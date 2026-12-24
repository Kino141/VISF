//! The fork runs scene endings through `finisher.rs`; from upstream's climax it uses only the
//! OCum 3D effect (ropes, droplets, sticky splatters, shaft pulses, climax face). Its own endings
//! stay off: no auto-climax timer, no paired climax body clip, no end-scene-after-climax, no speed
//! change and no climax vocals (the finisher yells).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Fires the OCum effect for the finisher's climax beat. `false` when effects are off or no scene
/// is tracked by climax.
pub fn trigger_visual(now_ms: u64, source: &str) -> bool {
    if trigger_climax(now_ms, source).is_none() {
        return false;
    }
    if let Ok(mut rt) = RUNTIME.lock() {
        rt.pending_audio_burst = false;
        rt.afterglow_sigh_fired = true;
    }
    true
}

/// `lib.rs::tick_frame`: steps the OCum simulation. Climax's own events are ignored.
pub fn tick_visuals(now_ms: u64, game_paused: bool) {
    AUTO_MODE.store(AutoClimaxMode::Manual as u8, Ordering::Relaxed);
    END_SCENE_AFTER.store(false, Ordering::Relaxed);
    let _ = tick_main(now_ms, game_paused, None);
}
