//! LT+Y test strip: strips (or dresses again) the nearest woman.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

pub(super) static TEST_STRIP_ENABLED: AtomicBool = AtomicBool::new(true);

/// LT+Y: strips the nearest woman (or dresses her again), for testing nude NPCs.
pub(super) fn test_strip_nearest_woman() {
    let Some(player) = local_player_ped() else { return };
    let Some(ppos) = entity_world_pos(player) else { return };
    let mut best: Option<(usize, f32)> = None;
    rva::for_each_live_ped(player, |ped, pos, _| {
        let d = pos.dist(ppos);
        if ped != player && d <= 10.0 && rva::is_ped_female_human(ped) && !rva::is_ped_dead_or_dying(ped) && best.is_none_or(|b| d < b.1) {
            best = Some((ped, d));
        }
    });
    let Some((ped, d)) = best else {
        undress::request_toast("INTIMACY", "No woman within 10 m", 2.5);
        return;
    };
    let stripping = undress::toggle_test_nude(ped);
    tracing::info!("intimacy[test_strip]: ped={ped:#x} ({d:.1} m) -> {}", if stripping { "stripped" } else { "dressed again" });
    undress::request_toast("INTIMACY", if stripping { "Test strip: she's nude" } else { "Test strip: dressed again" }, 2.5);
}

/// Test strip (Controller LT+Y, Mod Settings "Test Strip Button"): the nearest woman within
/// 10 m (not the player) is stripped, or dressed again if this button stripped her. Returns
/// `true` when the button was used this frame (`lib.rs::tick_frame`, free roam).
pub(super) fn frame(pad: &gamepad::PadState, game_paused: bool, freeroam_mods: u32) -> bool {
    if TEST_STRIP_ENABLED.load(Ordering::Relaxed)
        && !game_paused
        && pad.bind_pressed_ex(gamepad::BTN_LT, gamepad::BTN_Y, freeroam_mods | gamepad::BTN_LB | gamepad::BTN_RB)
    {
        test_strip_nearest_woman();
        return true;
    }
    false
}
