//! The face sliders as rows of the Safehouse Wardrobe's Body Studio tab ("Face, Skin & Eyes").
//!
//! `wardrobe_studio.rs` lists `WardrobeRowKind::Kino(i)` rows (one per `face_sculpt::FEATURES`
//! entry) and hands their label, Left / Right and reset to this file. The rows edit the character
//! in the wardrobe and share their values with the Mod Settings rows (`face_settings.rs`), so a
//! change shows in both. Every entry point is panic-guarded.

use body_core::CharacterSlot;

use super::face_sculpt::{FEATURES, STEP_MAX};
use super::face_settings;
use super::guard::guard;

/// How many wardrobe rows the face sliders take (`Kino(0)` .. `Kino(ROWS - 1)`).
pub const ROWS: u8 = 12;
const _: () = assert!(FEATURES.len() == ROWS as usize, "wardrobe_studio.rs lists one Kino row per feature");

/// `[====----]`-style bar for `v` in `-STEP_MAX ..= STEP_MAX` (same look as the lip rows).
fn bar(v: i32) -> String {
    let filled = ((v + STEP_MAX) * 8 / (2 * STEP_MAX)).clamp(0, 8) as usize;
    format!("[{}{}]", "=".repeat(filled), "-".repeat(8 - filled))
}

pub(crate) fn label(slot: CharacterSlot, row: u8) -> String {
    guard("wardrobe face label", String::from("Face slider"), || {
        let Some(f) = FEATURES.get(row as usize) else { return String::from("Face slider") };
        let v = face_settings::value(slot, row as usize);
        format!("{}: {} {v:+}", f.label, bar(v))
    })
}

/// Left / Right: one step (fine or not, the steps are whole).
pub(crate) fn step(slot: CharacterSlot, row: u8, dir: f32) {
    guard("wardrobe face step", (), || {
        let d = if dir < 0.0 { -1 } else { 1 };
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
        assert_eq!(bar(-STEP_MAX), "[--------]");
        assert_eq!(bar(0), "[====----]");
        assert_eq!(bar(STEP_MAX), "[========]");
    }

    #[test]
    fn rows_step_clamp_and_reset() {
        let s = CharacterSlot::Vicky;
        for _ in 0..8 {
            step(s, 3, 1.0);
        }
        assert_eq!(face_settings::value(s, 3), STEP_MAX);
        assert!(label(s, 3).ends_with("+5"));
        reset(s, 3);
        assert_eq!(face_settings::value(s, 3), 0);
    }
}
