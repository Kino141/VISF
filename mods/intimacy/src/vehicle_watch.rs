//! Diagnostic: vehicles near an ambient NPC scene that vanish.
//! (Kino141 fork addition, kept out of the upstream files so upstream merges stay clean.)
//!
//! Reported: an NPC scene by a parked car or on a yacht makes that vehicle disappear when the
//! scene starts. VISF itself never deletes vehicles, so this logs what happens to every vehicle
//! within [`WATCH_M`] of the scene, from the man's walk-over until [`GRACE_MS`] after the end:
//! - `game queues vehicle destroy`: `CEntity::QueueDestroy` on it (`undress::hook_queue_destroy_entity`).
//! - `vehicle GONE`: no longer in `CVehiclePool` (deleted by any path, queued or not).
//! - `vehicle MOVED`: still there, but more than [`MOVED_M`] from where it was (flung, teleported).
//!
//! Each line gives the time from scene start (`t=-1200ms` = before it, during the walk-over).
//! Read-only pool reads only: safe on the frame thread and inside the destroy hook.
//! `visf.log` prefix: `intimacy[veh_watch]`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::math::Vec3;
use crate::rva;

/// Vehicles this close to the scene are watched.
const WATCH_M: f32 = 30.0;
/// A watched vehicle this far from its first position counts as moved.
const MOVED_M: f32 = 5.0;
/// Watching goes on this long after the scene ends.
const GRACE_MS: u64 = 5_000;
/// Watching stops this long after a walk-over that never became a scene.
const APPROACH_MAX_MS: u64 = 60_000;

struct Watched {
    veh: usize,
    pos: Vec3,
    dist: f32,
    seats: Option<u32>,
    queued: bool,
    moved: bool,
}

struct State {
    center: Vec3,
    scene_start_ms: Option<u64>,
    armed_ms: u64,
    until_ms: u64,
    list: Vec<Watched>,
}

static ARMED: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<Option<State>> = Mutex::new(None);

fn t_rel(s: &State, now: u64) -> i64 {
    now as i64 - s.scene_start_ms.unwrap_or(s.armed_ms) as i64
}

fn add_near(s: &mut State) {
    let center = s.center;
    let mut found = Vec::new();
    rva::for_each_live_vehicle(|veh, pos| {
        let dist = pos.dist(center);
        if dist <= WATCH_M {
            found.push((veh, pos, dist));
        }
    });
    for (veh, pos, dist) in found {
        if !s.list.iter().any(|w| w.veh == veh) {
            s.list.push(Watched { veh, pos, dist, seats: rva::vehicle_num_seats(veh), queued: false, moved: false });
        }
    }
}

/// He starts walking over to her at `her_pos` (`npc_sex.rs`).
pub fn on_approach(her_pos: Vec3, now: u64) {
    let Ok(mut g) = STATE.lock() else { return };
    let mut s = State { center: her_pos, scene_start_ms: None, armed_ms: now, until_ms: now + APPROACH_MAX_MS, list: Vec::new() };
    add_near(&mut s);
    tracing::info!("intimacy[veh_watch]: walk-over at ({:.1},{:.1},{:.1}): watching {} vehicle(s) within {WATCH_M} m", her_pos.x, her_pos.y, her_pos.z, s.list.len());
    *g = Some(s);
    ARMED.store(true, Ordering::Release);
}

/// An ambient scene starts at `anchor` (`ambient_scene::start_ambient_scene`).
pub fn on_scene_start(anchor: Vec3, now: u64) {
    let Ok(mut g) = STATE.lock() else { return };
    let s = g.get_or_insert_with(|| State { center: anchor, scene_start_ms: None, armed_ms: now, until_ms: 0, list: Vec::new() });
    s.center = anchor;
    s.scene_start_ms = Some(now);
    s.until_ms = u64::MAX;
    add_near(s);
    for w in &s.list {
        tracing::info!(
            "intimacy[veh_watch]: scene start: vehicle {:#x} {:.1} m away at ({:.1},{:.1},{:.1}) seats={:?}",
            w.veh, w.dist, w.pos.x, w.pos.y, w.pos.z, w.seats
        );
    }
    if s.list.is_empty() {
        tracing::info!("intimacy[veh_watch]: scene start: no vehicle within {WATCH_M} m");
    }
    ARMED.store(true, Ordering::Release);
}

/// The ambient scene ended: keep watching for [`GRACE_MS`].
pub fn on_scene_end(now: u64) {
    let Ok(mut g) = STATE.lock() else { return };
    if let Some(s) = g.as_mut() {
        s.until_ms = now + GRACE_MS;
        tracing::info!("intimacy[veh_watch]: scene ended at t={}ms; watching {} vehicle(s) {GRACE_MS} ms more", t_rel(s, now), s.list.len());
    }
}

/// `CEntity::QueueDestroy` on `entity` (game thread, `undress::hook_queue_destroy_entity`).
pub fn on_queue_destroy(entity: usize) {
    if !ARMED.load(Ordering::Acquire) {
        return;
    }
    // try_lock: never block inside the game's destroy path.
    let Ok(mut g) = STATE.try_lock() else { return };
    let Some(s) = g.as_mut() else { return };
    let now = crate::now_ms();
    let t = t_rel(s, now);
    if let Some(w) = s.list.iter_mut().find(|w| w.veh == entity && !w.queued) {
        w.queued = true;
        tracing::warn!("intimacy[veh_watch]: game queues vehicle destroy {:#x} ({:.1} m from scene) t={t}ms", w.veh, w.dist);
    }
}

/// Every frame (`lib.rs` `tick_frame`).
pub fn tick(now: u64) {
    if !ARMED.load(Ordering::Acquire) {
        return;
    }
    let Ok(mut g) = STATE.try_lock() else { return };
    let Some(s) = g.as_mut() else { return };
    let t = t_rel(s, now);
    s.list.retain_mut(|w| {
        if !rva::is_vehicle_live(w.veh) {
            tracing::warn!(
                "intimacy[veh_watch]: vehicle GONE {:#x} ({:.1} m from scene, seats={:?}, queued_destroy={}) t={t}ms",
                w.veh, w.dist, w.seats, w.queued
            );
            return false;
        }
        if !w.moved
            && let Some(p) = rva::entity_world_pos(w.veh)
            && p.dist(w.pos) > MOVED_M
        {
            w.moved = true;
            tracing::warn!(
                "intimacy[veh_watch]: vehicle MOVED {:#x} {:.1} m: ({:.1},{:.1},{:.1}) -> ({:.1},{:.1},{:.1}) t={t}ms",
                w.veh, p.dist(w.pos), w.pos.x, w.pos.y, w.pos.z, p.x, p.y, p.z
            );
        }
        true
    });
    if now >= s.until_ms {
        tracing::info!("intimacy[veh_watch]: done (t={t}ms, {} vehicle(s) still there)", s.list.len());
        *g = None;
        ARMED.store(false, Ordering::Release);
    }
}
