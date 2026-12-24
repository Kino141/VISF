//! Linux (PengVIn): mouse reports come from the host instead of Raw Input.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Mouse buttons last reported by the host (Linux), for the activity latch.
#[cfg(not(windows))]
static LAST_BUTTONS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Linux (PengVIn): one host mouse report — held buttons (bit 0 left, 1 right, 2 middle, 3 X1,
/// 4 X2), raw relative motion, and wheel notches (`+` = up).
#[cfg(not(windows))]
pub fn feed(buttons: u8, dx: i32, dy: i32, wheel_notches: i32) {
    bbc_mods::platform::set_mouse_buttons(buttons);
    let changed = LAST_BUTTONS.swap(buttons, Ordering::Relaxed) != buttons;
    let wheel = wheel_notches.saturating_mul(120);
    let activity = dx != 0 || dy != 0 || wheel != 0 || changed;
    record(dx, dy, wheel, activity, true, CAPTURE_ACTIVE.load(Ordering::Relaxed));
}

/// Linux (PengVIn): mouse input arrives through [`feed`]; nothing to start.
#[cfg(not(windows))]
pub fn start() {
    if !STARTED.swap(true, Ordering::AcqRel) {
        tracing::info!("intimacy: mouse orbit & scroll-wheel input fed by the host (PengVIn)");
    }
}
