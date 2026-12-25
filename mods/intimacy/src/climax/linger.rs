//! Keeps stuck OCum on the recipient after the scene ends (Kino141 fork addition).
//!
//! During a scene `skeleton.rs` publishes the recipient's head / chest / pelvis surface frames
//! every pose update, and stuck marks (`ocumstick.rs`) are redrawn on them. When the scene stops
//! those frames are cleared, so upstream wiped every mark. Instead, [`begin`] records each frame
//! relative to a game bone (`SKEL_Head`, `SKEL_Spine3`, `SKEL_Pelvis`) of the recipient, and
//! [`tick`] (every frame, from `lib.rs`) rebuilds the frames from the game's own live skeleton and
//! keeps stepping the marks, so they stay on her and follow her for their full 30-60 s.
//! Ends when the marks have faded, the ped is gone, OCum is switched off, or a new scene starts
//! (which clears marks as upstream does).

use super::*;

/// A surface frame stored in the axes of one game bone.
#[derive(Clone, Copy)]
struct Bound {
    slot: BoneSlot,
    bone_idx: i32,
    local: SurfaceAnchor,
}

struct Tracker {
    ped: usize,
    bones: Vec<Bound>,
    last_ms: u64,
}

static TRACKER: Mutex<Option<Tracker>> = Mutex::new(None);

/// A bone's world frame: origin and unit axes.
#[derive(Clone, Copy)]
struct Frame {
    o: Vec3,
    x: Vec3,
    y: Vec3,
    z: Vec3,
}

impl Frame {
    fn to_local_dir(&self, v: Vec3) -> Vec3 {
        Vec3::new(v.dot(self.x), v.dot(self.y), v.dot(self.z))
    }
    fn to_world_dir(&self, v: Vec3) -> Vec3 {
        self.x.scale(v.x).add(self.y.scale(v.y)).add(self.z.scale(v.z))
    }
    fn anchor_to_local(&self, a: SurfaceAnchor) -> SurfaceAnchor {
        SurfaceAnchor {
            pos: self.to_local_dir(a.pos.sub(self.o)),
            normal: self.to_local_dir(a.normal),
            right: self.to_local_dir(a.right),
            up: self.to_local_dir(a.up),
            profile: a.profile,
        }
    }
    fn anchor_to_world(&self, a: SurfaceAnchor) -> SurfaceAnchor {
        SurfaceAnchor {
            pos: self.o.add(self.to_world_dir(a.pos)),
            normal: self.to_world_dir(a.normal).normalize(),
            right: self.to_world_dir(a.right).normalize(),
            up: self.to_world_dir(a.up).normalize(),
            profile: a.profile,
        }
    }
}

fn bone_tag(slot: BoneSlot) -> &'static str {
    match slot {
        BoneSlot::Head => "SKEL_Head",
        BoneSlot::Chest => "SKEL_Spine3",
        BoneSlot::Pelvis => "SKEL_Pelvis",
    }
}

fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

/// The live world frame of bone `bone_idx` of `ped`, read from the game's skeleton (same layout
/// `skeleton.rs` reads: object-space quat + translation per active slot, times the ped matrix).
fn bone_frame(ped: usize, skel: usize, bone_idx: i32) -> Option<Frame> {
    use crate::rva::{ENT_FWD_OFF, ENT_POS_OFF, ENT_RIGHT_OFF, ENT_UP_OFF, is_valid_ptr, rd};
    let pose_buf = unsafe { rd::<usize>(skel) }?;
    let total = unsafe { rd::<i32>(skel + 0x1D4) }?;
    let slots = unsafe { rd::<i32>(skel + 0x1D8) }?;
    if !is_valid_ptr(pose_buf) || total <= 0 || slots <= 0 || bone_idx < 0 || bone_idx >= total {
        return None;
    }
    let n = slots as usize;
    let obj_base = pose_buf + n * 0x30 + 0x30;
    let remap_base = pose_buf + n * 0x60 + 0x30;
    let s = unsafe { rd::<i16>(remap_base + bone_idx as usize * 2) }?;
    if s < 0 || i32::from(s) >= slots {
        return None;
    }
    let p = obj_base + s as usize * 0x30;
    let q = unsafe { rd::<[f32; 4]>(p) }?;
    let t = unsafe { rd::<[f32; 3]>(p + 0x10) }?;
    let q = crate::math::Quat::new(q[0], q[1], q[2], q[3]).normalize();
    let axis = |off: usize| {
        let [x, y, z] = unsafe { rd::<[f32; 3]>(ped + off) }?;
        let v = Vec3::new(x, y, z);
        (v.len_sq().is_finite() && v.len_sq() > 0.25).then(|| v.normalize())
    };
    let (r, f, u) = (axis(ENT_RIGHT_OFF)?, axis(ENT_FWD_OFF)?, axis(ENT_UP_OFF)?);
    let pos = crate::math::unpack_world_pos(unsafe { rd::<[u32; 4]>(ped + ENT_POS_OFF) }?);
    let world = |v: Vec3| r.scale(v.x).add(f.scale(v.y)).add(u.scale(v.z));
    let frame = Frame {
        o: pos.add(world(Vec3::new(t[0], t[1], t[2]))),
        x: world(q.rotate_vec(Vec3::new(1.0, 0.0, 0.0))).normalize(),
        y: world(q.rotate_vec(Vec3::new(0.0, 1.0, 0.0))).normalize(),
        z: world(q.rotate_vec(Vec3::new(0.0, 0.0, 1.0))).normalize(),
    };
    [frame.o, frame.x, frame.y, frame.z].into_iter().all(finite).then_some(frame)
}

/// From `on_scene_stop`, with the last published anchors: binds each stuck mark's surface frame
/// to a bone of the recipient. Returns false (caller wipes as before) when nothing can linger.
pub(super) fn begin(rt: &mut ClimaxRuntime, last: &LiveAnchors, now_ms: u64) -> bool {
    let ped = last.female_ped;
    if rt.stick.is_empty() || ped == 0 || !crate::rva::is_ped_live(ped) {
        return false;
    }
    let Some(skel) = crate::rva::entity_skeleton(ped) else { return false };
    let mut bones = Vec::new();
    for slot in [BoneSlot::Head, BoneSlot::Chest, BoneSlot::Pelvis] {
        let Some(anchor) = surface_anchor(last, slot) else { continue };
        let Some(bone_idx) = crate::rva::bone_index_from_tag(skel, crate::math::joaat32(bone_tag(slot))) else {
            continue;
        };
        let Some(frame) = bone_frame(ped, skel, bone_idx) else { continue };
        bones.push(Bound { slot, bone_idx, local: frame.anchor_to_local(anchor) });
    }
    // Marks on a landmark that could not be bound cannot be placed any more.
    rt.stick.retain(|s| bones.iter().any(|b| b.slot == s.bone));
    if bones.is_empty() || rt.stick.is_empty() {
        return false;
    }
    // Skin patches need the scene's captured mesh, which is gone now: draw them on the grid.
    rt.stick.detach_patches();
    rt.projectiles.clear();
    tracing::info!(
        "intimacy[ocum_linger]: keeping {} stuck mark(s) on ped {ped:#x} after the scene ({} landmark(s))",
        rt.stick.len(),
        bones.len()
    );
    if let Ok(mut t) = TRACKER.lock() {
        *t = Some(Tracker { ped, bones, last_ms: now_ms });
    }
    true
}

fn end(reason: &str) {
    if let Ok(mut t) = TRACKER.lock() {
        if t.take().is_some() {
            tracing::info!("intimacy[ocum_linger]: done ({reason})");
        }
    }
}

/// Every frame from `lib.rs`: moves the lingering marks with the recipient and ages them.
pub fn tick(now_ms: u64) {
    let Ok(mut guard) = TRACKER.lock() else { return };
    let Some(t) = guard.as_mut() else { return };
    let dt = (now_ms.saturating_sub(t.last_ms) as f32 / 1000.0).clamp(0.0, 0.05);
    t.last_ms = now_ms;
    let (ped, bones) = (t.ped, t.bones.clone());
    drop(guard);

    let Ok(mut rt) = RUNTIME.lock() else { return };
    if rt.scene_active {
        // A new scene owns the anchors (and upstream cleared the marks when it started).
        drop(rt);
        return end("new scene");
    }
    if !enabled() || rt.stick.is_empty() {
        rt.clear_visuals();
        drop(rt);
        return end(if enabled() { "marks faded" } else { "OCum switched off" });
    }
    let skel = crate::rva::is_ped_live(ped).then(|| crate::rva::entity_skeleton(ped)).flatten();
    let Some(skel) = skel else {
        rt.clear_visuals();
        drop(rt);
        clear_anchors();
        return end("recipient gone");
    };
    let mut anchors = LiveAnchors { female_ped: ped, ..LiveAnchors::default() };
    for b in &bones {
        let Some(frame) = bone_frame(ped, skel, b.bone_idx) else { continue };
        let world = Some(frame.anchor_to_world(b.local));
        match b.slot {
            BoneSlot::Head => anchors.female_head = world,
            BoneSlot::Chest => anchors.female_chest = world,
            BoneSlot::Pelvis => anchors.female_pelvis = world,
        }
    }
    if let Ok(mut a) = ANCHORS.lock() {
        *a = anchors;
    }
    // Paused: keep drawing where she is, but do not age or drip.
    if crate::rva::is_game_paused() || dt <= 0.0 {
        return;
    }
    step_physics(&mut rt, &anchors, dt);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_round_trips_through_a_bone_frame() {
        let frame = Frame {
            o: Vec3::new(10.0, -4.0, 1.2),
            x: Vec3::new(0.0, 1.0, 0.0),
            y: Vec3::new(-1.0, 0.0, 0.0),
            z: Vec3::new(0.0, 0.0, 1.0),
        };
        let a = SurfaceAnchor {
            pos: Vec3::new(10.1, -3.9, 1.3),
            normal: Vec3::new(1.0, 0.0, 0.0),
            right: Vec3::new(0.0, 1.0, 0.0),
            up: Vec3::new(0.0, 0.0, 1.0),
            profile: Profile::Rounded(0.08),
        };
        let back = frame.anchor_to_world(frame.anchor_to_local(a));
        assert!(back.pos.dist(a.pos) < 1e-5 && back.normal.dist(a.normal) < 1e-5);
        // The same local frame on a bone that turned 90 degrees turns with it.
        let turned = Frame { x: frame.y.scale(-1.0), y: frame.x, ..frame };
        let moved = turned.anchor_to_world(frame.anchor_to_local(a));
        assert!(moved.normal.dist(Vec3::new(0.0, -1.0, 0.0)) < 1e-5, "{:?}", moved.normal);
    }
}
