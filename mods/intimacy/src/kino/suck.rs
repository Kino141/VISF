//! Oral sounds: `suck*.wav` from `mods\intimacy\sounds\`, on stages where actor 1 gives oral.
//!
//! Each frame the distance from actor 1's head to actor 0's pelvis is tracked; the moment it starts
//! closing again (an inward stroke) a sound starts, but only if the last one has finished. A sound
//! is never cut off and never doubled; strokes during it are skipped. Random pick, no repeats in a row.

use std::sync::Mutex;

use super::wav::{self, ClipSet};
use crate::math::{Vec3, joaat32};
use crate::rva::entity_bone_world_pos;
use crate::skeleton::KinoScene;

/// How far the head must come back in (after moving out) to count as a stroke in, and go back out
/// to arm the next one (m).
const IN_STEP: f32 = 0.012;
const OUT_STEP: f32 = 0.012;
/// Gap after a sound before the next may start (ms).
const GAP_MS: u64 = 40;

#[derive(Default)]
pub(super) struct Stroke {
    started: bool,
    inward: bool,
    low: f32,
    high: f32,
}

impl Stroke {
    /// Feeds the head-to-pelvis distance; true on the frame an inward stroke starts.
    pub fn step(&mut self, d: f32) -> bool {
        if !d.is_finite() {
            return false;
        }
        if !self.started {
            *self = Self { started: true, inward: false, low: d, high: d };
            return false;
        }
        if self.inward {
            self.low = self.low.min(d);
            if d > self.low + OUT_STEP {
                self.inward = false;
                self.high = d;
            }
            false
        } else {
            self.high = self.high.max(d);
            if d < self.high - IN_STEP {
                self.inward = true;
                self.low = d;
                return true;
            }
            false
        }
    }
}

struct State {
    clips: ClipSet,
    stroke: Stroke,
    busy_until_ms: u64,
}

static STATE: Mutex<State> = Mutex::new(State {
    clips: ClipSet::new("suck", "suck"),
    stroke: Stroke { started: false, inward: false, low: 0.0, high: 0.0 },
    busy_until_ms: 0,
});

/// Each frame of an active scene (`None` when the sounds are off or no scene runs).
pub(super) fn tick(scene: Option<&KinoScene>, now_ms: u64) {
    let Ok(mut st) = STATE.lock() else { return };
    let Some(scene) = scene.filter(|s| s.female_oral) else {
        st.stroke = Stroke::default();
        return;
    };
    let head = entity_bone_world_pos(scene.peds[1], joaat32("SKEL_Head"));
    let pelvis = entity_bone_world_pos(scene.peds[0], joaat32("SKEL_Pelvis"));
    let (Some(head), Some(pelvis)) = (head, pelvis) else { return };
    let d = Vec3::dist(head, pelvis);
    if !st.stroke.step(d) || now_ms < st.busy_until_ms {
        return;
    }
    let Some(clip) = st.clips.pick() else { return };
    let dur = clip.duration_ms();
    wav::play(clip, super::suck_volume());
    st.busy_until_ms = now_ms + dur + GAP_MS;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_once_per_stroke_in() {
        let mut s = Stroke::default();
        let path = [0.20, 0.21, 0.23, 0.24, 0.22, 0.20, 0.18, 0.17, 0.19, 0.22, 0.24, 0.225, 0.20];
        let fired: Vec<usize> = path.iter().enumerate().filter(|&(_, &d)| s.step(d)).map(|(i, _)| i).collect();
        assert_eq!(fired, vec![4, 11]);
    }

    #[test]
    fn jitter_does_not_fire() {
        let mut s = Stroke::default();
        assert!(![0.20, 0.205, 0.198, 0.204, 0.199].iter().any(|&d| s.step(d)));
    }
}
