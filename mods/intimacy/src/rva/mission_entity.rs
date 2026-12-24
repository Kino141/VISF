//! Mission-entity claim/release, so population cleanup leaves NPC scene peds alone.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// `SET_ENTITY_AS_MISSION_ENTITY` body (`0x141852B70`, from handler `0x143C12F00`):
/// `fn(&EntityRef16, p1: bool, by_this_script: bool)`. Takes the current script handler
/// (`0x140A54D90`) itself, so callers check [`has_current_script_handler_locked`] first; skips an
/// entity another script already owns.
pub const RVA_SET_ENTITY_AS_MISSION_ENTITY: usize = 0x0185_2B70;

pub const ENTRY_SET_ENTITY_AS_MISSION_ENTITY: &[u8] = &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x44, 0x89, 0xC3, 0x89, 0xD6, 0x48, 0x89, 0xCF];

/// `SET_ENTITY_AS_NO_LONGER_NEEDED` body (`0x141556AB0`, reached by a `jmp` at `0x141556AA0` from
/// handler `0x143C13010`): `fn(&mut EntityRef16)`; zeroes the reference when it releases.
pub const RVA_SET_ENTITY_AS_NO_LONGER_NEEDED: usize = 0x0155_6AB0;

pub const ENTRY_SET_ENTITY_AS_NO_LONGER_NEEDED: &[u8] = &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x89, 0xCE, 0x48, 0x8B, 0x01, 0x48, 0x8B, 0x49, 0x08];

/// `IS_ENTITY_A_MISSION_ENTITY` body (`0x1420843F0`, from handler `0x143C0D820`):
/// `fn(&EntityRef16) -> bool` (`(flags@0xE8 & 0x380000) == 0x180000`).
pub const RVA_IS_ENTITY_A_MISSION_ENTITY: usize = 0x0208_43F0;

pub const ENTRY_IS_ENTITY_A_MISSION_ENTITY: &[u8] = &[0x48, 0x83, 0xEC, 0x38, 0x48, 0x8B, 0x01, 0x48, 0x8B, 0x49, 0x08, 0x48, 0x89, 0x44, 0x24, 0x28];

/// Keeps an ambient ped from the game's population cleanup: makes it a mission entity of the
/// current script. Returns `true` only when this call took it, so the caller releases exactly what
/// it took (a ped that already was a mission entity, a story or job ped, is left alone).
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
pub unsafe fn claim_as_mission_entity_locked(ped: usize) -> bool {
    let b = base();
    if b == 0 || local_player_ped() == Some(ped) || !unsafe { has_current_script_handler_locked() } {
        return false;
    }
    let Some(r) = (unsafe { entity_to_ref16_locked(ped) }) else { return false };
    // SAFETY: bodies verified in `verify_all_entries`; `r` is a live reference made this call and
    // the script handler the setter reads was checked above.
    unsafe {
        let is_mission: unsafe extern "win64" fn(*const EntityRef16) -> u8 = std::mem::transmute(b + RVA_IS_ENTITY_A_MISSION_ENTITY);
        if is_mission(&r) != 0 {
            return false;
        }
        let set: unsafe extern "win64" fn(*const EntityRef16, u8, u8) = std::mem::transmute(b + RVA_SET_ENTITY_AS_MISSION_ENTITY);
        set(&r, 1, 1);
        is_mission(&r) != 0
    }
}

/// Hands a ped taken by [`claim_as_mission_entity_locked`] back to the game's population.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
pub unsafe fn release_mission_entity_locked(ped: usize) {
    let b = base();
    if b == 0 || local_player_ped() == Some(ped) {
        return;
    }
    let Some(mut r) = (unsafe { entity_to_ref16_locked(ped) }) else { return };
    // SAFETY: body verified in `verify_all_entries`; `r` is a live reference made this call.
    unsafe {
        let release: unsafe extern "win64" fn(*mut EntityRef16) = std::mem::transmute(b + RVA_SET_ENTITY_AS_NO_LONGER_NEEDED);
        release(&mut r);
    }
}
