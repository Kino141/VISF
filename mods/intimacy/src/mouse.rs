//! Mouse deltas and scroll-wheel detents for the scene orbit camera and `WheelUp` / `WheelDown` binds.
//!
//! - Windows: a standalone Win32 Raw Input listener on a hidden `HWND_MESSAGE` thread (or a
//!   read-only tap on the host's `GetRawInputData` import when the host already owns raw mouse
//!   input), receiving relative hardware deltas (`lLastX`, `lLastY`) and wheel detents
//!   (`RI_MOUSE_WHEEL`) without touching the launcher's window procedure.
//! - Linux (PengVIn): the host's mouse listener calls [`feed`] with raw deltas, held buttons and
//!   wheel notches; notches are scaled to Win32's 120 units so every consumer stays the same.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

static STARTED: AtomicBool = AtomicBool::new(false);
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
static ACCUM_DX: AtomicI32 = AtomicI32::new(0);
static ACCUM_DY: AtomicI32 = AtomicI32::new(0);
static ACCUM_WHEEL: AtomicI32 = AtomicI32::new(0);
/// Always-on scroll wheel accumulator for KB+M `WheelUp` / `WheelDown` keybinds (even outside scenes).
static ACCUM_BIND_WHEEL: AtomicI32 = AtomicI32::new(0);
/// Always-on mouse movement/button activity latch for live KB+M vs Controller prompt icon switching.
static MOUSE_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Accumulates one mouse packet: relative motion (only while the orbit camera captures), wheel
/// detents in Win32 units (`120` per notch, `+` = away from the user), and the activity latch.
fn record(dx: i32, dy: i32, wheel: i32, activity: bool, relative: bool, orbit_capture: bool) {
    if activity {
        MOUSE_ACTIVE.store(true, Ordering::Relaxed);
    }
    if wheel != 0 {
        ACCUM_BIND_WHEEL.fetch_add(wheel, Ordering::Relaxed);
    }
    if !orbit_capture {
        return;
    }
    if relative {
        if dx != 0 {
            ACCUM_DX.fetch_add(dx, Ordering::Relaxed);
        }
        if dy != 0 {
            ACCUM_DY.fetch_add(dy, Ordering::Relaxed);
        }
    }
    if wheel != 0 {
        ACCUM_WHEEL.fetch_add(wheel, Ordering::Relaxed);
    }
}

/// Enables or disables accumulating raw mouse deltas (clears any queued deltas when turned off).
pub fn set_capture(on: bool) {
    let prev = CAPTURE_ACTIVE.swap(on, Ordering::Relaxed);
    if !on || !prev {
        ACCUM_DX.store(0, Ordering::Relaxed);
        ACCUM_DY.store(0, Ordering::Relaxed);
        ACCUM_WHEEL.store(0, Ordering::Relaxed);
    }
}

/// Drains accumulated `(dx, dy, wheel_notches_120)` since the previous frame.
pub fn take_deltas() -> (i32, i32, i32) {
    let dx = ACCUM_DX.swap(0, Ordering::Relaxed);
    let dy = ACCUM_DY.swap(0, Ordering::Relaxed);
    let wh = ACCUM_WHEEL.swap(0, Ordering::Relaxed);
    (dx, dy, wh)
}

/// Drains raw scroll-wheel detents for `WheelUp` / `WheelDown` keybinds (call once per frame).
pub fn take_bind_wheel() -> i32 {
    ACCUM_BIND_WHEEL.swap(0, Ordering::Relaxed)
}

/// Returns true once if any raw mouse movement, click, or scroll occurred since last poll.
pub fn take_mouse_activity() -> bool {
    MOUSE_ACTIVE.swap(false, Ordering::Relaxed)
}

// Linux (PengVIn): mouse reports come from the host instead of Raw Input. See `mouse/host_feed.rs`.
#[cfg(not(windows))]
mod host_feed;
#[cfg(not(windows))]
pub use host_feed::{feed, start};

#[cfg(windows)]
pub use win32::start;

#[cfg(windows)]
mod win32;
