//! After the finisher: the frame step that runs the finisher and its climax clip, and End Scene
//! with finishers on. When the finisher ends, the scene ends and she goes limp (he too when his
//! time is above 0; `limp.rs`) instead of the old get-up clip.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// The scene that is ending may go limp: not in a car seat or on a hood/trunk, where a ragdoll
/// would fall through the car or off it.
pub(super) fn limp_allowed() -> bool {
    let car = SESSION.lock().ok().and_then(|s| s.car_constraint);
    let ok = !matches!(car, Some(furniture::CarSceneConstraint::Cabin(_) | furniture::CarSceneConstraint::Hood(_)));
    if !ok {
        tracing::info!("intimacy[limp]: skipped (car seat / hood scene)");
    }
    ok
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

/// `lib.rs::tick_frame` step while the player's scene runs: the finisher (then the limp and hurt
/// animations after the scene), the man's tremor, and the speed the finisher drives. Returns
/// `None` when the scene ended this frame, else the speed.
pub(super) fn scene_frame(now: u64, actor0: usize, actor1: usize, speed: f32) -> Option<f32> {
    // Endings follow the finisher: with finishers on, climax.rs may not end the scene or start one
    // by timer itself (its public setters; its OCum effect is fired from finisher.rs).
    if finisher::finishers_enabled() {
        climax::set_auto_mode(0);
        climax::set_end_scene_after(false);
    }
    if finisher::is_running() && finisher::tick(now, false) {
        finisher::queue_after_scene_anims(now, actor0, actor1, limp_allowed());
        stop_scene("user exit");
        return None;
    }
    finisher_clip_step(now);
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
        None => speed,
    })
}

/// End Scene pressed (no exit pending). During the finisher (second press): skips to its end (and
/// the limp). Otherwise starts the finisher when finishers are on. Returns `true` when it handled
/// the press; `false` leaves upstream's delayed exit to run.
pub(super) fn on_end_scene_pressed() -> bool {
    let (a0, a1, speed) = SESSION.lock().map_or((0, 0, 1.0), |s| (s.actor0, s.actor1, s.speed));
    if finisher::is_running() {
        finisher::tick(now_ms(), true);
        finisher::queue_after_scene_anims(now_ms(), a0, a1, limp_allowed());
        stop_scene("user exit");
        return true;
    }
    if finisher::begin(now_ms(), a0, a1, speed) {
        scene_toast("INTIMACY", "Cumming... (End Scene again to skip)", 3.0);
        return true;
    }
    false
}
