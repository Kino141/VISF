//! Drop-in packs: reload the pack list when files in the pack folders change.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// What the pack folders held when they were last loaded ([`pack::packs_fingerprint`]).
pub(super) static PACKS_FINGERPRINT: AtomicU64 = AtomicU64::new(0);

/// Drag-and-drop packs: when a scene is about to start and nothing is playing, reloads the packs
/// if a `.panim` / `pack.json` was added, removed or replaced since they were loaded. Never while
/// a scene (or an NPC pair) holds pack / stage indexes.
pub(super) fn refresh_packs_if_changed() {
    if SCENE_ACTIVE.load(Ordering::Acquire) || is_ambient_scene_active() || SESSION.lock().map(|s| s.active).unwrap_or(true) {
        return;
    }
    let lock = packs();
    let fp = pack::packs_fingerprint();
    if fp == 0 || fp == PACKS_FINGERPRINT.load(Ordering::Relaxed) {
        return;
    }
    let fresh = pack::load_all_packs();
    if fresh.is_empty() {
        return;
    }
    let Ok(mut g) = lock.lock() else { return };
    tracing::info!("intimacy: pack folders changed: reloaded {} pack(s) (was {})", fresh.len(), g.len());
    if SELECTED_PACK.load(Ordering::Relaxed) >= fresh.len() {
        SELECTED_PACK.store(0, Ordering::Relaxed);
    }
    *g = fresh;
    PACKS_FINGERPRINT.store(fp, Ordering::Relaxed);
}
