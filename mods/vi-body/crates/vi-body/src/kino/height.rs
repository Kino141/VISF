//! Per-character height: after the game, VISF and `bones.rs` have posed a skeleton, every bone's
//! object transform (entity space, Z up) is scaled about the floor point under the ped, so the
//! body grows or shrinks while the feet stay on the ground.
//!
//! Own detours on `crSkeleton::PoseAndUpdateFused` / `crSkeleton::Update`, chained (via
//! `detour_or_chain`) on top of `bones.rs`'s: each call recomputes the object transforms from the
//! local pose first, so the scale is applied exactly once per update. Purely visual: collision
//! capsule, camera and the ped's own position are the game's.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use crate::detour;
use crate::rva::{
    ENTRY_CR_SKELETON_POSE_UPDATE, ENTRY_CR_SKELETON_UPDATE, RVA_CR_SKELETON_POSE_UPDATE,
    RVA_CR_SKELETON_UPDATE, is_valid_ptr, rd,
};

/// Floor height in a ped's entity space (its origin sits ~1 m above the ground; the packs and
/// rig tools use the same value). An error `e` here moves the feet by `e * (scale - 1)`: under
/// 2 mm at 115%.
const FLOOR_Z: f32 = -0.98;
const MAX_TRACKED: usize = 8;

static ORIG_POSE_UPDATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_SKEL_UPDATE: AtomicUsize = AtomicUsize::new(0);

/// Lock-free (skeleton, scale bits) table read from the animation threads.
static SKELS: [AtomicUsize; MAX_TRACKED] = [const { AtomicUsize::new(0) }; MAX_TRACKED];
static SCALES: [AtomicU32; MAX_TRACKED] = [const { AtomicU32::new(0) }; MAX_TRACKED];

/// Replaces the tracked skeletons (script thread, once per tick).
pub fn set_tracked(entries: &[(usize, f32)]) {
    for i in 0..MAX_TRACKED {
        match entries.get(i) {
            Some(&(skel, scale)) => {
                SCALES[i].store(scale.clamp(0.5, 1.5).to_bits(), Ordering::Release);
                SKELS[i].store(skel, Ordering::Release);
            }
            None => SKELS[i].store(0, Ordering::Release),
        }
    }
}

fn scale_for(skel: usize) -> Option<f32> {
    (0..MAX_TRACKED)
        .find(|&i| SKELS[i].load(Ordering::Acquire) == skel)
        .map(|i| f32::from_bits(SCALES[i].load(Ordering::Acquire)))
}

/// One bone's object transform: translation scaled about the floor point, scale multiplied.
pub(super) fn scale_about_floor(t: [f32; 3], s: [f32; 3], k: f32) -> ([f32; 3], [f32; 3]) {
    (
        [t[0] * k, t[1] * k, FLOOR_Z + (t[2] - FLOOR_Z) * k],
        [s[0] * k, s[1] * k, s[2] * k],
    )
}

unsafe fn apply(skel: usize, k: f32) {
    let (Some(pose_buf), Some(active_slots)) = (unsafe { rd::<usize>(skel) }, unsafe { rd::<i32>(skel + 0x1D8) }) else {
        return;
    };
    if !is_valid_ptr(pose_buf) || active_slots <= 0 || active_slots > 2048 {
        return;
    }
    let n = active_slots as usize;
    // Same layout as `bones.rs`: locals at `pose_buf`, object transforms after them (0x30 each:
    // quat, translation, scale).
    let obj_base = pose_buf + n * 0x30 + 0x30;
    for sl in 0..n {
        let p = obj_base + sl * 0x30;
        let (Some(t), Some(s)) = (unsafe { rd::<[f32; 4]>(p + 0x10) }, unsafe { rd::<[f32; 4]>(p + 0x20) }) else {
            return;
        };
        if !(t[0].is_finite() && t[1].is_finite() && t[2].is_finite()) {
            continue;
        }
        let (nt, ns) = scale_about_floor([t[0], t[1], t[2]], [s[0], s[1], s[2]], k);
        unsafe {
            std::ptr::write_unaligned((p + 0x10) as *mut [f32; 4], [nt[0], nt[1], nt[2], t[3]]);
            std::ptr::write_unaligned((p + 0x20) as *mut [f32; 4], [ns[0], ns[1], ns[2], s[3]]);
        }
    }
}

unsafe extern "system" fn hook_pose_update(skel: usize, frame_data: usize, map: usize) {
    let orig = ORIG_POSE_UPDATE.load(Ordering::Acquire);
    if orig != 0 {
        let f: unsafe extern "system" fn(usize, usize, usize) = unsafe { std::mem::transmute(orig) };
        unsafe { f(skel, frame_data, map) };
    }
    if let Some(k) = scale_for(skel) {
        unsafe { apply(skel, k) };
    }
}

unsafe extern "system" fn hook_skel_update(skel: usize) {
    let orig = ORIG_SKEL_UPDATE.load(Ordering::Acquire);
    if orig != 0 {
        let f: unsafe extern "system" fn(usize) = unsafe { std::mem::transmute(orig) };
        unsafe { f(skel) };
    }
    if let Some(k) = scale_for(skel) {
        unsafe { apply(skel, k) };
    }
}

pub fn install(base: usize) {
    for (name, rva, entry, hook, orig) in [
        ("PoseAndUpdateFused", RVA_CR_SKELETON_POSE_UPDATE, ENTRY_CR_SKELETON_POSE_UPDATE, hook_pose_update as *const () as usize, &ORIG_POSE_UPDATE),
        ("Update", RVA_CR_SKELETON_UPDATE, ENTRY_CR_SKELETON_UPDATE, hook_skel_update as *const () as usize, &ORIG_SKEL_UPDATE),
    ] {
        match unsafe { detour::detour_or_chain(base + rva, entry, &[], hook, orig) } {
            Ok(mode) => tracing::info!("vi_body [kino height]: crSkeleton::{name} hook placed ({mode})"),
            Err(e) => tracing::warn!("vi_body [kino height]: crSkeleton::{name} hook failed: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feet_stay_on_the_floor_and_the_head_rises() {
        let (foot, _) = scale_about_floor([0.1, 0.0, FLOOR_Z], [1.0; 3], 1.1);
        assert!((foot[2] - FLOOR_Z).abs() < 1e-6);
        assert!((foot[0] - 0.11).abs() < 1e-6);
        let (head, s) = scale_about_floor([0.0, 0.0, 0.7], [1.0; 3], 1.1);
        assert!((head[2] - (FLOOR_Z + 1.68 * 1.1)).abs() < 1e-5);
        assert_eq!(s, [1.1; 3]);
    }

    #[test]
    fn table_tracks_and_forgets() {
        set_tracked(&[(0x1000, 1.05), (0x2000, 0.9)]);
        assert_eq!(scale_for(0x2000), Some(0.9));
        set_tracked(&[(0x2000, 0.9)]);
        assert_eq!(scale_for(0x1000), None);
        set_tracked(&[]);
        assert_eq!(scale_for(0x2000), None);
    }
}
