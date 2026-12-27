//! Scene rewards and the shared cash calls.
//!
//! 1. **Cash** ([`credit_locked`], [`charge_locked`]): one place for paying or charging the player.
//!    Each call makes the Wallet transaction, plays the text alert and `[sounds] paid` (credits),
//!    and refreshes the HUD cash counter [`HUD_REFRESH_DELAY_MS`] later, once the inventory
//!    transaction has committed, logging the checked change. The caller shows its own toast.
//! 2. **Finished-scene rewards** ([`on_scene_completed`], from `scene_end.rs`), moved here from
//!    `finisher.rs`. All ranges come from Mod Settings (`extra_switches.rs`), each growing with
//!    scene length:
//!    - **Jason pays** (`[jason_pays]`): Pester dates, flirt pickups and Mandy. Fappages escorts
//!      already charge their ad rate; scenes with Lucia are free (Quick Start: the tip below).
//!    - **Quick Start** (`[quick_start]`, [`mark_quick_start`]): an encounter started with the Quick
//!      Start hotkey pays the player a small amount, Jason or Lucia, also when Jason and Lucia
//!      are together (their other scenes stay free).
//!      With `[jason_pays] enabled = 0`, free encounters pay *him* instead (**Jason's Cut**,
//!      `intimacy.jason_pay` tiers).
//!    - **Lucia earns** (`[lucia_earns]`) from every Pester date and Fappages man, and from a man
//!      who asked her (`npc_sex.rs`, [`mark_npc_asked`]).
//!    - **Arranged scenes** (`[arrange]`, [`mark_arranged`]): Jason is paid for giving Lucia to a
//!      client; Lucia is paid for offering a woman to Jason.
//!    - **Relationship:** a finished scene between Jason and Lucia raises the game's Jason/Lucia
//!      relationship score (`relationship_boost` points, through the game's own score setter).
//!    - Escort jobs, strip-club VIP and Mandy mission scenes keep their own money flows.
//!
//!    Rewards need at least `min_scene_seconds` of scene time, so start/stop spam earns nothing.
//!
//! Script-thread work runs from `undress/fork_pump.rs` under `RVA_NATIVES_LOCK`.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};

use crate::extra_switches::Tuning;
use crate::rva::{CashAddResult, CashDeductResult, LiveCashSnapshot};

// ---------------------------------------------------------------------------------------------
// Shared cash calls

/// The HUD cash counter is refreshed this long after a Wallet transaction (it commits async).
pub const HUD_REFRESH_DELAY_MS: u64 = 450;

/// A Wallet transaction whose HUD refresh and check are still to come.
#[derive(Clone, Copy, Debug)]
struct HudRefresh {
    /// Log tag of the caller, e.g. `"finisher"`.
    tag: &'static str,
    /// Dollars added (`> 0`) or removed (`< 0`).
    delta_usd: i64,
    op_id: u32,
    before: LiveCashSnapshot,
    at_ms: u64,
}

static HUD_REFRESHES: Mutex<Vec<HudRefresh>> = Mutex::new(Vec::new());
static HUD_REFRESH_PENDING: AtomicBool = AtomicBool::new(false);

fn queue_hud_refresh(r: HudRefresh) {
    if let Ok(mut q) = HUD_REFRESHES.lock() {
        q.push(r);
        HUD_REFRESH_PENDING.store(true, Ordering::Release);
    }
}

/// Cash the player is shown having after `r` (the immediate read can lag the commit).
pub fn balance_after_credit(r: &CashAddResult, usd: u32) -> i64 {
    let usd = i64::from(usd);
    if r.before.is_sp_inv {
        r.after_immediate.sp_96f2.max(r.before.sp_96f2 + usd)
    } else {
        r.after_immediate.total.max(r.before.total + usd)
    }
}

/// A credit that went through: what was added and the balance to show.
#[derive(Clone, Copy, Debug)]
pub struct Credited {
    pub usd: u32,
    pub balance: i64,
}

/// Pays the player `usd` of real Wallet cash: the text alert and `[sounds] paid`, then the HUD
/// refresh after the transaction commits. `None` when the Wallet call failed (logged).
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
pub unsafe fn credit_locked(usd: u32, tag: &'static str, now_ms: u64) -> Option<Credited> {
    if usd == 0 {
        return None;
    }
    let Some(r) = (unsafe { crate::rva::add_player_cash_locked(usd) }) else {
        tracing::warn!("intimacy[{tag}]: add_player_cash_locked(+${usd}) failed; payout dropped");
        return None;
    };
    crate::rva::play_text_alert_sound();
    crate::sounds::fire(crate::sounds::Event::Paid);
    queue_hud_refresh(HudRefresh {
        tag,
        delta_usd: i64::from(usd),
        op_id: r.op_id,
        before: r.before,
        at_ms: now_ms.saturating_add(HUD_REFRESH_DELAY_MS),
    });
    let balance = balance_after_credit(&r, usd);
    tracing::info!("intimacy[{tag}]: credited +${usd} (op_id=0x{:08X}, cash now ${balance})", r.op_id);
    Some(Credited { usd, balance })
}

/// Takes up to `usd` from the player's Wallet (never below zero), then refreshes the HUD after the
/// transaction commits. `None` when the Wallet call failed (logged); `deducted_usd` may be less
/// than asked, or `0` with an empty Wallet.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
pub unsafe fn charge_locked(usd: u32, tag: &'static str, now_ms: u64) -> Option<CashDeductResult> {
    if usd == 0 {
        return None;
    }
    let Some(r) = (unsafe { crate::rva::remove_player_cash_locked(usd) }) else {
        tracing::warn!("intimacy[{tag}]: remove_player_cash_locked(-${usd}) failed; charge dropped");
        return None;
    };
    if r.deducted_usd > 0 {
        queue_hud_refresh(HudRefresh {
            tag,
            delta_usd: -r.deducted_usd,
            op_id: r.op_id,
            before: r.before,
            at_ms: now_ms.saturating_add(HUD_REFRESH_DELAY_MS),
        });
    }
    tracing::info!("intimacy[{tag}]: charged ${} of ${usd} (op_id=0x{:08X})", r.deducted_usd, r.op_id);
    Some(r)
}

/// Refreshes the HUD for every transaction that is due and logs the checked change.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn pump_hud_refreshes_locked(now_ms: u64) {
    let due: Vec<HudRefresh> = {
        let Ok(mut q) = HUD_REFRESHES.lock() else { return };
        let (due, keep): (Vec<_>, Vec<_>) = q.drain(..).partition(|r| now_ms >= r.at_ms);
        *q = keep;
        HUD_REFRESH_PENDING.store(!q.is_empty(), Ordering::Release);
        due
    };
    if due.is_empty() || !crate::rva::local_player_ped().is_some_and(crate::rva::is_ped_live) {
        return;
    }
    unsafe { crate::rva::refresh_native_hud_cash_locked() };
    let Some(after) = (unsafe { crate::rva::snapshot_player_cash_locked() }) else { return };
    for r in due {
        tracing::info!(
            "intimacy[{}]: verified {:+} $ (op_id=0x{:08X}): Wallet {} -> {} (delta={:+}), total {} -> {} (delta={:+})",
            r.tag,
            r.delta_usd,
            r.op_id,
            r.before.sp_96f2,
            after.sp_96f2,
            after.sp_96f2 - r.before.sp_96f2,
            r.before.total,
            after.total,
            after.total - r.before.total,
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Settings

static PAY_TIER: AtomicU32 = AtomicU32::new(PayTier::Normal as u32);

/// How much Jason makes from a finished free encounter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayTier {
    Off = 0,
    Small = 1,
    Normal = 2,
    Generous = 3,
}

impl PayTier {
    /// Menu labels, with the dollar ranges from Mod Settings (`extra_switches.rs`).
    pub fn labels() -> Vec<String> {
        let t = crate::extra_switches::get();
        let r = |(lo, hi): (u32, u32)| format!("${lo}-{hi}");
        vec![
            "Off".to_owned(),
            format!("Small ({})", r(t.pay_small)),
            format!("Normal ({})", r(t.pay_normal)),
            format!("Generous ({})", r(t.pay_generous)),
        ]
    }

    fn from_idx(i: usize) -> Self {
        match i {
            0 => Self::Off,
            1 => Self::Small,
            3 => Self::Generous,
            _ => Self::Normal,
        }
    }

    /// `(min, max)` dollars; the max is reached at `full_pay_scene_seconds` of scene time.
    fn range(self, t: &Tuning) -> (u32, u32) {
        match self {
            Self::Off => (0, 0),
            Self::Small => t.pay_small,
            Self::Normal => t.pay_normal,
            Self::Generous => t.pay_generous,
        }
    }
}

pub fn pay_tier_idx() -> usize {
    PAY_TIER.load(Ordering::Relaxed) as usize
}

pub fn set_pay_tier_idx(i: usize) {
    PAY_TIER.store(PayTier::from_idx(i) as u32, Ordering::Relaxed);
}

// ---------------------------------------------------------------------------------------------
// Finished-scene rewards

/// What a just-finished scene was.
#[derive(Clone, Copy, Debug)]
pub struct Completion {
    /// Scene time (including the finisher), in milliseconds.
    pub scene_ms: u64,
    /// The player is Jason (not Lucia).
    pub player_is_jason: bool,
    /// Bootycall, escort job, strip-club VIP or Mandy mission scene (they have their own payouts).
    pub paid_or_mission: bool,
    /// The pair was Jason (`actor0`) and Lucia (`actor1`): the relationship gets a boost.
    pub jason_and_lucia: bool,
    /// The bootycall companion's source, when it was a bootycall scene.
    pub companion: Option<crate::bootycall::CompanionSource>,
    /// The player arranged the scene and only watched.
    pub arranged: Option<ArrangeKind>,
    /// Started with the Quick Start hotkey.
    pub quick_start: bool,
    /// Playing Lucia: a man walked up and asked her, and she accepted (`npc_sex.rs`).
    pub npc_asked: bool,
    /// A trio with your partner as the second guest (`partner_trio.rs`): the guest pays the player.
    pub partner_trio: bool,
}

/// A scene the player set up between the other protagonist and a third ped (Arrange hotkey).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrangeKind {
    /// Playing Jason: Lucia with a male client.
    JasonGivesLucia,
    /// Playing Lucia: Jason with a woman she found.
    LuciaOffersGirl,
}

/// The arranged scene running now: `(kind, actor0, actor1)`.
static ARRANGED: Mutex<Option<(ArrangeKind, usize, usize)>> = Mutex::new(None);

/// The scene just started between `a0` and `a1` was arranged by the player.
pub fn mark_arranged(kind: ArrangeKind, a0: usize, a1: usize) {
    if let Ok(mut g) = ARRANGED.lock() {
        *g = Some((kind, a0, a1));
    }
}

/// Takes (and clears) the arranged kind if the scene between `a0` and `a1` was arranged.
pub fn take_arranged(a0: usize, a1: usize) -> Option<ArrangeKind> {
    let taken = ARRANGED.lock().ok().and_then(|mut g| g.take())?;
    (taken.1 == a0 && taken.2 == a1).then_some(taken.0)
}

/// The Quick Start scene running now: `(actor0, actor1)`.
static QUICK_START: Mutex<Option<(usize, usize)>> = Mutex::new(None);

/// The scene just started between `a0` and `a1` came from the Quick Start hotkey.
pub fn mark_quick_start(a0: usize, a1: usize) {
    if let Ok(mut g) = QUICK_START.lock() {
        *g = Some((a0, a1));
    }
}

/// Takes (and clears) the Quick Start mark; `true` if it was for the scene between `a0` and `a1`.
pub fn take_quick_start(a0: usize, a1: usize) -> bool {
    QUICK_START.lock().ok().and_then(|mut g| g.take()) == Some((a0, a1))
}

/// The scene running now came from a man asking Lucia (`npc_sex.rs`): `(actor0, actor1)`.
static NPC_ASKED: Mutex<Option<(usize, usize)>> = Mutex::new(None);

/// The scene just started between `a0` and `a1` is one Lucia accepted when a man asked her.
pub fn mark_npc_asked(a0: usize, a1: usize) {
    if let Ok(mut g) = NPC_ASKED.lock() {
        *g = Some((a0, a1));
    }
}

/// Takes (and clears) that mark; `true` if it was for the scene between `a0` and `a1`.
pub fn take_npc_asked(a0: usize, a1: usize) -> bool {
    NPC_ASKED.lock().ok().and_then(|mut g| g.take()) == Some((a0, a1))
}

/// Who pays whom after a finished scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Money {
    None,
    /// The player receives this, with this toast title.
    Earn(u32, &'static str),
    /// The player pays this.
    Pay(u32),
}

/// Decides the money for a finished scene (pure; `jitter` is any `u64`).
pub fn scene_money(t: &Tuning, cut_tier: PayTier, c: &Completion, jitter: u64) -> Money {
    use crate::bootycall::CompanionSource as Src;
    let amount = |range: (u32, u32)| scaled_usd(t, range, c.scene_ms, jitter);
    let earn = |range, title| match amount(range) {
        0 => Money::None,
        usd => Money::Earn(usd, title),
    };
    // Partner threesome: the guest pays the player (`[threesome]`), instead of any other flow.
    if c.partner_trio {
        return if c.player_is_jason {
            earn(t.threesome_jason_pay, "SHE PAID YOU BOTH")
        } else {
            earn(t.threesome_lucia_pay, "HE PAID YOU BOTH")
        };
    }
    if let Some(kind) = c.arranged {
        return match kind {
            ArrangeKind::JasonGivesLucia => earn(t.arrange_lucia_pay, "LUCIA'S CLIENT PAID"),
            ArrangeKind::LuciaOffersGirl => earn(t.arrange_girl_pay, "JASON'S GIRL PAID"),
        };
    }
    let tip = || if c.player_is_jason {
        earn(t.quick_jason_pay, "JASON'S TIP")
    } else {
        earn(t.quick_lucia_pay, "LUCIA'S TIP")
    };
    // Jason & Lucia: free, except a Quick Start scene, which pays the player the same tip.
    if c.jason_and_lucia {
        return if c.quick_start && !c.paid_or_mission { tip() } else { Money::None };
    }
    // A man asked a nude Lucia and she said yes: he pays her (`[npc_sex] lucia_pay_*`).
    if c.npc_asked && !c.player_is_jason {
        return earn(t.npc_sex_lucia_pay, "HE PAID LUCIA");
    }
    // Quick Start with anyone who has no money flow of their own: a small take for the player.
    if c.quick_start && c.companion.is_none() && !c.paid_or_mission {
        return tip();
    }
    if !c.player_is_jason {
        return match c.companion {
            Some(Src::Pester) => earn(t.lucia_pester_pay, "PESTER DATE PAID"),
            Some(Src::Fappages) => earn(t.lucia_fappages_pay, "FAPPAGES CLIENT PAID"),
            _ => Money::None,
        };
    }
    if t.jason_pays {
        let pays = match c.companion {
            Some(Src::Pester | Src::Flirt) => true,
            Some(Src::Mandy) => t.jason_pays_mandy,
            Some(Src::Fappages | Src::Story) => false,
            None => !c.paid_or_mission,
        };
        return match (pays, amount(t.jason_pay)) {
            (true, usd) if usd > 0 => Money::Pay(usd),
            _ => Money::None,
        };
    }
    if c.companion.is_none() && !c.paid_or_mission && cut_tier != PayTier::Off {
        return earn(cut_tier.range(t), "JASON'S CUT");
    }
    Money::None
}

/// Scene time from its start stamp (`0` = unknown start, which earns nothing).
pub fn scene_time_ms(started_ms: u64, now_ms: u64) -> u64 {
    if started_ms == 0 { 0 } else { now_ms.saturating_sub(started_ms) }
}

static PENDING_PAY_USD: AtomicU32 = AtomicU32::new(0);
static PENDING_PAY_TITLE: Mutex<&'static str> = Mutex::new("JASON'S CUT");
/// Cash the player owes for a finished scene (Jason paying her).
static PENDING_CHARGE_USD: AtomicU32 = AtomicU32::new(0);
static PENDING_RELATIONSHIP: AtomicI32 = AtomicI32::new(0);

/// Payout for `scene_ms` of scene time: the tier's minimum at `min_scene_seconds`, rising
/// linearly to its maximum at `full_pay_scene_seconds`, ±10% from `jitter` (any `u64`), rounded to $5.
#[cfg(test)]
fn payout_usd(tune: &Tuning, tier: PayTier, scene_ms: u64, jitter: u64) -> u32 {
    scaled_usd(tune, tier.range(tune), scene_ms, jitter)
}

/// An amount in `(lo, hi)` dollars for `scene_ms` of scene time: `lo` at `min_scene_seconds`, rising
/// linearly to `hi` at `full_pay_scene_seconds`, ±10% from `jitter` (any `u64`), rounded to $5.
fn scaled_usd(tune: &Tuning, (lo, hi): (u32, u32), scene_ms: u64, jitter: u64) -> u32 {
    let min_ms = tune.min_scene_secs * 1000;
    let full_ms = (tune.full_pay_scene_secs * 1000).max(min_ms + 1);
    if hi == 0 || scene_ms < min_ms {
        return 0;
    }
    let span = (full_ms - min_ms) as f32;
    let t = ((scene_ms - min_ms) as f32 / span).clamp(0.0, 1.0);
    let base = lo as f32 + (hi - lo) as f32 * t;
    let wobble = 0.9 + 0.2 * ((jitter % 1001) as f32 / 1000.0);
    let usd = ((base * wobble) / 5.0).round() * 5.0;
    (usd as u32).clamp(lo.saturating_sub(5).max(5), hi + 30)
}

/// Queues the rewards for a finished scene (called from `stop_scene` on a user exit).
pub fn on_scene_completed(c: Completion, now_ms: u64) {
    let tune = crate::extra_switches::get();
    if c.scene_ms < tune.min_scene_secs * 1000 {
        tracing::info!(
            "intimacy[rewards]: scene lasted {} s (< {} s) -> no rewards",
            c.scene_ms / 1000,
            tune.min_scene_secs
        );
        return;
    }
    let tier = PayTier::from_idx(pay_tier_idx());
    match scene_money(&tune, tier, &c, now_ms ^ c.scene_ms.rotate_left(17)) {
        Money::Earn(usd, title) => {
            if let Ok(mut t) = PENDING_PAY_TITLE.lock() {
                *t = title;
            }
            PENDING_PAY_USD.fetch_add(usd, Ordering::AcqRel);
            tracing::info!("intimacy[rewards]: queued +${usd} ({title}, {} s scene)", c.scene_ms / 1000);
        }
        Money::Pay(usd) => {
            PENDING_CHARGE_USD.fetch_add(usd, Ordering::AcqRel);
            tracing::info!("intimacy[rewards]: queued -${usd} (Jason pays her, {} s scene)", c.scene_ms / 1000);
        }
        Money::None => tracing::info!("intimacy[rewards]: no money for this scene ({c:?})"),
    }
    if c.jason_and_lucia && tune.relationship_boost > 0 {
        PENDING_RELATIONSHIP.fetch_add(tune.relationship_boost, Ordering::AcqRel);
        tracing::info!("intimacy[rewards]: queued Jason/Lucia relationship +{}", tune.relationship_boost);
    }
}

// ---------------------------------------------------------------------------------------------
// Script thread

/// Script-thread work is pending: a payout, a charge, a relationship boost or a HUD refresh.
pub fn has_script_work() -> bool {
    PENDING_PAY_USD.load(Ordering::Acquire) != 0
        || PENDING_CHARGE_USD.load(Ordering::Acquire) != 0
        || PENDING_RELATIONSHIP.load(Ordering::Acquire) != 0
        || HUD_REFRESH_PENDING.load(Ordering::Acquire)
}

/// Credits/charges the finished-scene money, applies the relationship boost, refreshes the HUD.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK` (`undress::hook_unlock`).
pub unsafe fn pump_script_thread_locked(now_ms: u64) {
    let usd = PENDING_PAY_USD.swap(0, Ordering::AcqRel);
    if usd != 0 {
        if let Some(c) = unsafe { credit_locked(usd, "rewards", now_ms) } {
            let title = PENDING_PAY_TITLE.lock().map_or("PAID", |t| *t);
            crate::scene_toast(title, &format!("+${} (Cash: ${})", c.usd, c.balance), 3.5);
        }
    }

    let owed = PENDING_CHARGE_USD.swap(0, Ordering::AcqRel);
    if owed != 0 {
        match unsafe { charge_locked(owed, "rewards", now_ms) } {
            Some(r) if r.deducted_usd > 0 => crate::scene_toast("PAID HER", &format!("-${}", r.deducted_usd), 3.5),
            Some(_) => {
                crate::scene_toast("PAID HER", "Wallet empty - she left unpaid", 3.5);
                tracing::info!("intimacy[rewards]: Jason owed ${owed} but the Wallet is empty");
            }
            None => {}
        }
    }

    let points = PENDING_RELATIONSHIP.swap(0, Ordering::AcqRel);
    if points != 0 {
        match unsafe { crate::rva::boost_relationship_locked(points) } {
            Some((before, after)) if after > before => {
                crate::scene_toast("RELATIONSHIP", &format!("Jason & Lucia +{} ({after})", after - before), 3.5);
                tracing::info!("intimacy[rewards]: relationship {before} -> {after}");
            }
            Some((before, _)) => tracing::info!("intimacy[rewards]: relationship already at its cap ({before})"),
            None => tracing::warn!("intimacy[rewards]: relationship boost +{points} unavailable; dropped"),
        }
    }

    if HUD_REFRESH_PENDING.load(Ordering::Acquire) {
        unsafe { pump_hud_refreshes_locked(now_ms) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: Tuning = Tuning::DEFAULT;

    fn completion(player_is_jason: bool) -> Completion {
        Completion {
            scene_ms: 120_000,
            player_is_jason,
            paid_or_mission: false,
            jason_and_lucia: false,
            companion: None,
            arranged: None,
            quick_start: false,
            npc_asked: false,
            partner_trio: false,
        }
    }

    #[test]
    fn the_guest_pays_the_player_after_a_partner_threesome() {
        use crate::bootycall::CompanionSource as Src;
        let t = D;
        // A flirt pickup: without the trio Jason pays her; with it she pays him.
        let flirt = |jason| Completion { companion: Some(Src::Flirt), partner_trio: true, ..completion(jason) };
        let Money::Earn(usd, "SHE PAID YOU BOTH") = scene_money(&t, PayTier::Off, &flirt(true), 9) else { panic!() };
        assert!(usd >= t.threesome_jason_pay.0.saturating_sub(5) && usd <= t.threesome_jason_pay.1 + 30);
        assert!(matches!(scene_money(&t, PayTier::Off, &flirt(false), 9), Money::Earn(_, "HE PAID YOU BOTH")));
        let off = Tuning { threesome_jason_pay: (0, 0), ..t };
        assert_eq!(scene_money(&off, PayTier::Off, &flirt(true), 9), Money::None, "0 turns it off");
        let pair = Completion { partner_trio: false, ..flirt(true) };
        assert!(matches!(scene_money(&t, PayTier::Off, &pair, 9), Money::Pay(_)), "a pair scene keeps its flow");
    }

    #[test]
    fn a_man_who_asked_lucia_pays_her_from_the_npc_sex_range() {
        let t = D;
        let c = Completion { npc_asked: true, ..completion(false) };
        let Money::Earn(usd, "HE PAID LUCIA") = scene_money(&t, PayTier::Off, &c, 3) else { panic!() };
        assert!(usd >= t.npc_sex_lucia_pay.0.saturating_sub(5) && usd <= t.npc_sex_lucia_pay.1 + 30);
        let off = Tuning { npc_sex_lucia_pay: (0, 0), ..t };
        assert_eq!(scene_money(&off, PayTier::Off, &c, 3), Money::None, "0 turns it off");
        let jason = Completion { npc_asked: true, ..completion(true) };
        assert!(!matches!(scene_money(&t, PayTier::Off, &jason, 3), Money::Earn(_, "HE PAID LUCIA")));
    }

    #[test]
    fn quick_start_pays_the_player_a_small_amount() {
        use crate::bootycall::CompanionSource as Src;
        let t = D;
        let q = |jason| Completion { quick_start: true, ..completion(jason) };
        let Money::Earn(usd, "JASON'S TIP") = scene_money(&t, PayTier::Off, &q(true), 7) else { panic!() };
        assert!(usd >= t.quick_jason_pay.0.saturating_sub(5) && usd <= t.quick_jason_pay.1 + 30);
        assert!(matches!(scene_money(&t, PayTier::Off, &q(false), 7), Money::Earn(_, "LUCIA'S TIP")));
        // Jason no longer pays a Quick Start stranger; without the mark he still does.
        assert!(matches!(scene_money(&t, PayTier::Off, &completion(true), 7), Money::Pay(_)));
        // Companions keep their own flows, Jason & Lucia stay free.
        let pester = Completion { companion: Some(Src::Pester), paid_or_mission: true, ..q(true) };
        assert!(matches!(scene_money(&t, PayTier::Off, &pester, 7), Money::Pay(_)));
        let lucia_pester = Completion { companion: Some(Src::Pester), paid_or_mission: true, ..q(false) };
        assert!(matches!(scene_money(&t, PayTier::Off, &lucia_pester, 7), Money::Earn(_, "PESTER DATE PAID")));
        // Jason & Lucia: a Quick Start scene pays the same tip, whoever the player is (also when
        // Lucia is his story companion); without Quick Start they stay free.
        let jl = |jason| Completion { jason_and_lucia: true, ..q(jason) };
        assert!(matches!(scene_money(&t, PayTier::Off, &jl(true), 7), Money::Earn(_, "JASON'S TIP")));
        assert!(matches!(scene_money(&t, PayTier::Off, &jl(false), 7), Money::Earn(_, "LUCIA'S TIP")));
        let story = Completion { companion: Some(Src::Story), ..jl(true) };
        assert!(matches!(scene_money(&t, PayTier::Off, &story, 7), Money::Earn(_, "JASON'S TIP")));
        let mission = Completion { paid_or_mission: true, ..jl(true) };
        assert_eq!(scene_money(&t, PayTier::Off, &mission, 7), Money::None);
        let plain = Completion { quick_start: false, ..jl(true) };
        assert_eq!(scene_money(&t, PayTier::Off, &plain, 7), Money::None);
        // Zero amounts in the INI turn it off.
        let off = Tuning { quick_jason_pay: (0, 0), ..D };
        assert_eq!(scene_money(&off, PayTier::Off, &q(true), 7), Money::None);
    }

    #[test]
    fn take_quick_start_only_matches_the_same_pair() {
        mark_quick_start(1, 2);
        assert!(!take_quick_start(1, 3));
        assert!(!take_quick_start(1, 2), "cleared by the previous take");
        mark_quick_start(5, 6);
        assert!(take_quick_start(5, 6));
    }

    #[test]
    fn jason_pays_for_free_encounters_but_not_lucia_or_fappages() {
        use crate::bootycall::CompanionSource as Src;
        let t = D;
        let tier = PayTier::Normal;
        let pays = |c: &Completion| matches!(scene_money(&t, tier, c, 7), Money::Pay(_));
        // A free encounter (not Quick Start), Pester date, flirt pickup, Mandy.
        assert!(pays(&completion(true)));
        for src in [Src::Pester, Src::Flirt, Src::Mandy] {
            assert!(pays(&Completion { companion: Some(src), paid_or_mission: true, ..completion(true) }), "{src:?}");
        }
        // Fappages already charged the ad rate; Lucia is free; escort/club/mission scenes have their own flow.
        assert_eq!(scene_money(&t, tier, &Completion { companion: Some(Src::Fappages), ..completion(true) }, 7), Money::None);
        assert_eq!(scene_money(&t, tier, &Completion { jason_and_lucia: true, ..completion(true) }, 7), Money::None);
        assert_eq!(scene_money(&t, tier, &Completion { paid_or_mission: true, ..completion(true) }, 7), Money::None);
        // pay_mandy = 0 lets Mandy off.
        let free_mandy = Tuning { jason_pays_mandy: false, ..D };
        assert_eq!(
            scene_money(&free_mandy, tier, &Completion { companion: Some(Src::Mandy), ..completion(true) }, 7),
            Money::None
        );
        // Amount stays inside the range.
        let Money::Pay(usd) = scene_money(&t, tier, &completion(true), 7) else { panic!() };
        assert!(usd >= t.jason_pay.0 - 5 && usd <= t.jason_pay.1 + 30);
    }

    #[test]
    fn jasons_cut_returns_when_jason_pays_is_off() {
        let t = Tuning { jason_pays: false, ..D };
        assert!(matches!(scene_money(&t, PayTier::Normal, &completion(true), 7), Money::Earn(_, "JASON'S CUT")));
        assert_eq!(scene_money(&t, PayTier::Off, &completion(true), 7), Money::None);
    }

    #[test]
    fn lucia_earns_from_pester_and_fappages_only() {
        use crate::bootycall::CompanionSource as Src;
        let t = D;
        let m = |src| scene_money(&t, PayTier::Normal, &Completion { companion: Some(src), paid_or_mission: true, ..completion(false) }, 7);
        assert!(matches!(m(Src::Pester), Money::Earn(_, "PESTER DATE PAID")));
        assert!(matches!(m(Src::Fappages), Money::Earn(_, "FAPPAGES CLIENT PAID")));
        assert_eq!(m(Src::Story), Money::None);
        assert_eq!(scene_money(&t, PayTier::Normal, &completion(false), 7), Money::None);
    }

    #[test]
    fn arranged_scenes_pay_the_player() {
        let t = D;
        let j = Completion { arranged: Some(ArrangeKind::JasonGivesLucia), ..completion(true) };
        let l = Completion { arranged: Some(ArrangeKind::LuciaOffersGirl), ..completion(false) };
        assert!(matches!(scene_money(&t, PayTier::Off, &j, 7), Money::Earn(_, "LUCIA'S CLIENT PAID")));
        assert!(matches!(scene_money(&t, PayTier::Off, &l, 7), Money::Earn(_, "JASON'S GIRL PAID")));
    }

    #[test]
    fn take_arranged_only_matches_the_same_pair() {
        mark_arranged(ArrangeKind::JasonGivesLucia, 1, 2);
        assert_eq!(take_arranged(1, 3), None);
        assert_eq!(take_arranged(1, 2), None, "cleared by the previous take");
        mark_arranged(ArrangeKind::LuciaOffersGirl, 5, 6);
        assert_eq!(take_arranged(5, 6), Some(ArrangeKind::LuciaOffersGirl));
    }

    #[test]
    fn payout_scales_with_scene_time_and_respects_tiers() {
        let min_ms = D.min_scene_secs * 1000;
        let full_ms = D.full_pay_scene_secs * 1000;
        assert_eq!(payout_usd(&D, PayTier::Normal, min_ms - 1, 0), 0);
        assert_eq!(payout_usd(&D, PayTier::Off, full_ms, 0), 0);
        let short = payout_usd(&D, PayTier::Normal, min_ms, 500);
        let long = payout_usd(&D, PayTier::Normal, full_ms * 3, 500);
        assert_eq!((short, long), (50, 150));
        for j in [0, 250, 999, 12345] {
            let v = payout_usd(&D, PayTier::Small, 120_000, j);
            assert!((15..=90).contains(&v) && v % 5 == 0, "{v}");
            let g = payout_usd(&D, PayTier::Generous, full_ms, j);
            assert!((270..=330).contains(&g), "{g}");
        }
        let custom = Tuning { pay_normal: (500, 1_000), ..D };
        assert_eq!(payout_usd(&custom, PayTier::Normal, full_ms, 500), 1_000);
    }

    #[test]
    fn relationship_boost_caps_and_never_lowers() {
        use crate::rva::boosted_relationship_score as b;
        assert_eq!(b(40, 100, 3), 43);
        assert_eq!(b(99, 100, 3), 100);
        assert_eq!(b(100, 100, 3), 100);
        assert_eq!(b(120, 100, 3), 120, "already above the cap: untouched");
        assert_eq!(b(10, 0, 5), 15, "unset max falls back to 100");
        assert_eq!(b(98, -7, 5), 100);
        assert_eq!(b(10, 100, -5), 10, "never lowers");
    }

    #[test]
    fn pay_tier_labels_show_the_tuned_values() {
        assert_eq!(PayTier::labels().len(), 4);
    }

    fn snap(sp: i64, total: i64) -> LiveCashSnapshot {
        LiveCashSnapshot { total, is_sp_inv: true, sp_96f2: sp }
    }

    #[test]
    fn shown_balance_never_lags_the_credit() {
        let r = CashAddResult { before: snap(100, 100), after_immediate: snap(100, 100), requested_usd: 50, op_id: 1 };
        assert_eq!(balance_after_credit(&r, 50), 150, "immediate read not committed yet");
        let r = CashAddResult { after_immediate: snap(150, 150), ..r };
        assert_eq!(balance_after_credit(&r, 50), 150);
        let r = CashAddResult { before: LiveCashSnapshot { is_sp_inv: false, ..snap(0, 400) }, after_immediate: snap(0, 400), ..r };
        assert_eq!(balance_after_credit(&r, 50), 450, "non-SP inventory uses the total");
    }
}
