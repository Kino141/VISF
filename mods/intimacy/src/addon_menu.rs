//! Input for an add-on menu that owns some buttons while it is open: the Cash Menu add-on
//! (`cash_menu.dll`) and the Lucia Shift add-on (`lucia_shift.dll`). (Kino141 fork addition.)
//!
//! One panel is open at a time: a capture names its owner ([`owner`]). While one owner's panel
//! is open, the other's open bind is not reported, and the panel buttons (`cash_give` /
//! `cash_take` / `cash_give_all` / `cash_close`) reach the open one. Lucia Shift opens with
//! `shift_menu` / `pad_shift_menu` ([`bit::SHIFT_PAD`] / [`bit::SHIFT_KEY`]).
//!
//! The core reads the menu's binds from `intimacy-keys.ini` on its input pass ([`frame`], from
//! `lib.rs::tick_frame`, free roam): `cash_menu` / `pad_cash_menu` (open), `cash_give`,
//! `cash_take`, `cash_give_all`, `cash_close` and their `pad_` ones. The add-on reads them on its
//! script frame through `visf_addon_menu_input_v1` (held now + pressed since its last read, so no
//! tap is lost between the two passes).
//!
//! While the add-on says its panel is open (`visf_addon_menu_capture_v1`, refreshed every frame),
//! the core skips its other free-roam hotkeys and switches the game's own actions on those pad
//! buttons off (`mandy_sink::hook_control_update`). A scene starting, the name box opening, or the
//! add-on not refreshing for [`STALE_MS`] ends that at once.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use crate::{gamepad, keybinds};

/// [`take_input`] bits.
pub mod bit {
    /// The pad open bind (`pad_cash_menu`). Shut: held / pressed alone (no LB/RB/LT/RT or other
    /// free-roam modifier held). Open: held / pressed at all (a tap closes).
    pub const OPEN_PAD: u32 = 1 << 0;
    /// The keyboard open bind (`cash_menu`), pressed.
    pub const OPEN_KEY: u32 = 1 << 1;
    /// `cash_give` / `pad_cash_give` (only while captured).
    pub const GIVE: u32 = 1 << 2;
    pub const TAKE: u32 = 1 << 3;
    pub const GIVE_ALL: u32 = 1 << 4;
    pub const CLOSE: u32 = 1 << 5;
    /// The Lucia Shift pad open bind (`pad_shift_menu`), like [`OPEN_PAD`].
    pub const SHIFT_PAD: u32 = 1 << 6;
    /// The Lucia Shift keyboard open bind (`shift_menu`), pressed.
    pub const SHIFT_KEY: u32 = 1 << 7;
}

/// Who holds the capture.
pub mod owner {
    pub const NONE: u32 = 0;
    /// The Cash Menu (`visf_addon_menu_capture_v1`).
    pub const CASH: u32 = 1;
    /// Lucia Shift (`visf_addon_menu_capture_as_v1`).
    pub const SHIFT: u32 = 2;
}

/// The add-on's capture lapses after this long without a refresh (its DLL stopped calling).
const STALE_MS: u64 = 500;
/// "Free" from an input pass older than this is not trusted (the pass stopped reaching [`frame`]).
const FREE_STALE_MS: u64 = 250;

static HELD: AtomicU32 = AtomicU32::new(0);
static PRESSED: AtomicU32 = AtomicU32::new(0);
static FREE_AT_MS: AtomicU64 = AtomicU64::new(0);
static CAPTURE_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static CAPTURE_OWNER: AtomicU32 = AtomicU32::new(owner::NONE);

fn blocked_now() -> bool {
    crate::is_scene_active() || crate::name_entry::is_open()
}

/// An add-on's panel owns its buttons now.
pub fn captured() -> bool {
    captured_by() != owner::NONE
}

/// Whose panel is open now ([`owner::NONE`] = none).
pub fn captured_by() -> u32 {
    if crate::now_ms() < CAPTURE_UNTIL_MS.load(Ordering::Acquire) && !blocked_now() {
        CAPTURE_OWNER.load(Ordering::Acquire)
    } else {
        owner::NONE
    }
}

/// The Cash Menu opens (`on`) or keeps open its panel, or closes it.
pub fn set_capture(on: bool) {
    set_capture_as(owner::CASH, on);
}

/// Add-on `who` opens (`on`) or keeps open its panel, or closes it. While another owner's panel
/// is open, opening is refused (returns `false`) and closing leaves that panel alone.
pub fn set_capture_as(who: u32, on: bool) -> bool {
    if who == owner::NONE {
        return false;
    }
    let holder = captured_by();
    if holder != owner::NONE && holder != who {
        return !on;
    }
    if on && !blocked_now() {
        CAPTURE_OWNER.store(who, Ordering::Release);
        CAPTURE_UNTIL_MS.store(crate::now_ms().saturating_add(STALE_MS), Ordering::Release);
        true
    } else {
        if holder == who {
            CAPTURE_UNTIL_MS.store(0, Ordering::Release);
            CAPTURE_OWNER.store(owner::NONE, Ordering::Release);
        }
        !on
    }
}

/// Nothing else owns the screen or these buttons: foreground, not paused, on foot, no scene,
/// modal, name box, pole or lap dance, escort prompt, phone or story scene.
pub fn is_free() -> bool {
    let at = FREE_AT_MS.load(Ordering::Acquire);
    at != 0 && crate::now_ms().saturating_sub(at) <= FREE_STALE_MS && !blocked_now()
}

/// `(held, pressed since the last call)` ([`bit`]).
pub fn take_input() -> (u32, u32) {
    (HELD.load(Ordering::Acquire), PRESSED.swap(0, Ordering::AcqRel))
}

/// The pad buttons the game must not act on while captured (`mandy_sink::hook_control_update`).
pub fn capture_pad_mask(binds: &keybinds::Bindings) -> u32 {
    use keybinds::PadAction as P;
    [P::CashMenu, P::ShiftMenu, P::CashGive, P::CashTake, P::CashGiveAll, P::CashClose]
        .iter()
        .map(|&a| {
            let b = binds.get_pad(a);
            b.modifier | b.button
        })
        .fold(0, |m, b| m | b)
}

/// One input pass (`lib.rs::tick_frame`, free roam). Returns `true` while captured: the caller
/// then skips its other free-roam hotkeys this frame.
#[allow(clippy::too_many_arguments)]
pub(crate) fn frame(
    now: u64,
    binds: &keybinds::Bindings,
    pad: &gamepad::PadState,
    keys: &crate::KeyLatch,
    foreground: bool,
    game_paused: bool,
    freeroam_mods: u32,
    freeroam_kb_mods: &keybinds::KbModSet,
) -> bool {
    use keybinds::{Action, PadAction};
    let on_foot = crate::local_player_ped().is_some_and(|p| crate::rva::ped_current_vehicle(p).is_none());
    let free = foreground
        && !game_paused
        && !crate::native_ui::is_modal_open()
        && on_foot
        && crate::escort::is_pole_dancing().is_none()
        && !crate::strip_club::is_lap_dancing()
        && !crate::prompt::has_escort_prompts()
        && !crate::rva::is_cellphone_active()
        && !crate::ambient::story_running();
    FREE_AT_MS.store(if free { now.max(1) } else { 0 }, Ordering::Release);

    let holder = captured_by();
    let open = holder != owner::NONE;
    let mut held = 0;
    let mut pressed = 0;

    // Open binds. Shut: only alone, since with LB / RB / LT / RT held they belong to other combos
    // and the game's own lock-on interactions (give weapon, give food, ...). While one panel is
    // open, only its own open bind is read (a tap closes it); the other's is left out.
    for (who, pa, a, pad_bit, key_bit) in [
        (owner::CASH, PadAction::CashMenu, Action::CashMenu, bit::OPEN_PAD, bit::OPEN_KEY),
        (owner::SHIFT, PadAction::ShiftMenu, Action::ShiftMenu, bit::SHIFT_PAD, bit::SHIFT_KEY),
    ] {
        if open && holder != who {
            continue;
        }
        let pb = binds.get_pad(pa);
        let both = pb.modifier | pb.button;
        if both != 0 {
            if open {
                if pad.held(both) {
                    held |= pad_bit;
                }
                if pad.bind_pressed_ex(pb.modifier, pb.button, 0) {
                    pressed |= pad_bit;
                }
            } else {
                let exclude = freeroam_mods | gamepad::BTN_LB | gamepad::BTN_RB | gamepad::BTN_LT | gamepad::BTN_RT;
                let others = exclude & !both;
                if pad.held(both) && (pb.modifier != 0 || !pad.any_held(others)) {
                    held |= pad_bit;
                }
                if pad.bind_pressed_ex(pb.modifier, pb.button, exclude) {
                    pressed |= pad_bit;
                }
            }
        }
        if keys.action_pressed_ex(binds, a, freeroam_kb_mods.as_slice()) {
            pressed |= key_bit;
        }
    }

    if open {
        for (pa, a, b) in [
            (PadAction::CashGive, Action::CashGive, bit::GIVE),
            (PadAction::CashTake, Action::CashTake, bit::TAKE),
            (PadAction::CashGiveAll, Action::CashGiveAll, bit::GIVE_ALL),
            (PadAction::CashClose, Action::CashClose, bit::CLOSE),
        ] {
            let p = binds.get_pad(pa);
            if pad.held(p.modifier | p.button) || keys.action_held(binds, a) {
                held |= b;
            }
            if pad.bind_pressed_ex(p.modifier, p.button, 0) || keys.action_pressed_ex(binds, a, &[]) {
                pressed |= b;
            }
        }
    }
    HELD.store(held, Ordering::Release);
    if pressed != 0 {
        PRESSED.fetch_or(pressed, Ordering::AcqRel);
    }
    open
}
