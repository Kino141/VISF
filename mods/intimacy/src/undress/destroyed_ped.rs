//! Drop every reference to an ambient-scene ped the game is deleting.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// A ped in an ambient NPC scene that the game is deleting (`hook_destroy_ped`): drops every
/// reference this module holds to it (protection, position/outfit locks, frozen tasks, queued
/// clothing and entity commands), so nothing reads or writes it once it is freed. Runs on the
/// game's thread inside `CPed::Destroy`: atomics and a `try_lock` only, never blocks.
pub(super) fn forget_destroyed_ped(ped: usize) {
    test_nude::forget(ped);
    clear_protected_scene_ped(ped);
    clear_locked_pos_ped(ped);
    clear_outfit_locked_ped(ped);
    crate::mandy_sink::clear_frozen_task_ped(ped);
    let Ok(mut st) = STATE.try_lock() else {
        tracing::warn!("intimacy[npc_sex]: clothing state busy while ped={ped:#x} is deleted; its queued work stays");
        return;
    };
    st.locked.retain(|l| l.ped != ped);
    st.saved.retain(|(p, _)| *p != ped);
    st.added_nude.retain(|(p, _)| *p != ped);
    st.targets.retain(|t| t.ped != ped);
    st.atomic_batches.retain(|b| b.ped != ped);
    st.entity_cmds.retain(|c| match c {
        EntityCmd::FreezeInPlace { ped: p }
        | EntityCmd::Lock { ped: p, .. }
        | EntityCmd::Move { ped: p, .. }
        | EntityCmd::Unlock { ped: p, .. } => *p != ped,
        EntityCmd::LockVehicle { .. } | EntityCmd::UnlockVehicle { .. } => true,
    });
}
