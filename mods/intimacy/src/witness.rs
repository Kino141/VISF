//! Who a crowd feature may task, and the shared "can they see it" rules (Kino141 fork).
//!
//! Bystanders Notice Nudity itself is its own mod now (`mods/witness`, `witness.dll` /
//! `libwitness.so`), and so is Sex Crowd (`mods/sex-crowd`); both ask these rules through
//! `addon_api` (`flag::FREE`, claimed peds). NPC Sex and Lucia's stage show still use them here.

use crate::rva;

/// Stable 0..1 roll per bystander and moment.
pub(crate) fn roll(handle: u32, now_ms: u64) -> f32 {
    let mut x = (u64::from(handle) << 32) ^ now_ms ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x % 1_000) as f32 / 1_000.0
}

/// An ordinary NPC on foot that no other feature owns.
pub(crate) fn can_be_tasked(ped: usize) -> bool {
    can_be_tasked_any_outfit(ped) && !crate::undress::is_outfit_in_use(ped)
}

/// [`can_be_tasked`], but VISF may have her clothes (a woman stripped earlier still has her
/// clothes on record until she is dressed again).
pub(crate) fn can_be_tasked_any_outfit(ped: usize) -> bool {
    rva::is_ped_live(ped)
        && !rva::is_ped_dead_or_dying(ped)
        && rva::ped_current_vehicle(ped).is_none()
        && rva::local_player_ped() != Some(ped)
        && !rva::is_jason_ped(ped)
        && !rva::is_lucia_ped(ped)
        && !rva::is_mandy_ped(ped)
        && crate::bootycall::active_companion_ped() != Some(ped)
        && rva::ped_cz_staff_roster_hash_native(ped).is_none()
        && !crate::npc_sex::is_involved(ped)
        // Sex Crowd's watchers (`sex_crowd.dll`), and any other add-on's.
        && !crate::addon_api::is_claimed(ped)
        && !crate::lucia_stage::is_in_crowd(ped)
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn rolls_stay_in_range_and_spread() {
        let low = (0..1_000u32).filter(|&h| roll(h, 5_000) < 0.5).count();
        assert!((0..1_000u32).all(|h| (0.0..1.0).contains(&roll(h, 5_000))));
        assert!((400..600).contains(&low), "{low}");
    }
}
