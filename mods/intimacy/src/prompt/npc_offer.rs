//! The Flirt prompt slot (`slot[9]`) used as `npc_sex.rs`'s "Accept His Offer" prompt while Lucia
//! is offered a scene. Upstream's flirt prompt is now driven only by `update_flirt_prompt`, so the
//! fork keeps its own show / hide / poll here.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Shows (`Some`) or hides (`None`) a label on the Flirt prompt slot.
/// Must be called on the script thread under `RVA_NATIVES_LOCK`.
pub fn set_flirt_prompt(label: Option<&str>) {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    let Ok(mut mgr) = PROMPTS.try_lock() else {
        return;
    };
    if label.is_none() {
        if !mgr.init_attempted {
            return;
        }
        apply_slot(base, &mut mgr.slots[9], None);
        apply_escort_primary(base, &mut mgr);
        return;
    }
    if !ensure_initialized(&mut mgr, base) {
        return;
    }
    apply_slot(base, &mut mgr.slots[9], label);
    apply_escort_primary(base, &mut mgr);
}

/// Polls the Flirt prompt slot for a press.
pub fn poll_flirt_triggered() -> bool {
    if !READY.load(Ordering::Acquire) {
        return false;
    }
    let Ok(mut mgr) = PROMPTS.try_lock() else {
        return false;
    };
    poll_slot_triggered(&mut mgr.slots[9], "Flirt", false)
}
