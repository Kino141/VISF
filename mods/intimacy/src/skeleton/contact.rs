//! Contact point in world space and anal-stage check (finisher mess placement).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Where the penis is on her right now: her open mouth on a female-oral stage, else her vaginal /
/// anal entrance on a penetration stage (`true` = mouth). `None` on other stages.
/// The stage playing now is anal (`pack.json` contact mode).
pub fn is_anal_stage() -> bool {
    DRIVER.lock().is_ok_and(|s| s.contact_mode == ContactMode::Anal)
}

pub fn contact_point_world() -> Option<(Vec3, bool)> {
    let read = |w: &[AtomicU32; 3]| {
        let v = Vec3::new(
            f32::from_bits(w[0].load(Ordering::Relaxed)),
            f32::from_bits(w[1].load(Ordering::Relaxed)),
            f32::from_bits(w[2].load(Ordering::Relaxed)),
        );
        (v.x.is_finite() && v.y.is_finite() && v.z.is_finite() && (v.x != 0.0 || v.y != 0.0)).then_some(v)
    };
    let mouth_open = f32::from_bits(ORAL_MOUTH_OPEN_BITS.load(Ordering::Relaxed)) > 0.005;
    if mouth_open && ORAL_MOUTH_TARGET_VALID.load(Ordering::Acquire) {
        if let Some(v) = read(&ORAL_MOUTH_TARGET_W) {
            return Some((v, true));
        }
    }
    if VAGINAL_TARGET_VALID.load(Ordering::Acquire) {
        return read(&VAGINAL_ENTRY_W).map(|v| (v, false));
    }
    None
}
