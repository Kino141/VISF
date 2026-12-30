//! `witness.dll` / `libwitness.so` (Kino141 fork): Bystanders Notice Nudity, split out of
//! intimacy.
//!
//! About once a second, looks for nude people near the player (the player, the other protagonist
//! or any NPC, male or female) and for clothed NPCs on foot who can see them: close enough, facing
//! the right way, no wall in between. A bystander who notices turns and stares. If the nude person
//! is the player or the other protagonist, some then walk away. Each bystander reacts once, then not
//! again for the cooldown. Nobody walks away from nude NPCs, so a nudist beach keeps its crowd.
//!
//! Quiet during scenes, pole and lap dances and club shifts (`visf_addon_world_busy_v1`). VISF's
//! companions, protagonists, venue staff, drivers and anyone another VISF feature owns are never
//! tasked (`flag::FREE`). Runs on the core's script frame.
//!
//! Settings: Mod Settings > Witness, `witness.ini` beside `mods.ini` (values carry over from
//! `mods.ini`, where they were while this was part of intimacy). Delete the library and nothing of
//! it is left.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use addon_sdk::settings::{self, Kind, Row, Table};
use addon_sdk::world::{self, flag};
use addon_sdk::{Vec3, core};

// ---- Settings --------------------------------------------------------------------------------

const ENABLED: usize = 0;
const RADIUS_M: usize = 1;
const LOOK_MS: usize = 2;
const WALK_CHANCE_PC: usize = 3;
const WALK_M: usize = 4;
const COOLDOWN_S: usize = 5;
const MAX_AT_ONCE: usize = 6;

static TABLE: Table = Table {
    tab: "Witness",
    file: "witness.ini",
    section: "witness",
    title: "Witness (witness.dll): bystanders notice nudity.",
    rows: &[
        Row {
            key: "enabled",
            mods_ini_key: "intimacy.nude_witness",
            label: "Bystanders Notice Nudity",
            help: "People who can see a nude person turn and stare, and some walk away from you.",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "radius_meters",
            mods_ini_key: "visf.witness.radius_meters",
            label: "Bystander Radius",
            help: "People who see a nude person this close turn and stare.",
            kind: Kind::Slider { min: 3, max: 60, step: 1, suffix: " m", default: 18 },
        },
        Row {
            key: "look_ms",
            mods_ini_key: "visf.witness.look_ms",
            label: "Stare Length",
            help: "How long they stare.",
            kind: Kind::Slider { min: 500, max: 30_000, step: 250, suffix: " ms", default: 4_000 },
        },
        Row {
            key: "walk_away_chance",
            mods_ini_key: "visf.witness.walk_away_chance",
            label: "Walk-Away Chance",
            help: "Chance they then walk away from a nude Jason or Lucia.",
            kind: Kind::Slider { min: 0, max: 100, step: 5, suffix: "%", default: 40 },
        },
        Row {
            key: "walk_away_meters",
            mods_ini_key: "visf.witness.walk_away_meters",
            label: "Walk-Away Distance",
            help: "How far they walk away.",
            kind: Kind::Slider { min: 5, max: 100, step: 5, suffix: " m", default: 30 },
        },
        Row {
            key: "cooldown_seconds",
            mods_ini_key: "visf.witness.cooldown_seconds",
            label: "Bystander Cooldown",
            help: "The same person does not react again for this long.",
            kind: Kind::Slider { min: 10, max: 3_600, step: 10, suffix: " s", default: 120 },
        },
        Row {
            key: "max_at_once",
            mods_ini_key: "visf.witness.max_at_once",
            label: "Most at Once",
            help: "Most people who start reacting in one second.",
            kind: Kind::Slider { min: 1, max: 12, step: 1, suffix: "", default: 3 },
        },
    ],
};

struct Tuning {
    radius_m: f32,
    look_ms: u64,
    walk_away_chance: f32,
    walk_away_m: f32,
    cooldown_ms: u64,
    max_at_once: usize,
}

fn tuning() -> Tuning {
    Tuning {
        radius_m: settings::get(RADIUS_M) as f32,
        look_ms: settings::get(LOOK_MS).max(0) as u64,
        walk_away_chance: settings::get(WALK_CHANCE_PC) as f32 / 100.0,
        walk_away_m: settings::get(WALK_M) as f32,
        cooldown_ms: settings::get(COOLDOWN_S).max(0) as u64 * 1_000,
        max_at_once: settings::get(MAX_AT_ONCE).max(1) as usize,
    }
}

// ---- Rules (pure) ----------------------------------------------------------------------------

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

/// Can a bystander at `dist` notice? `facing` is the cosine between their forward and the direction
/// to the nude person.
fn notices(dist: f32, facing: f32, radius: f32) -> bool {
    dist <= radius && (dist <= NEAR_M || facing >= FOV_COS)
}

/// Cosine between `fwd` and the direction `from -> to`, on the ground plane.
fn facing_cos(from: Vec3, fwd: Vec3, to: Vec3) -> f32 {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let len = ((dx * dx + dy * dy) * (fwd.x * fwd.x + fwd.y * fwd.y)).sqrt();
    if len < 1e-4 { 1.0 } else { (dx * fwd.x + dy * fwd.y) / len }
}

/// Stable 0..1 roll per bystander and moment.
fn roll(handle: u32, now_ms: u64) -> f32 {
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

fn chest(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.y, p.z + CHEST_UP_M)
}

// ---- The frame -------------------------------------------------------------------------------

/// A bystander who has reacted. The handle guards against a reused ped slot.
#[derive(Clone, Copy, Debug)]
struct Seen {
    ped: usize,
    handle: u32,
    /// When they walk away, and from where (`None` = they only stare, or have already left).
    leave: Option<(u64, Vec3)>,
    again_at_ms: u64,
}

static NEXT_SCAN_MS: AtomicU64 = AtomicU64::new(0);
static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
static WORLD_OK: AtomicBool = AtomicBool::new(false);

extern "C" fn frame() {
    if !WORLD_OK.load(Ordering::Relaxed) || !settings::on(ENABLED) {
        return;
    }
    let now = addon_sdk::now_ms();
    if now < NEXT_SCAN_MS.load(Ordering::Relaxed) {
        return;
    }
    NEXT_SCAN_MS.store(now + SCAN_EVERY_MS, Ordering::Relaxed);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if world::world_busy() {
        // Nobody is sent walking into a scene that started meanwhile.
        for s in seen.iter_mut() {
            s.leave = None;
        }
        return;
    }
    let t = tuning();
    seen.retain(|s| now < s.again_at_ms && world::ped_flags(s.ped) & flag::LIVE != 0 && world::entity_handle(s.ped) == s.handle);
    send_off(&mut seen, now, &t);
    look_around(&mut seen, now, &t);
}

fn send_off(seen: &mut [Seen], now: u64, t: &Tuning) {
    for s in seen.iter_mut() {
        let Some((at, from)) = s.leave else { continue };
        if now < at {
            continue;
        }
        s.leave = None;
        if now > at + LEAVE_GRACE_MS {
            continue;
        }
        let Some(pos) = world::entity_pos(s.ped) else { continue };
        // Refused unless they are still free (no other VISF feature took them meanwhile).
        world::task_walk_to(s.ped, away_from(pos, from, t.walk_away_m), WALK_SPEED, WALK_TIMEOUT_MS);
    }
}

fn look_around(seen: &mut Vec<Seen>, now: u64, t: &Tuning) {
    let player = world::player();
    let Some(ppos) = world::entity_pos(player) else { return };

    // Everyone near enough to matter, split into nude and clothed.
    let mut nude: Vec<(usize, Vec3, u32)> = Vec::new();
    let mut clothed: Vec<(usize, Vec3, u32)> = Vec::new();
    for ped in world::peds_near(ppos, t.radius_m * 2.0) {
        let f = world::ped_flags(ped);
        if f & flag::LIVE == 0 || f & flag::DEAD_OR_DYING != 0 {
            continue;
        }
        let Some(pos) = world::entity_pos(ped) else { continue };
        if f & flag::NUDE != 0 { nude.push((ped, pos, f)) } else { clothed.push((ped, pos, f)) }
    }
    if nude.is_empty() {
        return;
    }
    clothed.sort_by(|a, b| a.1.dist(ppos).total_cmp(&b.1.dist(ppos)));

    let mut reacted = 0usize;
    for (ped, pos, f) in clothed {
        if reacted >= t.max_at_once {
            break;
        }
        if f & flag::FREE == 0 || seen.iter().any(|s| s.ped == ped) {
            continue;
        }
        let handle = world::entity_handle(ped);
        let Some(fwd) = world::entity_forward(ped) else { continue };
        if handle == 0 {
            continue;
        }
        let Some(&(who, wpos, wf)) = nude.iter().find(|&&(_, npos, _)| {
            notices(pos.dist(npos), facing_cos(pos, fwd, npos), t.radius_m) && world::line_clear(chest(pos), chest(npos))
        }) else {
            continue;
        };
        if !world::task_face(ped, who, t.look_ms.min(i32::MAX as u64) as i32) {
            continue;
        }
        let protagonist = wf & (flag::PLAYER | flag::JASON | flag::LUCIA) != 0;
        let leaves = protagonist && roll(handle, now) < t.walk_away_chance;
        seen.push(Seen { ped, handle, leave: leaves.then_some((now + t.look_ms, wpos)), again_at_ms: now + t.cooldown_ms });
        reacted += 1;
    }
    if reacted > 0 {
        core::log(&format!("{reacted} bystander(s) noticed ({} nude nearby)", nude.len()));
    }
}

// ---- Entry -----------------------------------------------------------------------------------

fn init(_base: usize) {
    core::set_name("witness");
    if !core::present() {
        return;
    }
    settings::install(&TABLE);
    if !world::available() {
        core::log("this BBC Mods core lacks the visf_addon world services (update bbc_mods): Witness stays off");
        return;
    }
    WORLD_OK.store(true, Ordering::Relaxed);
    core::join_script_frame(frame);
    core::log(&format!("loaded v{} (Bystanders Notice Nudity)", env!("CARGO_PKG_VERSION")));
}

addon_sdk::addon_entry!("witness", init);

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

    #[test]
    fn every_default_is_valid_and_keys_are_unique() {
        let mut keys: Vec<&str> = TABLE.rows.iter().map(|r| r.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), TABLE.rows.len());
        assert!(TABLE.rows.len() <= settings::MAX_ROWS);
        for r in TABLE.rows {
            if let Kind::Slider { default, .. } = r.kind {
                assert_eq!(r.kind.normalize(default), default, "{}", r.key);
            }
        }
    }
}
