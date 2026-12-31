//! Kino141 fork additions to VI Body Studio, kept out of the upstream files.
//!
//! - `face_bones.rs`: logs every head / face bone name once per character, for the face sliders.
//! - `face_sculpt.rs` / `face_settings.rs`: chin, jaw, cheek, ear and head sliders per character.
//! - `wardrobe_face.rs`: the same sliders as Body Studio rows in the Safehouse Wardrobe.
//! - `nipple_tone.rs`: nipple colour, step 1: logs the Mode-5 skin overlay entries to find the areola.
//! - `guard.rs`: panic guard on every entry point (logged once, never a toast, never a crash).
//! - `ranges.rs`: "Extreme Slider Limits" switch, wider body morph and lip ranges (hook lines in
//!   morphs.rs, wardrobe_studio.rs, face_lips.rs; mod_settings.rs lists -400 .. +400 %).
//! - `ranges.rs`: "Extreme Slider Limits" switch, wider body morph and lip ranges (hook lines in
//!   morphs.rs, wardrobe_studio.rs, face_lips.rs; mod_settings.rs lists -400 .. +400 %).
//! - `settings.rs`: the "Body Studio Extras" testing switch (values saved by the host's mods.ini).
//!
//! Hooks in upstream code: `mod kino;`, `kino::install(base)` after `bones::install` (so this
//! skeleton hook wraps `bones.rs`'s and runs after it), and `kino::refresh(...)` once per tick
//! after `bones::refresh_tracked_skeletons`.

use body_core::CharacterSlot;

mod face_bones;
mod face_sculpt;
mod face_settings;
mod guard;
mod nipple_tone;
pub(crate) mod ranges;
mod settings;
pub(crate) mod wardrobe_face;

/// Places the skeleton hooks and registers the Mod Settings rows. Call after `bones::install`.
pub fn install(base: usize) {
    guard::guard("install", (), || install_inner(base));
}

fn install_inner(base: usize) {
    face_sculpt::install(base);
    nipple_tone::install(base);
    settings::register();
    ranges::register();
    face_settings::register();
}

/// Once per script tick: the live story characters (`slot`, `CPed*`).
pub fn refresh(peds: &[(CharacterSlot, usize)]) {
    guard::guard("refresh", (), || refresh_inner(peds));
}

fn refresh_inner(peds: &[(CharacterSlot, usize)]) {
    let mut faces = Vec::with_capacity(peds.len());
    for &(slot, ped) in peds {
        let Some(skel) = crate::rva::entity_skeleton(ped) else { continue };
        faces.push((skel, slot, face_settings::values(slot)));
        if settings::log_head_bones() {
            face_bones::log_once(slot, skel);
        }
    }
    face_sculpt::set_tracked(&faces);
}
