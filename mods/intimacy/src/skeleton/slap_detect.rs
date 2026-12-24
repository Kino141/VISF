//! Thrust-impact slap detection for the stereo slap mixer (slap.rs).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Plays the slap sound each time his hips meet hers on a vaginal/anal stage (every thrust).
pub(super) fn detect_slap(st: &mut DriverState) {
    if !st.contact_mode.is_pelvic_penetration() {
        return;
    }
    let (Some(p0), Some(p1)) = (actor_pelvis_world(0), actor_pelvis_world(1)) else { return };
    let tune = crate::extra_switches::get();
    let d = p0.sub(p1).len_sq().sqrt();
    let dt = st.last_dt_secs.clamp(0.004, 0.05);
    if let Some(s) = st.butt_phys.slap.step_with(d, dt, st.sim_frame, crate::now_ms(), 0.05, tune.slap_min_gap_ms) {
        crate::slap::trigger(s);
    }
}
