//! Partner threesome: with your partner (Lucia when you play Jason, Jason when you play Lucia)
//! standing close by on foot, a flirted (or Pester / Fappages) follower's Spend Time offers Trio,
//! and Trio plays the existing trio packs with the partner as the second guest:
//! Jason + the woman + Lucia (`threesome_mff`), Lucia + the man + Jason (`threesome_mmf`).
//!
//! `bootycall.rs` asks [`guest`] for that second guest when it has no second follower; the trio
//! scene itself (binding, locks, strip, restore) is the existing one. After a finished threesome
//! the guest pays the player (`rewards.rs`, Mod Settings > Threesome).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use std::sync::Mutex;

use crate::bootycall::GuestId;
use crate::math::Vec3;
use crate::rva::{self, JASON_MODEL_KEY, LUCIA_MODEL_KEY};

/// The partner may stand this much higher or lower than the player.
const MAX_DZ_M: f32 = 2.2;
/// The ped pool is walked at most this often; in between the found partner is re-checked.
const SCAN_MS: u64 = 250;

/// `(last scan ms, ped, handle)` of the partner found by the last scan (`ped == 0`: none).
static FOUND: Mutex<(u64, usize, u32)> = Mutex::new((0, 0, 0));

/// Mod Settings > Threesome > Partner Threesome.
pub(crate) fn enabled() -> bool {
    crate::extra_switches::threesome_enabled()
}

/// `ped` is the other lead for a player who is Jason (`player_is_jason`) or Lucia.
fn is_partner(ped: usize, player_is_jason: bool) -> bool {
    if player_is_jason { rva::is_lucia_ped(ped) } else { rva::is_jason_ped(ped) }
}

/// `ped` stands within `max_m` of `pos`, on foot and alive.
fn usable(ped: usize, pos: Vec3, max_m: f32) -> bool {
    rva::is_ped_live(ped)
        && !rva::is_ped_dead_or_dying(ped)
        && rva::ped_current_vehicle(ped).is_none()
        && rva::entity_world_pos(ped).is_some_and(|p| p.dist(pos) <= max_m && (p.z - pos.z).abs() <= MAX_DZ_M)
}

/// Your partner as a trio guest, when the switch is on and they stand within `max_m` of the
/// player (`player` at `pos`) on foot.
pub(crate) fn guest(player: usize, pos: Vec3, max_m: f32) -> Option<GuestId> {
    if !enabled() {
        return None;
    }
    let player_is_jason = rva::is_jason_ped(player);
    if !player_is_jason && !rva::is_lucia_ped(player) {
        return None;
    }
    let now = crate::now_ms();
    let mut found = FOUND.lock().ok()?;
    let (scanned, ped, handle) = *found;
    let still = ped != 0
        && rva::entity_handle(ped) == Some(handle)
        && is_partner(ped, player_is_jason)
        && usable(ped, pos, max_m);
    if !still && now.saturating_sub(scanned) >= SCAN_MS {
        let mut best = (f32::MAX, 0usize);
        rva::for_each_live_ped(player, |p, ppos, _| {
            let d = ppos.dist(pos);
            if d < best.0 && is_partner(p, player_is_jason) && usable(p, pos, max_m) {
                best = (d, p);
            }
        });
        *found = (now, best.1, if best.1 == 0 { 0 } else { rva::entity_handle(best.1).unwrap_or(0) });
    } else if !still {
        return None;
    }
    let (_, ped, handle) = *found;
    if ped == 0 || handle == 0 {
        return None;
    }
    let male = !player_is_jason;
    Some(GuestId {
        ped,
        handle,
        key: if male { JASON_MODEL_KEY } else { LUCIA_MODEL_KEY },
        male,
        name: if male { "Jason" } else { "Lucia" },
    })
}

/// The trio's second guest `ped` is the partner (a lead who is not the player).
pub(crate) fn is_partner_guest(ped: usize) -> bool {
    ped != 0 && rva::local_player_ped() != Some(ped) && (rva::is_jason_ped(ped) || rva::is_lucia_ped(ped))
}
