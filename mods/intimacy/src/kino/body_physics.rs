//! Always-on breast and butt physics, outside scenes.
//!
//! The same spring-damper model as the scene jiggle in `skeleton.rs` (`apply_breast_physics` /
//! `apply_butt_physics`: two coupled layers per breast, one per glute, same frequencies, damping,
//! gains and limits), but on women walking around: the player and the nearest female peds
//! (`MAX_PEDS` within `RANGE` m). It is driven by the bones' world-space motion (walking, running,
//! jumping, landing, cars), not by thrusts. A ped in a scene is left to the scene's own physics.
//!
//! - `frame()` (game thread, every frame, from `lib.rs`'s `tick_frame`): picks the women and
//!   reads each one's world basis.
//! - `crSkeleton` hooks (chained after `skeleton.rs`'s and the smack's): after the pose is built,
//!   steps the springs and writes the `SEC_*_Breast` / `MH_*_Butt` local and object transforms.
//!
//! The offsets ride on whatever the bone's local transform was before this file touched it (so
//! body morphs from vi-body stay), and fade in and out over ~0.3 s when a woman enters or leaves,
//! or the switch is turned off. Every entry point is panic-guarded.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::time::Instant;

use super::guard::guard;
use crate::math::{Quat, Vec3, joaat32};
use crate::rva::{
    ENTRY_CR_SKELETON_POSE_UPDATE, ENTRY_CR_SKELETON_UPDATE, RVA_CR_SKELETON_POSE_UPDATE,
    RVA_CR_SKELETON_UPDATE, bone_index_from_tag, entity_basis_and_pos, entity_skeleton,
    for_each_live_ped, is_ped_female_human, is_valid_ptr, local_player_ped, rd,
};

pub(super) static ON: AtomicBool = AtomicBool::new(true);
/// Percent, 0..=200 (100 = the scene physics' default).
pub(super) static BREAST: AtomicI32 = AtomicI32::new(100);
pub(super) static BUTT: AtomicI32 = AtomicI32::new(100);

const MAX_PEDS: usize = 4;
const RANGE: f32 = 25.0;
/// How often the list of women is rebuilt (their transforms are read every frame).
const PICK_EVERY_MS: u64 = 500;
/// Fade speed of the offsets (per second): ~0.3 s from 0 to full.
const FADE_PER_S: f32 = 3.5;

static ORIG_POSE_UPDATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_SKEL_UPDATE: AtomicUsize = AtomicUsize::new(0);
/// Skeletons this file drives, so the hook skips every other skeleton without a lock.
static TRACKED: [AtomicUsize; MAX_PEDS] = [const { AtomicUsize::new(0) }; MAX_PEDS];
static SIMS: Mutex<Vec<Sim>> = Mutex::new(Vec::new());
static PICKED: Mutex<(u64, Vec<usize>)> = Mutex::new((0, Vec::new()));

const WORLD_G: Vec3 = Vec3::new(0.0, 0.0, -9.81);
const AXIS_X: Vec3 = Vec3::new(1.0, 0.0, 0.0);
const AXIS_Z: Vec3 = Vec3::new(0.0, 0.0, 1.0);

/// Ped world basis (`right`, `forward`, `up` = object-space X, Y, Z) and position.
#[derive(Clone, Copy)]
struct Basis {
    right: Vec3,
    fwd: Vec3,
    up: Vec3,
    pos: Vec3,
}

impl Basis {
    fn to_world(self, t: Vec3) -> Vec3 {
        self.pos.add(self.right.scale(t.x)).add(self.fwd.scale(t.y)).add(self.up.scale(t.z))
    }
    fn to_object(self, v: Vec3) -> Vec3 {
        Vec3::new(v.dot(self.right), v.dot(self.fwd), v.dot(self.up))
    }
}

/// World-motion tracker shared by both spring kinds: filtered acceleration of the driving bone.
#[derive(Clone, Copy, Default)]
struct Motion {
    init: bool,
    prev_pos: Vec3,
    prev_vel: Vec3,
    acc: Vec3,
}

impl Motion {
    fn update(&mut self, p: Vec3, dt: f32, max_acc: f32, filt: f32) {
        if !self.init {
            *self = Self { init: true, prev_pos: p, ..Self::default() };
            return;
        }
        let dp = p.sub(self.prev_pos);
        self.prev_pos = p;
        if dp.len_sq() > 0.09 {
            // Teleport, cutscene cut or respawn: no velocity spike.
            self.prev_vel = Vec3::ZERO;
            self.acc = self.acc.scale(0.3);
            return;
        }
        let vel = dp.scale(1.0 / dt);
        let mut a = vel.sub(self.prev_vel).scale(1.0 / dt);
        let m = a.len_sq().sqrt();
        if m > max_acc {
            a = a.scale(max_acc / m);
        }
        self.prev_vel = vel;
        self.acc = self.acc.lerp(a, filt);
    }
}

fn clamp3(v: Vec3, lo: Vec3, hi: Vec3) -> Vec3 {
    Vec3::new(v.x.clamp(lo.x, hi.x), v.y.clamp(lo.y, hi.y), v.z.clamp(lo.z, hi.z))
}

fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

/// One breast: primary mass (`SEC_*_Full_Breast`) and the lagging ripple (`SEC_*_Mid_Breast`).
/// Same integration as `skeleton.rs` `BreastSpringSide::step`.
#[derive(Clone, Copy, Default)]
struct BreastSpring {
    motion: Motion,
    full_x: Vec3,
    full_v: Vec3,
    mid_x: Vec3,
    mid_v: Vec3,
}

impl BreastSpring {
    fn step(&mut self, drive: Vec3, dt: f32, (wf, zf, wm, zm): (f32, f32, f32, f32)) {
        let sub = (dt * 0.5).clamp(0.001, 0.025);
        let (kf, cf, km, cm) = (wf * wf, 2.0 * zf * wf, wm * wm, 2.0 * zm * wm);
        for _ in 0..2 {
            let af = drive.sub(self.full_x.scale(kf)).sub(self.full_v.scale(cf));
            self.full_v = self.full_v.add(af.scale(sub));
            self.full_x = clamp3(self.full_x.add(self.full_v.scale(sub)), Vec3::new(-0.024, -0.015, -0.022), Vec3::new(0.024, 0.019, 0.022));
            let md = drive.scale(0.55).add(self.full_x.sub(self.mid_x).scale(km * 0.75));
            let am = md.sub(self.mid_x.scale(km * 0.55)).sub(self.mid_v.scale(cm));
            self.mid_v = self.mid_v.add(am.scale(sub));
            self.mid_x = clamp3(self.mid_x.add(self.mid_v.scale(sub)), Vec3::new(-0.014, -0.009, -0.013), Vec3::new(0.014, 0.011, 0.013));
        }
        if !finite(self.full_x) || !finite(self.mid_x) {
            *self = Self { motion: self.motion, ..Self::default() };
        }
    }
}

/// One glute (`MH_*_Butt`). Same integration as `skeleton.rs` `ButtSpringSide::step`.
#[derive(Clone, Copy, Default)]
struct ButtSpring {
    motion: Motion,
    x: Vec3,
    v: Vec3,
}

impl ButtSpring {
    fn step(&mut self, drive: Vec3, dt: f32, w: f32, z: f32) {
        let sub = (dt * 0.5).clamp(0.001, 0.025);
        let (k, c) = (w * w, 2.0 * z * w);
        for _ in 0..2 {
            let a = drive.sub(self.x.scale(k)).sub(self.v.scale(c));
            self.v = self.v.add(a.scale(sub));
            self.x = clamp3(self.x.add(self.v.scale(sub)), Vec3::new(-0.024, -0.020, -0.020), Vec3::new(0.024, 0.020, 0.020));
        }
        if !finite(self.x) {
            *self = Self { motion: self.motion, ..Self::default() };
        }
    }
}

/// Local transform this file last wrote to a bone, and what was there before it (the base).
#[derive(Clone, Copy)]
struct Track {
    bone: i32,
    base: [f32; 12],
    wrote: [f32; 12],
}

#[derive(Clone, Copy)]
struct BreastBones {
    bm: i32,
    full: i32,
    mid: i32,
}

#[derive(Clone, Copy)]
struct ButtBones {
    bm: i32,
    mh: i32,
}

struct Sim {
    skel: usize,
    basis: Option<Basis>,
    /// `true` while the woman is picked; `false` = fading out, then dropped.
    wanted: bool,
    level: f32,
    breasts: [Option<BreastBones>; 2],
    butt: [Option<ButtBones>; 2],
    bs: [BreastSpring; 2],
    us: [ButtSpring; 2],
    tracks: Vec<Track>,
    last: Option<Instant>,
}

impl Sim {
    fn new(skel: usize) -> Self {
        let idx = |name: &str| bone_index_from_tag(skel, joaat32(name));
        let breast = |s: &str| -> Option<BreastBones> {
            Some(BreastBones {
                bm: idx(&format!("BM_{s}_Breast"))?,
                full: idx(&format!("SEC_{s}_Full_Breast"))?,
                mid: idx(&format!("SEC_{s}_Mid_Breast"))?,
            })
        };
        let butt = |s: &str| -> Option<ButtBones> {
            Some(ButtBones { bm: idx(&format!("BM_{s}_Butt"))?, mh: idx(&format!("MH_{s}_Butt"))? })
        };
        Self {
            skel,
            basis: None,
            wanted: true,
            level: 0.0,
            breasts: [breast("L"), breast("R")],
            butt: [butt("L"), butt("R")],
            bs: [BreastSpring::default(); 2],
            us: [ButtSpring::default(); 2],
            tracks: Vec::new(),
            last: None,
        }
    }
}

/// The posed skeleton's buffers.
struct Pose {
    pose_buf: usize,
    n: usize,
    total: i32,
}

impl Pose {
    unsafe fn of(skel: usize) -> Option<Self> {
        let pose_buf = unsafe { rd::<usize>(skel)? };
        let total = unsafe { rd::<i32>(skel + 0x1D4)? };
        let n = unsafe { rd::<i32>(skel + 0x1D8)? };
        (is_valid_ptr(pose_buf) && total > 0 && n > 0).then_some(Self { pose_buf, n: n as usize, total })
    }
    unsafe fn slot(&self, bone: i32) -> Option<usize> {
        if bone < 0 || bone >= self.total {
            return None;
        }
        let s = unsafe { rd::<i16>(self.pose_buf + self.n * 0x60 + 0x30 + bone as usize * 2)? };
        (s >= 0 && (s as usize) < self.n).then_some(s as usize)
    }
    fn local(&self, slot: usize) -> usize {
        self.pose_buf + slot * 0x30
    }
    fn obj(&self, slot: usize) -> usize {
        self.pose_buf + self.n * 0x30 + 0x30 + slot * 0x30
    }
    /// Object transform (rotation, translation, scale) of a slot.
    unsafe fn read_obj(&self, slot: usize) -> Option<(Quat, Vec3, Vec3)> {
        let p = self.obj(slot);
        let q = unsafe { rd::<[f32; 4]>(p)? };
        let t = unsafe { rd::<[f32; 4]>(p + 0x10)? };
        let s = unsafe { rd::<[f32; 4]>(p + 0x20)? };
        let t3 = Vec3::new(t[0], t[1], t[2]);
        finite(t3).then(|| (Quat::new(q[0], q[1], q[2], q[3]).normalize(), t3, Vec3::new(s[0], s[1], s[2])))
    }
}

fn near(a: &[f32; 12], b: &[f32; 12]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
}

/// Writes `bone`'s local transform as its base turned by `q_delta` and moved by `dt_local`, and its
/// object transform under `parent`. Returns the new object transform (for a child bone).
#[allow(clippy::too_many_arguments)]
unsafe fn write_bone(
    pose: &Pose,
    tracks: &mut Vec<Track>,
    bone: i32,
    slot: usize,
    q_delta: Quat,
    dt_local: Vec3,
    parent: (Quat, Vec3, Vec3),
) -> Option<(Quat, Vec3, Vec3)> {
    let lp = pose.local(slot);
    let cur = unsafe { rd::<[f32; 12]>(lp)? };
    let ti = match tracks.iter().position(|t| t.bone == bone) {
        Some(i) => i,
        None => {
            tracks.push(Track { bone, base: cur, wrote: [f32::NAN; 12] });
            tracks.len() - 1
        }
    };
    // Something else rewrote the bone since our last write (animation, morphs): that is the new base.
    if !near(&cur, &tracks[ti].wrote) {
        tracks[ti].base = cur;
    }
    let b = tracks[ti].base;
    let bq = Quat::new(b[0], b[1], b[2], b[3]).normalize();
    let lq = bq.mul(q_delta).normalize();
    let lt = Vec3::new(b[4], b[5], b[6]).add(dt_local);
    let ls = Vec3::new(b[8], b[9], b[10]);
    let out = [lq.x, lq.y, lq.z, lq.w, lt.x, lt.y, lt.z, b[7], ls.x, ls.y, ls.z, b[11]];
    unsafe { std::ptr::write_unaligned(lp as *mut [f32; 12], out) };
    tracks[ti].wrote = out;

    let (pq, pt, ps) = parent;
    let oq = pq.mul(lq).normalize();
    let ot = pt.add(pq.rotate_vec(Vec3::new(ps.x * lt.x, ps.y * lt.y, ps.z * lt.z)));
    let os = Vec3::new(ps.x * ls.x, ps.y * ls.y, ps.z * ls.z);
    let op = pose.obj(slot);
    unsafe {
        std::ptr::write_unaligned(op as *mut [f32; 4], [oq.x, oq.y, oq.z, oq.w]);
        std::ptr::write_unaligned((op + 0x10) as *mut [f32; 4], [ot.x, ot.y, ot.z, 0.0]);
        std::ptr::write_unaligned((op + 0x20) as *mut [f32; 4], [os.x, os.y, os.z, 0.0]);
    }
    Some((oq, ot, os))
}

unsafe fn apply(skel: usize) {
    if skel == 0 || !TRACKED.iter().any(|t| t.load(Ordering::Relaxed) == skel) {
        return;
    }
    let Ok(mut sims) = SIMS.lock() else { return };
    let Some(sim) = sims.iter_mut().find(|s| s.skel == skel) else { return };
    let Some(basis) = sim.basis else { return };
    let Some(pose) = (unsafe { Pose::of(skel) }) else { return };

    let now = Instant::now();
    let dt = sim.last.map_or(0.0, |l| now.duration_since(l).as_secs_f32());
    // Both skeleton hooks can fire in one frame: step once per frame, write every time.
    let stepping = sim.last.is_none() || dt >= 0.004;
    if stepping {
        sim.last = Some(now);
        if dt > 0.25 {
            // Paused, loading or a hitch: start the motion history over.
            sim.bs.iter_mut().for_each(|s| s.motion = Motion::default());
            sim.us.iter_mut().for_each(|s| s.motion = Motion::default());
        }
        let target = if sim.wanted && ON.load(Ordering::Relaxed) { 1.0 } else { 0.0 };
        let step = FADE_PER_S * dt.clamp(0.0, 0.1);
        sim.level = if sim.level < target { (sim.level + step).min(target) } else { (sim.level - step).max(target) };
    }
    let dt = dt.clamp(0.004, 0.05);
    let level = sim.level;

    // --- breasts (`SEC_*_Breast` axes: +X up, +Y out through the nipple, +Z lateral)
    let strength = BREAST.load(Ordering::Relaxed).clamp(0, 200) as f32 * 0.01 * level;
    let params = [(14.5f32, 0.23f32, 18.5f32, 0.20f32), (15.3, 0.22, 19.2, 0.19)];
    let rest_g = Vec3::new(-9.81, 0.0, 0.0);
    for side in 0..2 {
        let Some(bb) = sim.breasts[side] else { continue };
        let (Some(bm_s), Some(full_s), Some(mid_s)) =
            (unsafe { pose.slot(bb.bm) }, unsafe { pose.slot(bb.full) }, unsafe { pose.slot(bb.mid) })
        else {
            continue;
        };
        let Some((q_bm, t_bm, s_bm)) = (unsafe { pose.read_obj(bm_s) }) else { continue };
        let spring = &mut sim.bs[side];
        if stepping {
            spring.motion.update(basis.to_world(t_bm), dt, 42.0, 0.55);
            let inv = q_bm.conj();
            let a_local = inv.rotate_vec(basis.to_object(spring.motion.acc.scale(-1.0)));
            let g_local = inv.rotate_vec(basis.to_object(WORLD_G)).sub(rest_g);
            spring.step(a_local.scale(1.65).add(g_local.scale(0.18)), dt, params[side]);
        }
        let (df, dm) = (spring.full_x.scale(strength), spring.mid_x.scale(strength));
        let turn = |d: Vec3, gz: f32, gx: f32, mz: f32, mx: f32| {
            let pitch = (-d.x * gz).clamp(-mz, mz);
            let yaw = (d.z * gx).clamp(-mx, mx);
            Quat::from_axis_angle(AXIS_Z, pitch).mul(Quat::from_axis_angle(AXIS_X, yaw)).normalize()
        };
        let move_ = |d: Vec3, g: f32| Vec3::new(d.x * g, d.y * g, d.z * g * 0.85);
        let full = unsafe {
            write_bone(&pose, &mut sim.tracks, bb.full, full_s, turn(df, 16.0, 14.0, 0.34 * strength, 0.28 * strength), move_(df, 0.45), (q_bm, t_bm, s_bm))
        };
        if let Some(parent) = full {
            unsafe {
                write_bone(&pose, &mut sim.tracks, bb.mid, mid_s, turn(dm, 14.0, 12.0, 0.24 * strength, 0.20 * strength), move_(dm, 0.35), parent);
            }
        }
    }

    // --- glutes (`MH_*_Butt` axes: +X down, -Y back through the cheek, +Z right)
    let strength = BUTT.load(Ordering::Relaxed).clamp(0, 200) as f32 * 0.01 * level;
    let params = [(13.4f32, 0.24f32), (14.1, 0.23)];
    let rest_g = Vec3::new(9.81, 0.0, 0.0);
    for side in 0..2 {
        let Some(ub) = sim.butt[side] else { continue };
        let (Some(bm_s), Some(mh_s)) = (unsafe { pose.slot(ub.bm) }, unsafe { pose.slot(ub.mh) }) else { continue };
        let Some((q_bm, t_bm, s_bm)) = (unsafe { pose.read_obj(bm_s) }) else { continue };
        let spring = &mut sim.us[side];
        if stepping {
            spring.motion.update(basis.to_world(t_bm), dt, 45.0, 0.58);
            let inv = q_bm.conj();
            let a = inv.rotate_vec(basis.to_object(spring.motion.acc.scale(-1.0)));
            let g = inv.rotate_vec(basis.to_object(WORLD_G)).sub(rest_g);
            let spread = if side == 0 { -1.0 } else { 1.0 } * a.y * 0.28;
            let drive = Vec3::new(a.x * 1.85 + g.x * 0.16, a.y * 1.85 + g.y * 0.16, a.z * 1.70 + g.z * 0.14 + spread);
            spring.step(drive, dt, params[side].0, params[side].1);
        }
        let d = spring.x.scale(strength);
        let pitch = (d.x * 12.0).clamp(-0.24 * strength, 0.24 * strength);
        let yaw = (-d.z * 10.0).clamp(-0.20 * strength, 0.20 * strength);
        let q = Quat::from_axis_angle(AXIS_Z, pitch).mul(Quat::from_axis_angle(AXIS_X, yaw)).normalize();
        unsafe {
            write_bone(&pose, &mut sim.tracks, ub.mh, mh_s, q, Vec3::new(d.x * 0.65, d.y * 0.70, d.z * 0.55), (q_bm, t_bm, s_bm));
        }
    }
}

/// Every frame on the game thread: picks the women and hands their transforms to the hook.
pub(super) fn frame(now_ms: u64) {
    guard("body physics frame", (), || frame_inner(now_ms));
}

fn frame_inner(now_ms: u64) {
    let on = ON.load(Ordering::Relaxed);
    let picked: Vec<usize> = {
        let Ok(mut p) = PICKED.lock() else { return };
        if !on {
            p.1.clear();
        } else if now_ms.saturating_sub(p.0) >= PICK_EVERY_MS || p.1.is_empty() && now_ms.saturating_sub(p.0) >= 100 {
            p.0 = now_ms;
            p.1 = pick_women();
        }
        p.1.clone()
    };
    let in_scene = crate::skeleton::kino_scene_skels();
    let mut wanted: Vec<(usize, Basis)> = Vec::new();
    for &ped in &picked {
        let (Some(skel), Some((right, fwd, up, pos))) = (entity_skeleton(ped), entity_basis_and_pos(ped)) else { continue };
        if !in_scene.contains(&skel) && !wanted.iter().any(|w| w.0 == skel) {
            wanted.push((skel, Basis { right, fwd, up, pos }));
        }
    }
    let Ok(mut sims) = SIMS.lock() else { return };
    for s in sims.iter_mut() {
        match wanted.iter().find(|w| w.0 == s.skel) {
            Some(w) => {
                s.wanted = true;
                s.basis = Some(w.1);
            }
            None => s.wanted = false,
        }
    }
    // A woman who left (or the switch went off) stays until her offsets have faded to zero, so no
    // bone is left displaced. A skeleton that stopped updating (despawned) is dropped after 1 s.
    sims.retain(|s| s.wanted || (s.level > 0.0 && s.last.is_some_and(|l| l.elapsed().as_secs_f32() < 1.0)));
    for (skel, basis) in wanted {
        if sims.len() < MAX_PEDS && !sims.iter().any(|s| s.skel == skel) {
            let mut s = Sim::new(skel);
            if s.breasts.iter().all(Option::is_none) && s.butt.iter().all(Option::is_none) {
                continue;
            }
            s.basis = Some(basis);
            sims.push(s);
        }
    }
    for (i, t) in TRACKED.iter().enumerate() {
        t.store(sims.get(i).map_or(0, |s| s.skel), Ordering::Relaxed);
    }
}

/// The player (if a woman) and the nearest women within `RANGE`, at most `MAX_PEDS`.
fn pick_women() -> Vec<usize> {
    let player = local_player_ped().unwrap_or(0);
    let Some(origin) = (player != 0).then(|| entity_basis_and_pos(player)).flatten().map(|b| b.3) else {
        return Vec::new();
    };
    let mut found: Vec<(f32, usize)> = Vec::new();
    if is_ped_female_human(player) {
        found.push((0.0, player));
    }
    for_each_live_ped(player, |ped, pos, _| {
        let d = pos.dist(origin);
        if d <= RANGE && is_ped_female_human(ped) {
            found.push((d, ped));
        }
    });
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().take(MAX_PEDS).map(|f| f.1).collect()
}

extern "win64" fn hook_pose_update(skel: usize, frame_data: usize, map: usize) {
    let orig = ORIG_POSE_UPDATE.load(Ordering::Acquire);
    if orig != 0 {
        let f: extern "win64" fn(usize, usize, usize) = unsafe { std::mem::transmute(orig) };
        f(skel, frame_data, map);
    }
    guard("body physics pose hook", (), || unsafe { apply(skel) });
}

extern "win64" fn hook_skel_update(skel: usize) {
    let orig = ORIG_SKEL_UPDATE.load(Ordering::Acquire);
    if orig != 0 {
        let f: extern "win64" fn(usize) = unsafe { std::mem::transmute(orig) };
        f(skel);
    }
    guard("body physics update hook", (), || unsafe { apply(skel) });
}

pub(super) fn install(base: usize) {
    for (name, rva, entry, hook, orig) in [
        ("PoseAndUpdateFused", RVA_CR_SKELETON_POSE_UPDATE, ENTRY_CR_SKELETON_POSE_UPDATE, hook_pose_update as *const () as usize, &ORIG_POSE_UPDATE),
        ("Update", RVA_CR_SKELETON_UPDATE, ENTRY_CR_SKELETON_UPDATE, hook_skel_update as *const () as usize, &ORIG_SKEL_UPDATE),
    ] {
        match bbc_mods::host::detour(base + rva, entry, hook, orig) {
            Ok(()) => tracing::info!("intimacy[kino physics]: crSkeleton::{name} hook chained"),
            Err(e) => tracing::warn!("intimacy[kino physics]: crSkeleton::{name} hook failed: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bone_names_hash_to_the_scene_tags() {
        // skeleton.rs's verified tags.
        assert_eq!(joaat32("BM_L_Breast"), 0xDD55_D570);
        assert_eq!(joaat32("SEC_L_Full_Breast"), 0xB9F6_05FE);
        assert_eq!(joaat32("SEC_R_Mid_Breast"), 0xC20A_F69B);
        assert_eq!(joaat32("BM_L_Butt"), 0xB2A7_CDA2);
        assert_eq!(joaat32("MH_R_Butt"), 0xA6CB_B422);
    }

    #[test]
    fn a_bounce_rings_down_and_stays_in_limits() {
        let mut b = BreastSpring::default();
        b.step(Vec3::new(30.0, 0.0, 0.0), 1.0 / 60.0, (14.5, 0.23, 18.5, 0.20));
        assert!(b.full_x.x > 0.0);
        for _ in 0..240 {
            b.step(Vec3::ZERO, 1.0 / 60.0, (14.5, 0.23, 18.5, 0.20));
            assert!(b.full_x.x.abs() <= 0.024 && b.mid_x.x.abs() <= 0.014);
        }
        assert!(b.full_x.len_sq() < 1e-8, "settles after 4 s");
        let mut u = ButtSpring::default();
        u.step(Vec3::new(0.0, -40.0, 0.0), 1.0 / 60.0, 13.4, 0.24);
        assert!(u.x.y < 0.0);
    }

    #[test]
    fn walking_bob_drives_the_motion_tracker() {
        let mut m = Motion::default();
        let dt = 1.0 / 60.0;
        let mut peak = 0.0f32;
        for i in 0..120 {
            let t = i as f32 * dt;
            m.update(Vec3::new(t * 1.4, 0.0, 1.0 + 0.03 * (t * 2.0 * std::f32::consts::PI * 1.8).sin()), dt, 42.0, 0.55);
            peak = peak.max(m.acc.z.abs());
        }
        assert!(peak > 1.0 && peak <= 42.0, "a 3 cm, 1.8 Hz bob gives a few m/s^2 ({peak})");
        m.update(Vec3::new(50.0, 0.0, 1.0), dt, 42.0, 0.55);
        assert_eq!(m.prev_vel, Vec3::ZERO, "teleport resets the velocity");
    }

    #[test]
    fn basis_round_trips() {
        let b = Basis { right: Vec3::new(0.0, 1.0, 0.0), fwd: Vec3::new(-1.0, 0.0, 0.0), up: Vec3::new(0.0, 0.0, 1.0), pos: Vec3::new(5.0, 6.0, 7.0) };
        let w = b.to_world(Vec3::new(1.0, 2.0, 3.0));
        let o = b.to_object(w.sub(b.pos));
        assert!((o.x - 1.0).abs() < 1e-6 && (o.y - 2.0).abs() < 1e-6 && (o.z - 3.0).abs() < 1e-6);
    }
}
