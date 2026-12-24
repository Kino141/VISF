//! Women keep accessories/shoes when stripped; per-ped strip rule.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Jewellery and small worn accessories: necklaces, watches, bracelets, glasses, bandanas, rings,
/// hats, scarves, belts, gloves (all from `TOP_SLOTS` / `FULL_EXTRA_SLOTS`).
pub(super) const ACCESSORY_SLOTS: &[u32] = &[
    0x284F_1925, 0x7FE8_4E9E, 0xE42F_A6F7, 0xD49A_5421, 0xB8F8_D0AE, 0x7939_AA29, 0x9925_C067, 0x2A22_B906,
    0xA6D1_34C6, 0xEABE_0032,
];

/// A woman keeps this on when stripped to `Top` / `Full` (`[strip] keep_accessories` / `keep_shoes`):
/// only her tops and bottoms (and underwear) come off. Stage and bikini outfits are left as they are.
pub(super) fn woman_keeps(slot: u32, level: StripLevel, keep_accessories: bool, keep_shoes: bool) -> bool {
    matches!(level, StripLevel::Top | StripLevel::Full)
        && ((keep_accessories && ACCESSORY_SLOTS.contains(&slot)) || (keep_shoes && SHOE_SLOTS.contains(&slot)))
}

/// [`piece_should_strip_for`], plus [`woman_keeps`] for women.
pub(super) fn piece_should_strip_ped(p: Piece, level: StripLevel, is_female: bool, is_mandy: bool) -> bool {
    if !piece_should_strip_for(p, level, is_female && is_mandy) {
        return false;
    }
    if !is_female {
        return true;
    }
    let t = crate::extra_switches::get();
    !woman_keeps(p.slot, level, t.strip_keep_accessories, t.strip_keep_shoes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stripped_women_keep_jewellery_and_shoes_but_not_clothes() {
        let (necklace, watch, shoes, pants, top) = (0x284F_1925, 0x7FE8_4E9E, 0xD7C6_BADD, BOTTOMS_ONLY_SLOTS[0], TOP_SLOTS[0]);
        assert!(woman_keeps(necklace, StripLevel::Full, true, false) && woman_keeps(watch, StripLevel::Top, true, false));
        assert!(woman_keeps(shoes, StripLevel::Full, false, true) && !woman_keeps(shoes, StripLevel::Full, true, false));
        assert!(!woman_keeps(pants, StripLevel::Full, true, true) && !woman_keeps(top, StripLevel::Full, true, true));
        assert!(!woman_keeps(watch, StripLevel::Full, false, false), "both off = full strip as before");
        assert!(!woman_keeps(watch, StripLevel::StageLingerie, true, true), "stage outfits unchanged");
    }

    #[test]
    fn kept_accessory_and_shoe_slots_are_strip_slots() {
        for s in ACCESSORY_SLOTS.iter().chain(SHOE_SLOTS) {
            assert!(TOP_SLOTS.contains(s) || FULL_EXTRA_SLOTS.contains(s), "{s:#x} is a strip slot");
        }
    }
}
