//! Protagonist cash inventories: read, add and remove cash (cash menu, rewards).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// `ped`'s own spendable-cash inventory: only when the game gives that ped an inventory of its own
/// (not the player's, not the local fallback) that holds single-player currency. `Err` = the ped
/// has no wallet the game keeps for it, and says why (for the log). Script thread, under
/// `RVA_NATIVES_LOCK`.
pub unsafe fn own_cash_inventory_why_locked(ped: usize) -> Result<usize, String> {
    let b = base();
    if b == 0 || !is_valid_ptr(ped) {
        return Err("no game base or bad ped pointer".to_owned());
    }
    let Some(handle) = (unsafe { rd::<u32>(ped + ENT_HANDLE_OFF) }) else {
        return Err("ped handle unreadable".to_owned());
    };
    let get_ped_inv: unsafe extern "win64" fn(u32) -> usize =
        unsafe { std::mem::transmute(b + RVA_GET_PED_INVENTORY) };
    let inv = unsafe { get_ped_inv(handle) };
    if !is_valid_ptr(inv) {
        return Err(format!("CInventory::GetPed(handle {handle:#x}) gave no inventory ({inv:#x})"));
    }
    let get_local_inv: unsafe extern "win64" fn() -> usize =
        unsafe { std::mem::transmute(b + RVA_GET_LOCAL_INVENTORY) };
    let local = unsafe { get_local_inv() };
    let player_inv = local_player_ped().and_then(|p| unsafe { get_ped_or_local_inventory_locked(p) });
    if inv == local {
        return Err(format!("her inventory {inv:#x} is the local (player's) inventory"));
    }
    if Some(inv) == player_inv {
        return Err(format!("her inventory {inv:#x} is the player ped's inventory"));
    }
    let is_sp_fn: unsafe extern "win64" fn(usize) -> u8 =
        unsafe { std::mem::transmute(b + RVA_IS_SP_CURRENCY_INV) };
    if unsafe { is_sp_fn(inv) } == 0 {
        return Err(format!("her inventory {inv:#x} holds no single-player cash"));
    }
    Ok(inv)
}

/// Spendable cash (`0x96F2_DE61`) in `inv`. Script thread, under `RVA_NATIVES_LOCK`.
pub unsafe fn inventory_cash_locked(inv: usize) -> i64 {
    let b = base();
    if b == 0 || !is_valid_ptr(inv) {
        return 0;
    }
    let get_bal: unsafe extern "win64" fn(usize, u32, u32) -> i64 =
        unsafe { std::mem::transmute(b + RVA_GET_CURRENCY_BALANCE) };
    unsafe { get_bal(inv, HASH_CURRENCY_CAT, HASH_SP_CASH_96F2) }
}

/// Adds `amount_usd` cash to `inv` (`AddItemAutoResolve`) and returns `(before, after)` as read back.
/// Script thread, under `RVA_NATIVES_LOCK`.
pub unsafe fn inventory_add_cash_locked(inv: usize, amount_usd: u32) -> Option<(i64, i64)> {
    let b = base();
    if b == 0 || amount_usd == 0 || !is_valid_ptr(inv) {
        return None;
    }
    unsafe { item_def_mgr_find_locked(HASH_CURRENCY_CAT)? };
    let before = unsafe { inventory_cash_locked(inv) };
    let mut out_op_id: u32 = 0;
    let flag: u8 = 0;
    let add_auto: unsafe extern "win64" fn(usize, *mut u32, u32, i64, u32, *const u8) =
        unsafe { std::mem::transmute(b + RVA_INV_ADD_ITEM_AUTO) };
    unsafe { add_auto(inv, &mut out_op_id, HASH_CURRENCY_CAT, amount_usd as i64, INV_GRANT_REASON_DEFAULT, &flag) };
    let after = unsafe { inventory_cash_locked(inv) };
    tracing::info!("intimacy[cash]: AddItemAutoResolve inv={inv:#x} +${amount_usd} op_id=0x{out_op_id:08X} {before} -> {after}");
    Some((before, after))
}

/// Removes up to `amount_usd` cash from `inv` (`RemoveItemAutoResolve`, clamped to its balance) and
/// returns `(before, after)` as read back. Script thread, under `RVA_NATIVES_LOCK`.
pub unsafe fn inventory_remove_cash_locked(inv: usize, amount_usd: u32) -> Option<(i64, i64)> {
    let b = base();
    if b == 0 || amount_usd == 0 || !is_valid_ptr(inv) {
        return None;
    }
    unsafe { item_def_mgr_find_locked(HASH_CURRENCY_CAT)? };
    let before = unsafe { inventory_cash_locked(inv) };
    let take = compute_cash_deduction(amount_usd, before);
    if take <= 0 {
        return Some((before, before));
    }
    let mut out_op_id: u32 = 0;
    let flag: u8 = 0;
    let remove_auto: unsafe extern "win64" fn(usize, *mut u32, u32, i64, u32, u32, *const u8, u32) =
        unsafe { std::mem::transmute(b + RVA_INV_REMOVE_ITEM_AUTO) };
    unsafe {
        remove_auto(
            inv,
            &mut out_op_id,
            HASH_CURRENCY_CAT,
            take,
            INV_REMOVE_CONTAINER_FILTER,
            INV_REMOVE_REASON_SPEND,
            &flag,
            0,
        )
    };
    let after = unsafe { inventory_cash_locked(inv) };
    tracing::info!("intimacy[cash]: RemoveItemAutoResolve inv={inv:#x} -${take} op_id=0x{out_op_id:08X} {before} -> {after}");
    Some((before, after))
}
