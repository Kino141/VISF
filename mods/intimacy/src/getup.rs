//! Post-finisher get-up clip (built-in getup.panim or after-finisher/getup.panim override).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// `now_ms()` at which the get-up ends and the scene stops (`0` = not getting up).
pub(super) static GETUP_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

/// Get-up playback speed (`[getup] speed`), as `f32` bits.
pub(super) static GETUP_SPEED_BITS: AtomicU32 = AtomicU32::new(0x3F80_0000);

/// Optional override of the embedded get-up clip, inside the packs folder (a folder without a
/// `pack.json`, so the pack loader skips it).
pub(super) const GETUP_OVERRIDE_REL: &str = "after-finisher/getup.panim";

/// The get-up clip (`tools/intimacy/build_getup_from_mocap.py`, from mocap): actor0 (male) rises
/// from a kneel, actor1 (female) from lying on her back. `packs/after-finisher/getup.panim` is
/// used when present and valid, otherwise the copy embedded in the DLL.
pub(super) fn getup_clip() -> Option<&'static pack::PanimClip> {
    static CLIP: OnceLock<Option<pack::PanimClip>> = OnceLock::new();
    CLIP.get_or_init(|| {
        if let Some(path) = pack::packs_dir().map(|d| d.join(GETUP_OVERRIDE_REL)) {
            if path.is_file() {
                match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| pack::parse_panim(&b)) {
                    Ok(c) if c.actors.len() >= 2 => {
                        tracing::info!("intimacy[getup]: using {} ({:.2} s)", path.display(), c.duration);
                        return Some(c);
                    }
                    Ok(_) => tracing::warn!(
                        "intimacy[getup]: {} has fewer than 2 actors; using the built-in clip",
                        path.display()
                    ),
                    Err(e) => tracing::warn!(
                        "intimacy[getup]: {} unreadable ({e}); using the built-in clip",
                        path.display()
                    ),
                }
            }
        }
        match pack::parse_panim(include_bytes!("../assets/getup.panim")) {
            Ok(c) if c.actors.len() >= 2 => Some(c),
            Ok(_) => {
                tracing::warn!("intimacy[getup]: built-in clip has fewer than 2 actors; get-up disabled");
                None
            }
            Err(e) => {
                tracing::warn!("intimacy[getup]: built-in clip unreadable ({e}); get-up disabled");
                None
            }
        }
    })
    .as_ref()
}

pub(super) fn getup_running() -> bool {
    GETUP_UNTIL_MS.load(Ordering::Acquire) != 0
}

/// After the finisher: cross-fades both actors into the get-up clip (he gets up from a kneel, she
/// from lying on her back). `false` when off (`[getup] enabled = 0`), in a car seat or on a hood/trunk,
/// or the clip could not start; the caller then ends the scene at once.
pub(super) fn try_start_getup(now: u64) -> bool {
    let t = extra_switches::get();
    if !t.getup {
        return false;
    }
    if finisher::game_getup_configured() {
        tracing::info!("intimacy[getup]: built-in clip skipped (the [getup] game animation plays after the scene)");
        return false;
    }
    let Some(clip) = getup_clip() else { return false };
    let (active, a0, a1, anchor, anchor_yaw, car_constraint) = {
        let Ok(s) = SESSION.lock() else { return false };
        (s.active, s.actor0, s.actor1, s.anchor, s.anchor_yaw, s.car_constraint)
    };
    if !active {
        return false;
    }
    if matches!(
        car_constraint,
        Some(furniture::CarSceneConstraint::Cabin(_) | furniture::CarSceneConstraint::Hood(_))
    ) {
        tracing::info!("intimacy[getup]: skipped (car seat / hood scene)");
        return false;
    }
    if !skeleton::set_stage(
        "getup",
        anchor,
        anchor_yaw,
        &[a0, a1],
        clip.fps,
        clip.frame_count,
        false,
        &clip.actors,
        0.0,
        0.0,
        pack::OralRole::None,
        pack::ContactMode::None,
        0.12,
        false,
        car_constraint,
        true,
    ) {
        tracing::warn!("intimacy[getup]: set_stage failed; ending the scene");
        return false;
    }
    if let Some((ped0, pos0, yaw0)) = skeleton::actor_world_transform(0) {
        undress::update_locked_target(ped0, pos0, yaw0);
    }
    if let Some((ped1, pos1, yaw1)) = skeleton::actor_world_transform(1) {
        undress::update_locked_target(ped1, pos1, yaw1);
    }
    audio::request_stop_scene_audio();
    let speed = t.getup_speed;
    GETUP_SPEED_BITS.store(speed.to_bits(), Ordering::Relaxed);
    // A short hold on the last (standing) frame so the hand-off to the game is not mid-motion.
    let ms = (clip.duration / speed * 1000.0) as u64 + 250;
    GETUP_UNTIL_MS.store(now.saturating_add(ms).max(1), Ordering::Release);
    tracing::info!("intimacy[getup]: started ({ms} ms at {speed:.2}x)");
    true
}

#[cfg(test)]
pub(super) mod getup_tests {
    #[test]
    fn built_in_getup_clip_parses() {
        let clip = crate::pack::parse_panim(include_bytes!("../assets/getup.panim")).expect("assets/getup.panim parses");
        assert!(!clip.looping, "plays once, holds the last (standing) frame");
        assert!((3.0..9.0).contains(&clip.duration), "{}", clip.duration);
        assert_eq!(clip.actors.len(), 2);
        assert_eq!((clip.actors[0].rig_kind, clip.actors[1].rig_kind), (0, 1), "male actor0, female actor1");
        let root = crate::math::joaat32("SKEL_ROOT");
        for a in &clip.actors {
            assert!(a.tracks.len() >= 70, "full body");
            let r = a.tracks.iter().find(|t| t.bone_hash == root).expect("ROOT track");
            let trans = r.trans.as_ref().expect("ROOT translation");
            // Starts low (kneeling / lying), ends standing (ped origin ~1 m above the feet).
            assert!(trans[0].z < -0.4, "start {:?}", trans[0]);
            assert!(trans.last().unwrap().z > -0.25, "end {:?}", trans.last());
        }
    }
}

/// The running scene's stage has a matched climax clip (`<pack>__<stage>` in `climax\`) that
/// `activate_climax_body_clip` would play. Stages without one (the foot packs, ...) keep the
/// loop: the finisher only fires OCum there.
fn has_matched_climax_clip() -> bool {
    let Some(cpack) = climax_pack() else { return false };
    let Some((pack_idx, stage_idx)) = SESSION.lock().ok().map(|s| (s.pack_idx, s.stage_idx)) else { return false };
    let Ok(guard) = packs().lock() else { return false };
    let Some(pack) = guard.get(pack_idx) else { return false };
    let Some(st) = pack.stages.get(stage_idx) else { return false };
    let key = format!("{}__{}", pack.id, st.id);
    st.uses_paired_finish() && cpack.stages.iter().any(|c| c.id == key)
}

/// The finisher's climax clip (`finisher::ClipState`), every scene frame (player and ambient):
/// starts the matched clip at the climax beat, and once it has played (or a stage switch cut it)
/// blends back to the loop and starts the recovery.
pub(super) fn finisher_clip_step(now: u64) {
    if finisher::take_clip_request() {
        if !has_matched_climax_clip() {
            tracing::info!("intimacy[finisher]: no matched climax clip for this stage, OCum only");
            return;
        }
        activate_climax_body_clip(now);
        if SESSION.lock().is_ok_and(|s| s.active && s.climax_clip_active) {
            finisher::clip_started();
        }
        return;
    }
    if finisher::clip_state() != finisher::ClipState::Playing {
        return;
    }
    if SESSION.lock().is_ok_and(|s| s.climax_clip_active) && skeleton::reached_last_frame() {
        restore_stage_after_climax(now);
    }
    if !SESSION.lock().is_ok_and(|s| s.climax_clip_active) {
        finisher::clip_done(now);
    }
}

/// `lib.rs::tick_frame` step while the player's scene runs: the finisher, then the get-up clip (or
/// the game's get-up / hurt animations after the scene), the man's tremor, and the speed the
/// finisher or get-up drives. Returns `None` when the scene ended this frame, else the speed.
pub(super) fn scene_frame(now: u64, actor0: usize, actor1: usize, speed: f32) -> Option<f32> {
    // Endings follow the finisher: with finishers on, climax.rs may not end the scene or start one
    // by timer itself (its public setters; its OCum effect is fired from finisher.rs).
    if finisher::finishers_enabled() {
        climax::set_auto_mode(0);
        climax::set_end_scene_after(false);
    }
    if finisher::is_running() && finisher::tick(now, false) && !try_start_getup(now) {
        // No built-in get-up: the game's get-up (if set) and hurt animations play after the scene.
        finisher::queue_after_scene_anims(now, actor0, actor1, true);
        stop_scene("user exit");
        return None;
    }
    finisher_clip_step(now);
    let getup_until = GETUP_UNTIL_MS.load(Ordering::Acquire);
    if getup_until != 0 && now >= getup_until {
        tracing::info!("intimacy[getup]: done");
        finisher::queue_after_scene_anims(now, actor0, actor1, false);
        stop_scene("user exit");
        return None;
    }
    match finisher::male_tremor(now) {
        Some((amp, hz)) => skeleton::set_male_tremor(amp, hz),
        None => skeleton::set_male_tremor(0.0, 1.0),
    }
    Some(match finisher::speed_override(now) {
        Some(fs) => {
            audio::update_speed(fs);
            face::update_speed(fs);
            fs
        }
        None if getup_until != 0 => f32::from_bits(GETUP_SPEED_BITS.load(Ordering::Relaxed)),
        None => speed,
    })
}

/// End Scene pressed (no exit pending). During the get-up: skips the rest of it. During the
/// finisher (second press): skips to its end. Otherwise starts the finisher when finishers are
/// on. Returns `true` when it handled the press; `false` leaves upstream's delayed exit to run.
pub(super) fn on_end_scene_pressed() -> bool {
    let (a0, a1, speed) = SESSION.lock().map_or((0, 0, 1.0), |s| (s.actor0, s.actor1, s.speed));
    if getup_running() {
        finisher::queue_after_scene_anims(now_ms(), a0, a1, false);
        stop_scene("user exit");
        return true;
    }
    if finisher::is_running() {
        finisher::tick(now_ms(), true);
        finisher::queue_after_scene_anims(now_ms(), a0, a1, true);
        stop_scene("user exit");
        return true;
    }
    if finisher::begin(now_ms(), a0, a1, speed) {
        scene_toast("INTIMACY", "Cumming... (End Scene again to skip)", 3.0);
        return true;
    }
    false
}
