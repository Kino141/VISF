//! Finisher tremor on the male (actor0 only), on a real-time clock.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Finisher tremor on the male (`actor0`) only: peak angle (radians) and frequency (Hz).
static MALE_TREMOR_AMP_BITS: AtomicU32 = AtomicU32::new(0);

static MALE_TREMOR_HZ_BITS: AtomicU32 = AtomicU32::new(0);

/// Real (unscaled) seconds, so the tremor keeps its rate while the scene clock crawls.
static TREMOR_CLOCK_BITS: AtomicU32 = AtomicU32::new(0);

/// Sets the male's finisher tremor (`amp_rad` <= 0 turns it off). Only `actor0` shakes; the
/// shared scene clock (and so the female's motion) is untouched.
pub fn set_male_tremor(amp_rad: f32, hz: f32) {
    let amp = if amp_rad.is_finite() { amp_rad.clamp(0.0, 0.35) } else { 0.0 };
    MALE_TREMOR_AMP_BITS.store(amp.to_bits(), Ordering::Relaxed);
    MALE_TREMOR_HZ_BITS.store(hz.clamp(1.0, 40.0).to_bits(), Ordering::Relaxed);
}

/// Tremor rotation angles `(about x, about z)` at `clock` seconds: two incommensurate
/// frequencies so it reads as a shudder rather than a clean wobble.
fn tremor_angles(amp: f32, hz: f32, clock: f32) -> (f32, f32) {
    if amp <= 0.0 {
        return (0.0, 0.0);
    }
    let w = std::f32::consts::TAU * hz * clock;
    (amp * w.sin(), amp * 0.6 * (w * 1.37 + 0.9).sin())
}

/// Advances the tremor's real-time clock (`advance_clock`, unscaled seconds).
pub(super) fn advance_clock(dt_secs: f32) {
    let tc = f32::from_bits(TREMOR_CLOCK_BITS.load(Ordering::Relaxed)) + dt_secs;
    TREMOR_CLOCK_BITS.store((if tc > 3_600.0 { 0.0 } else { tc }).to_bits(), Ordering::Relaxed);
}

/// This frame's tremor for one actor (`apply_pose_to_skeleton`): male only, spread over
/// pelvis -> spine -> neck.
pub(super) struct Tremor {
    x: f32,
    z: f32,
    h_neck: u32,
}

impl Tremor {
    pub(super) fn for_actor(actor_idx: usize) -> Self {
        let (x, z) = if actor_idx == 0 {
            tremor_angles(
                f32::from_bits(MALE_TREMOR_AMP_BITS.load(Ordering::Relaxed)),
                f32::from_bits(MALE_TREMOR_HZ_BITS.load(Ordering::Relaxed)),
                f32::from_bits(TREMOR_CLOCK_BITS.load(Ordering::Relaxed)),
            )
        } else {
            (0.0, 0.0)
        };
        Self { x, z, h_neck: if x != 0.0 || z != 0.0 { joaat32("SKEL_Neck0") } else { 0 } }
    }

    /// `q` with this bone's share of the tremor: strongest at the hips, a little through the
    /// back, a touch at the neck so the head shudders with it. `[pelvis, spine root, spine2, spine3]`.
    pub(super) fn apply(&self, q: Quat, bone_hash: u32, hips_spine: [u32; 4]) -> Quat {
        if self.x == 0.0 && self.z == 0.0 {
            return q;
        }
        let share = if bone_hash == hips_spine[0] {
            0.55
        } else if bone_hash == hips_spine[1] {
            0.45
        } else if bone_hash == hips_spine[2] {
            0.35
        } else if bone_hash == hips_spine[3] {
            0.3
        } else if bone_hash == self.h_neck {
            0.4
        } else {
            return q;
        };
        q.mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), self.x * share))
            .mul(Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), self.z * share))
            .normalize()
    }
}
