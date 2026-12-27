//! The context prompt row's buttons come from `intimacy-keys.ini` (`pad_row_primary`,
//! `pad_row_secondary`, `pad_row_cancel`; defaults Y, X, B): Lucia's dance / escort loops, the
//! stage show and the add-ons' `[Y]` prompt (LT+Y Knock Down) all use this row (`prompt.rs`
//! slots 6, 7, 8). A rebound button is written into the game's own prompt, so its icon and its
//! press follow the file; the keyboard key is the game's own key for that button.
//! (Kino141 fork addition.)

use crate::keybinds::{self, PadAction, PadBind};

const ROW: [PadAction; 3] = [PadAction::RowPrimary, PadAction::RowSecondary, PadAction::RowCancel];

/// The button `row` (0 = primary, 1 = secondary, 2 = cancel) should use.
pub(crate) fn bind(row: usize) -> PadBind {
    keybinds::current().get_pad(ROW[row.min(2)])
}

/// `row`'s button was pressed this frame (a single button: not with LB / RB held, as before).
pub(crate) fn pad_pressed(row: usize, pad: &crate::gamepad::PadState) -> bool {
    let b = bind(row);
    b != PadBind::NONE && pad.bind_pressed(b.modifier, b.button)
}

/// `row`'s button (all of a combo) is held.
pub(crate) fn pad_held(row: usize, pad: &crate::gamepad::PadState) -> bool {
    let b = bind(row);
    b != PadBind::NONE && pad.held(b.modifier | b.button)
}

/// What the row's prompt slot must be switched to, if anything: `None` while it still has the
/// game's own control and the file keeps the default, or while it already has `wanted`.
pub(crate) fn needs_sync(row: usize, current: Option<PadBind>) -> Option<PadBind> {
    decide(bind(row), keybinds::Bindings::pad_defaults(false)[ROW[row.min(2)].idx()], current)
}

fn decide(wanted: PadBind, default: PadBind, current: Option<PadBind>) -> Option<PadBind> {
    match current {
        // Untouched slot: the game's own control already is the default button.
        None if wanted == default => None,
        Some(c) if c == wanted => None,
        // Unbound in the file: keep the game's default rather than a prompt nobody can press.
        _ if wanted == PadBind::NONE => (current.is_some_and(|c| c != default)).then_some(default),
        _ => Some(wanted),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamepad::{BTN_LB, BTN_Y};

    #[test]
    fn only_a_changed_button_rewrites_the_prompt() {
        let y = PadBind::single(BTN_Y);
        let lb_y = PadBind::combo(BTN_LB, BTN_Y);
        assert_eq!(decide(y, y, None), None, "default, untouched slot: leave the game's control");
        assert_eq!(decide(lb_y, y, None), Some(lb_y), "rebound: write it");
        assert_eq!(decide(lb_y, y, Some(lb_y)), None, "already written");
        assert_eq!(decide(y, y, Some(lb_y)), Some(y), "back to the default: write it back");
        assert_eq!(decide(PadBind::NONE, y, Some(lb_y)), Some(y), "unbound: fall back to the default");
        assert_eq!(decide(PadBind::NONE, y, None), None);
    }
}
