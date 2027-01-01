//! `sex_crowd.dll` / `libsex_crowd.so` (Kino141 fork): Sex Crowd, split out of intimacy.
//!
//! While a scene plays (yours, or an NPC pair's), people on foot who can see it (in range, facing
//! that way or right next to it, no wall in between) stop what they were doing, come over, stand
//! in a ring around the pair and cheer. The cheer is the Jack of Hearts club patrons' "Make It
//! Rain" stand-and-cheer clips (from `anim.rpf`), cycled every few seconds. They ignore the world
//! while they watch, and are let go (anim stopped, events back on) the moment the scene ends.
//!
//! Venue staff, companions, protagonists, the scene's own actors, nude people and anyone another
//! VISF feature owns never join (`flag::FREE`). Each watcher is claimed from the core
//! (`visf_addon_claim_ped_v1`), so Witness, NPC Sex and the stage show leave them alone. Nothing
//! happens during dances and club shifts (`visf_addon_scene_v1` answers "no scene" then). Runs on
//! the core's script frame, twice a second.
//!
//! Settings: Mod Settings > Sex Crowd, `sex-crowd.ini` beside `mods.ini` (values carry over from
//! `mods.ini`, where they were while this was part of intimacy). Delete the library and nothing of
//! it is left.

use std::ffi::CStr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use addon_sdk::settings::{self, Kind, Row, Table};
use addon_sdk::world::{self, Anim, flag, scene_kind};
use addon_sdk::{Vec3, core};

// ---- Settings --------------------------------------------------------------------------------

const ENABLED: usize = 0;
const PLAYER_SCENES: usize = 1;
const NPC_SCENES: usize = 2;
const RADIUS_M: usize = 3;
const WATCH_CM: usize = 4;
const MAX_PEOPLE: usize = 5;
const PER_SECOND: usize = 6;
const SPEED: usize = 7;
const CLIP_S: usize = 8;
const GIVE_UP_S: usize = 9;

static TABLE: Table = Table {
    tab: "Sex Crowd",
    file: "sex-crowd.ini",
    section: "sex_crowd",
    title: "Sex Crowd (sex_crowd.dll): people come over and cheer at sex.",
    rows: &[
        Row {
            key: "enabled",
            mods_ini_key: "intimacy.sex_crowd",
            label: "Crowd Cheers at Sex",
            help: "People who can see a scene (yours or an NPC pair's) come over, stand around and cheer until it ends.",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "player_scenes",
            mods_ini_key: "visf.sex_crowd.player_scenes",
            label: "Crowd at Your Scenes",
            help: "A crowd gathers at your own scenes.",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "npc_scenes",
            mods_ini_key: "visf.sex_crowd.npc_scenes",
            label: "Crowd at NPC Scenes",
            help: "A crowd gathers at NPC pairs' scenes.",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "radius_meters",
            mods_ini_key: "visf.sex_crowd.radius_meters",
            label: "Crowd Radius",
            help: "People this close who can see a scene come over and cheer.",
            kind: Kind::Slider { min: 5, max: 60, step: 1, suffix: " m", default: 25 },
        },
        Row {
            key: "watch_cm",
            mods_ini_key: "visf.sex_crowd.watch_meters",
            label: "Crowd Stands At",
            help: "How far from the pair they stand.",
            kind: Kind::Slider { min: 200, max: 1_000, step: 50, suffix: " cm", default: 350 },
        },
        Row {
            key: "max_people",
            mods_ini_key: "visf.sex_crowd.max_people",
            label: "Crowd Size",
            help: "Most people in the crowd (0 = nobody comes).",
            kind: Kind::Slider { min: 0, max: 16, step: 1, suffix: "", default: 6 },
        },
        Row {
            key: "join_per_second",
            mods_ini_key: "visf.sex_crowd.join_per_second",
            label: "Join Per Second",
            help: "Most who join in one second.",
            kind: Kind::Slider { min: 1, max: 6, step: 1, suffix: "", default: 2 },
        },
        Row {
            key: "approach_speed",
            mods_ini_key: "visf.sex_crowd.approach_speed",
            label: "They Come Over By",
            help: "How they come over: walking, jogging or sprinting.",
            kind: Kind::Choice { words: &["Walk", "Jog", "Sprint"], default: 1 },
        },
        Row {
            key: "cheer_clip_seconds",
            mods_ini_key: "visf.sex_crowd.cheer_clip_seconds",
            label: "Cheer Clip Length",
            help: "Each cheer clip plays this long before the next one.",
            kind: Kind::Slider { min: 3, max: 30, step: 1, suffix: " s", default: 7 },
        },
        Row {
            key: "give_up_seconds",
            mods_ini_key: "visf.sex_crowd.give_up_seconds",
            label: "Walk Give-Up Time",
            help: "Someone who has not reached his spot by then cheers from where he is.",
            kind: Kind::Slider { min: 5, max: 60, step: 1, suffix: " s", default: 15 },
        },
    ],
};

struct Tuning {
    player_scenes: bool,
    npc_scenes: bool,
    radius_m: f32,
    watch_m: f32,
    max_people: usize,
    per_second: usize,
    /// 1 walk, 2 jog, 3 sprint.
    speed: f32,
    clip_ms: u64,
    give_up_ms: u64,
}

fn tuning() -> Tuning {
    Tuning {
        player_scenes: settings::on(PLAYER_SCENES),
        npc_scenes: settings::on(NPC_SCENES),
        radius_m: settings::get(RADIUS_M) as f32,
        watch_m: settings::get(WATCH_CM) as f32 / 100.0,
        max_people: settings::get(MAX_PEOPLE).max(0) as usize,
        per_second: settings::get(PER_SECOND).max(1) as usize,
        speed: (settings::get(SPEED) + 1) as f32,
        clip_ms: settings::get(CLIP_S).max(1) as u64 * 1_000,
        give_up_ms: settings::get(GIVE_UP_S).max(1) as u64 * 1_000,
    }
}

// ---- Rules (pure) ----------------------------------------------------------------------------

/// Time between two steps.
const STEP_EVERY_MS: u64 = 500;
/// A joiner this close to his spot has arrived.
const ARRIVED_M: f32 = 1.0;
/// The navmesh task's own timeout (longer than any give-up time, which ends the walk first).
const WALK_TIMEOUT_MS: i32 = 65_000;
/// After arriving he turns to the pair for this long before cheering.
const TURN_MS: u64 = 900;
/// Two spots in the ring at least this far apart.
const SPOT_GAP_M: f32 = 1.1;
/// Chest height above the ped origin, for the line of sight.
const CHEST_UP_M: f32 = 0.4;
/// This close, someone sees the scene whichever way they face.
const NEAR_M: f32 = 2.5;
/// Cosine of half the field of view (75 degrees each way).
const FOV_COS: f32 = 0.26;
/// `task_scripted_anim` flags: loop.
const ANIM_LOOP: u64 = 1;

/// Club patrons' stand-and-cheer clips (verified in `anim.rpf`), without the ones that throw cash.
const CHEER_CLIPS: &[(&CStr, &CStr)] = &[
    (c"ambient@scenarios@lite@stand@joh@makeitrain@near@male_a@average@base", c"base"),
    (c"ambient@scenarios@lite@stand@joh@makeitrain@near@male_a@average@idles@idle_med", c"idle_e"),
    (c"ambient@scenarios@lite@stand@joh@makeitrain@near@male_b@average@base", c"base"),
];

/// Where a joiner standing at `from` watches a scene centred on `center`: on the ring `dist` out,
/// on his side of it, turned along the ring until it is `SPOT_GAP_M` from every `taken` spot.
///
/// No `atan2f` / `hypotf`: their glibc versions are newer than the Steam Deck's (the `.so` must
/// need glibc 2.35 at most), so the angle is a rotation of his direction from the centre.
fn ring_spot(center: Vec3, from: Vec3, dist: f32, taken: &[Vec3]) -> Vec3 {
    let (dx, dy) = (from.x - center.x, from.y - center.y);
    let len = (dx * dx + dy * dy).sqrt();
    let (ux, uy) = if len > 1e-4 && len.is_finite() { (dx / len, dy / len) } else { (1.0, 0.0) };
    let step = (SPOT_GAP_M / dist.max(0.5)).min(1.0);
    let at = |a: f32| {
        let (s, c) = a.sin_cos();
        Vec3::new(center.x + (ux * c - uy * s) * dist, center.y + (ux * s + uy * c) * dist, from.z)
    };
    for k in 0..24 {
        // 0, +1, -1, +2, -2, ...
        let n = ((k + 1) / 2) as f32 * if k % 2 == 1 { 1.0 } else { -1.0 };
        let p = at(n * step);
        if taken.iter().all(|t| flat_dist(*t, p) >= SPOT_GAP_M) {
            return p;
        }
    }
    at(0.0)
}

/// Distance on the ground plane.
fn flat_dist(a: Vec3, b: Vec3) -> f32 {
    let (dx, dy) = (a.x - b.x, a.y - b.y);
    (dx * dx + dy * dy).sqrt()
}

/// Can someone at `dist` see the scene? `facing` is the cosine between their forward and the
/// direction to it.
fn sees(dist: f32, facing: f32, radius: f32) -> bool {
    dist <= radius && (dist <= NEAR_M || facing >= FOV_COS)
}

/// Cosine between `fwd` and the direction `from -> to`, on the ground plane.
fn facing_cos(from: Vec3, fwd: Vec3, to: Vec3) -> f32 {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let len = ((dx * dx + dy * dy) * (fwd.x * fwd.x + fwd.y * fwd.y)).sqrt();
    if len < 1e-4 { 1.0 } else { (dx * fwd.x + dy * fwd.y) / len }
}

/// Scenes of this kind draw a crowd.
fn wanted(kind: u32, t: &Tuning) -> bool {
    match kind {
        scene_kind::PLAYER => t.player_scenes,
        scene_kind::NPC => t.npc_scenes,
        _ => false,
    }
}

/// How many may join this step: half the per-second figure (two steps a second), at least one, and
/// no more than the room left.
fn joins_this_step(per_second: usize, max_people: usize, in_crowd: usize) -> usize {
    let room = max_people.saturating_sub(in_crowd);
    per_second.div_ceil(2).max(1).min(room)
}

fn chest(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.y, p.z + CHEST_UP_M)
}

// ---- The frame -------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Walking { since_ms: u64 },
    Turning { since_ms: u64 },
    Cheering { clip: usize, playing: bool, next_ms: u64 },
}

#[derive(Clone, Copy, Debug)]
struct Watcher {
    ped: usize,
    handle: u32,
    spot: Vec3,
    stage: Stage,
}

static NEXT_STEP_MS: AtomicU64 = AtomicU64::new(0);
static CROWD: Mutex<Vec<Watcher>> = Mutex::new(Vec::new());
static WORLD_OK: AtomicBool = AtomicBool::new(false);

extern "C" fn frame() {
    if !WORLD_OK.load(Ordering::Relaxed) {
        return;
    }
    let now = addon_sdk::now_ms();
    if now < NEXT_STEP_MS.load(Ordering::Relaxed) {
        return;
    }
    NEXT_STEP_MS.store(now + STEP_EVERY_MS, Ordering::Relaxed);
    let t = tuning();
    let mut crowd = CROWD.lock().unwrap_or_else(|e| e.into_inner());
    crowd.retain(|w| {
        let alive = world::ped_flags(w.ped) & flag::LIVE != 0 && world::entity_handle(w.ped) == w.handle;
        if !alive {
            world::claim(w.ped, false);
        }
        alive
    });
    // No crowd while Ransom holds a hostage (`visf_addon_npc_scenes_quiet_v1`).
    let scene = (settings::on(ENABLED) && t.max_people > 0 && !world::npc_scenes_quiet())
        .then(world::scene)
        .flatten()
        .filter(|&(kind, _, _)| wanted(kind, &t));
    let Some((_, center, actors)) = scene else {
        if !crowd.is_empty() {
            let n = crowd.len();
            for w in crowd.drain(..) {
                let_go(&w);
            }
            core::log(&format!("scene over, {n} watcher(s) let go"));
        }
        return;
    };
    step_crowd(&mut crowd, now, &t, actors[1]);
    join(&mut crowd, now, &t, center, actors);
}

fn let_go(w: &Watcher) {
    if let Stage::Cheering { clip, playing: true, .. } = w.stage {
        let (d, c) = CHEER_CLIPS[clip % CHEER_CLIPS.len()];
        world::stop_anim(w.ped, d, c, -4.0);
    }
    world::hold(w.ped, false);
    world::claim(w.ped, false);
}

/// Walking -> turning to her -> cheering (clips cycled).
fn step_crowd(crowd: &mut [Watcher], now: u64, t: &Tuning, her: usize) {
    for w in crowd.iter_mut() {
        w.stage = match w.stage {
            Stage::Walking { since_ms } => {
                let near = world::entity_pos(w.ped).is_some_and(|p| flat_dist(p, w.spot) <= ARRIVED_M);
                if near || now > since_ms + t.give_up_ms {
                    world::task_face(w.ped, her, (TURN_MS + 600) as i32);
                    Stage::Turning { since_ms: now }
                } else {
                    w.stage
                }
            }
            Stage::Turning { since_ms } if now >= since_ms + TURN_MS => {
                Stage::Cheering { clip: (w.handle as usize) % CHEER_CLIPS.len(), playing: false, next_ms: 0 }
            }
            Stage::Turning { .. } => w.stage,
            Stage::Cheering { mut clip, mut playing, mut next_ms } => {
                if playing && now >= next_ms {
                    let (d, c) = CHEER_CLIPS[clip % CHEER_CLIPS.len()];
                    world::stop_anim(w.ped, d, c, -4.0);
                    clip = (clip + 1) % CHEER_CLIPS.len();
                    playing = false;
                }
                if !playing {
                    let (d, c) = CHEER_CLIPS[clip % CHEER_CLIPS.len()];
                    match world::play_anim(w.ped, d, c, ANIM_LOOP, 0.3, 0.35) {
                        Anim::Playing => {
                            playing = true;
                            next_ms = now + t.clip_ms;
                        }
                        Anim::Loading => {}
                        Anim::Failed => clip = (clip + 1) % CHEER_CLIPS.len(),
                    }
                }
                Stage::Cheering { clip, playing, next_ms }
            }
        };
    }
}

/// Up to `join_per_second` new people who can see the scene come over.
fn join(crowd: &mut Vec<Watcher>, now: u64, t: &Tuning, center: Vec3, actors: [usize; 2]) {
    let per_step = joins_this_step(t.per_second, t.max_people, crowd.len());
    if per_step == 0 {
        return;
    }
    let mut near: Vec<(usize, Vec3)> = world::peds_near(center, t.radius_m)
        .into_iter()
        .filter(|&ped| {
            let f = world::ped_flags(ped);
            !actors.contains(&ped)
                && f & flag::FREE != 0
                && f & (flag::NUDE | flag::PLAYER) == 0
                && !crowd.iter().any(|w| w.ped == ped)
        })
        .filter_map(|ped| world::entity_pos(ped).map(|p| (ped, p)))
        .collect();
    near.sort_by(|a, b| a.1.dist(center).total_cmp(&b.1.dist(center)));
    let mut joined = 0usize;
    for (ped, pos) in near {
        if joined >= per_step {
            break;
        }
        let handle = world::entity_handle(ped);
        let Some(fwd) = world::entity_forward(ped) else { continue };
        if handle == 0
            || !sees(pos.dist(center), facing_cos(pos, fwd, center), t.radius_m)
            || !world::line_clear(chest(pos), chest(center))
        {
            continue;
        }
        if !world::claim(ped, true) {
            continue;
        }
        let taken: Vec<Vec3> = crowd.iter().map(|w| w.spot).collect();
        let spot = ring_spot(center, pos, t.watch_m, &taken);
        world::hold(ped, true);
        if !world::task_go_to(ped, spot, t.speed, WALK_TIMEOUT_MS, 0.5) {
            world::hold(ped, false);
            world::claim(ped, false);
            continue;
        }
        crowd.push(Watcher { ped, handle, spot, stage: Stage::Walking { since_ms: now } });
        joined += 1;
    }
    if joined > 0 {
        core::log(&format!("{joined} more came over to watch ({} in the crowd)", crowd.len()));
    }
}

// ---- Entry -----------------------------------------------------------------------------------

fn init(_base: usize) {
    core::set_name("sex-crowd");
    if !core::present() {
        return;
    }
    settings::install(&TABLE);
    if !world::available() || !world::scene_available() {
        core::log("this BBC Mods core lacks the visf_addon scene services (update bbc_mods): Sex Crowd stays off");
        return;
    }
    WORLD_OK.store(true, Ordering::Relaxed);
    core::join_script_frame(frame);
    core::log(&format!("loaded v{} (Sex Crowd)", env!("CARGO_PKG_VERSION")));
}

addon_sdk::addon_entry!("sex-crowd", init);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_spot_is_on_his_side_at_the_watch_distance() {
        let c = Vec3::new(10.0, 10.0, 1.0);
        let p = ring_spot(c, Vec3::new(30.0, 10.0, 1.2), 3.5, &[]);
        assert!((p.x - 13.5).abs() < 1e-3 && (p.y - 10.0).abs() < 1e-3, "({}, {})", p.x, p.y);
        assert_eq!(p.z, 1.2, "keeps his own height for the navmesh");
    }

    #[test]
    fn ring_spots_spread_out_instead_of_stacking() {
        let mut taken = Vec::new();
        for _ in 0..8 {
            let p = ring_spot(Vec3::ZERO, Vec3::new(20.0, 0.0, 0.0), 3.5, &taken);
            assert!(((p.x * p.x + p.y * p.y).sqrt() - 3.5).abs() < 1e-3);
            assert!(taken.iter().all(|t: &Vec3| flat_dist(*t, p) >= SPOT_GAP_M - 1e-3));
            taken.push(p);
        }
    }

    #[test]
    fn standing_on_the_centre_still_gets_a_spot() {
        let p = ring_spot(Vec3::ZERO, Vec3::ZERO, 3.0, &[]);
        assert!(((p.x * p.x + p.y * p.y).sqrt() - 3.0).abs() < 1e-3);
    }

    #[test]
    fn sees_only_in_range_and_in_view_unless_very_close() {
        assert!(sees(10.0, 0.9, 25.0));
        assert!(!sees(10.0, -0.5, 25.0), "behind their back");
        assert!(sees(2.0, -1.0, 25.0), "right next to it");
        assert!(!sees(26.0, 1.0, 25.0), "too far");
    }

    #[test]
    fn joins_are_split_over_two_steps_and_capped_by_room() {
        assert_eq!(joins_this_step(2, 6, 0), 1);
        assert_eq!(joins_this_step(5, 6, 0), 3);
        assert_eq!(joins_this_step(6, 6, 5), 1, "one place left");
        assert_eq!(joins_this_step(2, 6, 6), 0, "full");
        assert_eq!(joins_this_step(2, 0, 0), 0, "crowd size 0");
    }

    #[test]
    fn cheer_clips_are_the_club_ones() {
        assert!(!CHEER_CLIPS.is_empty());
        assert!(CHEER_CLIPS.iter().all(|(d, _)| {
            let d = d.to_str().unwrap();
            d.contains("makeitrain") && !d.contains("idle_prop")
        }));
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
