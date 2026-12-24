//! Street client "do it right here" (`[X / G]`, Kino141 fork): skip the drive. The client leaves
//! (or never reaches) his car and follows her on foot, exactly as at a secluded spot, so any
//! wall, furniture, car hood or open street spot works. Also: is an escort job's scene running.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// An escort job's scene is running (Lucia's paid loop).
pub fn in_paid_scene() -> bool {
    STATE.lock().is_ok_and(|st| st.solicit == SolicitPhase::InScene)
}

/// `[X / G]` pressed near the client or his car while following him to it (`tick_frame`).
pub(super) fn start(st: &mut EscortState, now: u64, client_in_car: bool) {
    st.pending_player_board_car = false;
    st.solicit = SolicitPhase::AtSecludedSpot;
    st.client_entered_phase_ms = now;
    st.spot_walked_out = false;
    st.spot_primary_target = None;
    st.spot_secondary_target = None;
    st.client_exited_car_cmd_sent = false;
    st.last_spot_group_check_ms = 0;
    st.last_drive_cmd_ms = 0;
    st.client_on_foot_tasks_cleared = false;
    tracing::info!("intimacy[escort]: 'do it right here' (client in car={client_in_car}) -> AtSecludedSpot on foot");
    undress::request_toast("STREET CLIENT", "Right here. You were always for the streets!", 2.0);
    HAS_SCRIPT_WORK.store(true, Ordering::Release);
}

/// "Do it right here" can arrive while he is still tasked to walk back to (or enter) his car:
/// drops that once so the group follow takes over (`pump_script_thread_locked`).
///
/// # Safety
/// Script thread, natives lock held.
pub(super) unsafe fn clear_car_tasks_once_locked(st: &mut EscortState, c_ped: usize) {
    if !st.client_on_foot_tasks_cleared {
        st.client_on_foot_tasks_cleared = true;
        unsafe {
            let _ = clear_ped_tasks_real_locked(c_ped);
        }
    }
}
