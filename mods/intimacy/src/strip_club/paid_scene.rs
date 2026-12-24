//! Is a club VIP scene running (finisher rewards skip paid scenes).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Called by `lib.rs::stop_scene` when a VISF scene ends. If Lucia was running a VIP Booth Happy
/// Ending session, credits the full VIP payout (`$400`), keeps her in the private VIP booth with
/// `[Y/E] Leave Private Booth` (or returns to floor if no booth return spot was saved), and
/// re-applies her shift outfit after unlock settles!
/// A strip-club VIP scene is running (paid through the club shift).
pub fn in_paid_scene() -> bool {
    STATE.lock().is_ok_and(|st| st.phase == ClubPhase::InVisfVipScene)
}
