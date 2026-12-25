//! Butt smack: Y alone during a scene where one actor is behind the other.
//!
//! * **Who:** the giver is whoever is behind (their chest is behind the other's back and they face
//!   the other's pelvis), so it works for any cast, and never on face-to-face stages.
//! * **Which hand / cheek:** the shoulder nearest a butt bone (`BM_L/R_Butt`), and that cheek.
//! * **Swing (~0.46 s):** wind up above the cheek, strike, hold, return. A two-bone arm solve in
//!   the giver's object space, applied after `skeleton.rs` poses the skeleton (own chained hooks):
//!   upper arm and forearm subtrees are turned rigidly, so hand, fingers and twist bones follow.
//! * **On contact:** a random `butt-smack*.wav` (none: the thrust slap, `slap::trigger`) and
//!   `skeleton::kino_butt_impact` (the thrust jiggle).
//!
//! World targets come from the game's bone positions each tick; the hook maps them into object
//! space with the giver's pelvis and shoulder line, so no entity-matrix convention is assumed.

use std::f32::consts::PI;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::gamepad::{self, PadState};
use crate::keybinds::{Bindings, PadAction, PadBind};
use crate::math::{Quat, Vec3, joaat32};
use crate::rva::{
    ENTRY_CR_SKELETON_POSE_UPDATE, ENTRY_CR_SKELETON_UPDATE, RVA_CR_SKELETON_POSE_UPDATE,
    RVA_CR_SKELETON_UPDATE, bone_index_from_tag, entity_bone_world_pos, is_valid_ptr, rd,
};
use super::guard::guard;
use super::wav::{self, ClipSet};
use crate::skeleton::KinoScene;

static ORIG_POSE_UPDATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_SKEL_UPDATE: AtomicUsize = AtomicUsize::new(0);

/// Swing timeline (seconds): reach full weight, start the strike, contact, start the return, done.
const T_IN: f32 = 0.10;
const T_WIND: f32 = 0.13;
const T_HIT: f32 = 0.21;
const T_HOLD: f32 = 0.27;
const T_END: f32 = 0.46;
/// Farthest a shoulder may be from the cheek's skin point for a smack (m).
const MAX_REACH: f32 = 0.85;

/// Pressing Y alone (no LB / RB / LT / RT, nothing else in the scene bound to plain Y).
pub(super) fn y_pressed(pad: &PadState, binds: &Bindings) -> bool {
    let y = PadBind::single(gamepad::BTN_Y);
    let taken = PadAction::ALL.iter().any(|&a| binds.get_pad(a) == y && scene_action(a));
    let exclude = binds.scene_used_pad_modifiers() | gamepad::BTN_LB | gamepad::BTN_RB | gamepad::BTN_LT | gamepad::BTN_RT;
    !taken && pad.bind_pressed_ex(0, gamepad::BTN_Y, exclude)
}

fn scene_action(a: PadAction) -> bool {
    use PadAction::*;
    matches!(
        a,
        EndScene | NextStage | PrevStage | NextPack | PrevPack | SpeedUp | SpeedDown | CycleCamera
            | CycleOutfit | Climax | ResetPos | ErectUp | ErectDown | MoveMod
    )
}

// ---- body frames ------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub(super) struct Body {
    pub pelvis: Vec3,
    pub chest: Vec3,
    pub shoulders: [Vec3; 2],
    pub butt: [Vec3; 2],
}

impl Body {
    /// Torso facing: up the spine crossed with the shoulder line (left -> right).
    pub fn forward(&self) -> Vec3 {
        let up = self.chest.sub(self.pelvis).normalize();
        let right = self.shoulders[1].sub(self.shoulders[0]);
        let right = right.sub(up.scale(right.dot(up))).normalize();
        up.cross(right)
    }
}

/// The actor who is behind the other, if any.
pub(super) fn pick_giver(b: &[Body; 2]) -> Option<usize> {
    (0..2).find(|&g| {
        let (gb, rb) = (&b[g], &b[1 - g]);
        let to_giver = gb.chest.sub(rb.pelvis);
        let to_recipient = rb.pelvis.sub(gb.chest);
        to_giver.len_sq() < 1.2 * 1.2
            && rb.forward().dot(to_giver.normalize()) < -0.3
            && gb.forward().dot(to_recipient.normalize()) > 0.0
    })
}

/// Skin point to hit on cheek `side`, a little out from the bone, away from the pelvis.
fn skin_point(r: &Body, side: usize) -> Vec3 {
    let out = r.butt[side].sub(r.pelvis).normalize();
    r.butt[side].add(out.scale(0.06))
}

/// `(hand side, cheek side)`: the shoulder nearest any cheek, and that cheek.
pub(super) fn pick_sides(g: &Body, r: &Body) -> (usize, usize, f32) {
    let mut best = (1, 1, f32::MAX);
    for (h, shoulder) in g.shoulders.iter().enumerate() {
        for c in 0..2 {
            let d = shoulder.dist(skin_point(r, c));
            if d < best.2 {
                best = (h, c, d);
            }
        }
    }
    best
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// `(blend weight, windup -> contact)` at `t` seconds into the swing.
pub(super) fn swing_curve(t: f32) -> (f32, f32) {
    let w = if t < T_HOLD { smooth(t / T_IN) } else { 1.0 - smooth((t - T_HOLD) / (T_END - T_HOLD)) };
    let reach = if t < T_WIND {
        0.0
    } else if t < T_HOLD {
        smooth((t - T_WIND) / (T_HIT - T_WIND))
    } else {
        1.0 - smooth((t - T_HOLD) / (T_END - T_HOLD))
    };
    (w, reach)
}

// ---- shared state ------------------------------------------------------------------------------

#[derive(Clone)]
struct Rig {
    skel: usize,
    pelvis: i32,
    shoulders: [i32; 2],
    upper: i32,
    fore: i32,
    hand: i32,
    /// Descendants (inclusive) of the upper arm and of the forearm, in index order.
    upper_tree: Vec<i32>,
    fore_tree: Vec<i32>,
}

struct Swing {
    rig: Rig,
    start_ms: u64,
    now_ms: u64,
    hit: bool,
    /// World: hand target at windup and at contact, giver pelvis, and the giver's shoulder-line yaw.
    windup: Vec3,
    contact: Vec3,
    pelvis: Vec3,
    shoulder_yaw: f32,
}

static SWING: Mutex<Option<Swing>> = Mutex::new(None);
static SOUNDS: Mutex<ClipSet> = Mutex::new(ClipSet::new("butt-smack", "smack"));

/// Your `butt-smack*.wav`, or the thrust slap when there is none.
fn play_smack(strength: f32) {
    if let Ok(mut set) = SOUNDS.lock()
        && let Some(clip) = set.pick()
    {
        wav::play(clip, super::smack_volume());
        return;
    }
    crate::slap::trigger(strength);
}

fn tag(name: &str) -> u32 {
    joaat32(name)
}

fn body_of(ped: usize) -> Option<Body> {
    let p = |n: &str| entity_bone_world_pos(ped, tag(n));
    Some(Body {
        pelvis: p("SKEL_Pelvis")?,
        chest: p("SKEL_Spine3")?,
        shoulders: [p("SKEL_L_UpperArm")?, p("SKEL_R_UpperArm")?],
        butt: [p("BM_L_Butt")?, p("BM_R_Butt")?],
    })
}

fn yaw_of(v: Vec3) -> f32 {
    v.y.atan2(v.x)
}

/// Each frame of an active scene; `pressed` = Y this frame (and the smack is switched on).
pub(super) fn tick(scene: Option<&KinoScene>, pressed: bool, now_ms: u64) {
    let Ok(mut guard) = SWING.lock() else { return };
    let Some(scene) = scene.filter(|s| s.penetration) else {
        *guard = None;
        return;
    };
    if let Some(sw) = guard.as_mut() {
        let giver = if scene.skels[0] == sw.rig.skel { 0 } else if scene.skels[1] == sw.rig.skel { 1 } else { 2 };
        let t = now_ms.saturating_sub(sw.start_ms) as f32 / 1000.0;
        if giver == 2 || t > T_END {
            *guard = None;
            return;
        }
        // Follow both bodies while the swing runs.
        if let (Some(g), Some(r)) = (body_of(scene.peds[giver]), body_of(scene.peds[1 - giver])) {
            let side = usize::from(sw.rig.shoulders[1] == sw.rig.upper);
            let (_, cheek, _) = pick_sides(&g, &r);
            let (contact, windup) = targets(&g, &r, side, cheek);
            sw.contact = contact;
            sw.windup = windup;
            sw.pelvis = g.pelvis;
            sw.shoulder_yaw = yaw_of(g.shoulders[1].sub(g.shoulders[0]));
        }
        sw.now_ms = now_ms;
        if !sw.hit && t >= T_HIT {
            sw.hit = true;
            let s = super::smack_strength();
            play_smack(s);
            crate::skeleton::kino_butt_impact(s);
        }
        return;
    }
    if !pressed {
        return;
    }
    let (Some(b0), Some(b1)) = (body_of(scene.peds[0]), body_of(scene.peds[1])) else { return };
    let bodies = [b0, b1];
    let Some(giver) = pick_giver(&bodies) else {
        tracing::info!("intimacy[kino smack]: Y ignored, nobody is behind their partner on this stage");
        return;
    };
    let (g, r) = (&bodies[giver], &bodies[1 - giver]);
    let (side, cheek, reach) = pick_sides(g, r);
    if reach > MAX_REACH {
        tracing::info!("intimacy[kino smack]: Y ignored, butt out of reach ({reach:.2} m)");
        return;
    }
    let Some(rig) = (unsafe { build_rig(scene.skels[giver], side) }) else {
        tracing::warn!("intimacy[kino smack]: arm bones not found on actor {giver}");
        return;
    };
    let (contact, windup) = targets(g, r, side, cheek);
    tracing::info!("intimacy[kino smack]: actor {giver} smacks with the {} hand", ["left", "right"][side]);
    *guard = Some(Swing {
        rig,
        start_ms: now_ms,
        now_ms,
        hit: false,
        windup,
        contact,
        pelvis: g.pelvis,
        shoulder_yaw: yaw_of(g.shoulders[1].sub(g.shoulders[0])),
    });
}

/// World hand targets `(contact, windup)`: the hand bone sits ~7 cm short of the palm centre.
fn targets(g: &Body, r: &Body, side: usize, cheek: usize) -> (Vec3, Vec3) {
    let skin = skin_point(r, cheek);
    let back = g.shoulders[side].sub(skin);
    let contact = skin.add(back.normalize().scale(0.07));
    let flat = Vec3::new(back.x, back.y, 0.0);
    let flat = if flat.len_sq() > 1e-6 { flat.normalize() } else { Vec3::ZERO };
    let windup = contact.add(Vec3::new(0.0, 0.0, 0.22)).add(flat.scale(0.08));
    (contact, windup)
}

// ---- skeleton access ---------------------------------------------------------------------------

unsafe fn parents(skel: usize) -> Option<Vec<i32>> {
    let total = unsafe { rd::<i32>(skel + 0x1D4)? };
    let part0 = unsafe { rd::<i32>(skel + 0x1D0)? };
    if !(1..=4096).contains(&total) {
        return None;
    }
    let sd0 = unsafe { rd::<usize>(skel + 0x18)? };
    let p0 = if is_valid_ptr(sd0) { unsafe { rd::<usize>(sd0 + 0x40) }.unwrap_or(0) } else { 0 };
    let extra = unsafe { rd::<usize>(skel + 0x198) }.unwrap_or(0);
    Some(
        (0..total)
            .map(|i| {
                let (base, at) = if i < part0 { (p0, i) } else { (extra, i - part0) };
                if is_valid_ptr(base) { unsafe { rd::<i16>(base + at as usize * 2) }.map_or(-1, i32::from) } else { -1 }
            })
            .collect(),
    )
}

/// `root` and everything under it, in index order.
pub(super) fn subtree(parents: &[i32], root: i32) -> Vec<i32> {
    let mut inside = vec![false; parents.len()];
    if root < 0 || root as usize >= parents.len() {
        return Vec::new();
    }
    inside[root as usize] = true;
    loop {
        let mut grew = false;
        for (i, &p) in parents.iter().enumerate() {
            if !inside[i] && p >= 0 && (p as usize) < inside.len() && inside[p as usize] {
                inside[i] = true;
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    (0..parents.len() as i32).filter(|&i| inside[i as usize]).collect()
}

unsafe fn build_rig(skel: usize, side: usize) -> Option<Rig> {
    let idx = |n: &str| bone_index_from_tag(skel, tag(n));
    let lr = ["L", "R"][side];
    let upper = idx(&format!("SKEL_{lr}_UpperArm"))?;
    let fore = idx(&format!("SKEL_{lr}_Forearm"))?;
    let hand = idx(&format!("SKEL_{lr}_Hand"))?;
    let parents = unsafe { parents(skel)? };
    Some(Rig {
        skel,
        pelvis: idx("SKEL_Pelvis")?,
        shoulders: [idx("SKEL_L_UpperArm")?, idx("SKEL_R_UpperArm")?],
        upper,
        fore,
        hand,
        upper_tree: subtree(&parents, upper),
        fore_tree: subtree(&parents, fore),
    })
}

/// Address of `bone`'s object transform (quat at +0, translation at +0x10), if it is posed.
unsafe fn obj_slot(skel: usize, bone: i32) -> Option<usize> {
    let pose_buf = unsafe { rd::<usize>(skel)? };
    let total = unsafe { rd::<i32>(skel + 0x1D4)? };
    let n = unsafe { rd::<i32>(skel + 0x1D8)? };
    if !is_valid_ptr(pose_buf) || bone < 0 || bone >= total || n <= 0 {
        return None;
    }
    let n = n as usize;
    let slot = unsafe { rd::<i16>(pose_buf + n * 0x60 + 0x30 + bone as usize * 2)? };
    (slot >= 0 && (slot as usize) < n).then(|| pose_buf + n * 0x30 + 0x30 + slot as usize * 0x30)
}

unsafe fn pos(skel: usize, bone: i32) -> Option<Vec3> {
    let t = unsafe { rd::<[f32; 3]>(obj_slot(skel, bone)? + 0x10)? };
    t.iter().all(|v| v.is_finite()).then(|| Vec3::new(t[0], t[1], t[2]))
}

/// Turns every posed bone of `tree` by `r` about `pivot`.
unsafe fn turn_tree(skel: usize, tree: &[i32], r: Quat, pivot: Vec3) {
    for &b in tree {
        let Some(p) = (unsafe { obj_slot(skel, b) }) else { continue };
        let (Some(q), Some(t)) = (unsafe { rd::<[f32; 4]>(p) }, unsafe { rd::<[f32; 3]>(p + 0x10) }) else { continue };
        let q = r.mul(Quat::new(q[0], q[1], q[2], q[3])).normalize();
        let t = pivot.add(r.rotate_vec(Vec3::new(t[0], t[1], t[2]).sub(pivot)));
        unsafe {
            std::ptr::write_unaligned(p as *mut [f32; 4], [q.x, q.y, q.z, q.w]);
            std::ptr::write_unaligned((p + 0x10) as *mut [f32; 3], [t.x, t.y, t.z]);
        }
    }
}

/// Shortest rotation taking direction `a` to direction `b`.
pub(super) fn between(a: Vec3, b: Vec3) -> Quat {
    let (a, b) = (a.normalize(), b.normalize());
    let d = a.dot(b);
    if d < -0.9999 {
        let axis = if a.x.abs() < 0.9 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
        return Quat::from_axis_angle(a.cross(axis).normalize(), PI);
    }
    let c = a.cross(b);
    Quat::new(c.x, c.y, c.z, 1.0 + d).normalize()
}

/// Two-bone solve: new elbow for shoulder `s`, elbow `e`, wrist `w` reaching `t` (bend plane kept).
pub(super) fn solve_elbow(s: Vec3, e: Vec3, w: Vec3, t: Vec3) -> Vec3 {
    let (a, b) = (e.dist(s), w.dist(e));
    let to = t.sub(s);
    let d = to.len_sq().sqrt().clamp(0.05, (a + b) * 0.995);
    let dir = to.normalize();
    let bend = e.sub(s);
    let mut pole = bend.sub(dir.scale(bend.dot(dir)));
    if pole.len_sq() < 1e-8 {
        pole = Vec3::new(0.0, 0.0, -1.0).sub(dir.scale(-dir.z));
    }
    let pole = pole.normalize();
    let cos_a = ((a * a + d * d - b * b) / (2.0 * a * d)).clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).sqrt();
    s.add(dir.scale(a * cos_a)).add(pole.scale(a * sin_a))
}

unsafe fn apply(skel: usize) {
    let Ok(guard) = SWING.try_lock() else { return };
    let Some(sw) = guard.as_ref().filter(|s| s.rig.skel == skel) else { return };
    let rig = &sw.rig;
    let t = sw.now_ms.saturating_sub(sw.start_ms) as f32 / 1000.0;
    let (w, reach) = swing_curve(t);
    if w <= 0.001 {
        return;
    }
    let read = |b: i32| unsafe { pos(skel, b) };
    let (Some(pel), Some(l), Some(r), Some(s), Some(e), Some(h)) = (
        read(rig.pelvis),
        read(rig.shoulders[0]),
        read(rig.shoulders[1]),
        read(rig.upper),
        read(rig.fore),
        read(rig.hand),
    ) else {
        return;
    };
    // World -> object: same pelvis, shoulder line turned back by the yaw difference.
    let dyaw = sw.shoulder_yaw - yaw_of(r.sub(l));
    let world = sw.windup.lerp(sw.contact, reach);
    let target_obj = pel.add(world.sub(sw.pelvis).rotate_z(-dyaw));
    let target = h.lerp(target_obj, w);
    let e2 = solve_elbow(s, e, h, target);
    let r1 = between(e.sub(s), e2.sub(s));
    unsafe { turn_tree(skel, &rig.upper_tree, r1, s) };
    let h1 = s.add(r1.rotate_vec(h.sub(s)));
    let r2 = between(h1.sub(e2), target.sub(e2));
    unsafe { turn_tree(skel, &rig.fore_tree, r2, e2) };
}

extern "win64" fn hook_pose_update(skel: usize, frame_data: usize, map: usize) {
    let orig = ORIG_POSE_UPDATE.load(Ordering::Acquire);
    if orig != 0 {
        let f: extern "win64" fn(usize, usize, usize) = unsafe { std::mem::transmute(orig) };
        f(skel, frame_data, map);
    }
    guard("smack pose hook", (), || unsafe { apply(skel) });
}

extern "win64" fn hook_skel_update(skel: usize) {
    let orig = ORIG_SKEL_UPDATE.load(Ordering::Acquire);
    if orig != 0 {
        let f: extern "win64" fn(usize) = unsafe { std::mem::transmute(orig) };
        f(skel);
    }
    guard("smack update hook", (), || unsafe { apply(skel) });
}

pub(super) fn install(base: usize) {
    for (name, rva, entry, hook, orig) in [
        ("PoseAndUpdateFused", RVA_CR_SKELETON_POSE_UPDATE, ENTRY_CR_SKELETON_POSE_UPDATE, hook_pose_update as *const () as usize, &ORIG_POSE_UPDATE),
        ("Update", RVA_CR_SKELETON_UPDATE, ENTRY_CR_SKELETON_UPDATE, hook_skel_update as *const () as usize, &ORIG_SKEL_UPDATE),
    ] {
        match bbc_mods::host::detour(base + rva, entry, hook, orig) {
            Ok(()) => tracing::info!("intimacy[kino smack]: crSkeleton::{name} hook chained"),
            Err(e) => tracing::warn!("intimacy[kino smack]: crSkeleton::{name} hook failed: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(pelvis: Vec3, facing_yaw: f32, lying: bool) -> Body {
        // Upright: spine +Z, shoulders along X turned by yaw, forward +Y turned by yaw.
        let up = if lying { Vec3::new(0.0, 0.0, 1.0).cross(Vec3::new(1.0, 0.0, 0.0)) } else { Vec3::new(0.0, 0.0, 1.0) };
        let up = up.rotate_z(facing_yaw);
        let right = Vec3::new(1.0, 0.0, 0.0).rotate_z(facing_yaw);
        let chest = pelvis.add(up.scale(0.45));
        let back = up.cross(right).scale(-0.08);
        Body {
            pelvis,
            chest,
            shoulders: [chest.sub(right.scale(0.18)), chest.add(right.scale(0.18))],
            butt: [pelvis.add(back).sub(right.scale(0.07)), pelvis.add(back).add(right.scale(0.07))],
        }
    }

    #[test]
    fn upright_forward_is_plus_y() {
        let f = body(Vec3::ZERO, 0.0, false).forward();
        assert!(f.dist(Vec3::new(0.0, 1.0, 0.0)) < 1e-4, "{f:?}");
    }

    #[test]
    fn the_one_behind_gives_and_face_to_face_does_not() {
        // Doggy-like: both face +Y, actor 1 kneels 0.25 m behind actor 0.
        let front = body(Vec3::new(0.0, 0.3, 0.0), 0.0, false);
        let behind = body(Vec3::new(0.0, 0.0, 0.0), 0.0, false);
        assert_eq!(pick_giver(&[front, behind]), Some(1));
        assert_eq!(pick_giver(&[behind, front]), Some(0));
        // Face to face: actor 1 turned round.
        let facing = body(Vec3::new(0.0, 0.3, 0.0), PI, false);
        assert_eq!(pick_giver(&[behind, facing]), None);
    }

    #[test]
    fn the_curve_strikes_then_returns() {
        assert_eq!(swing_curve(0.0), (0.0, 0.0));
        let (w, r) = swing_curve(T_HIT);
        assert!(w > 0.99 && r > 0.99);
        let (w, _) = swing_curve(T_END);
        assert!(w < 1e-4);
    }

    #[test]
    fn elbow_solve_reaches_and_keeps_lengths() {
        let (s, e, w) = (Vec3::ZERO, Vec3::new(0.0, 0.0, -0.3), Vec3::new(0.0, 0.2, -0.5));
        let t = Vec3::new(0.25, 0.25, -0.2);
        let e2 = solve_elbow(s, e, w, t);
        assert!((e2.dist(s) - 0.3).abs() < 1e-3);
        assert!((t.dist(e2) - w.dist(e)).abs() < 1e-3);
        let q = between(e.sub(s), e2.sub(s));
        assert!(q.rotate_vec(e.sub(s)).dist(e2.sub(s)) < 1e-3);
    }

    #[test]
    fn subtree_follows_children_only() {
        let parents = [-1, 0, 1, 2, 1, 0];
        assert_eq!(subtree(&parents, 1), vec![1, 2, 3, 4]);
        assert_eq!(subtree(&parents, 5), vec![5]);
    }
}
