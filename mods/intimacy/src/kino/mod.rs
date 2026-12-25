//! Kino141 fork additions to the intimacy scenes, kept out of the upstream files.
//!
//! - `butt_smack.rs`: Y (alone) during a scene where one actor is behind the other: the one behind
//!   swings the nearer hand onto the other's butt, with the slap sound and a glute jiggle.
//! - `suck.rs`: on oral stages where actor 1 gives, a `suck*.wav` plays on each inward stroke,
//!   one at a time and always to the end.
//! - `body_physics.rs`: always-on breast and butt physics outside scenes (the player and the
//!   nearest women), the scene jiggle's spring model driven by walking and running.
//! - `wav.rs`: WAV reader, clip loader and the one-voice player the smack and suck sounds use.
//! - `guard.rs`: panic guard on every entry point (logged once, never a toast, never a crash).
//!
//! Hooks in upstream code: `mod kino;` and `kino::install(base)` in `lib.rs` (after the skeleton
//! hooks, so the smack's skeleton hook wraps `skeleton.rs`'s and runs after it), `kino::tick(...)`
//! in the scene input path, `kino::frame(now)` every frame in `tick_frame`, and `skeleton::kino_scene` / `kino_scene_skels` / `kino_butt_impact` at the end of
//! `skeleton.rs`.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bbc_mods::switches::{Choice, Slider, Switch, register, register_choice, register_slider};

use crate::gamepad::PadState;
use crate::keybinds::Bindings;

mod body_physics;
mod butt_smack;
pub(crate) mod guard;
mod suck;
mod wav;

static SMACK_ON: AtomicBool = AtomicBool::new(true);
static SMACK_STRENGTH: AtomicUsize = AtomicUsize::new(1);
static SUCK_ON: AtomicBool = AtomicBool::new(true);
/// Indexes into `VOLUMES` (suck default 5%, smack default 25%).
static SUCK_VOLUME: AtomicUsize = AtomicUsize::new(3);
static SMACK_VOLUME: AtomicUsize = AtomicUsize::new(8);

const STRENGTHS: [(&str, f32); 3] = [("Light", 0.6), ("Medium", 1.0), ("Hard", 1.5)];
/// Sample gain in percent. Files play at full scale through Windows, so the useful range is low.
const VOLUMES: [u32; 13] = [1, 2, 3, 5, 8, 10, 15, 20, 25, 35, 50, 75, 100];

pub(crate) fn smack_strength() -> f32 {
    STRENGTHS[SMACK_STRENGTH.load(Ordering::Relaxed).min(STRENGTHS.len() - 1)].1
}

fn volume_at(idx: &AtomicUsize) -> f32 {
    VOLUMES[idx.load(Ordering::Relaxed).min(VOLUMES.len() - 1)] as f32 / 100.0
}

pub(crate) fn suck_volume() -> f32 {
    volume_at(&SUCK_VOLUME)
}

/// Gain for `butt-smack*.wav` files (times the smack strength).
pub(crate) fn smack_volume() -> f32 {
    volume_at(&SMACK_VOLUME) * smack_strength()
}

fn volume_labels() -> Vec<String> {
    VOLUMES.iter().map(|v| format!("{v}%")).collect()
}

/// Places the smack's skeleton hooks and registers the Mod Settings rows.
pub(crate) fn install(base: usize) {
    guard::guard("install", (), || install_inner(base));
}

fn install_inner(base: usize) {
    butt_smack::install(base);
    body_physics::install(base);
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
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.butt_smack_volume",
        label: "Butt Smack Sound Volume",
        help: "Loudness of your butt-smack*.wav files (without any, the thrust slap plays at Slap Volume).",
        values: volume_labels,
        get: || SMACK_VOLUME.load(Ordering::Relaxed),
        set: |i| SMACK_VOLUME.store(i.min(VOLUMES.len() - 1), Ordering::Relaxed),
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
        key: "intimacy.suck_volume_v2",
        label: "Oral Sound Volume",
        help: "Loudness of the suck*.wav sounds.",
        values: volume_labels,
        get: || SUCK_VOLUME.load(Ordering::Relaxed),
        set: |i| SUCK_VOLUME.store(i.min(VOLUMES.len() - 1), Ordering::Relaxed),
    });
    register(Switch {
        group: "Intimacy",
        key: "intimacy.body_physics",
        label: "Body Physics (outside scenes)",
        help: "Breast and butt jiggle all the time, on you and the nearest women (4 within 25 m), driven by walking, running and jumping. Scenes keep their own physics.",
        get: || body_physics::ON.load(Ordering::Relaxed),
        set: |on| body_physics::ON.store(on, Ordering::Relaxed),
    });
    register_slider(Slider {
        group: "Intimacy",
        key: "intimacy.body_physics_breast",
        label: "Body Physics: Breast Strength",
        help: "Breast jiggle outside scenes (0% = off, 100% = same as scenes, 200% = max).",
        min: 0,
        max: 200,
        step: 5,
        suffix: "%",
        legacy_on: None,
        get: || body_physics::BREAST.load(Ordering::Relaxed),
        set: |v| body_physics::BREAST.store(v.clamp(0, 200), Ordering::Relaxed),
    });
    register_slider(Slider {
        group: "Intimacy",
        key: "intimacy.body_physics_butt",
        label: "Body Physics: Butt Strength",
        help: "Butt jiggle outside scenes (0% = off, 100% = same as scenes, 200% = max).",
        min: 0,
        max: 200,
        step: 5,
        suffix: "%",
        legacy_on: None,
        get: || body_physics::BUTT.load(Ordering::Relaxed),
        set: |v| body_physics::BUTT.store(v.clamp(0, 200), Ordering::Relaxed),
    });
}

/// Every frame, scene or not (from `lib.rs`'s `tick_frame`): the always-on body physics.
pub(crate) fn frame(now_ms: u64) {
    body_physics::frame(now_ms);
}

/// Every frame of an active, unpaused scene (from `lib.rs`'s scene input path).
pub(crate) fn tick(pad: &PadState, binds: &Bindings, foreground: bool, now_ms: u64) {
    guard::guard("tick", (), || tick_inner(pad, binds, foreground, now_ms));
}

fn tick_inner(pad: &PadState, binds: &Bindings, foreground: bool, now_ms: u64) {
    let scene = crate::skeleton::kino_scene();
    butt_smack::tick(
        scene.as_ref(),
        foreground && SMACK_ON.load(Ordering::Relaxed) && butt_smack::y_pressed(pad, binds),
        now_ms,
    );
    suck::tick(scene.as_ref().filter(|_| SUCK_ON.load(Ordering::Relaxed)), now_ms);
}
