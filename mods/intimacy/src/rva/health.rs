//! Player invincibility through CHealthData (Afterglow buff).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// `GetHealthComponent(u32 entity_id) -> *mut u8` (`0x145049640`); `CHealthData*` at `+0x20`.
/// Same build-1.0.2.1 RVA that `bbc-mods/classic-mode` uses (`GET_HEALTH_COMP_RVA`).
pub const RVA_GET_HEALTH_COMP: usize = 0x0504_9640;

/// `CHealthData::SetInvincible(hdata, u8 invincible)` (`0x14151A710`): the writer behind
/// `SET_ENTITY_INVINCIBLE`; flag byte at `hdata + 0x89`. Entry = `cmp byte ptr [rcx+0x89], dl`.
pub const RVA_HEALTH_SET_INVINCIBLE: usize = 0x0151_A710;

pub const ENTRY_HEALTH_SET_INVINCIBLE: &[u8] = &[0x38, 0x91, 0x89, 0x00, 0x00, 0x00];

pub(super) const HEALTH_COMP_DATA_OFF: usize = 0x20;

pub(super) const HEALTH_DATA_INVINCIBLE_OFF: usize = 0x89;

/// `(entity_id, CHealthData*)` of `ped`. Script thread, under `RVA_NATIVES_LOCK`.
pub unsafe fn ped_health_data_locked(ped: usize) -> Option<(u32, usize)> {
    let b = base();
    if b == 0 || !is_valid_ptr(ped) {
        return None;
    }
    let entity_id = unsafe { rd::<u32>(ped + ENT_HANDLE_OFF)? };
    let get_health: unsafe extern "win64" fn(u32) -> usize =
        unsafe { std::mem::transmute(b + RVA_GET_HEALTH_COMP) };
    let hc = unsafe { get_health(entity_id) };
    let hdata = unsafe { rd::<usize>(hc + HEALTH_COMP_DATA_OFF)? };
    is_valid_ptr(hdata).then_some((entity_id, hdata))
}

/// Current `CHealthData` invincibility flag.
pub unsafe fn health_invincible(hdata: usize) -> bool {
    unsafe { rd::<u8>(hdata + HEALTH_DATA_INVINCIBLE_OFF) }.is_some_and(|v| v != 0)
}

/// Calls `CHealthData::SetInvincible(hdata, on)`, but only if its entry is the pristine 1.0.2.1
/// prologue or another mod's detour (e.g. `classic-mode`, which passes the local player through).
/// Script thread, under `RVA_NATIVES_LOCK`.
pub unsafe fn set_health_invincible_locked(hdata: usize, on: bool) -> bool {
    let b = base();
    if b == 0 || !is_valid_ptr(hdata) {
        return false;
    }
    let addr = b + RVA_HEALTH_SET_INVINCIBLE;
    if !check_bytes(addr, ENTRY_HEALTH_SET_INVINCIBLE) && detect_external_detour_kind(addr).is_none() {
        tracing::warn!("intimacy: CHealthData::SetInvincible prologue mismatch at +{RVA_HEALTH_SET_INVINCIBLE:#x}; not calling it");
        return false;
    }
    let set_inv: unsafe extern "win64" fn(usize, u8) = unsafe { std::mem::transmute(addr) };
    unsafe { set_inv(hdata, u8::from(on)) };
    true
}
