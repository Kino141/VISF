//! Kino141 fork additions to VI Body Studio, kept out of the upstream files.
//!
//! - `height.rs`: per-character height scale (whole posed skeleton, feet kept on the floor).
//! - `face_bones.rs`: logs every head / face bone name once per character, for the face sliders.
//! - `settings.rs`: the "Body Studio Extras" Mod Settings rows (values saved by the host's mods.ini).
//!
//! Hooks in upstream code: `mod kino;`, `kino::install(base)` after `bones::install` (so this
//! skeleton hook wraps `bones.rs`'s and runs after it), and `kino::refresh(...)` once per tick
//! after `bones::refresh_tracked_skeletons`.

use body_core::CharacterSlot;

mod face_bones;
mod height;
mod settings;

/// Places the skeleton hooks and registers the Mod Settings rows. Call after `bones::install`.
pub fn install(base: usize) {
    height::install(base);
    settings::register();
}

/// Once per script tick: the live story characters (`slot`, `CPed*`).
pub fn refresh(peds: &[(CharacterSlot, usize)]) {
    let mut table = Vec::with_capacity(peds.len());
    for &(slot, ped) in peds {
        let Some(skel) = crate::rva::entity_skeleton(ped) else { continue };
        let scale = settings::height_scale(slot);
        if (scale - 1.0).abs() > 0.001 {
            table.push((skel, scale));
        }
        if settings::log_head_bones() {
            face_bones::log_once(slot, skel);
        }
    }
    height::set_tracked(&table);
}
