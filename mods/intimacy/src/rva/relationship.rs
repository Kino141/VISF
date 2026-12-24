//! Jason-Lucia relationship score: read and boost (finisher rewards).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Jason and Lucia's relationship score (`None` when the manager is not up yet).
/// Script thread, under `RVA_NATIVES_LOCK`.
pub unsafe fn relationship_score_locked() -> Option<i32> {
    let b = base();
    if b == 0 {
        return None;
    }
    let mgr = unsafe { rd::<usize>(b + RVA_TEMPERAMENT_MGR_PTR) }.filter(|&p| is_valid_ptr(p))?;
    unsafe { rd::<i32>(mgr + MGR_REL_SCORE_OFF) }
}

/// `g_TemperamentMgr` pointer slot (build 1.0.2.1; same RVA bbc-mods classic-mode uses). The
/// manager holds the Jason/Lucia relationship state.
pub const RVA_TEMPERAMENT_MGR_PTR: usize = 0x0A94_B7A8;

/// `Rel_SetScore(score: i32, reason_hash: u32)`: the game's own Jason/Lucia relationship score
/// setter (refreshes HUD/scripts). Classic-mode may detour it; its hook passes increases through.
pub const RVA_REL_SET_SCORE: usize = 0x0285_1BD0;

pub const ENTRY_REL_SET_SCORE: &[u8] = &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0xD8, 0x00, 0x00, 0x00];

pub(super) const MGR_REL_SCORE_OFF: usize = 0x17C;

pub(super) const MGR_REL_MAX_OFF: usize = 0x188;

pub(super) const MGR_REL_BROKEN_OFF: usize = 0x190;

pub(super) const MGR_REL_LOCKED_OFF: usize = 0x191;

/// The relationship score's usual ceiling, used when the manager's own max reads as unset.
pub(super) const REL_SCORE_CAP: i32 = 100;

/// New relationship score after a `points` boost: capped at the manager's max (or
/// [`REL_SCORE_CAP`] when that is unset or nonsensical), never lowered.
pub fn boosted_relationship_score(current: i32, max: i32, points: i32) -> i32 {
    let cap = if (1..=10_000).contains(&max) { max } else { REL_SCORE_CAP };
    if current >= cap {
        return current;
    }
    current.saturating_add(points.max(0)).min(cap)
}

/// Raises the Jason/Lucia relationship score by `points` through the game's `Rel_SetScore`.
/// Returns `(before, after)`, or `None` when the manager or setter is unavailable, or the
/// relationship is broken/locked by the story (left alone).
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK` (`undress::hook_unlock`).
pub unsafe fn boost_relationship_locked(points: i32) -> Option<(i32, i32)> {
    let b = base();
    if b == 0 || points <= 0 {
        return None;
    }
    let mgr = unsafe { rd::<usize>(b + RVA_TEMPERAMENT_MGR_PTR) }.filter(|&p| is_valid_ptr(p))?;
    let broken = unsafe { rd::<u8>(mgr + MGR_REL_BROKEN_OFF) }?;
    let locked = unsafe { rd::<u8>(mgr + MGR_REL_LOCKED_OFF) }?;
    if broken != 0 || locked != 0 {
        tracing::info!("intimacy: relationship is broken/locked (broken={broken}, locked={locked}); no boost");
        return None;
    }
    let before = unsafe { rd::<i32>(mgr + MGR_REL_SCORE_OFF) }?;
    let max = unsafe { rd::<i32>(mgr + MGR_REL_MAX_OFF) }.unwrap_or(REL_SCORE_CAP);
    let after = boosted_relationship_score(before, max, points);
    if after == before {
        return Some((before, before));
    }
    let addr = b + RVA_REL_SET_SCORE;
    if !check_bytes(addr, ENTRY_REL_SET_SCORE) && detect_external_detour_kind(addr).is_none() {
        tracing::warn!("intimacy: Rel_SetScore prologue mismatch at +{RVA_REL_SET_SCORE:#x}; not calling it");
        return None;
    }
    let set_score: unsafe extern "win64" fn(i32, u32) = unsafe { std::mem::transmute(addr) };
    unsafe { set_score(after, 0) };
    let now = unsafe { rd::<i32>(mgr + MGR_REL_SCORE_OFF) }.unwrap_or(after);
    Some((before, now))
}
