//! Who the scene's companion is and whether it is paid (finisher rewards).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Where a companion came from (decides who pays whom after a finished scene, see `finisher.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompanionSource {
    Mandy,
    /// Lucia's story contacts (WhatUp!).
    Story,
    Fappages,
    Pester,
    /// A club or street woman picked up by flirting.
    Flirt,
}

/// A bootycall scene is running (the player pays the companion; no "Jason's cut").
pub fn in_paid_scene() -> bool {
    IN_BOOTYCALL_SCENE.load(Ordering::Acquire)
}

/// Source of the companion in the running bootycall scene (`None` = not a bootycall scene, or a
/// paying incall client, whose payout `on_scene_stopped` already credits).
pub fn scene_companion_source() -> Option<CompanionSource> {
    if !IN_BOOTYCALL_SCENE.load(Ordering::Acquire) {
        return None;
    }
    STATE.lock().ok().filter(|st| !st.active_spec.is_paying_client).map(|st| st.active_spec.source)
}
