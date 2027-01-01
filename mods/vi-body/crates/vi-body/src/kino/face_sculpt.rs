//! Face sculpting: head shape, chin, jaw, cheeks, ears, back of the head (with left / right and
//! width / height / depth rows), left / right asymmetry, eyes (size, spacing, height, depth), plus test rows for the nose and brow helper bones. Values are percent,
//! -300 .. +300.
//!
//! After the skeleton is posed (own chained `crSkeleton` hooks, wrapping `bones.rs`'s), each edited bone's object transform is moved / scaled /
//! turned, then its child bones are rebuilt from their local poses so ears, teeth and so on follow.
//! Local poses are never written, so an edit cannot build up from frame to frame.
//!
//! Moves are given in a head frame rebuilt every update from the bones themselves (neck -> head =
//! up, left ear -> right ear = right, forward = up x right), so they follow the head whatever the
//! animation does and need no knowledge of each bone's own axes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::sync::atomic::{AtomicUsize, Ordering};

use body_core::CharacterSlot;

use super::face_bones::{bone_table, layout_sig};
use super::guard::guard;
use crate::detour;
use crate::rva::{
    ENTRY_CR_SKELETON_POSE_UPDATE, ENTRY_CR_SKELETON_UPDATE, RVA_CR_SKELETON_POSE_UPDATE,
    RVA_CR_SKELETON_UPDATE, is_valid_ptr, rd,
};

/// One slider, in percent (`-PCT_MAX ..= PCT_MAX`). Its bone edits are given for 100 %.
pub struct Feature {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub bones: &'static [BoneEdit],
}

/// Edit of one bone at 100 %: head-frame move (metres: right, up, forward), head-frame scale
/// change (right = width, up = height, forward = depth; 0.2 = +20 %), turn about the head's up
/// axis (degrees).
pub struct BoneEdit {
    pub bone: &'static str,
    pub mv: [f32; 3],
    pub scale: [f32; 3],
    pub turn_deg: f32,
}

const fn mv(bone: &'static str, r: f32, u: f32, f: f32) -> BoneEdit {
    BoneEdit { bone, mv: [r, u, f], scale: [0.0; 3], turn_deg: 0.0 }
}
/// Even scale.
const fn sc(bone: &'static str, s: f32) -> BoneEdit {
    BoneEdit { bone, mv: [0.0; 3], scale: [s, s, s], turn_deg: 0.0 }
}
/// Scale along the head's right / up / forward axes.
const fn sc3(bone: &'static str, w: f32, h: f32, d: f32) -> BoneEdit {
    BoneEdit { bone, mv: [0.0; 3], scale: [w, h, d], turn_deg: 0.0 }
}
const fn tn(bone: &'static str, deg: f32) -> BoneEdit {
    BoneEdit { bone, mv: [0.0; 3], scale: [0.0; 3], turn_deg: deg }
}

const fn f(key: &'static str, label: &'static str, help: &'static str, bones: &'static [BoneEdit]) -> Feature {
    Feature { key, label, help, bones }
}

// Old (-5 .. +5 step) keys keep their names so `face_settings.rs` can carry saved values over;
// their 100 % edit is the old +5.
//
// Edits run in this order and each one rebuilds its bone's children from their local poses, so the
// head-shape rows (which rebuild every face bone) must come first or they would undo the rest.
pub const FEATURES: &[Feature] = &[
    // Head shape (whole head, scaled from the neck joint)
    f("head_shape_width", "Head Width", "Wider or slimmer head.", &[sc3("SKEL_Head", 0.15, 0.0, 0.0)]),
    f("head_shape_height", "Head Height", "Taller or shorter head.", &[sc3("SKEL_Head", 0.0, 0.15, 0.0)]),
    f("head_shape_depth", "Head Depth", "Longer or flatter head, front to back.", &[sc3("SKEL_Head", 0.0, 0.0, 0.15)]),
    f("head_size", "Head Size", "Bigger or smaller head overall.", &[sc("SKEL_Head", 0.12)]),
    // Chin
    f("chin_length", "Chin Length", "Longer or shorter chin.", &[mv("BM_Chin", 0.0, -0.020, 0.0)]),
    f("chin_forward", "Chin Depth", "Pushes the chin out or tucks it in.", &[mv("BM_Chin", 0.0, 0.0, 0.015)]),
    f("chin_width", "Chin Width", "Wider or narrower chin.", &[sc3("BM_Chin", 0.25, 0.0, 0.0)]),
    f("chin_size", "Chin Size", "Bigger or smaller chin.", &[sc("BM_Chin", 0.20)]),
    f(
        "chin_point",
        "Chin Shape (Square / Pointed)",
        "+ narrows the chin and draws it down to a point, - squares it off.",
        &[BoneEdit { bone: "BM_Chin", mv: [0.0, -0.006, 0.004], scale: [-0.30, 0.0, 0.0], turn_deg: 0.0 }],
    ),
    f("chin_height", "Chin Height", "Moves the whole chin up or down.", &[mv("BM_Chin", 0.0, 0.015, 0.0)]),
    // Jaw
    f("jaw_width", "Jaw Width", "Wider or narrower jaw below the ears.", &[mv("EarJaw_L", -0.015, 0.0, 0.0), mv("EarJaw_R", 0.015, 0.0, 0.0)]),
    f("jaw_height", "Jaw Height", "Raises or lowers the jaw angle below the ears.", &[mv("EarJaw_L", 0.0, 0.015, 0.0), mv("EarJaw_R", 0.0, 0.015, 0.0)]),
    f("jaw_depth", "Jaw Depth", "Moves the jaw angle forward or back.", &[mv("EarJaw_L", 0.0, 0.0, 0.015), mv("EarJaw_R", 0.0, 0.0, 0.015)]),
    f("jaw_width_l", "Jaw Width Left", "Left side of the jaw only.", &[mv("EarJaw_L", -0.015, 0.0, 0.0)]),
    f("jaw_width_r", "Jaw Width Right", "Right side of the jaw only.", &[mv("EarJaw_R", 0.015, 0.0, 0.0)]),
    f(
        "jaw_square",
        "Jaw Shape (Soft / Square)",
        "+ pushes the jaw corners out and down for a square jaw, - softens them.",
        &[mv("EarJaw_L", -0.008, -0.012, 0.0), mv("EarJaw_R", 0.008, -0.012, 0.0)],
    ),
    f("jaw_size", "Jaw Size", "Bigger or smaller jaw corners.", &[sc("EarJaw_L", 0.25), sc("EarJaw_R", 0.25)]),
    // Cheeks
    f(
        "cheek_fullness",
        "Cheek Fullness",
        "Fuller or hollower cheeks.",
        &[
            BoneEdit { bone: "BM_L_Cheek", mv: [-0.010, 0.0, 0.010], scale: [0.15; 3], turn_deg: 0.0 },
            BoneEdit { bone: "BM_R_Cheek", mv: [0.010, 0.0, 0.010], scale: [0.15; 3], turn_deg: 0.0 },
        ],
    ),
    f("cheek_height", "Cheekbone Height", "Higher or lower cheeks.", &[mv("BM_L_Cheek", 0.0, 0.015, 0.0), mv("BM_R_Cheek", 0.0, 0.015, 0.0)]),
    f("cheek_width", "Cheekbone Width", "Cheeks further out or closer in.", &[mv("BM_L_Cheek", -0.012, 0.0, 0.0), mv("BM_R_Cheek", 0.012, 0.0, 0.0)]),
    f("cheek_depth", "Cheekbone Depth", "Cheeks further forward or back.", &[mv("BM_L_Cheek", 0.0, 0.0, 0.012), mv("BM_R_Cheek", 0.0, 0.0, 0.012)]),
    f("cheek_height_l", "Cheek Height Left", "Left cheek only.", &[mv("BM_L_Cheek", 0.0, 0.015, 0.0)]),
    f("cheek_height_r", "Cheek Height Right", "Right cheek only.", &[mv("BM_R_Cheek", 0.0, 0.015, 0.0)]),
    f("cheek_width_l", "Cheek Width Left", "Left cheek only.", &[mv("BM_L_Cheek", -0.012, 0.0, 0.0)]),
    f("cheek_width_r", "Cheek Width Right", "Right cheek only.", &[mv("BM_R_Cheek", 0.012, 0.0, 0.0)]),
    f("cheek_size", "Cheek Size", "Bigger or smaller cheeks.", &[sc("BM_L_Cheek", 0.20), sc("BM_R_Cheek", 0.20)]),
    f("cheek_depth_l", "Cheek Depth Left", "Left cheek only.", &[mv("BM_L_Cheek", 0.0, 0.0, 0.012)]),
    f("cheek_depth_r", "Cheek Depth Right", "Right cheek only.", &[mv("BM_R_Cheek", 0.0, 0.0, 0.012)]),
    // Ears
    f("ear_size", "Ear Size", "Bigger or smaller ears.", &[sc("EarRig_L_Canal", 0.25), sc("EarRig_R_Canal", 0.25)]),
    f("ear_angle", "Ear Angle", "Ears stick out more or lie flatter.", &[tn("EarRig_L_Canal", 15.0), tn("EarRig_R_Canal", -15.0)]),
    f("ear_height", "Ear Height", "Ears higher or lower.", &[mv("EarRig_L_Canal", 0.0, 0.012, 0.0), mv("EarRig_R_Canal", 0.0, 0.012, 0.0)]),
    f("ear_size_l", "Ear Size Left", "Left ear only.", &[sc("EarRig_L_Canal", 0.25)]),
    f("ear_size_r", "Ear Size Right", "Right ear only.", &[sc("EarRig_R_Canal", 0.25)]),
    f("ear_angle_l", "Ear Angle Left", "Left ear only.", &[tn("EarRig_L_Canal", 15.0)]),
    f("ear_angle_r", "Ear Angle Right", "Right ear only.", &[tn("EarRig_R_Canal", -15.0)]),
    // Head
    f("head_back", "Back of Head", "Rounder or flatter back of the head.", &[mv("BM_Occipitalis", 0.0, 0.0, -0.020)]),
    f("head_width", "Head Width (Back)", "Wider or narrower behind the ears.", &[mv("BM_L_Mastoid2", -0.015, 0.0, 0.0), mv("BM_R_Mastoid2", 0.015, 0.0, 0.0)]),
    // Symmetry (+ favours the character's left side)
    f(
        "asym_height",
        "Asymmetry: Height",
        "Left cheek, jaw and ear up, right ones down (- the other way).",
        &[
            mv("BM_L_Cheek", 0.0, 0.010, 0.0),
            mv("EarJaw_L", 0.0, 0.010, 0.0),
            mv("EarRig_L_Canal", 0.0, 0.010, 0.0),
            mv("BM_R_Cheek", 0.0, -0.010, 0.0),
            mv("EarJaw_R", 0.0, -0.010, 0.0),
            mv("EarRig_R_Canal", 0.0, -0.010, 0.0),
        ],
    ),
    f(
        "asym_size",
        "Asymmetry: Size",
        "Left cheek, jaw and ear bigger, right ones smaller (- the other way).",
        &[
            sc("BM_L_Cheek", 0.15),
            sc("EarJaw_L", 0.15),
            sc("EarRig_L_Canal", 0.15),
            sc("BM_R_Cheek", -0.15),
            sc("EarJaw_R", -0.15),
            sc("EarRig_R_Canal", -0.15),
        ],
    ),
    f(
        "asym_shift",
        "Asymmetry: Chin & Nose Shift",
        "Moves the chin and nose toward the left side (- toward the right).",
        &[mv("BM_Chin", -0.008, 0.0, 0.0), mv("FB_Retargeting_Nose", -0.006, 0.0, 0.0), mv("FB_Retargeting_NoseTip", -0.006, 0.0, 0.0)],
    ),
    // Eyes (the eyeballs only: lids and sockets have no known bones, so large values push the
    // eye through the lids)
    f("eye_size", "Eye Size", "Bigger or smaller eyes.", &[sc("FB_L_Eyeball", 0.15), sc("FB_R_Eyeball", 0.15)]),
    f("eye_size_l", "Eye Size Left", "Left eye only.", &[sc("FB_L_Eyeball", 0.15)]),
    f("eye_size_r", "Eye Size Right", "Right eye only.", &[sc("FB_R_Eyeball", 0.15)]),
    f("eye_spacing", "Eye Spacing", "Eyes further apart or closer together.", &[mv("FB_L_Eyeball", -0.004, 0.0, 0.0), mv("FB_R_Eyeball", 0.004, 0.0, 0.0)]),
    f("eye_height", "Eye Height", "Eyes higher or lower.", &[mv("FB_L_Eyeball", 0.0, 0.004, 0.0), mv("FB_R_Eyeball", 0.0, 0.004, 0.0)]),
    f("eye_depth", "Eye Depth", "Eyes further out or deeper set.", &[mv("FB_L_Eyeball", 0.0, 0.0, 0.004), mv("FB_R_Eyeball", 0.0, 0.0, 0.004)]),
    // Tests
    f(
        "nose_size",
        "Nose Size (test)",
        "Test: moves the nose helper bones. If nothing changes, the nose can't be edited this way.",
        &[sc("FB_Retargeting_Nose", 0.30), BoneEdit { bone: "FB_Retargeting_NoseTip", mv: [0.0, 0.0, 0.015], scale: [0.30; 3], turn_deg: 0.0 }],
    ),
    f(
        "brow_height",
        "Brow Height (test)",
        "Test: moves the brow helper bones. If nothing changes, the brows can't be edited this way.",
        &[
            mv("FB_Retargeting_L_EyebrowInner", 0.0, 0.015, 0.0),
            mv("FB_Retargeting_L_EyebrowOuter", 0.0, 0.015, 0.0),
            mv("FB_Retargeting_R_EyebrowInner", 0.0, 0.015, 0.0),
            mv("FB_Retargeting_R_EyebrowOuter", 0.0, 0.015, 0.0),
        ],
    ),
];
/// Slider range in percent.
pub const PCT_MAX: i32 = 300;
/// Mod Settings tick and Wardrobe fine step, in percent.
pub const PCT_STEP: i32 = 5;
/// Scale factor limits per axis, whatever the sliders add up to.
const SCALE_MIN: f32 = 0.2;
const SCALE_MAX: f32 = 3.0;

// ---------------------------------------------------------------------------------------------
// Math

#[derive(Clone, Copy)]
struct Q([f32; 4]);

impl Q {
    fn mul(self, b: Q) -> Q {
        let [ax, ay, az, aw] = self.0;
        let [bx, by, bz, bw] = b.0;
        Q([
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ])
    }
    fn rot(self, v: [f32; 3]) -> [f32; 3] {
        let [x, y, z, w] = self.0;
        let t = [2.0 * (y * v[2] - z * v[1]), 2.0 * (z * v[0] - x * v[2]), 2.0 * (x * v[1] - y * v[0])];
        [
            v[0] + w * t[0] + (y * t[2] - z * t[1]),
            v[1] + w * t[1] + (z * t[0] - x * t[2]),
            v[2] + w * t[2] + (x * t[1] - y * t[0]),
        ]
    }
    fn axis_angle(axis: [f32; 3], rad: f32) -> Q {
        let (s, c) = (rad * 0.5).sin_cos();
        Q([axis[0] * s, axis[1] * s, axis[2] * s, c])
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: [f32; 3]) -> Option<[f32; 3]> {
    let l = dot(a, a).sqrt();
    (l > 1e-5).then(|| [a[0] / l, a[1] / l, a[2] / l])
}

/// Head frame (right, up, forward) from neck, head and the two ear positions.
fn head_frame(neck: [f32; 3], head: [f32; 3], ear_l: [f32; 3], ear_r: [f32; 3]) -> Option<[[f32; 3]; 3]> {
    let up = norm(sub(head, neck))?;
    let side = sub(ear_r, ear_l);
    let right = norm(sub(side, [up[0] * dot(side, up), up[1] * dot(side, up), up[2] * dot(side, up)]))?;
    Some([right, up, cross(up, right)])
}

// ---------------------------------------------------------------------------------------------
// Pose buffer access (same layout as `bones.rs`: locals, then object transforms, then the
// bone -> slot remap; 0x30 per transform: quat, translation, scale)

struct Pose {
    locals: usize,
    obj: usize,
    remap: usize,
    slots: i32,
}

#[derive(Clone, Copy)]
struct Xf {
    q: Q,
    t: [f32; 3],
    s: [f32; 3],
}

impl Pose {
    fn of(skel: usize) -> Option<Pose> {
        let buf = unsafe { rd::<usize>(skel) }?;
        let slots = unsafe { rd::<i32>(skel + 0x1D8) }?;
        if !is_valid_ptr(buf) || slots <= 0 || slots > 4096 {
            return None;
        }
        let n = slots as usize;
        Some(Pose { locals: buf, obj: buf + n * 0x30 + 0x30, remap: buf + n * 0x60 + 0x30, slots })
    }
    fn slot(&self, bone: i32) -> Option<usize> {
        if bone < 0 {
            return None;
        }
        let sl = unsafe { rd::<i16>(self.remap + bone as usize * 2) }?;
        (sl >= 0 && i32::from(sl) < self.slots).then_some(sl as usize)
    }
    fn read(base: usize, sl: usize) -> Option<Xf> {
        let p = base + sl * 0x30;
        let q = unsafe { rd::<[f32; 4]>(p) }?;
        let t = unsafe { rd::<[f32; 4]>(p + 0x10) }?;
        let s = unsafe { rd::<[f32; 4]>(p + 0x20) }?;
        Some(Xf { q: Q(q), t: [t[0], t[1], t[2]], s: [s[0], s[1], s[2]] })
    }
    fn obj(&self, bone: i32) -> Option<Xf> {
        Self::read(self.obj, self.slot(bone)?)
    }
    fn local(&self, bone: i32) -> Option<Xf> {
        Self::read(self.locals, self.slot(bone)?)
    }
    fn write_obj(&self, bone: i32, x: Xf) {
        let Some(sl) = self.slot(bone) else { return };
        let p = self.obj + sl * 0x30;
        unsafe {
            let w3 = rd::<f32>(p + 0x1C).unwrap_or(0.0);
            let s3 = rd::<f32>(p + 0x2C).unwrap_or(0.0);
            std::ptr::write_unaligned(p as *mut [f32; 4], x.q.0);
            std::ptr::write_unaligned((p + 0x10) as *mut [f32; 4], [x.t[0], x.t[1], x.t[2], w3]);
            std::ptr::write_unaligned((p + 0x20) as *mut [f32; 4], [x.s[0], x.s[1], x.s[2], s3]);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Full stretch down the chain
//
// A bone's object transform holds only a turn and a scale along its own three axes. Squeeze the
// head along one axis and a child bone turned differently (BM_Head, the facial root, eyes, teeth)
// would get that squeeze on the wrong axis if scales were copied axis by axis. So each rebuilt
// bone carries its full 3x3 stretch (`m`, columns = its own axes in object space) to its
// children: positions come out exact, and each bone's own scale is the nearest fit on its axes.

/// 3x3 matrix as three columns.
type M3 = [[f32; 3]; 3];

const AXES: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn m_mul_v(m: &M3, v: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|r| m[0][r] * v[0] + m[1][r] * v[1] + m[2][r] * v[2])
}

#[derive(Clone, Copy)]
struct Full {
    q: Q,
    t: [f32; 3],
    m: M3,
}

impl Full {
    fn of(x: Xf) -> Full {
        Full { q: x.q, t: x.t, m: [0, 1, 2].map(|i| x.q.rot(AXES[i]).map(|c| c * x.s[i])) }
    }
    /// The object transform to write back: own-axis scale = the stretch of each column measured
    /// along the bone's axis.
    fn xf(&self) -> Xf {
        let s = [0, 1, 2].map(|i| {
            let c = self.m[i];
            let len = dot(c, c).sqrt();
            if dot(self.q.rot(AXES[i]), c) < 0.0 { -len } else { len }
        });
        Xf { q: self.q, t: self.t, s }
    }
    /// A child's full transform from this one and the child's local pose.
    fn child(&self, l: Xf) -> Full {
        let off = m_mul_v(&self.m, l.t);
        Full {
            q: self.q.mul(l.q),
            t: [self.t[0] + off[0], self.t[1] + off[1], self.t[2] + off[2]],
            m: [0, 1, 2].map(|i| m_mul_v(&self.m, l.q.rot(AXES[i]).map(|c| c * l.s[i]))),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Tracked skeletons

/// One bone edit resolved for a skeleton, already multiplied by its slider value.
struct Resolved {
    bone: i32,
    mv: [f32; 3],
    /// Head-frame scale factors (right, up, forward).
    scale: [f32; 3],
    turn_rad: f32,
    /// Children to rebuild afterwards, parents before children: (bone, parent).
    children: Vec<(i32, i32)>,
}

struct FaceSkel {
    skel: usize,
    /// `layout_sig` the bone indices below were read with; a frame whose skeleton no longer
    /// matches is left alone (the indices would land on other bones).
    sig: u64,
    neck: i32,
    head: i32,
    ear_l: i32,
    ear_r: i32,
    edits: Vec<Resolved>,
}

/// Bone table per skeleton and layout (names are read on the script thread, again whenever the
/// skeleton's parts change, e.g. on undressing).
type Table = (HashMap<String, (i32, i32)>, Vec<(i32, i32)>);
static TABLES: Mutex<Vec<(usize, u64, Table)>> = Mutex::new(Vec::new());
// RwLock of Arcs: the hooks run on several worker threads at once; each takes its entry and lets
// the lock go before editing the pose, so no skeleton is turned away (a Mutex + try_lock held for
// the whole edit dropped other characters' face edits for that frame).
static TRACKED: RwLock<Vec<Arc<FaceSkel>>> = RwLock::new(Vec::new());
static ORIG_POSE_UPDATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_SKEL_UPDATE: AtomicUsize = AtomicUsize::new(0);

fn table_for(skel: usize, sig: u64) -> Option<Table> {
    let mut tables = TABLES.lock().ok()?;
    if let Some((_, _, t)) = tables.iter().find(|(s, g, _)| *s == skel && *g == sig) {
        return Some((t.0.clone(), t.1.clone()));
    }
    let before = tables.len();
    tables.retain(|(s, _, _)| *s != skel); // stale layout of this skeleton
    if tables.len() != before {
        tracing::info!("vi_body [kino face]: skel={skel:#x} bone layout changed (outfit?), bone table re-read");
    }
    let rows = bone_table(skel);
    if rows.is_empty() {
        return None;
    }
    let by_name = rows.iter().map(|(i, n, p)| (n.clone(), (*i, *p))).collect();
    let parents = rows.iter().map(|(i, _, p)| (*i, *p)).collect();
    tables.push((skel, sig, (by_name, parents)));
    if tables.len() > 16 {
        tables.remove(0);
    }
    let t = &tables.last()?.2;
    Some((t.0.clone(), t.1.clone()))
}

/// Child bones of `root` in index order (only where every parent comes before its child).
fn children_of(root: i32, parents: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let top = parents.iter().map(|&(b, _)| b).max().unwrap_or(root).max(root);
    let mut inside = vec![false; top as usize + 1];
    inside[root as usize] = true;
    let mut out = Vec::new();
    for &(b, p) in parents {
        if b > root && p >= 0 && p < b && inside[p as usize] {
            inside[b as usize] = true;
            out.push((b, p));
        }
    }
    out
}

/// Adds one edit, folding it into an earlier edit of the same bone (moves and turns add, scales
/// multiply) so each bone, and its children, is rebuilt once.
fn push_edit(edits: &mut Vec<Resolved>, e: Resolved) {
    if let Some(old) = edits.iter_mut().find(|o| o.bone == e.bone) {
        for i in 0..3 {
            old.mv[i] += e.mv[i];
            old.scale[i] = (old.scale[i] * e.scale[i]).clamp(SCALE_MIN, SCALE_MAX);
        }
        old.turn_rad += e.turn_rad;
    } else {
        edits.push(e);
    }
}

/// Replaces the tracked faces (script thread, once per tick): (skeleton, slider values).
pub fn set_tracked(entries: &[(usize, CharacterSlot, Vec<i32>)]) {
    let mut next = Vec::new();
    for (skel, slot, values) in entries {
        if values.iter().all(|&v| v == 0) || !is_valid_ptr(*skel) {
            continue;
        }
        let sig = layout_sig(*skel);
        let Some((by_name, parents)) = table_for(*skel, sig) else { continue };
        let idx = |n: &str| by_name.get(n).map_or(-1, |&(i, _)| i);
        let mut edits = Vec::new();
        let mut missing = Vec::new();
        for (f, &v) in FEATURES.iter().zip(values) {
            if v == 0 {
                continue;
            }
            let k = v.clamp(-PCT_MAX, PCT_MAX) as f32 / 100.0;
            for e in f.bones {
                let bone = idx(e.bone);
                if bone < 0 {
                    missing.push(e.bone);
                    continue;
                }
                // A bone already edited keeps its child list; only the first edit needs one.
                let children = if edits.iter().any(|o: &Resolved| o.bone == bone) { Vec::new() } else { children_of(bone, &parents) };
                push_edit(
                    &mut edits,
                    Resolved {
                        bone,
                        mv: [e.mv[0] * k, e.mv[1] * k, e.mv[2] * k],
                        scale: e.scale.map(|s| (1.0 + s * k).clamp(SCALE_MIN, SCALE_MAX)),
                        turn_rad: (e.turn_deg * k).to_radians(),
                        children,
                    },
                );
            }
        }
        if !missing.is_empty() {
            log_missing_once(*slot, *skel, &missing);
        }
        next.push(FaceSkel {
            skel: *skel,
            sig,
            neck: idx("SKEL_Neck2"),
            head: idx("SKEL_Head"),
            ear_l: idx("EarRig_L_Canal"),
            ear_r: idx("EarRig_R_Canal"),
            edits,
        });
    }
    if let Ok(mut g) = TRACKED.write() {
        *g = next.into_iter().map(Arc::new).collect();
    }
}

fn log_missing_once(slot: CharacterSlot, skel: usize, missing: &[&str]) {
    static SEEN: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    if let Ok(mut s) = SEEN.lock() {
        if s.contains(&skel) {
            return;
        }
        s.push(skel);
    }
    tracing::info!("vi_body [kino face]: {} skel={skel:#x}: no bone named {missing:?}", slot.display_name());
}

/// Applies head-frame scale factors to a bone's own-axis scale: each head axis goes to the bone
/// axis that lines up with it best.
fn scaled_in_head_frame(x: Xf, frame: [[f32; 3]; 3], factors: [f32; 3]) -> [f32; 3] {
    let mut s = x.s;
    if factors.iter().all(|&k| k == factors[0]) {
        return s.map(|v| v * factors[0]);
    }
    let local = [x.q.rot([1.0, 0.0, 0.0]), x.q.rot([0.0, 1.0, 0.0]), x.q.rot([0.0, 0.0, 1.0])];
    for (axis, &k) in frame.iter().zip(&factors) {
        if k == 1.0 {
            continue;
        }
        let best = (0..3).max_by(|&a, &b| dot(local[a], *axis).abs().total_cmp(&dot(local[b], *axis).abs())).unwrap_or(0);
        s[best] *= k;
    }
    s
}

unsafe fn apply(f: &FaceSkel) {
    if layout_sig(f.skel) != f.sig {
        return; // parts changed since this tick's table: wait for the next tick to re-read it
    }
    let Some(pose) = Pose::of(f.skel) else { return };
    let pos = |b: i32| pose.obj(b).map(|x| x.t);
    let (Some(neck), Some(head), Some(el), Some(er)) = (pos(f.neck), pos(f.head), pos(f.ear_l), pos(f.ear_r)) else {
        return; // head bones not posed (far away / low detail)
    };
    let Some([right, up, fwd]) = head_frame(neck, head, el, er) else { return };
    // Bones rebuilt this frame, with their full stretch (a later edit on a face bone keeps the
    // head's squeeze instead of starting again from the written, nearest-fit scale).
    let mut done: HashMap<i32, Full> = HashMap::new();
    let full_of = |done: &HashMap<i32, Full>, b: i32| done.get(&b).copied().or_else(|| pose.obj(b).map(Full::of));
    for e in &f.edits {
        let Some(mut x) = full_of(&done, e.bone) else { continue };
        for (i, axis) in [right, up, fwd].iter().enumerate() {
            for j in 0..3 {
                x.t[j] += axis[j] * e.mv[i];
            }
        }
        let k = scaled_in_head_frame(Xf { q: x.q, t: x.t, s: [1.0; 3] }, [right, up, fwd], e.scale);
        for i in 0..3 {
            x.m[i] = x.m[i].map(|c| c * k[i]);
        }
        if e.turn_rad != 0.0 {
            let r = Q::axis_angle(up, e.turn_rad);
            x.q = r.mul(x.q);
            x.m = x.m.map(|c| r.rot(c));
        }
        pose.write_obj(e.bone, x.xf());
        done.insert(e.bone, x);
        for &(b, p) in &e.children {
            let (Some(parent), Some(l)) = (full_of(&done, p), pose.local(b)) else { continue };
            let c = parent.child(l);
            pose.write_obj(b, c.xf());
            done.insert(b, c);
        }
    }
}

fn run(skel: usize) {
    let found = {
        let Ok(g) = TRACKED.read() else { return };
        g.iter().find(|f| f.skel == skel).cloned()
    };
    if let Some(f) = found {
        unsafe { apply(&f) };
    }
}

unsafe extern "win64" fn hook_pose_update(skel: usize, frame_data: usize, map: usize) {
    let orig = ORIG_POSE_UPDATE.load(Ordering::Acquire);
    if orig != 0 {
        let f: unsafe extern "win64" fn(usize, usize, usize) = unsafe { std::mem::transmute(orig) };
        unsafe { f(skel, frame_data, map) };
    }
    guard("face pose hook", (), || run(skel));
}

unsafe extern "win64" fn hook_skel_update(skel: usize) {
    let orig = ORIG_SKEL_UPDATE.load(Ordering::Acquire);
    if orig != 0 {
        let f: unsafe extern "win64" fn(usize) = unsafe { std::mem::transmute(orig) };
        unsafe { f(skel) };
    }
    guard("face update hook", (), || run(skel));
}

pub fn install(base: usize) {
    for (name, rva, entry, hook, orig) in [
        ("PoseAndUpdateFused", RVA_CR_SKELETON_POSE_UPDATE, ENTRY_CR_SKELETON_POSE_UPDATE, hook_pose_update as *const () as usize, &ORIG_POSE_UPDATE),
        ("Update", RVA_CR_SKELETON_UPDATE, ENTRY_CR_SKELETON_UPDATE, hook_skel_update as *const () as usize, &ORIG_SKEL_UPDATE),
    ] {
        match unsafe { detour::detour_or_chain(base + rva, entry, &[], hook, orig) } {
            Ok(mode) => tracing::info!("vi_body [kino face]: crSkeleton::{name} hook placed ({mode})"),
            Err(e) => tracing::warn!("vi_body [kino face]: crSkeleton::{name} hook failed: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_of_one_bone_merge() {
        let r = |mv: f32, sc: f32, kids: Vec<(i32, i32)>| Resolved { bone: 7, mv: [mv, 0.0, 0.0], scale: [sc; 3], turn_rad: 0.1, children: kids };
        let mut v = Vec::new();
        push_edit(&mut v, r(0.01, 1.5, vec![(8, 7)]));
        push_edit(&mut v, r(0.02, 1.5, Vec::new()));
        assert_eq!(v.len(), 1);
        assert!((v[0].mv[0] - 0.03).abs() < 1e-6 && (v[0].scale[0] - 2.25).abs() < 1e-6 && (v[0].turn_rad - 0.2).abs() < 1e-6);
        assert_eq!(v[0].children, vec![(8, 7)]);
    }

    #[test]
    fn head_shape_rows_come_first() {
        let first_other = FEATURES.iter().position(|f| f.bones.iter().all(|b| b.bone != "SKEL_Head")).unwrap();
        assert!(FEATURES[first_other..].iter().all(|f| f.bones.iter().all(|b| b.bone != "SKEL_Head")));
    }

    #[test]
    fn head_frame_scale_finds_the_matching_bone_axis() {
        let frame = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        // Bone turned 90 degrees about z: its own y axis points along the head's -right.
        let q = Q::axis_angle([0.0, 0.0, 1.0], std::f32::consts::FRAC_PI_2);
        let x = Xf { q, t: [0.0; 3], s: [1.0, 1.0, 1.0] };
        let s = scaled_in_head_frame(x, frame, [2.0, 1.0, 1.0]);
        assert!((s[1] - 2.0).abs() < 1e-5 && (s[0] - 1.0).abs() < 1e-5 && (s[2] - 1.0).abs() < 1e-5);
        assert_eq!(scaled_in_head_frame(x, frame, [1.5; 3]), [1.5; 3]);
    }

    #[test]
    fn side_squeeze_reaches_turned_children_on_the_right_axis() {
        let close = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5);
        // Head squeezed to half width (x), no turn.
        let head = Full::of(Xf { q: Q([0.0, 0.0, 0.0, 1.0]), t: [0.0; 3], s: [0.5, 1.0, 1.0] });
        // Child turned 90 degrees about z (its x = head's y, its y = head's -x), 0.1 to the side.
        let turn = Q::axis_angle([0.0, 0.0, 1.0], std::f32::consts::FRAC_PI_2);
        let child = head.child(Xf { q: turn, t: [0.1, 0.0, 0.0], s: [1.0; 3] });
        assert!(close(child.t, [0.05, 0.0, 0.0]), "moves in with the squeeze: {:?}", child.t);
        // The squeeze lands on the child's own y (side to side), not on its x (front to back).
        assert!(close(child.xf().s, [1.0, 0.5, 1.0]), "{:?}", child.xf().s);
        // Grandchild 0.1 along the child's x (= forward): not pulled in at all.
        let grand = child.child(Xf { q: Q([0.0, 0.0, 0.0, 1.0]), t: [0.1, 0.0, 0.0], s: [1.0; 3] });
        assert!(close(grand.t, [0.05, 0.1, 0.0]), "{:?}", grand.t);
    }

    #[test]
    fn unscaled_chain_matches_plain_pose() {
        let turn = Q::axis_angle([0.0, 0.0, 1.0], 0.7);
        let p = Full::of(Xf { q: turn, t: [1.0, 2.0, 3.0], s: [1.0; 3] });
        let c = p.child(Xf { q: turn, t: [0.2, 0.0, 0.1], s: [1.0; 3] });
        let r = turn.rot([0.2, 0.0, 0.1]);
        assert!((0..3).all(|i| (c.t[i] - [1.0 + r[0], 2.0 + r[1], 3.0 + r[2]][i]).abs() < 1e-5));
        assert!(c.xf().s.iter().all(|s| (s - 1.0).abs() < 1e-5));
    }

    #[test]
    fn head_frame_is_right_handed_and_upright() {
        let [r, u, f] = head_frame([0.0, 0.0, 0.5], [0.0, 0.0, 0.6], [-0.07, 0.0, 0.62], [0.07, 0.0, 0.62]).unwrap();
        assert!((r[0] - 1.0).abs() < 1e-5 && (u[2] - 1.0).abs() < 1e-5);
        assert!((f[1] - 1.0).abs() < 1e-5, "forward is +Y when right is +X and up is +Z: {f:?}");
    }

    #[test]
    fn children_follow_in_parent_order() {
        let parents = [(10, 5), (11, 10), (12, 11), (13, 5), (14, 12)];
        assert_eq!(children_of(10, &parents), vec![(11, 10), (12, 11), (14, 12)]);
    }

    #[test]
    fn every_feature_has_bones_and_unique_keys() {
        let mut keys: Vec<_> = FEATURES.iter().map(|f| f.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), FEATURES.len());
        assert!(FEATURES.iter().all(|f| !f.bones.is_empty()));
    }
}
