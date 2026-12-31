//! "Extreme Slider Limits": wider ranges for the body morph and lip sliders, past vi-body's own
//! Uncapped limits.
//!
//! Off by default: then every range is vi-body's own. On, the body morphs go to `±MORPH_MAX`
//! (one-sided channels stay `0 ..`), the lip sliders to `±LIP_MAX`, and the lip FaceEngine
//! controls may go past 1.0 so the wider lip values still show. Past about ±200 % meshes can fold
//! or tear; that is the point of a separate switch.
//!
//! Upstream hook lines call `morph_limits`, `lip_range` and `lip_dof_max` (morphs.rs,
//! wardrobe_studio.rs, face_lips.rs, mod_settings.rs).

use std::sync::atomic::{AtomicBool, Ordering};

use body_core::NativeMorphChannel;

use crate::sdk;

const GROUP: &str = "Body Studio Extras";

/// Body morph limit with Extreme on (4.0 = 400 %).
pub const MORPH_MAX: f32 = 4.0;
/// Lip slider limit with Extreme on (3.0 = 300 %).
pub const LIP_MAX: f32 = 3.0;

static EXTREME: AtomicBool = AtomicBool::new(false);

pub fn extreme() -> bool {
    EXTREME.load(Ordering::Relaxed)
}

/// Clamp range of one body morph channel. `uncapped` is the preset's own Uncapped switch.
pub fn morph_limits(ch: &NativeMorphChannel, uncapped: bool) -> (f32, f32) {
    if extreme() {
        // One-sided channels (no negative shape) keep their floor.
        (if ch.ext_min < 0.0 { -MORPH_MAX } else { ch.ext_min }, MORPH_MAX)
    } else if uncapped {
        (ch.ext_min, ch.ext_max)
    } else {
        (ch.std_min, ch.std_max)
    }
}

/// Range of a lip slider whose own range is `lo ..= hi`.
pub fn lip_range(lo: f32, hi: f32) -> (f32, f32) {
    if extreme() { (-LIP_MAX, LIP_MAX) } else { (lo, hi) }
}

/// Largest weight written to one lip FaceEngine control.
pub fn lip_dof_max() -> f32 {
    if extreme() { LIP_MAX } else { 1.0 }
}

extern "C" fn get_extreme() -> bool {
    extreme()
}
extern "C" fn set_extreme(v: bool) {
    EXTREME.store(v, Ordering::Relaxed);
}

pub fn register() {
    if !sdk::has_mod_settings_sdk() {
        return;
    }
    sdk::register_switch(
        GROUP,
        "vi_body_extras.extreme_limits",
        "Extreme Slider Limits",
        "Body sliders to +-400% and lip sliders to +-300%, past Uncapped. Past about 200% the body can fold or tear.",
        get_extreme,
        set_extreme,
    );
}

#[cfg(test)]
pub(crate) fn set_for_test(v: bool) {
    EXTREME.store(v, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extreme_widens_and_keeps_one_sided_floor() {
        let two = body_core::find_morph_channel("gcbreasts").unwrap();
        let one = body_core::NATIVE_MORPH_CHANNELS.iter().find(|c| c.ext_min >= 0.0).unwrap();
        set_for_test(false);
        assert_eq!(morph_limits(two, false), (two.std_min, two.std_max));
        assert_eq!(morph_limits(two, true), (two.ext_min, two.ext_max));
        assert_eq!(lip_range(-1.0, 1.5), (-1.0, 1.5));
        set_for_test(true);
        assert_eq!(morph_limits(two, false), (-MORPH_MAX, MORPH_MAX));
        assert_eq!(morph_limits(one, true).0, one.ext_min);
        assert_eq!(lip_range(-1.0, 1.0), (-LIP_MAX, LIP_MAX));
        set_for_test(false);
    }
}
