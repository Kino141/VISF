//! Face sculpting: chin, jaw, cheeks, ears, back of the head, plus test rows for the nose and
//! brow helper bones.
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

use super::face_bones::bone_table;
use super::guard::guard;
use crate::detour;
use crate::rva::{
    ENTRY_CR_SKELETON_POSE_UPDATE, ENTRY_CR_SKELETON_UPDATE, RVA_CR_SKELETON_POSE_UPDATE,
    RVA_CR_SKELETON_UPDATE, is_valid_ptr, rd,
};

/// One slider. Each value step (-5 .. +5) applies these per bone.
pub struct Feature {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub bones: &'static [BoneEdit],
}

/// Per-step edit of one bone: head-frame move (metres: right, up, forward), uniform scale
/// change, turn about the head's up axis (degrees).
pub struct BoneEdit {
    pub bone: &'static str,
    pub mv: [f32; 3],
    pub scale: f32,
    pub turn_deg: f32,
}

const fn mv(bone: &'static str, r: f32, u: f32, f: f32) -> BoneEdit {
    BoneEdit { bone, mv: [r, u, f], scale: 0.0, turn_deg: 0.0 }
}
const fn sc(bone: &'static str, s: f32) -> BoneEdit {
    BoneEdit { bone, mv: [0.0; 3], scale: s, turn_deg: 0.0 }
}
const fn tn(bone: &'static str, deg: f32) -> BoneEdit {
    BoneEdit { bone, mv: [0.0; 3], scale: 0.0, turn_deg: deg }
}

pub const FEATURES: &[Feature] = &[
    Feature { key: "chin_length", label: "Chin Length", help: "Longer or shorter chin.", bones: &[mv("BM_Chin", 0.0, -0.004, 0.0)] },
    Feature { key: "chin_forward", label: "Chin Forward", help: "Pushes the chin out or tucks it in.", bones: &[mv("BM_Chin", 0.0, 0.0, 0.003)] },
    Feature { key: "chin_size", label: "Chin Size", help: "Bigger or smaller chin.", bones: &[sc("BM_Chin", 0.04)] },
    Feature { key: "jaw_width", label: "Jaw Width", help: "Wider or narrower jaw below the ears.", bones: &[mv("EarJaw_L", -0.003, 0.0, 0.0), mv("EarJaw_R", 0.003, 0.0, 0.0)] },
    Feature {
        key: "cheek_fullness",
        label: "Cheek Fullness",
        help: "Fuller or hollower cheeks.",
        bones: &[
            BoneEdit { bone: "BM_L_Cheek", mv: [-0.002, 0.0, 0.002], scale: 0.03, turn_deg: 0.0 },
            BoneEdit { bone: "BM_R_Cheek", mv: [0.002, 0.0, 0.002], scale: 0.03, turn_deg: 0.0 },
        ],
    },
    Feature { key: "cheek_height", label: "Cheekbone Height", help: "Higher or lower cheeks.", bones: &[mv("BM_L_Cheek", 0.0, 0.003, 0.0), mv("BM_R_Cheek", 0.0, 0.003, 0.0)] },
    Feature { key: "ear_size", label: "Ear Size", help: "Bigger or smaller ears.", bones: &[sc("EarRig_L_Canal", 0.05), sc("EarRig_R_Canal", 0.05)] },
    Feature { key: "ear_angle", label: "Ear Angle", help: "Ears stick out more or lie flatter.", bones: &[tn("EarRig_L_Canal", 3.0), tn("EarRig_R_Canal", -3.0)] },
    Feature { key: "head_back", label: "Back of Head", help: "Rounder or flatter back of the head.", bones: &[mv("BM_Occipitalis", 0.0, 0.0, -0.004)] },
    Feature { key: "head_width", label: "Head Width (Back)", help: "Wider or narrower behind the ears.", bones: &[mv("BM_L_Mastoid2", -0.003, 0.0, 0.0), mv("BM_R_Mastoid2", 0.003, 0.0, 0.0)] },
    Feature {
        key: "nose_size",
        label: "Nose Size (test)",
        help: "Test: moves the nose helper bones. If nothing changes, the nose can't be edited this way.",
        bones: &[sc("FB_Retargeting_Nose", 0.06), BoneEdit { bone: "FB_Retargeting_NoseTip", mv: [0.0, 0.0, 0.003], scale: 0.06, turn_deg: 0.0 }],
    },
    Feature {
        key: "brow_height",
        label: "Brow Height (test)",
        help: "Test: moves the brow helper bones. If nothing changes, the brows can't be edited this way.",
        bones: &[
            mv("FB_Retargeting_L_EyebrowInner", 0.0, 0.003, 0.0),
            mv("FB_Retargeting_L_EyebrowOuter", 0.0, 0.003, 0.0),
            mv("FB_Retargeting_R_EyebrowInner", 0.0, 0.003, 0.0),
            mv("FB_Retargeting_R_EyebrowOuter", 0.0, 0.003, 0.0),
        ],
    },
];
pub const STEP_MAX: i32 = 5;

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
    /// Rebuilds a bone's object transform from its parent's and its own local pose.
    fn rebuild(&self, bone: i32, parent: i32) {
        let (Some(sl), Some(p)) = (self.slot(bone), self.obj(parent)) else { return };
        let Some(l) = Self::read(self.locals, sl) else { return };
        let scaled = [p.s[0] * l.t[0], p.s[1] * l.t[1], p.s[2] * l.t[2]];
        let r = p.q.rot(scaled);
        self.write_obj(
            bone,
            Xf { q: p.q.mul(l.q), t: [p.t[0] + r[0], p.t[1] + r[1], p.t[2] + r[2]], s: [p.s[0] * l.s[0], p.s[1] * l.s[1], p.s[2] * l.s[2]] },
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Tracked skeletons

/// One bone edit resolved for a skeleton, already multiplied by its slider value.
struct Resolved {
    bone: i32,
    mv: [f32; 3],
    scale: f32,
    turn_rad: f32,
    /// Children to rebuild afterwards, parents before children: (bone, parent).
    children: Vec<(i32, i32)>,
}

struct FaceSkel {
    skel: usize,
    neck: i32,
    head: i32,
    ear_l: i32,
    ear_r: i32,
    edits: Vec<Resolved>,
}

/// Bone table per skeleton (names are read once, on the script thread).
type Table = (HashMap<String, (i32, i32)>, Vec<(i32, i32)>);
static TABLES: Mutex<Vec<(usize, Table)>> = Mutex::new(Vec::new());
// RwLock of Arcs: the hooks run on several worker threads at once; each takes its entry and lets
// the lock go before editing the pose, so no skeleton is turned away (a Mutex + try_lock held for
// the whole edit dropped other characters' face edits for that frame).
static TRACKED: RwLock<Vec<Arc<FaceSkel>>> = RwLock::new(Vec::new());
static ORIG_POSE_UPDATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_SKEL_UPDATE: AtomicUsize = AtomicUsize::new(0);

fn table_for(skel: usize) -> Option<Table> {
    let mut tables = TABLES.lock().ok()?;
    if let Some((_, t)) = tables.iter().find(|(s, _)| *s == skel) {
        return Some((t.0.clone(), t.1.clone()));
    }
    let rows = bone_table(skel);
    if rows.is_empty() {
        return None;
    }
    let by_name = rows.iter().map(|(i, n, p)| (n.clone(), (*i, *p))).collect();
    let parents = rows.iter().map(|(i, _, p)| (*i, *p)).collect();
    tables.push((skel, (by_name, parents)));
    if tables.len() > 16 {
        tables.remove(0);
    }
    let t = &tables.last()?.1;
    Some((t.0.clone(), t.1.clone()))
}

/// Child bones of `root` in index order (only where every parent comes before its child).
fn children_of(root: i32, parents: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut inside = vec![root];
    let mut out = Vec::new();
    for &(b, p) in parents {
        if b > root && p >= 0 && p < b && inside.contains(&p) {
            inside.push(b);
            out.push((b, p));
        }
    }
    out
}

/// Replaces the tracked faces (script thread, once per tick): (skeleton, slider values).
pub fn set_tracked(entries: &[(usize, CharacterSlot, Vec<i32>)]) {
    let mut next = Vec::new();
    for (skel, slot, values) in entries {
        if values.iter().all(|&v| v == 0) || !is_valid_ptr(*skel) {
            continue;
        }
        let Some((by_name, parents)) = table_for(*skel) else { continue };
        let idx = |n: &str| by_name.get(n).map_or(-1, |&(i, _)| i);
        let mut edits = Vec::new();
        let mut missing = Vec::new();
        for (f, &v) in FEATURES.iter().zip(values) {
            if v == 0 {
                continue;
            }
            let k = v.clamp(-STEP_MAX, STEP_MAX) as f32;
            for e in f.bones {
                let bone = idx(e.bone);
                if bone < 0 {
                    missing.push(e.bone);
                    continue;
                }
                edits.push(Resolved {
                    bone,
                    mv: [e.mv[0] * k, e.mv[1] * k, e.mv[2] * k],
                    scale: (1.0 + e.scale * k).clamp(0.5, 1.6),
                    turn_rad: (e.turn_deg * k).to_radians(),
                    children: children_of(bone, &parents),
                });
            }
        }
        if !missing.is_empty() {
            log_missing_once(*slot, *skel, &missing);
        }
        next.push(FaceSkel {
            skel: *skel,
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

unsafe fn apply(f: &FaceSkel) {
    let Some(pose) = Pose::of(f.skel) else { return };
    let pos = |b: i32| pose.obj(b).map(|x| x.t);
    let (Some(neck), Some(head), Some(el), Some(er)) = (pos(f.neck), pos(f.head), pos(f.ear_l), pos(f.ear_r)) else {
        return; // head bones not posed (far away / low detail)
    };
    let Some([right, up, fwd]) = head_frame(neck, head, el, er) else { return };
    for e in &f.edits {
        let Some(mut x) = pose.obj(e.bone) else { continue };
        for (i, axis) in [right, up, fwd].iter().enumerate() {
            for j in 0..3 {
                x.t[j] += axis[j] * e.mv[i];
            }
        }
        x.s = [x.s[0] * e.scale, x.s[1] * e.scale, x.s[2] * e.scale];
        if e.turn_rad != 0.0 {
            x.q = Q::axis_angle(up, e.turn_rad).mul(x.q);
        }
        pose.write_obj(e.bone, x);
        for &(b, p) in &e.children {
            pose.rebuild(b, p);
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
