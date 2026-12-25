//! Oral sounds: `suck*.wav` from `mods\intimacy\sounds\`, on stages where actor 1 gives oral.
//!
//! Each frame the distance from actor 1's head to actor 0's pelvis is tracked; the moment it starts
//! closing again (an inward stroke) a sound starts, but only if the last one has finished. A sound
//! is never cut off and never doubled; strokes during it are skipped. Random pick, no repeats in a row.

use std::path::PathBuf;
use std::sync::Mutex;

use super::wav::{self, Clip};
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
    clips: Option<Vec<Clip>>,
    stroke: Stroke,
    busy_until_ms: u64,
    last: usize,
    rng: u32,
}

static STATE: Mutex<State> = Mutex::new(State {
    clips: None,
    stroke: Stroke { started: false, inward: false, low: 0.0, high: 0.0 },
    busy_until_ms: 0,
    last: usize::MAX,
    rng: 0x9E37_79B9,
});

fn sounds_dir() -> Option<PathBuf> {
    Some(crate::pack::packs_dir()?.parent()?.join("sounds"))
}

fn load_clips() -> Vec<Clip> {
    let Some(dir) = sounds_dir() else { return Vec::new() };
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
                    n.starts_with("suck") && n.ends_with(".wav")
                })
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    let mut clips = Vec::new();
    for p in paths {
        match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| wav::decode(&b)) {
            Ok(c) if !c.samples.is_empty() => clips.push(c),
            Ok(_) => tracing::warn!("intimacy[kino suck]: {} is empty", p.display()),
            Err(e) => tracing::warn!("intimacy[kino suck]: {}: {e}", p.display()),
        }
    }
    tracing::info!("intimacy[kino suck]: {} suck sound(s) from {}", clips.len(), dir.display());
    clips
}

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
    if st.clips.is_none() {
        st.clips = Some(load_clips());
    }
    let count = st.clips.as_ref().map_or(0, Vec::len);
    if count == 0 {
        return;
    }
    st.rng ^= st.rng << 13;
    st.rng ^= st.rng >> 17;
    st.rng ^= st.rng << 5;
    let mut pick = st.rng as usize % count;
    if count > 1 && pick == st.last {
        pick = (pick + 1) % count;
    }
    st.last = pick;
    let Some(clip) = st.clips.as_ref().and_then(|c| c.get(pick)) else { return };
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
