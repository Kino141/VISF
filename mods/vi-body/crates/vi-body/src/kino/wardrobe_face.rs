//! The face sliders as rows of the Safehouse Wardrobe's Body Studio tab ("Face, Skin & Eyes").
//!
//! `wardrobe_studio.rs` lists `WardrobeRowKind::Kino(i)` rows (one per `face_sculpt::FEATURES`
//! entry) and hands their label, Left / Right and reset to this file. The rows edit the character
//! in the wardrobe and share their values with the Mod Settings rows (`face_settings.rs`), so a
//! change shows in both. Every entry point is panic-guarded.

use body_core::CharacterSlot;

use super::face_sculpt::{FEATURES, PCT_MAX, PCT_STEP};
use super::face_settings;
use super::guard::guard;

/// How many wardrobe rows the face sliders take (`Kino(0)` .. `Kino(ROWS - 1)`).
pub const ROWS: u8 = 42;
const _: () = assert!(FEATURES.len() == ROWS as usize, "wardrobe_studio.rs lists one Kino row per feature");

/// Left / Right step in percent: fine (held modifier) or normal.
const FINE_STEP: i32 = PCT_STEP;
const STEP: i32 = 25;

/// `[====----]`-style bar for `v` in `-PCT_MAX ..= PCT_MAX` (same look as the lip rows).
fn bar(v: i32) -> String {
    let filled = ((v + PCT_MAX) * 8 / (2 * PCT_MAX)).clamp(0, 8) as usize;
    format!("[{}{}]", "=".repeat(filled), "-".repeat(8 - filled))
}

pub(crate) fn label(slot: CharacterSlot, row: u8) -> String {
    guard("wardrobe face label", String::from("Face slider"), || {
        let Some(f) = FEATURES.get(row as usize) else { return String::from("Face slider") };
        let v = face_settings::value(slot, row as usize);
        format!("{}: {} {v:+}%", f.label, bar(v))
    })
}

/// Left / Right: 25 %, or 5 % when `fine`.
pub(crate) fn step(slot: CharacterSlot, row: u8, dir: f32, fine: bool) {
    guard("wardrobe face step", (), || {
        let d = if fine { FINE_STEP } else { STEP } * if dir < 0.0 { -1 } else { 1 };
        let v = face_settings::value(slot, row as usize);
        face_settings::set_value(slot, row as usize, v + d);
    });
}

/// Back to 0 (the wardrobe's reset-row button).
pub(crate) fn reset(slot: CharacterSlot, row: u8) {
    guard("wardrobe face reset", (), || face_settings::set_value(slot, row as usize, 0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_spans_the_range() {
        assert_eq!(bar(-PCT_MAX), "[--------]");
        assert_eq!(bar(0), "[====----]");
        assert_eq!(bar(PCT_MAX), "[========]");
    }

    #[test]
    fn rows_step_clamp_and_reset() {
        let s = CharacterSlot::Vicky;
        for _ in 0..20 {
            step(s, 3, 1.0, false);
        }
        assert_eq!(face_settings::value(s, 3), PCT_MAX);
        assert!(label(s, 3).ends_with("+300%"));
        step(s, 3, -1.0, true);
        assert_eq!(face_settings::value(s, 3), PCT_MAX - PCT_STEP);
        reset(s, 3);
        assert_eq!(face_settings::value(s, 3), 0);
    }
}
