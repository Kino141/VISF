//! Script-thread work of the fork's modules, run from `undress::hook_unlock` (natives lock held)
//! after upstream's own modules.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

/// Any fork module has queued script-thread work.
pub(super) fn has_work() -> bool {
    crate::finisher::has_script_work()
        || crate::rewards::has_script_work()
        || crate::cash_menu::has_script_work()
        || crate::name_entry::has_script_work()
        || crate::witness::has_script_work()
        || crate::cheer::has_script_work()
        || crate::npc_sex::has_script_work()
        || crate::lucia_stage::has_script_work()
        || crate::addon_api::has_script_work()
}

/// Runs each module that has work.
///
/// # Safety
/// Script thread, with the natives lock held (`hook_unlock`).
pub(super) unsafe fn pump_locked(now_ms: u64) {
    unsafe {
        if crate::finisher::has_script_work() {
            crate::finisher::pump_script_thread_locked(now_ms);
        }
        if crate::rewards::has_script_work() {
            crate::rewards::pump_script_thread_locked(now_ms);
        }
        if crate::cash_menu::has_script_work() {
            crate::cash_menu::pump_script_thread_locked(now_ms);
        }
        if crate::name_entry::has_script_work() {
            crate::name_entry::pump_script_thread_locked(now_ms);
        }
        if crate::witness::has_script_work() {
            crate::witness::pump_script_thread_locked(now_ms);
        }
        if crate::cheer::has_script_work() {
            crate::cheer::pump_script_thread_locked(now_ms);
        }
        if crate::npc_sex::has_script_work() {
            crate::npc_sex::pump_script_thread_locked(now_ms);
        }
        if crate::lucia_stage::has_script_work() {
            crate::lucia_stage::pump_script_thread_locked(now_ms);
        }
        if crate::addon_api::has_script_work() {
            crate::addon_api::pump_script_thread_locked(now_ms);
        }
    }
}
