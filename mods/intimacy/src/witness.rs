//! Bystanders notice nudity.
//!
//! About once a second, looks for nude people near the player (the player, the other protagonist or
//! any NPC, male or female) and for clothed NPCs on foot who can see them: close enough, facing the
//! right way, no wall in between. A bystander who notices turns and stares. If the nude person is the
//! player or the other protagonist, some then walk away. Each bystander reacts once, then not again
//! for `cooldown_seconds`.
//!
//! Nobody walks away from nude NPCs, so a nudist beach keeps its crowd.
//!
//! Quiet during scenes, pole and lap dances and club shifts. VISF companions, protagonists, venue
//! staff and drivers are never tasked.
//!
//! Switch: `intimacy.nude_witness`. Numbers: `[witness]` in Mod Settings (`extra_switches.rs`).
//! Runs on the script thread under `RVA_NATIVES_LOCK` (`undress::hook_unlock`).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::math::Vec3;
use crate::rva;
use crate::extra_switches::Tuning;

/// Time between two looks around.
const SCAN_EVERY_MS: u64 = 1_000;
/// This close, a bystander notices whichever way they face.
const NEAR_M: f32 = 2.5;
/// Cosine of half the field of view (75 degrees each way).
const FOV_COS: f32 = 0.26;
/// Chest height above the ped origin, for the line of sight.
const CHEST_UP_M: f32 = 0.4;
const WALK_SPEED: f32 = 1.0;
const WALK_TIMEOUT_MS: i32 = 25_000;
/// A bystander who should walk away is let go if the script thread was held up this long.
const LEAVE_GRACE_MS: u64 = 5_000;

static ENABLED: AtomicBool = AtomicBool::new(true);
static NEXT_SCAN_MS: AtomicU64 = AtomicU64::new(0);
static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

/// A bystander who has reacted. The handle guards against a reused ped slot.
#[derive(Clone, Copy, Debug)]
struct Seen {
    ped: usize,
    handle: u32,
    /// When they walk away, and from where (`None` = they only stare, or have already left).
    leave: Option<(u64, Vec3)>,
    again_at_ms: u64,
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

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

/// `dist` metres straight away from `from`.
fn away_from(pos: Vec3, from: Vec3, dist: f32) -> Vec3 {
    let (dx, dy) = (pos.x - from.x, pos.y - from.y);
    let len = (dx * dx + dy * dy).sqrt();
    let (dx, dy) = if len < 0.1 { (1.0, 0.0) } else { (dx / len, dy / len) };
    Vec3::new(pos.x + dx * dist, pos.y + dy * dist, pos.z)
}

/// Another VISF feature is using the player or the crowd.
fn busy() -> bool {
    crate::is_scene_active()
        || crate::escort::is_active_dance_or_solicit_fast()
        || crate::strip_club::is_lap_dancing_fast()
        || crate::strip_club::is_on_shift()
}

/// One or two atomic loads: called on every natives unlock.
pub fn has_script_work() -> bool {
    enabled() && crate::now_ms() >= NEXT_SCAN_MS.load(Ordering::Acquire)
}

/// Looks around once, and sends off those who have stared long enough.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK` (`undress::hook_unlock`).
pub unsafe fn pump_script_thread_locked(now_ms: u64) {
    NEXT_SCAN_MS.store(now_ms + SCAN_EVERY_MS, Ordering::Release);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if busy() || !crate::is_enabled() {
        // Nobody is sent walking into a scene that started meanwhile.
        for s in seen.iter_mut() {
            s.leave = None;
        }
        return;
    }
    let t = crate::extra_switches::get();
    seen.retain(|s| now_ms < s.again_at_ms && rva::is_ped_live(s.ped) && rva::entity_handle(s.ped) == Some(s.handle));
    // SAFETY: same thread and lock as this function requires.
    unsafe {
        send_off_locked(&mut seen, now_ms, &t);
        look_around_locked(&mut seen, now_ms, &t);
    }
}

/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn send_off_locked(seen: &mut [Seen], now_ms: u64, t: &Tuning) {
    for s in seen.iter_mut() {
        let Some((at, from)) = s.leave else { continue };
        if now_ms < at {
            continue;
        }
        s.leave = None;
        if now_ms > at + LEAVE_GRACE_MS || !can_be_tasked(s.ped) {
            continue;
        }
        let Some(pos) = rva::entity_world_pos(s.ped) else { continue };
        let to = away_from(pos, from, t.witness_walk_away_m);
        // SAFETY: live ped, script thread, natives lock held.
        unsafe {
            rva::task_follow_nav_mesh_to_coord_locked(
                s.ped,
                to,
                WALK_SPEED,
                WALK_TIMEOUT_MS,
                2.0,
                rva::DEFAULT_NAVMESH_FINAL_HEADING,
            );
        }
    }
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

/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn look_around_locked(seen: &mut Vec<Seen>, now_ms: u64, t: &Tuning) {
    let Some(player) = rva::local_player_ped() else { return };
    let Some(ppos) = rva::entity_world_pos(player) else { return };

    // Everyone near enough to matter, split into nude and clothed.
    let mut nude: Vec<(usize, Vec3)> = Vec::new();
    let mut clothed: Vec<(usize, Vec3)> = Vec::new();
    rva::for_each_live_ped(0, |ped, pos, _| {
        if pos.dist(ppos) > t.witness_radius_m * 2.0 || rva::is_ped_dead_or_dying(ped) {
            return;
        }
        if crate::undress::is_ped_nude(ped) {
            nude.push((ped, pos));
        } else {
            clothed.push((ped, pos));
        }
    });
    if nude.is_empty() {
        return;
    }
    clothed.sort_by(|a, b| a.1.dist(ppos).total_cmp(&b.1.dist(ppos)));

    let mut reacted = 0usize;
    for (ped, pos) in clothed {
        if reacted >= t.witness_max_at_once as usize {
            break;
        }
        if seen.iter().any(|s| s.ped == ped) || !can_be_tasked(ped) {
            continue;
        }
        let Some(handle) = rva::entity_handle(ped) else { continue };
        let Some((_, fwd, _, _)) = rva::entity_basis_and_pos(ped) else { continue };
        let chest = |p: Vec3| Vec3::new(p.x, p.y, p.z + CHEST_UP_M);
        let Some(&(who, wpos)) = nude.iter().find(|&&(_, npos)| {
            notices(pos.dist(npos), facing_cos(pos, fwd, npos), t.witness_radius_m)
                && rva::probe_world_ray(chest(pos), chest(npos), rva::WORLD_PROBE_FLAGS_MAP).is_none()
        }) else {
            continue;
        };
        // SAFETY: both peds were read live in this same locked call.
        if !unsafe { rva::task_turn_ped_to_face_entity_locked(ped, who, t.witness_look_ms as i32) } {
            continue;
        }
        let protagonist = who == player || rva::is_jason_ped(who) || rva::is_lucia_ped(who);
        let leaves = protagonist && roll(handle, now_ms) < t.witness_walk_away_chance;
        seen.push(Seen {
            ped,
            handle,
            leave: leaves.then_some((now_ms + t.witness_look_ms, wpos)),
            again_at_ms: now_ms + t.witness_cooldown_secs * 1_000,
        });
        reacted += 1;
    }
    if reacted > 0 {
        tracing::info!("intimacy[witness]: {reacted} bystander(s) noticed ({} nude nearby)", nude.len());
    }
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
    fn walks_straight_away_even_from_the_same_spot() {
        let to = away_from(Vec3::new(3.0, 0.0, 1.0), Vec3::ZERO, 10.0);
        assert!((to.x - 13.0).abs() < 1e-3 && to.y.abs() < 1e-3 && to.z == 1.0);
        assert!((away_from(Vec3::ZERO, Vec3::ZERO, 10.0).x - 10.0).abs() < 1e-3);
    }

    #[test]
    fn rolls_stay_in_range_and_spread() {
        let low = (0..1_000u32).filter(|&h| roll(h, 5_000) < 0.5).count();
        assert!((0..1_000u32).all(|h| (0.0..1.0).contains(&roll(h, 5_000))));
        assert!((400..600).contains(&low), "{low}");
    }
}
