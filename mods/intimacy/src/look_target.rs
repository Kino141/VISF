//! "Hold LT and look at it": the same gesture as talking to people, for things the game's own
//! interaction focus does not pick (a stage pole) or that VISF wants shown only on purpose (the
//! other lead's prompts). The aim is the gameplay camera's forward ray.
//! (Kino141 fork addition.)

use crate::math::Vec3;
use crate::rva;

/// The Look button is held this frame ([`poll`]).
static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The Look button (`intimacy-keys.ini`: `pad_look`, default LT; `look`, default `None` = the
/// game's aim key) is held.
pub(crate) fn held() -> bool {
    HELD.load(std::sync::atomic::Ordering::Acquire)
}

/// Reads the Look button once per frame, right after `focus::poll` (same `active`).
pub(crate) fn poll(active: bool, pad: &crate::gamepad::PadState, keys: &crate::KeyLatch) {
    use crate::keybinds::{self, Action, KeyChord, PadAction, PadBind};
    let b = keybinds::current();
    let pad_bind = b.get_pad(PadAction::Look);
    let key = b.keys[Action::Look.idx()];
    let lt = PadBind::single(crate::gamepad::BTN_LT);
    let held = active
        && if pad_bind == lt && key == keybinds::KeyPair::NONE {
            // The defaults: exactly the game's own aim input, as before.
            crate::focus::held()
        } else {
            // `focus::held` is LT or the game's aim key; without LT down it is the aim key.
            let aim_key = crate::focus::held() && !pad.held(crate::gamepad::BTN_LT);
            let chord = |c: KeyChord| c.key != 0 && keys.held(c.key) && (c.modifier == 0 || keys.held(c.modifier));
            let kb = if key == keybinds::KeyPair::NONE { aim_key } else { chord(key.0) || chord(key.1) };
            kb || (pad_bind != PadBind::NONE && pad.held(pad_bind.modifier | pad_bind.button))
        };
    HELD.store(held, std::sync::atomic::Ordering::Release);
}

/// Called with `focus::clear`.
pub(crate) fn clear() {
    HELD.store(false, std::sync::atomic::Ordering::Release);
}

/// The camera ray `cam + t * fwd` (t > 0) passes through the upright column at `c`:
/// within `radius` of its axis, and within `half_h` of `c.z` there.
pub(crate) fn ray_hits_column(cam: Vec3, fwd: Vec3, c: Vec3, radius: f32, half_h: f32) -> bool {
    let h = (fwd.x * fwd.x + fwd.y * fwd.y).sqrt();
    if h < 1e-3 {
        return false;
    }
    let (dx, dy) = (fwd.x / h, fwd.y / h);
    let (rx, ry) = (c.x - cam.x, c.y - cam.y);
    let along = rx * dx + ry * dy;
    if along <= 0.0 {
        return false;
    }
    if (rx * dy - ry * dx).abs() > radius {
        return false;
    }
    let z = cam.z + fwd.z / h * along;
    (z - c.z).abs() <= half_h
}

/// LT is held and the camera points at the column (see [`ray_hits_column`]).
pub(crate) fn lt_on_column(c: Vec3, radius: f32, half_h: f32) -> bool {
    held() && rva::gameplay_cam_frame().is_some_and(|(cam, fwd, _)| ray_hits_column(cam, fwd, c, radius, half_h))
}

/// LT is held and the camera points at a person standing at `ped_pos` (ped centre).
pub(crate) fn lt_on_ped(ped_pos: Vec3) -> bool {
    lt_on_column(ped_pos, 0.55, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_at_the_column_hits_and_one_beside_or_behind_misses() {
        let cam = Vec3::new(0.0, 0.0, 1.6);
        let pole = Vec3::new(0.0, 3.0, 1.5);
        assert!(ray_hits_column(cam, Vec3::new(0.0, 1.0, 0.0), pole, 0.45, 2.0));
        // 0.3 m to the side at 3 m still hits a 0.45 m column; 1 m does not.
        assert!(ray_hits_column(cam, Vec3::new(0.1, 1.0, 0.0), pole, 0.45, 2.0));
        assert!(!ray_hits_column(cam, Vec3::new(0.34, 1.0, 0.0), pole, 0.45, 2.0));
        // Looking away.
        assert!(!ray_hits_column(cam, Vec3::new(0.0, -1.0, 0.0), pole, 0.45, 2.0));
        // Looking at the ceiling above it.
        assert!(!ray_hits_column(cam, Vec3::new(0.0, 1.0, 1.5), pole, 0.45, 2.0));
        // Straight down never hits.
        assert!(!ray_hits_column(cam, Vec3::new(0.0, 0.0, -1.0), pole, 0.45, 2.0));
    }
}
