//! Is a ped nude now (bystanders, NPC sex, crowd).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Nude below the waist: nothing worn in the pants / skirt / underwear slots and the genitals piece
/// showing. Jason's own body has no separate genitals piece, so for him bare is enough. Requiring
/// the piece for everyone else keeps dresses and one-piece outfits from counting as nude.
pub(super) fn worn_is_nude(worn: &[Piece], is_jason: bool) -> bool {
    !worn.is_empty()
        && !worn.iter().any(|p| BOTTOMS_ONLY_SLOTS.contains(&p.slot))
        && (is_jason || worn.iter().any(|p| p.slot == SLOT_FEMALE_GENITALS || p.slot == SLOT_MALE_GENITALS))
}

/// True if `ped` is nude (see [`worn_is_nude`]).
pub fn is_ped_nude(ped: usize) -> bool {
    worn_is_nude(&worn_pieces(ped), is_jason_ped(ped))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nude_means_bare_below_and_unreadable_outfits_never_count() {
        let p = |slot| Piece { item: 1, variant: BASE_VARIANT, slot };
        let shoes = 0xD7C6_BADD;
        let pants = BOTTOMS_ONLY_SLOTS[0];
        assert!(worn_is_nude(&[p(shoes), p(SLOT_FEMALE_GENITALS)], false));
        assert!(worn_is_nude(&[p(SLOT_MALE_GENITALS)], false));
        assert!(!worn_is_nude(&[p(pants), p(SLOT_FEMALE_GENITALS)], false), "covered");
        assert!(!worn_is_nude(&[p(shoes)], false), "a dress or an unknown outfit");
        assert!(worn_is_nude(&[p(shoes)], true) && !worn_is_nude(&[p(pants)], true), "Jason");
        assert!(!worn_is_nude(&[], true), "nothing readable");
    }
}
