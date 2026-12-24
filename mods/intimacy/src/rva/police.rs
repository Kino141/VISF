//! Police checks: is a ped a cop, in combat, arresting (npc_sex police_join, engaged-cop check).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// `_IS_PED_A_COP` body (`0x145DC3680`, from handler `0x143E8C080`, hash `0xCC532654BF7AE433`,
/// verified against 1.0.2.1): `fn(CPed*) -> bool` (null = false).
pub const RVA_IS_PED_A_COP: usize = 0x05DC_3680;

pub const ENTRY_IS_PED_A_COP: &[u8] = &[0x48, 0x83, 0xEC, 0x28, 0x48, 0x85, 0xC9, 0x74, 0x19, 0x8B, 0x89, 0x9C, 0x00, 0x00, 0x00];

/// `IS_PED_IN_COMBAT` body (`0x14208DB90`, from handler `0x143CD46A0`, hash `0x9959D871B7A60E03`):
/// `fn(CPed*, target: *const [u64; 2]) -> bool`; an all-zero target reference = any target.
pub const RVA_IS_PED_IN_COMBAT: usize = 0x0208_DB90;

pub const ENTRY_IS_PED_IN_COMBAT: &[u8] = &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x8B, 0x02, 0x48, 0x8B, 0x52, 0x08];

/// `_IS_PED_ARRESTING_ANY_PED` body (`0x1444F41F0`, from handler `0x1444C0480`, hash `0x2AD242DA563387A9`):
/// `fn(CPed*) -> bool` (looks for task `0x52` in the ped's task tree).
pub const RVA_IS_PED_ARRESTING: usize = 0x044F_41F0;

pub const ENTRY_IS_PED_ARRESTING: &[u8] = &[0x48, 0x83, 0xEC, 0x28, 0x48, 0x85, 0xC9, 0x74, 0x2B, 0x8B, 0x89, 0x9C, 0x00, 0x00, 0x00];

/// A police officer busy with a suspect: fighting anyone, or arresting someone.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK` (the natives' own handlers hold it around these calls).
pub unsafe fn is_cop_engaged_locked(ped: usize) -> bool {
    let b = base();
    if b == 0 || !is_ped_live(ped) {
        return false;
    }
    // SAFETY: all three bodies verified in `verify_all_entries`; each takes a live `CPed*`.
    unsafe {
        let cop: unsafe extern "win64" fn(usize) -> u8 = std::mem::transmute(b + RVA_IS_PED_A_COP);
        if cop(ped) == 0 {
            return false;
        }
        let any_target = [0u64; 2];
        let combat: unsafe extern "win64" fn(usize, *const [u64; 2]) -> u8 = std::mem::transmute(b + RVA_IS_PED_IN_COMBAT);
        let arresting: unsafe extern "win64" fn(usize) -> u8 = std::mem::transmute(b + RVA_IS_PED_ARRESTING);
        combat(ped, &any_target) != 0 || arresting(ped) != 0
    }
}
