//! Ambient NPC scenes (npc_sex.rs): two NPCs play a stage while the player keeps playing.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// An ambient NPC scene is bound (`SESSION.ambient_until_ms != 0`).
pub(super) static AMBIENT_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Its two peds (male, female), readable from any thread (`undress::hook_destroy_ped`).
pub(super) static AMBIENT_PEDS: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

/// An ambient NPC scene is playing (see `npc_sex.rs`).
pub(crate) fn is_ambient_scene_active() -> bool {
    AMBIENT_ACTIVE.load(Ordering::Acquire)
}

/// `ped` is one of the two peds in the ambient NPC scene.
pub(crate) fn is_ambient_actor(ped: usize) -> bool {
    ped != 0 && AMBIENT_ACTIVE.load(Ordering::Acquire) && AMBIENT_PEDS.iter().any(|p| p.load(Ordering::Acquire) == ped)
}

/// The game is deleting a ped of the ambient NPC scene (`undress::hook_destroy_ped`, game thread,
/// inside `CPed::Destroy`). Unbinds the skeleton at once (atomics only), so no pose hook touches
/// the freed ped; `tick_ambient` sees it gone on the next frame and stops the scene.
pub(crate) fn on_ambient_ped_destroyed(ped: usize) {
    skeleton::clear();
    for p in &AMBIENT_PEDS {
        let _ = p.compare_exchange(ped, 0, Ordering::AcqRel, Ordering::Acquire);
    }
}

/// Runs `f` over the loaded packs (`None` if the pack list is poisoned).
pub(crate) fn with_packs<R>(f: impl FnOnce(&[AnimPack]) -> R) -> Option<R> {
    packs().lock().ok().map(|guard| f(&guard))
}

/// Packs usable for a free-standing ambient scene: general/bed packs, not first person and not
/// Lucia's own (`lucia_*`, posed for her body).
pub(crate) fn is_ambient_pack(p: &AnimPack) -> bool {
    pack_matches_anchor(p, None) && !p.first_person_pack && !p.id.starts_with("lucia_")
}

/// Starts an ambient scene between two NPCs at `spot` (a clear place near `female`, standing height): `male` is actor0, `female`
/// actor1, playing stage `stage_idx` of pack `pack_idx` until `until_ms`. Unlike `start_scene` it
/// leaves the camera, controls, prompts, rumble, toasts, `[sounds]` and rewards alone; the player
/// keeps playing. Only when no other scene is bound. Frame thread (same as `start_scene`).
pub(crate) fn start_ambient_scene(male: usize, female: usize, pack_idx: usize, stage_idx: usize, spot: Vec3, until_ms: u64) -> bool {
    let busy = if SCENE_ACTIVE.load(Ordering::Acquire) {
        Some("a player scene is running")
    } else if is_ambient_scene_active() {
        Some("another NPC scene is running")
    } else if !is_ped_live(male) || !is_ped_live(female) {
        Some("one of them is gone")
    } else if SESSION.lock().map(|s| s.active).unwrap_or(true) {
        Some("a session is active")
    } else {
        None
    };
    if let Some(why) = busy {
        tracing::info!("intimacy[npc_sex]: scene not started: {why}");
        return false;
    }
    let picked = with_packs(|packs| {
        let p = packs.get(pack_idx)?;
        let st = p.stages.get(stage_idx)?;
        Some((
            p.name.clone(),
            st.id.clone(),
            st.label.clone(),
            st.clip.fps,
            st.clip.frame_count,
            st.clip.looping,
            st.default_speed,
            st.penis_bend_deg,
            st.oral_mouth_open,
            st.oral_role,
            st.contact_mode,
            st.depth_limit_m,
            st.baked_alignment,
            st.clip.actors.clone(),
        ))
    })
    .flatten();
    let Some((pack_name, stage_id, label, fps, fc, looping, speed, bend, mouth, oral_role, contact, depth, baked, clips)) = picked
    else {
        tracing::info!("intimacy[npc_sex]: scene not started: stage {pack_idx}/{stage_idx} not loaded");
        return false;
    };
    let Some(fpos) = entity_world_pos(female) else {
        tracing::info!("intimacy[npc_sex]: scene not started: her position is unreadable");
        return false;
    };
    AMBIENT_PEDS[0].store(male, Ordering::Release);
    AMBIENT_PEDS[1].store(female, Ordering::Release);
    let yaw = entity_yaw(female);
    // `spot` passed `npc_sex`'s area check (flat, nothing within the pose's reach); the usual
    // boundary pass only snaps it to the floor and nudges it from anything it still touches.
    let anchor = rva::adjust_anchor_for_boundaries(spot, yaw);
    let male_pre = (entity_world_pos(male).unwrap_or(anchor), entity_yaw(male));
    if clips.len() != 2
        || !skeleton::set_stage(&stage_id, anchor, yaw, &[male, female], fps, fc, looping, &clips, bend, mouth, oral_role, contact, depth, baked, None, false)
    {
        tracing::warn!("intimacy[npc_sex]: could not bind {male:#x} + {female:#x}");
        return false;
    }
    let (_, pos0, yaw0) = skeleton::actor_world_transform(0).unwrap_or((male, anchor, yaw));
    let (_, pos1, yaw1) = skeleton::actor_world_transform(1).unwrap_or((female, anchor, yaw));
    // He steps back to where he stood when he asked; she stays where she was.
    undress::request_lock_actors(male, pos0, yaw0, female, pos1, yaw1, Some(male_pre), Some((fpos, yaw)), None, true);
    undress::request_strip(male, StripLevel::Full, false);
    undress::request_strip(female, StripLevel::Full, true);
    let now = now_ms();
    if let Ok(mut s) = SESSION.lock() {
        *s = SceneSession {
            active: true,
            climax_clip_active: false,
            outfits: outfit::Controls::new(),
            from_mandy_sink: false,
            bikini_mode: false,
            player_is_actor1: false,
            anchor_filter: None,
            car_exit: None,
            locked_vehicle: None,
            car_constraint: None,
            actor0: male,
            actor1: female,
            anchor,
            anchor_yaw: yaw,
            pack_idx,
            stage_idx,
            speed,
            strip_level: StripLevel::Full,
            started_ms: now,
            ambient_until_ms: until_ms.max(1),
            guests: None,
        };
    }
    AMBIENT_ACTIVE.store(true, Ordering::Release);
    AMBIENT_SENT_SPEED_BITS.store(0, Ordering::Relaxed);
    voice::set_scene_cast(male, female);
    audio::start_scene_audio(male, female, &stage_id, &label, mouth, oral_role, speed, now);
    face::start_scene(&stage_id, &label, mouth, oral_role, speed, now);
    // OCum 3D: armed as for the player's scene (`lib.rs` scene start), so the finisher's climax
    // beat (`finisher.rs` `trigger_climax`) has a scene to fire in.
    climax::on_scene_start(contact, oral_role, &stage_id, &label, now);
    tracing::info!(
        "intimacy[npc_sex]: scene STARTED {male:#x} + {female:#x}, '{pack_name}' / '{label}', {} ms",
        until_ms.saturating_sub(now)
    );
    crate::vehicle_watch::on_scene_start(anchor, now);
    true
}

/// Playing Lucia, she accepted a man who asked her (`npc_sex.rs`): a normal VISF scene with full
/// controls where she stands, and he pays her when it is finished (`[npc_sex] lucia_pay_*`).
pub(crate) fn start_npc_asked_scene(male: usize) -> bool {
    let Some(player) = local_player_ped() else { return false };
    if !rva::is_lucia_ped(player) || !is_ped_live(male) {
        return false;
    }
    let Some(ppos) = entity_world_pos(player) else { return false };
    let yaw = entity_yaw(player);
    let anchor = rva::adjust_anchor_for_boundaries(ppos, yaw);
    let roles = resolve_scene_roles_for(player, male, true);
    if start_scene(None, roles.actor0, roles.actor1, true, anchor, yaw, false, OutfitChoice::Auto, None, None, None, None)
        && is_scene_active()
    {
        rewards::mark_npc_asked(roles.actor0, roles.actor1);
        return true;
    }
    false
}

/// `stop_scene`'s ambient half: releases both NPCs without touching the player's camera or
/// controls, and pays nothing (except a watched arranged scene, `arrange_scene.rs`). Both get back what the scene took off (she was nude below before,
/// so she stays nude); women left nude earlier by the player stay outfit-locked.
pub(super) fn stop_ambient_scene(male: usize, female: usize, reason: &str) {
    skeleton::clear();
    face::clear();
    audio::request_stop_scene_audio();
    voice::clear_scene_cast();
    // OCum 3D: as the player's scene stop (marks linger, then clear).
    climax::on_scene_stop();
    undress::request_restore_all_keeping_locks(0);
    undress::request_unlock_all();
    npc_sex::on_ambient_scene_ended(male, female, reason == "ambient done");
    arrange_scene::on_ambient_scene_ended(male, female, reason == "ambient done", now_ms());
    tracing::info!("intimacy[npc_sex]: scene STOPPED ({reason})");
    crate::vehicle_watch::on_scene_end(now_ms());
}

/// NPC pair speed `elapsed_ms` into the scene: `start_speed`, eased (smoothstep) up to
/// `high_speed` over `ramp_seconds`, then held.
pub(super) fn npc_sex_speed(elapsed_ms: u64, t: &extra_switches::Tuning) -> f32 {
    let ramp_ms = (t.npc_sex_ramp_secs * 1_000.0).max(1.0);
    let x = (elapsed_ms as f32 / ramp_ms).clamp(0.0, 1.0);
    let e = x * x * (3.0 - 2.0 * x);
    t.npc_sex_start_speed + (t.npc_sex_high_speed - t.npc_sex_start_speed) * e
}

/// Last speed sent to the voices and face for an NPC pair (bits of an `f32`; 0 = none yet).
pub(super) static AMBIENT_SENT_SPEED_BITS: AtomicU32 = AtomicU32::new(0);

/// One frame of an ambient NPC scene. Returns `true` when the scene was stopped this frame.
pub(super) fn tick_ambient(now: u64, dt: f32, speed: f32, actor0: usize, actor1: usize, ambient_until: u64) -> bool {
    // A deleted actor's slot can be reused within a frame, so `is_ped_live` alone is not enough.
    let deleted = AMBIENT_PEDS[0].load(Ordering::Acquire) != actor0 || AMBIENT_PEDS[1].load(Ordering::Acquire) != actor1;
    if deleted || !is_ped_live(actor0) || !is_ped_live(actor1) {
        stop_scene("actor despawned");
        return true;
    }
    if finisher::is_running() {
        if finisher::tick(now, false) {
            finisher::queue_after_scene_anims(now, actor0, actor1, getup::limp_allowed());
            stop_scene("ambient done");
            return true;
        }
    } else if now >= ambient_until && !finisher::begin_quiet(now, actor0, actor1, speed) {
        // Finishers switched off: the scene just ends, as the player's does.
        finisher::queue_after_scene_anims(now, actor0, actor1, false);
        stop_scene("ambient done");
        return true;
    }
    getup::finisher_clip_step(now);
    // OCum 3D simulation, as the player's scene frame (`lib.rs`); NPC scenes have no climax
    // body clip, so its events need nothing here.
    let paused = rva::is_game_paused();
    let _ = ocumstick::try_catch("OCUM CLIMAX ERROR", "climax::tick_main (NPC scene)", || -> Result<climax::ClimaxTickEvent, String> {
        Ok(climax::tick_main(now, paused, None))
    });
    match finisher::male_tremor(now) {
        Some((amp, hz)) => skeleton::set_male_tremor(amp, hz),
        None => skeleton::set_male_tremor(0.0, 1.0),
    }
    let speed = match finisher::speed_override(now) {
        Some(fs) => {
            audio::update_speed(fs);
            face::update_speed(fs);
            fs
        }
        None => {
            // The ramp: voices and face follow in 0.05 steps, not every frame.
            let sent = f32::from_bits(AMBIENT_SENT_SPEED_BITS.load(Ordering::Relaxed));
            if (speed - sent).abs() >= 0.05 {
                AMBIENT_SENT_SPEED_BITS.store(speed.to_bits(), Ordering::Relaxed);
                audio::update_speed(speed);
                face::update_speed(speed);
            }
            speed
        }
    };
    skeleton::advance_clock(dt, speed);
    if skeleton::take_cabin_auto_dirty() {
        for i in 0..2 {
            if let Some((ped, pos, yaw)) = skeleton::actor_world_transform(i) {
                undress::update_locked_target(ped, pos, yaw);
            }
        }
    }
    if now.saturating_sub(LAST_REFRESH_MS.load(Ordering::Relaxed)) >= 1000 {
        LAST_REFRESH_MS.store(now, Ordering::Relaxed);
        skeleton::refresh_attached_bones();
    }
    false
}

#[cfg(test)]
pub(super) mod npc_speed_tests {
    use super::*;

    #[test]
    fn npc_pace_starts_slow_builds_to_high_and_holds() {
        let t = extra_switches::Tuning::DEFAULT;
        assert!((npc_sex_speed(0, &t) - t.npc_sex_start_speed).abs() < 1e-4);
        let ramp = (t.npc_sex_ramp_secs * 1_000.0) as u64;
        let mid = npc_sex_speed(ramp / 2, &t);
        assert!(mid > t.npc_sex_start_speed && mid < t.npc_sex_high_speed);
        assert!((npc_sex_speed(ramp, &t) - t.npc_sex_high_speed).abs() < 1e-4);
        assert!((npc_sex_speed(ramp * 10, &t) - t.npc_sex_high_speed).abs() < 1e-4, "held, never top speed");
        assert!(t.npc_sex_high_speed < t.max_speed, "high, not the top");
        let mut prev = 0.0;
        for ms in (0..=ramp).step_by(100) {
            let s = npc_sex_speed(ms, &t);
            assert!(s >= prev - 1e-5, "never slows while building");
            prev = s;
        }
    }
}

/// `lib.rs::tick_frame` step for the session. An ambient NPC scene: NPC pairs start slow and
/// quickly build to a high pace (`[npc_sex] start_speed / high_speed / ramp_seconds`) instead of
/// the stage's own speed; when its time is up he finishes and they get up exactly as in the
/// player's scenes, then it ends. The player's camera, controls and prompts carry on as if no
/// scene were running. Returns `None` when the frame is done, else `(player scene active, speed)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn frame(
    now: u64,
    dt: f32,
    active: bool,
    speed: f32,
    actor0: usize,
    actor1: usize,
    ambient_until: u64,
    started_ms: u64,
) -> Option<(bool, f32)> {
    if ambient_until == 0 {
        return Some((active, speed));
    }
    let speed = npc_sex_speed(now.saturating_sub(started_ms), &extra_switches::get());
    if active && tick_ambient(now, dt, speed, actor0, actor1, ambient_until) {
        return None;
    }
    Some((false, speed))
}
