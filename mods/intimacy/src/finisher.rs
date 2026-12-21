//! Scene finishers and completion rewards.
//!
//! 1. **Finisher:** pressing *End Scene* no longer cuts the scene off. The male partner (always
//!    `actor0`, whether the player is Jason or Lucia) finishes first: the rhythm builds up, he
//!    climaxes (his own native grunt, then her sigh), and over ~6 s the pair recover, the motion
//!    easing down to a crawl with slow breathing sighs, before the scene ends normally. Pressing *End Scene* again skips straight to the end. Toggle:
//!    `intimacy.finishers`.
//! 2. **Jason's cut:** when the player is Jason and the encounter was free (not a bootycall,
//!    escort job, strip-club VIP or Mandy mission scene, which have their own money flows), a
//!    finished scene credits real Wallet cash through the same `AddItemAutoResolve` path the
//!    escort and club payouts use. Amount grows with scene length. Choice: `intimacy.jason_pay`.
//! 3. **Afterglow:** a finished scene makes the player invincible for a short time
//!    (`CHealthData::SetInvincible`, the writer behind `SET_ENTITY_INVINCIBLE`). It is only cleared
//!    if we set it, so mission or other mods' invincibility is left alone. Choice:
//!    `intimacy.afterglow`.
//!
//! Rewards need at least [`MIN_REWARD_SCENE_MS`] of scene time, so start/stop spam earns nothing.
//! Cash and invincibility run on the script thread under `RVA_NATIVES_LOCK` (`undress::hook_unlock`).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use crate::audio::{CTX_MOAN_INTIMATE, CTX_PAIN_LOW, CTX_PAIN_MEDIUM, CTX_SIGH_HIGH, CTX_SIGH_LOW};

// ---------------------------------------------------------------------------------------------
// Settings

static FINISHERS: AtomicBool = AtomicBool::new(true);
static PAY_TIER: AtomicU32 = AtomicU32::new(PayTier::Normal as u32);
static AFTERGLOW: AtomicU32 = AtomicU32::new(Afterglow::Minute as u32);

pub fn finishers_enabled() -> bool {
    FINISHERS.load(Ordering::Relaxed)
}

pub fn set_finishers_enabled(on: bool) {
    FINISHERS.store(on, Ordering::Relaxed);
}

/// How much Jason makes from a finished free encounter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayTier {
    Off = 0,
    Small = 1,
    Normal = 2,
    Generous = 3,
}

impl PayTier {
    pub const fn labels() -> [&'static str; 4] {
        ["Off", "Small ($20-60)", "Normal ($50-150)", "Generous ($120-300)"]
    }

    fn from_idx(i: usize) -> Self {
        match i {
            0 => Self::Off,
            1 => Self::Small,
            3 => Self::Generous,
            _ => Self::Normal,
        }
    }

    /// `(min, max)` dollars; the max is reached at [`FULL_PAY_SCENE_MS`] of scene time.
    const fn range(self) -> (u32, u32) {
        match self {
            Self::Off => (0, 0),
            Self::Small => (20, 60),
            Self::Normal => (50, 150),
            Self::Generous => (120, 300),
        }
    }
}

pub fn pay_tier_idx() -> usize {
    PAY_TIER.load(Ordering::Relaxed) as usize
}

pub fn set_pay_tier_idx(i: usize) {
    PAY_TIER.store(PayTier::from_idx(i) as u32, Ordering::Relaxed);
}

/// How long the Afterglow buff lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Afterglow {
    Off = 0,
    HalfMinute = 1,
    Minute = 2,
    TwoMinutes = 3,
}

impl Afterglow {
    pub const fn labels() -> [&'static str; 4] {
        ["Off", "30 seconds", "1 minute", "2 minutes"]
    }

    fn from_idx(i: usize) -> Self {
        match i {
            0 => Self::Off,
            1 => Self::HalfMinute,
            3 => Self::TwoMinutes,
            _ => Self::Minute,
        }
    }

    const fn duration_ms(self) -> u64 {
        match self {
            Self::Off => 0,
            Self::HalfMinute => 30_000,
            Self::Minute => 60_000,
            Self::TwoMinutes => 120_000,
        }
    }
}

pub fn afterglow_idx() -> usize {
    AFTERGLOW.load(Ordering::Relaxed) as usize
}

pub fn set_afterglow_idx(i: usize) {
    AFTERGLOW.store(Afterglow::from_idx(i) as u32, Ordering::Relaxed);
}

// ---------------------------------------------------------------------------------------------
// Finisher timeline

/// Build-up: the rhythm ramps up to [`peak_speed`].
const BUILD_MS: u64 = 2_500;
/// Climax: a few deep, slow strokes; his grunt fires at the start, her sigh shortly after.
const CLIMAX_MS: u64 = 1_200;
/// Recovery: the motion eases from [`CLIMAX_SPEED`] down to a crawl ([`CRAWL_SPEED`]) while
/// both catch their breath. Climax + recovery = 7 s.
const RECOVERY_MS: u64 = 5_800;
const TOTAL_MS: u64 = BUILD_MS + CLIMAX_MS + RECOVERY_MS;
/// Her reaction follows his climax by this much.
const PARTNER_REACT_MS: u64 = 400;
/// Slow breathing sighs during recovery (his, then hers), from the start of recovery.
const MALE_BREATH_MS: u64 = 1_800;
const FEMALE_BREATH_MS: u64 = 3_600;

const CLIMAX_SPEED: f32 = 0.35;
const CRAWL_SPEED: f32 = 0.03;
/// Exponent of the recovery ease-out: most of the slowdown happens early, then it lingers.
const RECOVERY_EASE: f32 = 2.5;

/// A scene must have run this long to earn rewards.
pub const MIN_REWARD_SCENE_MS: u64 = 30_000;
/// Scene time at which the payout reaches its tier's maximum.
const FULL_PAY_SCENE_MS: u64 = 5 * 60_000;

#[derive(Clone, Copy, Debug)]
struct Run {
    started_ms: u64,
    base_speed: f32,
    male: usize,
    female: usize,
    male_voiced: bool,
    female_voiced: bool,
    male_breathed: bool,
    female_breathed: bool,
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Peak build-up speed: at least 0.6x faster than the current rhythm, within the 2.5x cap.
fn peak_speed(base: f32) -> f32 {
    (base.max(1.0) + 0.6).min(2.5)
}

/// Animation speed `elapsed_ms` into the finisher that started at `base` speed.
fn speed_at(elapsed_ms: u64, base: f32) -> f32 {
    if elapsed_ms < BUILD_MS {
        let t = elapsed_ms as f32 / BUILD_MS as f32;
        // Ease-in so the build-up accelerates toward the climax.
        base + (peak_speed(base) - base) * t * t
    } else if elapsed_ms < BUILD_MS + CLIMAX_MS {
        CLIMAX_SPEED
    } else {
        let t = ((elapsed_ms - BUILD_MS - CLIMAX_MS) as f32 / RECOVERY_MS as f32).min(1.0);
        CRAWL_SPEED + (CLIMAX_SPEED - CRAWL_SPEED) * (1.0 - t).powf(RECOVERY_EASE)
    }
}

/// Starts the finisher for the running scene. Returns `false` when disabled or already running.
pub fn begin(now_ms: u64, male: usize, female: usize, base_speed: f32) -> bool {
    if !finishers_enabled() || male == 0 || female == 0 {
        return false;
    }
    let Ok(mut run) = RUN.lock() else { return false };
    if run.is_some() {
        return false;
    }
    *run = Some(Run { started_ms: now_ms, base_speed, male, female, male_voiced: false, female_voiced: false, male_breathed: false, female_breathed: false });
    RUNNING.store(true, Ordering::Release);
    tracing::info!("intimacy[finisher]: started (base speed {base_speed:.2}x, {TOTAL_MS} ms)");
    true
}

pub fn is_running() -> bool {
    RUNNING.load(Ordering::Acquire)
}

/// Ends the finisher without a climax (scene stopped for another reason).
pub fn cancel() {
    if let Ok(mut run) = RUN.lock() {
        *run = None;
    }
    RUNNING.store(false, Ordering::Release);
}

/// Animation speed while the finisher runs, else `None`.
pub fn speed_override(now_ms: u64) -> Option<f32> {
    if !is_running() {
        return None;
    }
    let run = (*RUN.lock().ok()?)?;
    Some(speed_at(now_ms.saturating_sub(run.started_ms), run.base_speed))
}

/// Advances the finisher: fires the climax vocals and returns `true` once it has finished
/// (the caller then ends the scene). `skip` jumps straight to the end, still voicing the climax.
pub fn tick(now_ms: u64, skip: bool) -> bool {
    if !is_running() {
        return false;
    }
    let Ok(mut guard) = RUN.lock() else { return false };
    let Some(run) = guard.as_mut() else { return false };
    let elapsed = if skip { TOTAL_MS } else { now_ms.saturating_sub(run.started_ms) };
    if !run.male_voiced && elapsed >= BUILD_MS {
        run.male_voiced = true;
        crate::audio::request_ambient_speech(run.male, &[CTX_PAIN_MEDIUM, CTX_PAIN_LOW, CTX_SIGH_HIGH]);
        crate::scene_toast("INTIMACY", "He finished", 2.5);
        tracing::info!("intimacy[finisher]: climax (male ped {:#x})", run.male);
    }
    if !run.female_voiced && elapsed >= BUILD_MS + PARTNER_REACT_MS {
        run.female_voiced = true;
        crate::audio::request_ambient_speech(run.female, &[CTX_SIGH_HIGH, CTX_MOAN_INTIMATE, CTX_SIGH_LOW]);
    }
    let recovery = BUILD_MS + CLIMAX_MS;
    if !skip && !run.male_breathed && elapsed >= recovery + MALE_BREATH_MS {
        run.male_breathed = true;
        crate::audio::request_ambient_speech(run.male, &[CTX_SIGH_LOW]);
    }
    if !skip && !run.female_breathed && elapsed >= recovery + FEMALE_BREATH_MS {
        run.female_breathed = true;
        crate::audio::request_ambient_speech(run.female, &[CTX_SIGH_LOW, CTX_SIGH_HIGH]);
    }
    if elapsed >= TOTAL_MS {
        *guard = None;
        RUNNING.store(false, Ordering::Release);
        tracing::info!("intimacy[finisher]: done{}", if skip { " (skipped)" } else { "" });
        return true;
    }
    false
}

// ---------------------------------------------------------------------------------------------
// Completion rewards

/// What a just-finished scene was.
#[derive(Clone, Copy, Debug)]
pub struct Completion {
    /// Scene time (including the finisher), in milliseconds.
    pub scene_ms: u64,
    /// The player is Jason (the male `actor0`), not Lucia.
    pub player_is_jason: bool,
    /// Bootycall, escort job, strip-club VIP or Mandy mission scene (they have their own payouts).
    pub paid_or_mission: bool,
}

/// Scene time from its start stamp (`0` = unknown start, which earns nothing).
pub fn scene_time_ms(started_ms: u64, now_ms: u64) -> u64 {
    if started_ms == 0 { 0 } else { now_ms.saturating_sub(started_ms) }
}

static PENDING_PAY_USD: AtomicU32 = AtomicU32::new(0);
static PENDING_AFTERGLOW_MS: AtomicU64 = AtomicU64::new(0);
/// `now_ms` at which the running Afterglow expires (`0` = none).
static AFTERGLOW_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug)]
struct Buff {
    entity_id: u32,
    hdata: usize,
    /// We turned invincibility on (it was off), so we turn it off again.
    we_set: bool,
}

static BUFF: Mutex<Option<Buff>> = Mutex::new(None);

/// Payout for `scene_ms` of scene time: the tier's minimum at [`MIN_REWARD_SCENE_MS`], rising
/// linearly to its maximum at [`FULL_PAY_SCENE_MS`], ±10% from `jitter` (any `u64`), rounded to $5.
fn payout_usd(tier: PayTier, scene_ms: u64, jitter: u64) -> u32 {
    let (lo, hi) = tier.range();
    if hi == 0 || scene_ms < MIN_REWARD_SCENE_MS {
        return 0;
    }
    let span = (FULL_PAY_SCENE_MS - MIN_REWARD_SCENE_MS) as f32;
    let t = ((scene_ms - MIN_REWARD_SCENE_MS) as f32 / span).clamp(0.0, 1.0);
    let base = lo as f32 + (hi - lo) as f32 * t;
    let wobble = 0.9 + 0.2 * ((jitter % 1001) as f32 / 1000.0);
    let usd = ((base * wobble) / 5.0).round() * 5.0;
    (usd as u32).clamp(lo.saturating_sub(5).max(5), hi + 30)
}

/// Queues the rewards for a finished scene (called from `stop_scene` on a user exit).
pub fn on_scene_completed(c: Completion, now_ms: u64) {
    if c.scene_ms < MIN_REWARD_SCENE_MS {
        tracing::info!(
            "intimacy[finisher]: scene lasted {} s (< {} s) -> no rewards",
            c.scene_ms / 1000,
            MIN_REWARD_SCENE_MS / 1000
        );
        return;
    }
    let tier = PayTier::from_idx(pay_tier_idx());
    if c.player_is_jason && !c.paid_or_mission && tier != PayTier::Off {
        let usd = payout_usd(tier, c.scene_ms, now_ms ^ c.scene_ms.rotate_left(17));
        if usd > 0 {
            PENDING_PAY_USD.fetch_add(usd, Ordering::AcqRel);
            tracing::info!("intimacy[finisher]: queued Jason's cut +${usd} ({:?}, {} s scene)", tier, c.scene_ms / 1000);
        }
    } else {
        tracing::info!(
            "intimacy[finisher]: no payout (player_is_jason={}, paid_or_mission={}, tier={tier:?})",
            c.player_is_jason,
            c.paid_or_mission
        );
    }
    let glow = Afterglow::from_idx(afterglow_idx()).duration_ms();
    if glow > 0 {
        PENDING_AFTERGLOW_MS.store(glow, Ordering::Release);
    }
}

/// Script-thread work is pending: a payout, a new Afterglow, or an Afterglow to expire.
pub fn has_script_work() -> bool {
    if PENDING_PAY_USD.load(Ordering::Acquire) != 0 || PENDING_AFTERGLOW_MS.load(Ordering::Acquire) != 0 {
        return true;
    }
    let until = AFTERGLOW_UNTIL_MS.load(Ordering::Acquire);
    until != 0 && crate::now_ms() >= until
}

/// Credits the payout and starts/expires the Afterglow.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK` (`undress::hook_unlock`).
pub unsafe fn pump_script_thread_locked(now_ms: u64) {
    let usd = PENDING_PAY_USD.swap(0, Ordering::AcqRel);
    if usd != 0 {
        match unsafe { crate::rva::add_player_cash_locked(usd) } {
            Some(r) => {
                crate::scene_toast("JASON'S CUT", &format!("+${usd}"), 3.5);
                tracing::info!(
                    "intimacy[finisher]: credited +${usd} (Wallet {} -> {})",
                    r.before.sp_96f2,
                    r.after_immediate.sp_96f2
                );
            }
            None => tracing::warn!("intimacy[finisher]: add_player_cash_locked(+${usd}) failed; payout dropped"),
        }
    }

    let glow = PENDING_AFTERGLOW_MS.swap(0, Ordering::AcqRel);
    if glow != 0 {
        unsafe { start_afterglow_locked(now_ms, glow) };
    }

    let until = AFTERGLOW_UNTIL_MS.load(Ordering::Acquire);
    if until != 0 && now_ms >= until {
        unsafe { end_afterglow_locked() };
    }
}

unsafe fn start_afterglow_locked(now_ms: u64, duration_ms: u64) {
    let Some(ped) = crate::rva::local_player_ped() else { return };
    let Some((entity_id, hdata)) = (unsafe { crate::rva::ped_health_data_locked(ped) }) else {
        tracing::warn!("intimacy[finisher]: Afterglow skipped (no CHealthData for the player)");
        return;
    };
    let Ok(mut buff) = BUFF.lock() else { return };
    let extending = buff.is_some_and(|b| b.entity_id == entity_id && b.hdata == hdata);
    if !extending {
        let was = unsafe { crate::rva::health_invincible(hdata) };
        if !was && !unsafe { crate::rva::set_health_invincible_locked(hdata, true) } {
            tracing::warn!("intimacy[finisher]: Afterglow skipped (CHealthData::SetInvincible unavailable)");
            return;
        }
        *buff = Some(Buff { entity_id, hdata, we_set: !was });
    }
    AFTERGLOW_UNTIL_MS.store(now_ms.saturating_add(duration_ms), Ordering::Release);
    crate::scene_toast("AFTERGLOW", &format!("Invincible for {} s", duration_ms / 1000), 3.5);
    tracing::info!(
        "intimacy[finisher]: Afterglow {} for {} s (entity {entity_id:#x}, hdata {hdata:#x})",
        if extending { "extended" } else { "started" },
        duration_ms / 1000
    );
}

unsafe fn end_afterglow_locked() {
    AFTERGLOW_UNTIL_MS.store(0, Ordering::Release);
    let Ok(mut buff) = BUFF.lock() else { return };
    let Some(b) = buff.take() else { return };
    if !b.we_set {
        return;
    }
    // Only touch the same health block: after a death, reload or character switch it is gone.
    let same = crate::rva::local_player_ped()
        .and_then(|ped| unsafe { crate::rva::ped_health_data_locked(ped) })
        .is_some_and(|(id, hdata)| id == b.entity_id && hdata == b.hdata);
    if same {
        unsafe { crate::rva::set_health_invincible_locked(b.hdata, false) };
        crate::scene_toast("AFTERGLOW", "Worn off", 2.5);
        tracing::info!("intimacy[finisher]: Afterglow ended");
    } else {
        tracing::info!("intimacy[finisher]: Afterglow ended (player health block changed; left untouched)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finisher_speed_builds_then_settles() {
        assert!((speed_at(0, 1.0) - 1.0).abs() < 1e-6);
        let mid = speed_at(BUILD_MS / 2, 1.0);
        assert!(mid > 1.0 && mid < peak_speed(1.0));
        assert!((speed_at(BUILD_MS - 1, 1.0) - peak_speed(1.0)).abs() < 0.01);
        assert_eq!(speed_at(BUILD_MS, 1.0), CLIMAX_SPEED);
        // Recovery eases from the climax pace down to a crawl, never speeding back up.
        let rec = BUILD_MS + CLIMAX_MS;
        assert!((speed_at(rec, 1.0) - CLIMAX_SPEED).abs() < 1e-6);
        let mut prev = CLIMAX_SPEED;
        for ms in (0..=RECOVERY_MS).step_by(250) {
            let v = speed_at(rec + ms, 1.0);
            assert!(v <= prev + 1e-6 && v >= CRAWL_SPEED - 1e-6, "{ms}: {v}");
            prev = v;
        }
        assert!((speed_at(TOTAL_MS, 1.0) - CRAWL_SPEED).abs() < 1e-6);
        assert!(speed_at(rec + RECOVERY_MS / 2, 1.0) < 0.1, "half way it is already slow");
        assert_eq!(CLIMAX_MS + RECOVERY_MS, 7_000);
        assert_eq!(peak_speed(2.4), 2.5);
        assert_eq!(peak_speed(0.4), 1.6);
    }

    #[test]
    fn payout_scales_with_scene_time_and_respects_tiers() {
        assert_eq!(payout_usd(PayTier::Normal, MIN_REWARD_SCENE_MS - 1, 0), 0);
        assert_eq!(payout_usd(PayTier::Off, FULL_PAY_SCENE_MS, 0), 0);
        let short = payout_usd(PayTier::Normal, MIN_REWARD_SCENE_MS, 500);
        let long = payout_usd(PayTier::Normal, FULL_PAY_SCENE_MS * 3, 500);
        assert_eq!((short, long), (50, 150));
        for j in [0, 250, 999, 12345] {
            let v = payout_usd(PayTier::Small, 120_000, j);
            assert!((15..=90).contains(&v) && v % 5 == 0, "{v}");
            let g = payout_usd(PayTier::Generous, FULL_PAY_SCENE_MS, j);
            assert!((270..=330).contains(&g), "{g}");
        }
    }

    #[test]
    fn finisher_runs_once_and_ends_after_total() {
        cancel();
        set_finishers_enabled(true);
        assert!(begin(1_000, 0x10, 0x20, 1.0));
        assert!(!begin(1_000, 0x10, 0x20, 1.0), "already running");
        assert!(is_running());
        assert!(!tick(1_000 + BUILD_MS / 2, false));
        assert!(tick(1_000 + TOTAL_MS, false));
        assert!(!is_running());
        assert_eq!(speed_override(1_000 + TOTAL_MS), None);
        assert!(begin(50_000, 0x10, 0x20, 1.0));
        assert!(tick(50_001, true), "skip ends at once");
        set_finishers_enabled(false);
        assert!(!begin(60_000, 0x10, 0x20, 1.0));
        set_finishers_enabled(true);
    }
}
