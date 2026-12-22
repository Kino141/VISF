//! Diagnostic: lists the game's ped damage packs (`APPLY_PED_DAMAGE_PACK` presets) in `visf.log`,
//! once per game session, the first time the test strip button (LT+Y) is pressed.
//!
//! Read-only. The packs live in a hash map that `CPedDamage` pack lookup (`0x144EF6EA0`, verified
//! against 1.0.2.1) searches: bucket count `u32` at `0x14AAF41A8`, bucket array at `0x14AAF41A0`,
//! node `{ u32 hash; .. ; +0x08 pack*; +0x10 next* }`. The lookup's opening bytes (which hold both
//! RIP-relative addresses) are checked first; on any mismatch nothing is read.
//!
//! Pack names are not in the exe, so each hash is matched against [`GUESSED_NAMES`] (GTA V's pack
//! names); unmatched packs are logged by hash. The first 0x40 bytes of each pack are logged so its
//! decal entries can be worked out. Frame thread; the map is static after the game loads.
//! Not verified in-game yet.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::math::joaat32;
use crate::rva;

/// Pack lookup `fn(hash) -> pack*` (`0x144EF6EA0`).
const RVA_PACK_LOOKUP: usize = 0x04EF_6EA0;
/// `mov r8d, [rip+0x5BFD301]` (count) ... `mov r9, [rip+0x5BFD2E9]` (buckets).
const ENTRY_PACK_LOOKUP: &[u8] = &[
    0x44, 0x8B, 0x05, 0x01, 0xD3, 0xBF, 0x05, 0x45, 0x85, 0xC0, 0x74, 0x2F, 0x89, 0xC8, 0x31, 0xD2, 0x4C, 0x8B,
    0x0D, 0xE9, 0xD2, 0xBF, 0x05,
];
const RVA_PACK_COUNT: usize = 0x0AAF_41A8;
const RVA_PACK_BUCKETS: usize = 0x0AAF_41A0;

const MAX_BUCKETS: u32 = 65_536;
const MAX_CHAIN: usize = 64;
const MAX_PACKS: usize = 4_096;

static DONE: AtomicBool = AtomicBool::new(false);

/// GTA V damage pack names, tried against every hash (a match is a hint, not proof).
const GUESSED_NAMES: &[&str] = &[
    "BigHitByVehicle", "BigRunOverByVehicle", "Car_Crash_Light", "Car_Crash_Heavy", "Dirt_Dry", "Dirt_Grass",
    "Dirt_Mud", "Explosion_Large", "Explosion_Med", "Fall", "Fall_Low", "HOSPITAL_0", "HOSPITAL_1", "HOSPITAL_2",
    "HOSPITAL_3", "HOSPITAL_4", "HOSPITAL_5", "HOSPITAL_6", "HOSPITAL_7", "HOSPITAL_8", "HOSPITAL_9",
    "SCR_Dumpster", "SCR_Torture", "SCR_TrevorTreeBang", "SCR_Finale_Michael", "SCR_Franklin_finb",
    "SCR_Franklin_finb2", "SCR_Michael_finb", "SCR_Shark", "SCR_Cougar", "SCR_Chainsaw", "SCR_Cocaine",
    "SCR_Wet", "SCR_Dirt", "TD_KNIFE_FRONT", "TD_KNIFE_FRONT_VA", "TD_KNIFE_FRONT_VB", "TD_KNIFE_REAR",
    "TD_KNIFE_STEALTH", "TD_MELEE_FRONT", "TD_MELEE_REAR", "TD_MELEE_STEALTH", "TD_MELEE_BATWAIST",
    "TD_melee_face_l", "MTD_melee_face_r", "MTD_melee_face_jaw", "TD_PISTOL_FRONT", "TD_PISTOL_FRONT_KILL",
    "TD_PISTOL_REAR", "TD_PISTOL_REAR_KILL", "TD_RIFLE_FRONT_KILL", "TD_RIFLE_NONLETHAL_FRONT",
    "TD_RIFLE_NONLETHAL_REAR", "TD_SHOTGUN_FRONT_KILL", "TD_SHOTGUN_REAR_KILL", "Splashback_Face_0",
    "Splashback_Face_1", "Splashback_Torso_0", "Splashback_Torso_1", "Splashback_Back_0", "Wet", "Soaked",
    "Sweat", "Mud", "Dirt", "Blood", "Soot", "Burnt", "Paint", "Water", "Vomit", "Oil",
];

/// The name in [`GUESSED_NAMES`] whose hash is `hash`.
fn guess_name(hash: u32) -> Option<&'static str> {
    GUESSED_NAMES.iter().copied().find(|n| joaat32(n) == hash)
}

/// Dumps the pack list once per game session.
pub fn dump_once() {
    if DONE.swap(true, Ordering::AcqRel) {
        return;
    }
    let b = rva::base();
    if b == 0 {
        return;
    }
    // SAFETY: address range checked by `rd`; on a different build the bytes differ and we stop.
    let entry_ok = ENTRY_PACK_LOOKUP
        .iter()
        .enumerate()
        .all(|(i, &want)| unsafe { rva::rd::<u8>(b + RVA_PACK_LOOKUP + i) } == Some(want));
    if !entry_ok {
        tracing::warn!("intimacy[damage_packs]: pack lookup bytes differ from 1.0.2.1; not dumping");
        return;
    }
    // SAFETY: fixed data addresses of this verified build, read through `rd` (range-checked).
    let (Some(count), Some(buckets)) = (unsafe { rva::rd::<u32>(b + RVA_PACK_COUNT) }, unsafe { rva::rd::<usize>(b + RVA_PACK_BUCKETS) })
    else {
        return;
    };
    if count == 0 || count > MAX_BUCKETS || !rva::is_committed_read(buckets, count as usize * 8) {
        tracing::warn!("intimacy[damage_packs]: pack map not ready (buckets={count}, array={buckets:#x})");
        DONE.store(false, Ordering::Release);
        return;
    }
    let mut packs = 0usize;
    let mut named = 0usize;
    'outer: for i in 0..count as usize {
        // SAFETY: inside the committed bucket array checked above.
        let mut node = unsafe { rva::rd::<usize>(buckets + i * 8) }.unwrap_or(0);
        for _ in 0..MAX_CHAIN {
            if node == 0 || !rva::is_committed_read(node, 0x18) {
                break;
            }
            // SAFETY: node committed for 0x18 bytes.
            let (hash, pack, next) = unsafe {
                (rva::rd::<u32>(node).unwrap_or(0), rva::rd::<usize>(node + 8).unwrap_or(0), rva::rd::<usize>(node + 0x10).unwrap_or(0))
            };
            let bytes = if rva::is_committed_read(pack, 0x40) {
                // SAFETY: committed for 0x40 bytes.
                (0..8).map(|k| format!("{:016x}", unsafe { rva::rd::<u64>(pack + k * 8) }.unwrap_or(0))).collect::<Vec<_>>().join(" ")
            } else {
                "unreadable".to_owned()
            };
            let name = guess_name(hash);
            named += usize::from(name.is_some());
            tracing::info!(
                "intimacy[damage_packs]: {hash:#010x} {} pack={pack:#x} [{bytes}]",
                name.map_or_else(|| "?".to_owned(), |n| format!("'{n}'"))
            );
            packs += 1;
            if packs >= MAX_PACKS {
                break 'outer;
            }
            node = next;
        }
    }
    tracing::info!("intimacy[damage_packs]: {packs} pack(s), {named} with a guessed name ({count} buckets)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guessed_names_hash_back_to_themselves_and_are_unique() {
        for n in GUESSED_NAMES {
            assert_eq!(guess_name(joaat32(n)), Some(*n));
        }
        let mut h: Vec<u32> = GUESSED_NAMES.iter().map(|n| joaat32(n)).collect();
        h.sort_unstable();
        h.dedup();
        assert_eq!(h.len(), GUESSED_NAMES.len());
    }
}
