//! Who a crowd feature may task, and the shared "can they see it" rules (Kino141 fork).
//!
//! Bystanders Notice Nudity itself is its own mod now (`mods/witness`, `witness.dll` /
//! `libwitness.so`); it asks these rules through `addon_api` (`flag::FREE`). The crowd (`cheer.rs`),
//! NPC Sex and Lucia's stage show still use them here.

use crate::math::Vec3;
use crate::rva;

/// This close, a bystander notices whichever way they face.
const NEAR_M: f32 = 2.5;
/// Cosine of half the field of view (75 degrees each way).
const FOV_COS: f32 = 0.26;

/// Can a bystander at `dist` notice? `facing` is the cosine between their forward and the direction
/// to the nude person.
pub(crate) fn notices(dist: f32, facing: f32, radius: f32) -> bool {
    dist <= radius && (dist <= NEAR_M || facing >= FOV_COS)
}

/// Cosine between `fwd` and the direction `from -> to`, on the ground plane.
pub(crate) fn facing_cos(from: Vec3, fwd: Vec3, to: Vec3) -> f32 {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let len = ((dx * dx + dy * dy) * (fwd.x * fwd.x + fwd.y * fwd.y)).sqrt();
    if len < 1e-4 { 1.0 } else { (dx * fwd.x + dy * fwd.y) / len }
}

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
        && !crate::cheer::is_in_crowd(ped)
        && !crate::lucia_stage::is_in_crowd(ped)
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn notices_only_in_range_and_in_view_unless_very_close() {
        assert!(notices(10.0, 0.9, 18.0));
        assert!(!notices(10.0, -0.5, 18.0), "behind their back");
        assert!(notices(2.0, -1.0, 18.0), "right next to them");
        assert!(!notices(18.5, 1.0, 18.0), "too far");
    }

    #[test]
    fn facing_is_measured_on_the_ground_plane() {
        let north = Vec3::new(0.0, 1.0, 0.0);
        assert!(facing_cos(Vec3::ZERO, north, Vec3::new(0.0, 5.0, 3.0)) > 0.999);
        assert!(facing_cos(Vec3::ZERO, north, Vec3::new(0.0, -5.0, 0.0)) < -0.999);
        assert!(facing_cos(Vec3::ZERO, north, Vec3::new(5.0, 0.0, 0.0)).abs() < 1e-4);
        assert_eq!(facing_cos(Vec3::ZERO, north, Vec3::ZERO), 1.0, "same spot");
    }

    #[test]
    fn rolls_stay_in_range_and_spread() {
        let low = (0..1_000u32).filter(|&h| roll(h, 5_000) < 0.5).count();
        assert!((0..1_000u32).all(|h| (0.0..1.0).contains(&roll(h, 5_000))));
        assert!((400..600).contains(&low), "{low}");
    }
}
