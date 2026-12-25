//! Kino141 fork additions to the intimacy scenes, kept out of the upstream files.
//!
//! - `butt_smack.rs`: Y (alone) during a scene where one actor is behind the other: the one behind
//!   swings the nearer hand onto the other's butt, with the slap sound and a glute jiggle.
//! - `suck.rs`: on oral stages where actor 1 gives, a `suck*.wav` plays on each inward stroke,
//!   one at a time and always to the end.
//! - `wav.rs`: WAV reader and the one-voice player `suck.rs` uses.
//!
//! Hooks in upstream code: `mod kino;` and `kino::install(base)` in `lib.rs` (after the skeleton
//! hooks, so the smack's skeleton hook wraps `skeleton.rs`'s and runs after it), `kino::tick(...)`
//! in the scene input path, and `skeleton::kino_scene` / `kino_butt_impact` at the end of
//! `skeleton.rs`.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bbc_mods::switches::{Choice, Switch, register, register_choice};

use crate::gamepad::PadState;
use crate::keybinds::Bindings;

mod butt_smack;
mod suck;
mod wav;

static SMACK_ON: AtomicBool = AtomicBool::new(true);
static SMACK_STRENGTH: AtomicUsize = AtomicUsize::new(1);
static SUCK_ON: AtomicBool = AtomicBool::new(true);
/// Index into `SUCK_VOLUMES` (default 100%).
static SUCK_VOLUME: AtomicUsize = AtomicUsize::new(3);

const STRENGTHS: [(&str, f32); 3] = [("Light", 0.6), ("Medium", 1.0), ("Hard", 1.5)];
const SUCK_VOLUMES: [u32; 8] = [25, 50, 75, 100, 125, 150, 200, 300];

pub(crate) fn smack_strength() -> f32 {
    STRENGTHS[SMACK_STRENGTH.load(Ordering::Relaxed).min(STRENGTHS.len() - 1)].1
}

pub(crate) fn suck_volume() -> f32 {
    SUCK_VOLUMES[SUCK_VOLUME.load(Ordering::Relaxed).min(SUCK_VOLUMES.len() - 1)] as f32 / 100.0
}

/// Places the smack's skeleton hooks and registers the Mod Settings rows.
pub(crate) fn install(base: usize) {
    butt_smack::install(base);
    register(Switch {
        group: "Intimacy",
        key: "intimacy.butt_smack",
        label: "Butt Smack (Y)",
        help: "Y during a scene where one partner is behind the other (doggy, reverse cowgirl, spoon): the one behind smacks the other's butt.",
        get: || SMACK_ON.load(Ordering::Relaxed),
        set: |on| SMACK_ON.store(on, Ordering::Relaxed),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.butt_smack_strength",
        label: "Butt Smack Strength",
        help: "How loud the smack is and how much the butt jiggles.",
        values: || STRENGTHS.iter().map(|s| s.0.to_owned()).collect(),
        get: || SMACK_STRENGTH.load(Ordering::Relaxed),
        set: |i| SMACK_STRENGTH.store(i.min(STRENGTHS.len() - 1), Ordering::Relaxed),
    });
    register(Switch {
        group: "Intimacy",
        key: "intimacy.suck_sound",
        label: "Oral Sounds",
        help: "On oral stages, plays a suck*.wav from mods\\intimacy\\sounds on each stroke in. One at a time, always to the end.",
        get: || SUCK_ON.load(Ordering::Relaxed),
        set: |on| SUCK_ON.store(on, Ordering::Relaxed),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.suck_volume",
        label: "Oral Sound Volume",
        help: "Loudness of the suck*.wav sounds.",
        values: || SUCK_VOLUMES.iter().map(|v| format!("{v}%")).collect(),
        get: || SUCK_VOLUME.load(Ordering::Relaxed),
        set: |i| SUCK_VOLUME.store(i.min(SUCK_VOLUMES.len() - 1), Ordering::Relaxed),
    });
}

/// Every frame of an active, unpaused scene (from `lib.rs`'s scene input path).
pub(crate) fn tick(pad: &PadState, binds: &Bindings, foreground: bool, now_ms: u64) {
    let scene = crate::skeleton::kino_scene();
    butt_smack::tick(
        scene.as_ref(),
        foreground && SMACK_ON.load(Ordering::Relaxed) && butt_smack::y_pressed(pad, binds),
        now_ms,
    );
    suck::tick(scene.as_ref().filter(|_| SUCK_ON.load(Ordering::Relaxed)), now_ms);
}
