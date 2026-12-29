//! Wardrobe Anywhere: open the Safehouse Wardrobe where the player stands, from Mod Settings.
//!
//! The pause menu cannot run the wardrobe itself, so the row is a choice like the Names rows:
//! *Off* or *Open on resume*. Picking the second arms it; once the pause menu has been closed for
//! [`RESUME_DELAY_MS`], the script-thread pump opens the wardrobe at the player (the same
//! `wardrobe::queue_open_locked` the trunk prompt uses). Choice rows are not saved in `mods.ini`,
//! so it never comes back armed at the next start.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::rva::{is_game_paused, log, ped_current_vehicle};
use crate::{sdk, wardrobe};

/// Waits this long after the pause menu closes (its closing button, the screen fading back).
const RESUME_DELAY_MS: u64 = 500;

static ANYWHERE: AtomicBool = AtomicBool::new(true);
static ARMED: AtomicBool = AtomicBool::new(false);
/// When the game was first seen unpaused while armed; 0 = not yet.
static UNPAUSED_AT_MS: AtomicU64 = AtomicU64::new(0);

const VALUES: [&str; 2] = ["Off", "Open on resume"];

extern "C" fn get_anywhere() -> bool {
    ANYWHERE.load(Ordering::Acquire)
}

extern "C" fn set_anywhere(on: bool) {
    ANYWHERE.store(on, Ordering::Release);
    if !on {
        disarm();
    }
    log(&format!("setting: Wardrobe Anywhere = {}", if on { "On" } else { "Off" }));
}

extern "C" fn open_values(ctx: *mut core::ffi::c_void, push: sdk::ValuesPush) {
    for v in VALUES {
        push(ctx, v.as_ptr(), v.len());
    }
}

extern "C" fn open_get() -> usize {
    usize::from(ARMED.load(Ordering::Acquire))
}

extern "C" fn open_set(i: usize) {
    if i == 1 {
        if !ANYWHERE.load(Ordering::Acquire) {
            log("anywhere: Open on resume picked while Wardrobe Anywhere is Off; not armed");
            return;
        }
        UNPAUSED_AT_MS.store(0, Ordering::Release);
        ARMED.store(true, Ordering::Release);
        log("anywhere: armed (opens when the pause menu closes)");
    } else {
        disarm();
    }
}

fn disarm() {
    ARMED.store(false, Ordering::Release);
    UNPAUSED_AT_MS.store(0, Ordering::Release);
}

pub fn register(group: &str) {
    sdk::register_switch(
        group,
        "car_wardrobe.anywhere",
        "Wardrobe Anywhere",
        "Lets Open Wardrobe below open the game's Safehouse Wardrobe where you stand, on foot, anywhere.",
        get_anywhere,
        set_anywhere,
    );
    let ok = sdk::register_choice(
        group,
        "car_wardrobe.open_anywhere",
        "Open Wardrobe",
        "Pick Open on resume, then close the pause menu: the Safehouse Wardrobe opens where you stand (on foot, with Wardrobe Anywhere On).",
        open_values,
        open_get,
        open_set,
    );
    if ok {
        log("sdk: registered Wardrobe Anywhere rows");
    } else {
        log("sdk: this bbc_mods.dll has no choice rows (bbc_sdk_register_choice); Open Wardrobe is unavailable");
    }
}

/// True while armed: the trunk prompt stays hidden so nothing else opens the wardrobe meanwhile.
pub fn is_armed() -> bool {
    ARMED.load(Ordering::Acquire)
}

/// From the script-thread pump, with the natives lock held.
pub fn pump_locked(ped: usize, now: u64) {
    if !ARMED.load(Ordering::Acquire) {
        return;
    }
    if !ANYWHERE.load(Ordering::Acquire) {
        disarm();
        return;
    }
    if is_game_paused() {
        UNPAUSED_AT_MS.store(0, Ordering::Release);
        return;
    }
    let since = UNPAUSED_AT_MS.load(Ordering::Acquire);
    if since == 0 {
        UNPAUSED_AT_MS.store(now.max(1), Ordering::Release);
        return;
    }
    if now.saturating_sub(since) < RESUME_DELAY_MS {
        return;
    }
    disarm();
    if wardrobe::is_session_active() {
        log("anywhere: not opened: the wardrobe is already open");
        return;
    }
    if ped_current_vehicle(ped) != 0 {
        log("anywhere: not opened: the player is in a vehicle");
        return;
    }
    if wardrobe::queue_open_locked(ped) {
        log("session: opened from Mod Settings > Wardrobe > Open Wardrobe (where the player stands)");
    } else {
        log("anywhere: not opened: the wardrobe could not be queued (see the lines above)");
    }
}
