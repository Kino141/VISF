//! Breast tip test (testing rows only): tilts single breast bones and scales the tip bone, to find
//! which bone carries just the nipple area before building the real Breast Tip Angle / Areola Size /
//! Nipple Size sliders.
//!
//! Rows in Mod Settings > Body Studio Extras, applied to every story woman (Lucia, Mandy, Vicky),
//! both sides mirrored:
//! - **Tilt: SEC_Mid / SEC_Full / BM_Bot** (-20 .. +20 deg): turns the nipple direction (bone +Y)
//!   toward the chest-up axis (bone +X). Negative = points down. The turn axis is built from each
//!   bone's own axes, so left and right mirror without a sign table.
//! - **Tip Width / Tip Depth** (50% .. 200%): scales `SEC_*_Mid_Breast` across (X / Z) and outward
//!   (Y).
//!
//! Applied after the skeleton is posed (own chained `crSkeleton` hooks, after `face_sculpt.rs`'s),
//! on object transforms only. Child bones get the same rigid change around the edited bone's
//! pivot instead of a rebuild from their local poses, so offsets written before (jiggle physics)
//! are kept. Local poses are never written, so an edit cannot build up from frame to frame.
//! Each skeleton's resolved bones are logged once to `logs\vi-body.log` (`[kino breast]`).

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use body_core::CharacterSlot;

use super::face_sculpt::{Pose, Q, Xf, children_of, cross, norm, sub, table_for};
use super::guard::guard;
use crate::detour;
use crate::rva::{
    ENTRY_CR_SKELETON_POSE_UPDATE, ENTRY_CR_SKELETON_UPDATE, RVA_CR_SKELETON_POSE_UPDATE,
    RVA_CR_SKELETON_UPDATE, is_valid_ptr,
};
use crate::sdk::{self, CValuesPush};

// ---------------------------------------------------------------------------------------------
// Settings (the host saves each row's index in mods.ini and replays it at registration)

const GROUP: &str = "Body Studio Extras";
const TILT_STEP_DEG: i32 = 5;
const TILT_STEPS: usize = 9; // -20 .. +20
const TILT_ZERO: usize = 4;
const SCALE_STEPS: usize = 16; // 50% .. 200%
const SCALE_ONE: usize = 5;

/// Tilted bones, in row order (`{s}` = `L` / `R`).
const TILT_BONES: [&str; 3] = ["SEC_{s}_Mid_Breast", "SEC_{s}_Full_Breast", "BM_{s}_Bot_Breast"];
const TIP_BONE: &str = "SEC_{s}_Mid_Breast";

static TILT: [AtomicUsize; 3] = [AtomicUsize::new(TILT_ZERO), AtomicUsize::new(TILT_ZERO), AtomicUsize::new(TILT_ZERO)];
static WIDTH: AtomicUsize = AtomicUsize::new(SCALE_ONE);
static DEPTH: AtomicUsize = AtomicUsize::new(SCALE_ONE);

fn tilt_deg(idx: usize) -> i32 {
    (idx.min(TILT_STEPS - 1) as i32 - TILT_ZERO as i32) * TILT_STEP_DEG
}
fn scale_pct(idx: usize) -> i32 {
    50 + 10 * idx.min(SCALE_STEPS - 1) as i32
}

extern "C" fn values_tilt(ctx: *mut std::ffi::c_void, push: CValuesPush) {
    for i in 0..TILT_STEPS {
        let d = tilt_deg(i);
        let s = match d {
            0 => "0 (Default)".to_owned(),
            d if d < 0 => format!("{d} deg (down)"),
            d => format!("+{d} deg (up)"),
        };
        push(ctx, s.as_ptr(), s.len());
    }
}
extern "C" fn values_scale(ctx: *mut std::ffi::c_void, push: CValuesPush) {
    for i in 0..SCALE_STEPS {
        let p = scale_pct(i);
        let s = if p == 100 { "100% (Default)".to_owned() } else { format!("{p}%") };
        push(ctx, s.as_ptr(), s.len());
    }
}

macro_rules! idx_row {
    ($get:ident $set:ident $cell:expr, $max:expr) => {
        extern "C" fn $get() -> usize {
            $cell.load(Ordering::Relaxed)
        }
        extern "C" fn $set(v: usize) {
            $cell.store(v.min($max - 1), Ordering::Relaxed);
        }
    };
}
idx_row!(g_t0 s_t0 TILT[0], TILT_STEPS);
idx_row!(g_t1 s_t1 TILT[1], TILT_STEPS);
idx_row!(g_t2 s_t2 TILT[2], TILT_STEPS);
idx_row!(g_w s_w WIDTH, SCALE_STEPS);
idx_row!(g_d s_d DEPTH, SCALE_STEPS);

pub fn register() {
    if !sdk::has_mod_settings_sdk() {
        return;
    }
    let tilt_help = "Test: turns this breast bone so the nipple points down (-) or up (+). Find the bone that moves only the nipple area.";
    sdk::register_choice(GROUP, "vi_body_extras.breast_tilt_mid", "Breast Test: Tilt SEC_Mid", tilt_help, values_tilt, g_t0, s_t0);
    sdk::register_choice(GROUP, "vi_body_extras.breast_tilt_full", "Breast Test: Tilt SEC_Full", tilt_help, values_tilt, g_t1, s_t1);
    sdk::register_choice(GROUP, "vi_body_extras.breast_tilt_bot", "Breast Test: Tilt BM_Bot", tilt_help, values_tilt, g_t2, s_t2);
    sdk::register_choice(
        GROUP,
        "vi_body_extras.breast_tip_width",
        "Breast Test: Tip Width",
        "Test: scales the tip bone (SEC_Mid) across. If only the areola grows, this becomes Areola Size.",
        values_scale,
        g_w,
        s_w,
    );
    sdk::register_choice(
        GROUP,
        "vi_body_extras.breast_tip_depth",
        "Breast Test: Tip Depth",
        "Test: scales the tip bone (SEC_Mid) outward. If only the nipple sticks out more, this becomes Nipple Size.",
        values_scale,
        g_d,
        s_d,
    );
}

// ---------------------------------------------------------------------------------------------
// Math

fn conj(q: Q) -> Q {
    Q([-q.0[0], -q.0[1], -q.0[2], q.0[3]])
}
fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

/// Object-space turn that swings a bone's nipple direction (+Y) toward its chest-up axis (+X) by
/// `deg` (negative = down). Mirrored sides need no sign table: the axis comes from the bone.
fn tilt_turn(bone_q: Q, deg: f32) -> Option<Q> {
    let out = bone_q.rot([0.0, 1.0, 0.0]);
    let up = bone_q.rot([1.0, 0.0, 0.0]);
    let axis = norm(cross(out, up))?;
    Some(Q::axis_angle(axis, deg.to_radians()))
}

// ---------------------------------------------------------------------------------------------
// Tracked skeletons

struct Side {
    /// (bone, descendants) per `TILT_BONES` entry; `-1` = not on this skeleton.
    tilt: [(i32, Vec<i32>); 3],
    tip: (i32, Vec<i32>),
}

struct Skel {
    skel: usize,
    sides: Vec<Side>,
    tilt_deg: [f32; 3],
    /// Tip scale in the bone's own axes (X up, Y out, Z across).
    tip_scale: [f32; 3],
}

static TRACKED: Mutex<Vec<Skel>> = Mutex::new(Vec::new());
static LOGGED: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static ORIG_POSE_UPDATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_SKEL_UPDATE: AtomicUsize = AtomicUsize::new(0);

fn current() -> ([f32; 3], [f32; 3]) {
    let t = |i: usize| tilt_deg(TILT[i].load(Ordering::Relaxed)) as f32;
    let w = scale_pct(WIDTH.load(Ordering::Relaxed)) as f32 / 100.0;
    let d = scale_pct(DEPTH.load(Ordering::Relaxed)) as f32 / 100.0;
    ([t(0), t(1), t(2)], [w, d, w])
}

/// Script thread, once per tick: the live story characters.
pub fn set_tracked(peds: &[(CharacterSlot, usize)]) {
    let (tilt_deg, tip_scale) = current();
    let idle = tilt_deg.iter().all(|&d| d == 0.0) && tip_scale == [1.0; 3];
    let mut next = Vec::new();
    if !idle {
        for &(slot, ped) in peds {
            if slot == CharacterSlot::Jason {
                continue;
            }
            let Some(skel) = crate::rva::entity_skeleton(ped).filter(|&s| is_valid_ptr(s)) else { continue };
            let Some((by_name, parents)) = table_for(skel) else { continue };
            let resolve = |pattern: &str, side: &str| {
                let name = pattern.replace("{s}", side);
                let bone = by_name.get(&name).map_or(-1, |&(i, _)| i);
                let kids = if bone >= 0 { children_of(bone, &parents).into_iter().map(|(b, _)| b).collect() } else { Vec::new() };
                (bone, kids)
            };
            let sides: Vec<Side> = ["L", "R"]
                .iter()
                .map(|s| Side { tilt: TILT_BONES.map(|p| resolve(p, s)), tip: resolve(TIP_BONE, s) })
                .collect();
            log_once(slot, skel, &sides);
            next.push(Skel { skel, sides, tilt_deg, tip_scale });
        }
    }
    if let Ok(mut g) = TRACKED.lock() {
        *g = next;
    }
}

fn log_once(slot: CharacterSlot, skel: usize, sides: &[Side]) {
    if let Ok(mut l) = LOGGED.lock() {
        if l.contains(&skel) {
            return;
        }
        l.push(skel);
        if l.len() > 32 {
            l.remove(0);
        }
    }
    for (side, s) in ["L", "R"].iter().zip(sides) {
        let tilt: Vec<String> = TILT_BONES
            .iter()
            .zip(&s.tilt)
            .map(|(p, (b, kids))| format!("{}=#{b} ({} child bone(s))", p.replace("{s}", side), kids.len()))
            .collect();
        tracing::info!("vi_body [kino breast]: {} skel={skel:#x} side {side}: {}", slot.display_name(), tilt.join(", "));
    }
}

/// Turns `bone` by `turn` around its own position; its descendants swing rigidly with it.
fn turn_bone(pose: &Pose, bone: i32, kids: &[i32], turn: Q) {
    let Some(mut x) = pose.obj(bone) else { return };
    let pivot = x.t;
    x.q = turn.mul(x.q);
    pose.write_obj(bone, x);
    for &k in kids {
        let Some(mut c) = pose.obj(k) else { continue };
        c.t = add(pivot, turn.rot(sub(c.t, pivot)));
        c.q = turn.mul(c.q);
        pose.write_obj(k, c);
    }
}

/// Scales `bone` in its own axes; descendants' offsets and scales stretch with it.
fn scale_bone(pose: &Pose, bone: i32, kids: &[i32], f: [f32; 3]) {
    let Some(mut x) = pose.obj(bone) else { return };
    let (pivot, q) = (x.t, x.q);
    x.s = mul3(x.s, f);
    pose.write_obj(bone, x);
    for &k in kids {
        let Some(mut c) = pose.obj(k) else { continue };
        let local = mul3(conj(q).rot(sub(c.t, pivot)), f);
        c.t = add(pivot, q.rot(local));
        c.s = mul3(c.s, f);
        pose.write_obj(k, c);
    }
}

fn apply(s: &Skel) {
    let Some(pose) = Pose::of(s.skel) else { return };
    for side in &s.sides {
        // Outer bone first (SEC_Full carries SEC_Mid / BM_Bot), so its children move before their own tilt.
        for i in [1usize, 0, 2] {
            let (bone, kids) = &side.tilt[i];
            let deg = s.tilt_deg[i];
            if *bone < 0 || deg == 0.0 {
                continue;
            }
            let Some(Xf { q, .. }) = pose.obj(*bone) else { continue };
            if let Some(turn) = tilt_turn(q, deg) {
                turn_bone(&pose, *bone, kids, turn);
            }
        }
        if side.tip.0 >= 0 && s.tip_scale != [1.0; 3] {
            scale_bone(&pose, side.tip.0, &side.tip.1, s.tip_scale);
        }
    }
}

fn run(skel: usize) {
    let Ok(g) = TRACKED.try_lock() else { return };
    if let Some(s) = g.iter().find(|s| s.skel == skel) {
        apply(s);
    }
}

unsafe extern "system" fn hook_pose_update(skel: usize, frame_data: usize, map: usize) {
    let orig = ORIG_POSE_UPDATE.load(Ordering::Acquire);
    if orig != 0 {
        let f: unsafe extern "system" fn(usize, usize, usize) = unsafe { std::mem::transmute(orig) };
        unsafe { f(skel, frame_data, map) };
    }
    guard("breast pose hook", (), || run(skel));
}

unsafe extern "system" fn hook_skel_update(skel: usize) {
    let orig = ORIG_SKEL_UPDATE.load(Ordering::Acquire);
    if orig != 0 {
        let f: unsafe extern "system" fn(usize) = unsafe { std::mem::transmute(orig) };
        unsafe { f(skel) };
    }
    guard("breast update hook", (), || run(skel));
}

pub fn install(base: usize) {
    for (name, rva, entry, hook, orig) in [
        ("PoseAndUpdateFused", RVA_CR_SKELETON_POSE_UPDATE, ENTRY_CR_SKELETON_POSE_UPDATE, hook_pose_update as *const () as usize, &ORIG_POSE_UPDATE),
        ("Update", RVA_CR_SKELETON_UPDATE, ENTRY_CR_SKELETON_UPDATE, hook_skel_update as *const () as usize, &ORIG_SKEL_UPDATE),
    ] {
        match unsafe { detour::detour_or_chain(base + rva, entry, &[], hook, orig) } {
            Ok(mode) => tracing::info!("vi_body [kino breast]: crSkeleton::{name} hook placed ({mode})"),
            Err(e) => tracing::warn!("vi_body [kino breast]: crSkeleton::{name} hook failed: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4)
    }

    #[test]
    fn row_values_cover_the_ranges() {
        assert_eq!((tilt_deg(0), tilt_deg(TILT_ZERO), tilt_deg(TILT_STEPS - 1)), (-20, 0, 20));
        assert_eq!((scale_pct(0), scale_pct(SCALE_ONE), scale_pct(SCALE_STEPS - 1)), (50, 100, 200));
    }

    #[test]
    fn negative_tilt_points_the_nipple_down_on_both_sides() {
        // Left: bone axes = object axes (X up, Y out). Right: mirrored, Z flipped (a 180 deg turn about Y).
        let left = Q([0.0, 0.0, 0.0, 1.0]);
        let right = Q([0.0, 1.0, 0.0, 0.0]);
        for q in [left, right] {
            let up = q.rot([1.0, 0.0, 0.0]);
            let out = q.rot([0.0, 1.0, 0.0]);
            let turned = tilt_turn(q, -20.0).unwrap().mul(q).rot([0.0, 1.0, 0.0]);
            let along_up = turned[0] * up[0] + turned[1] * up[1] + turned[2] * up[2];
            assert!(along_up < -0.3, "nipple dips below its old direction: {turned:?}");
            assert!(turned[0] * out[0] + turned[1] * out[1] + turned[2] * out[2] > 0.9);
        }
    }

    #[test]
    fn children_swing_rigidly_around_the_pivot() {
        let turn = Q::axis_angle([0.0, 0.0, 1.0], std::f32::consts::FRAC_PI_2);
        let pivot = [1.0, 1.0, 0.0];
        let moved = add(pivot, turn.rot(sub([2.0, 1.0, 0.0], pivot)));
        assert!(close(moved, [1.0, 2.0, 0.0]), "{moved:?}");
    }
}
