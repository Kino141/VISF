//! Scene finishers and completion rewards.
//!
//! 1. **Finisher:** pressing *End Scene* no longer cuts the scene off. The male partner (always
//!    `actor0`, whether the player is Jason or Lucia) finishes first: the rhythm builds up, he
//!    shakes three times (fast bursts with a grunt each), finishes with a yell, she yells back
//!    (usually happy, sometimes disgusted), and the pair recover, the motion easing down to a
//!    crawl with slow breathing sighs, before the scene ends normally. Pressing *End Scene* again
//!    skips straight to the end. Toggle: `intimacy.finishers`.
//! 2. **Jason's cut:** when the player is Jason and the encounter was free (not a bootycall,
//!    escort job, strip-club VIP or Mandy mission scene, which have their own money flows), a
//!    finished scene credits real Wallet cash through the same `AddItemAutoResolve` path the
//!    escort and club payouts use. Amount grows with scene length. Choice: `intimacy.jason_pay`.
//! 3. **Afterglow:** a finished scene makes the player invincible for a short time
//!    (`CHealthData::SetInvincible`, the writer behind `SET_ENTITY_INVINCIBLE`). It is only cleared
//!    if we set it, so mission or other mods' invincibility is left alone. Choice:
//!    `intimacy.afterglow`.
//! 4. **Relationship:** a finished scene between Jason and Lucia raises the game's Jason/Lucia
//!    relationship score (`relationship_boost` points, through the game's own score setter).
//! 6. **Aftermath (Jason, random encounters):** after a finished Quick Start scene with a random
//!    stranger, everyone nearby panics and runs from him, as if he had fired a gun. See
//!    [`queue_panic`].
//! 5. **Mess:** as he finishes, a short white burst from his hips toward her, then white residue
//!    that stays on her pelvis for `[mess] seconds` (default 60), following her even after the
//!    scene ends. It is the game's own particle effects re-emitted on her pelvis bone (the blood /
//!    bruise decal system only paints red). See [`start_mess`].
//!
//! All numbers (timeline, payouts, Afterglow lengths, relationship points) come from
//! `intimacy-tuning.ini` ([`crate::tuning`]). Rewards need at least `min_scene_seconds` of scene
//! time, so start/stop spam earns nothing.
//! Cash and invincibility run on the script thread under `RVA_NATIVES_LOCK` (`undress::hook_unlock`).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering};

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
    /// Menu labels, with the dollar ranges from `intimacy-tuning.ini`.
    pub fn labels() -> Vec<String> {
        let t = crate::tuning::get();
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

/// How long the Afterglow buff lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Afterglow {
    Off = 0,
    HalfMinute = 1,
    Minute = 2,
    TwoMinutes = 3,
}

fn secs_label(secs: u64) -> String {
    if secs >= 60 && secs.is_multiple_of(60) {
        format!("{} min", secs / 60)
    } else {
        format!("{secs} s")
    }
}

impl Afterglow {
    /// Menu labels, with the lengths from `intimacy-tuning.ini`.
    pub fn labels() -> Vec<String> {
        let t = crate::tuning::get();
        vec![
            "Off".to_owned(),
            format!("Short ({})", secs_label(t.afterglow_short_secs)),
            format!("Medium ({})", secs_label(t.afterglow_medium_secs)),
            format!("Long ({})", secs_label(t.afterglow_long_secs)),
        ]
    }

    fn from_idx(i: usize) -> Self {
        match i {
            0 => Self::Off,
            1 => Self::HalfMinute,
            3 => Self::TwoMinutes,
            _ => Self::Minute,
        }
    }

    fn duration_ms(self, t: &Tuning) -> u64 {
        1000 * match self {
            Self::Off => 0,
            Self::HalfMinute => t.afterglow_short_secs,
            Self::Minute => t.afterglow_medium_secs,
            Self::TwoMinutes => t.afterglow_long_secs,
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
//
// build-up (ramp up) -> shakes (`shake_count` times: the male alone shudders through his hips and
// back for `shake_ms` with a grunt, then a pause; the shared clock stays slow, so she does not) ->
// he finishes (his yell, then hers: happy or, sometimes, disgusted) -> recovery (slows to a
// crawl, breathing sighs) -> scene ends. Every length and speed comes from `intimacy-tuning.ini`
// ([`crate::tuning`]); a running finisher keeps the values it started with.

use crate::audio::{
    CTX_GENERIC_CURSE_HIGH, CTX_GENERIC_SHOCKED, CTX_GET_LOST, CTX_LAUGH_INTIMATE, CTX_SCREAM_PANIC_SHORT,
    CTX_WHIMPER,
};
use crate::math::Vec3;
use crate::tuning::Tuning;

/// Her second sound (the tone: a laugh or a curse) follows her yell by this much.
const FEMALE_TONE_FOLLOW_MS: u64 = 900;

/// Which way her climax yell goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Happy,
    Disgusted,
}

impl Tone {
    /// Her yell, then the follow-up that carries the tone.
    fn female_lines(self) -> ([u32; 3], [u32; 3]) {
        match self {
            Self::Happy => (
                [CTX_SCREAM_PANIC_SHORT, CTX_MOAN_INTIMATE, CTX_SIGH_HIGH],
                [CTX_LAUGH_INTIMATE, CTX_MOAN_INTIMATE, CTX_SIGH_HIGH],
            ),
            Self::Disgusted => (
                [CTX_GENERIC_SHOCKED, CTX_SCREAM_PANIC_SHORT, CTX_WHIMPER],
                [CTX_GENERIC_CURSE_HIGH, CTX_GET_LOST, CTX_SIGH_LOW],
            ),
        }
    }

    /// Picks the tone from `seed` (any `u64`): disgusted with probability `disgusted_chance`.
    pub fn pick(seed: u64, disgusted_chance: f32) -> Self {
        // splitmix64 finaliser so nearby timestamps give unrelated rolls.
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let roll = (z >> 40) as f32 / (1u64 << 24) as f32; // [0, 1)
        if roll < disgusted_chance { Self::Disgusted } else { Self::Happy }
    }
}

#[derive(Clone, Copy, Debug)]
struct Run {
    started_ms: u64,
    base_speed: f32,
    male: usize,
    female: usize,
    tune: Tuning,
    tone: Tone,
    shakes_voiced: u32,
    male_yelled: bool,
    female_yelled: bool,
    female_toned: bool,
    male_breathed: bool,
    female_breathed: bool,
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Peak build-up speed: `build_extra_speed` faster than the current rhythm (at least 1.0x), within
/// the scene's `max_speed`.
fn peak_speed(t: &Tuning, base: f32) -> f32 {
    (base.max(1.0) + t.build_extra_speed).min(t.max_speed.max(base))
}

/// Start of the climax (his yell): after the build-up and the shakes.
fn climax_at(t: &Tuning) -> u64 {
    t.build_ms + t.shakes_total_ms()
}

/// Animation speed `elapsed_ms` into the finisher that started at `base` speed.
fn speed_at(t: &Tuning, elapsed_ms: u64, base: f32) -> f32 {
    if elapsed_ms < t.build_ms {
        let x = elapsed_ms as f32 / t.build_ms as f32;
        // Ease-in so the build-up accelerates toward the shakes.
        return base + (peak_speed(t, base) - base) * x * x;
    }
    let climax = climax_at(t);
    if elapsed_ms < climax {
        // Slow, deep strokes while he shakes; the shaking itself is his tremor, not the clock.
        return t.climax_speed;
    }
    if t.recovery_ms == 0 {
        return t.crawl_speed;
    }
    let x = ((elapsed_ms - climax) as f32 / t.recovery_ms as f32).min(1.0);
    t.crawl_speed + (t.climax_speed - t.crawl_speed) * (1.0 - x).powf(t.recovery_ease)
}

/// After the last shake, the finish itself: one stronger shudder that dies away over this long.
const CLIMAX_SHUDDER_MS: u64 = 900;

/// Male tremor envelope (0..=1) `elapsed_ms` into the finisher: a smooth swell and fade per shake,
/// then a decaying shudder as he finishes, else 0.
fn tremor_at(t: &Tuning, elapsed_ms: u64) -> f32 {
    if elapsed_ms < t.build_ms || t.shake_strength_deg <= 0.0 {
        return 0.0;
    }
    let climax = climax_at(t);
    if elapsed_ms < climax {
        let cycle = (t.shake_ms + t.shake_pause_ms).max(1);
        let into = (elapsed_ms - t.build_ms) % cycle;
        if into >= t.shake_ms {
            return 0.0;
        }
        return (std::f32::consts::PI * into as f32 / t.shake_ms as f32).sin();
    }
    let since = elapsed_ms - climax;
    if since >= CLIMAX_SHUDDER_MS {
        return 0.0;
    }
    1.2 * (-(since as f32) / 260.0).exp()
}

/// The male's tremor `(angle_rad, hz)` while the finisher runs, else `None`.
pub fn male_tremor(now_ms: u64) -> Option<(f32, f32)> {
    if !is_running() {
        return None;
    }
    let run = (*RUN.lock().ok()?)?;
    let env = tremor_at(&run.tune, now_ms.saturating_sub(run.started_ms));
    Some((run.tune.shake_strength_deg.to_radians() * env, run.tune.shake_hz))
}

/// Starts the finisher for the running scene. Returns `false` when disabled or already running.
pub fn begin(now_ms: u64, male: usize, female: usize, base_speed: f32) -> bool {
    begin_with(now_ms, male, female, base_speed, crate::tuning::get())
}

fn begin_with(now_ms: u64, male: usize, female: usize, base_speed: f32, tune: Tuning) -> bool {
    if !finishers_enabled() || male == 0 || female == 0 {
        return false;
    }
    let Ok(mut run) = RUN.lock() else { return false };
    if run.is_some() {
        return false;
    }
    let tone = Tone::pick(now_ms ^ (male as u64).rotate_left(21) ^ female as u64, tune.female_disgusted_chance);
    *run = Some(Run {
        started_ms: now_ms,
        base_speed,
        male,
        female,
        tune,
        tone,
        shakes_voiced: 0,
        male_yelled: false,
        female_yelled: false,
        female_toned: false,
        male_breathed: false,
        female_breathed: false,
    });
    RUNNING.store(true, Ordering::Release);
    tracing::info!(
        "intimacy[finisher]: started (base speed {base_speed:.2}x, {} shake(s), {} ms, her tone {tone:?})",
        tune.shake_count,
        tune.finisher_total_ms()
    );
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
    Some(speed_at(&run.tune, now_ms.saturating_sub(run.started_ms), run.base_speed))
}

/// Advances the finisher: fires the shake grunts, the climax yells and the recovery breaths, and
/// returns `true` once it has finished (the caller then ends the scene). `skip` jumps straight to
/// the end, still voicing the yells.
pub fn tick(now_ms: u64, skip: bool) -> bool {
    if !is_running() {
        return false;
    }
    let Ok(mut guard) = RUN.lock() else { return false };
    let Some(run) = guard.as_mut() else { return false };
    let t = run.tune;
    let total = t.finisher_total_ms();
    let elapsed = if skip { total } else { now_ms.saturating_sub(run.started_ms) };
    let climax = climax_at(&t);

    // One grunt at the start of each shake.
    if !skip {
        let cycle = (t.shake_ms + t.shake_pause_ms).max(1);
        while run.shakes_voiced < t.shake_count && elapsed >= t.build_ms + u64::from(run.shakes_voiced) * cycle {
            run.shakes_voiced += 1;
            crate::audio::request_ambient_speech(run.male, &[CTX_PAIN_LOW, CTX_SIGH_HIGH]);
        }
    }
    if !run.male_yelled && elapsed >= climax {
        run.male_yelled = true;
        crate::audio::request_ambient_speech(run.male, &[CTX_PAIN_MEDIUM, CTX_SCREAM_PANIC_SHORT, CTX_PAIN_LOW]);
        let how = match run.tone {
            Tone::Happy => "she loved it",
            Tone::Disgusted => "she's disgusted",
        };
        crate::scene_toast("INTIMACY", &format!("He finished - {how}"), 3.0);
        start_mess(now_ms, run.male, run.female, &t);
        tracing::info!("intimacy[finisher]: climax (male ped {:#x}, her tone {:?})", run.male, run.tone);
    }
    let (yell, follow) = run.tone.female_lines();
    if !run.female_yelled && elapsed >= climax + t.partner_yell_delay_ms {
        run.female_yelled = true;
        crate::audio::request_ambient_speech(run.female, &yell);
    }
    if !skip && !run.female_toned && elapsed >= climax + t.partner_yell_delay_ms + FEMALE_TONE_FOLLOW_MS {
        run.female_toned = true;
        crate::audio::request_ambient_speech(run.female, &follow);
    }
    if !skip && !run.male_breathed && elapsed >= climax + t.male_breath_ms {
        run.male_breathed = true;
        crate::audio::request_ambient_speech(run.male, &[CTX_SIGH_LOW]);
    }
    if !skip && !run.female_breathed && elapsed >= climax + t.female_breath_ms {
        run.female_breathed = true;
        crate::audio::request_ambient_speech(run.female, &[CTX_SIGH_LOW, CTX_SIGH_HIGH]);
    }
    if elapsed >= total {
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
    /// The pair was Jason (`actor0`) and Lucia (`actor1`): the relationship gets a boost.
    pub jason_and_lucia: bool,
}

/// Scene time from its start stamp (`0` = unknown start, which earns nothing).
pub fn scene_time_ms(started_ms: u64, now_ms: u64) -> u64 {
    if started_ms == 0 { 0 } else { now_ms.saturating_sub(started_ms) }
}

static PENDING_PAY_USD: AtomicU32 = AtomicU32::new(0);
static PENDING_AFTERGLOW_MS: AtomicU64 = AtomicU64::new(0);
static PENDING_RELATIONSHIP: AtomicI32 = AtomicI32::new(0);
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

/// Payout for `scene_ms` of scene time: the tier's minimum at `min_scene_seconds`, rising
/// linearly to its maximum at `full_pay_scene_seconds`, ±10% from `jitter` (any `u64`), rounded to $5.
fn payout_usd(tune: &Tuning, tier: PayTier, scene_ms: u64, jitter: u64) -> u32 {
    let (lo, hi) = tier.range(tune);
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
    let tune = crate::tuning::get();
    if c.scene_ms < tune.min_scene_secs * 1000 {
        tracing::info!(
            "intimacy[finisher]: scene lasted {} s (< {} s) -> no rewards",
            c.scene_ms / 1000,
            tune.min_scene_secs
        );
        return;
    }
    let tier = PayTier::from_idx(pay_tier_idx());
    if c.player_is_jason && !c.paid_or_mission && tier != PayTier::Off {
        let usd = payout_usd(&tune, tier, c.scene_ms, now_ms ^ c.scene_ms.rotate_left(17));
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
    let glow = Afterglow::from_idx(afterglow_idx()).duration_ms(&tune);
    if glow > 0 {
        PENDING_AFTERGLOW_MS.store(glow, Ordering::Release);
    }
    if c.jason_and_lucia && tune.relationship_boost > 0 {
        PENDING_RELATIONSHIP.fetch_add(tune.relationship_boost, Ordering::AcqRel);
        tracing::info!("intimacy[finisher]: queued Jason/Lucia relationship +{}", tune.relationship_boost);
    }
}

// ---------------------------------------------------------------------------------------------
// Mess (white burst + residue that sticks to her)

/// Bursts as he finishes, this far apart.
const MESS_BURST_GAP_MS: u64 = 260;
const MESS_BURSTS: u8 = 3;
/// Give up when the asset has not streamed in by then.
const MESS_ASSET_TIMEOUT_MS: u64 = 6_000;
/// An effect that reports failure this many times in a row is skipped for the next candidate.
const MESS_FX_MAX_FAILS: u8 = 3;

#[derive(Clone, Debug)]
struct Mess {
    male: usize,
    female: usize,
    asset: u32,
    effects: Vec<u32>,
    fx_idx: usize,
    fx_fails: u8,
    /// Every candidate failed: keep using the first one without trusting the result.
    fx_blind: bool,
    fx_logged: bool,
    started_ms: u64,
    asset_requested_ms: u64,
    asset_ready: bool,
    bursts_left: u8,
    next_burst_ms: u64,
    next_residue_ms: u64,
    until_ms: u64,
    burst_scale: f32,
    residue_scale: f32,
    residue_interval_ms: u64,
    jitter: u32,
}

static MESS: Mutex<Option<Mess>> = Mutex::new(None);
static MESS_PENDING: AtomicBool = AtomicBool::new(false);

/// Starts the mess as he finishes (a new one replaces any still running).
fn start_mess(now_ms: u64, male: usize, female: usize, t: &Tuning) {
    if t.mess_seconds == 0 || female == 0 {
        return;
    }
    let effects = t.mess_effects();
    if effects.is_empty() {
        return;
    }
    let mess = Mess {
        male,
        female,
        asset: t.mess_asset(),
        effects,
        fx_idx: 0,
        fx_fails: 0,
        fx_blind: false,
        fx_logged: false,
        started_ms: now_ms,
        asset_requested_ms: 0,
        asset_ready: false,
        bursts_left: MESS_BURSTS,
        next_burst_ms: now_ms,
        next_residue_ms: now_ms + u64::from(MESS_BURSTS) * MESS_BURST_GAP_MS,
        until_ms: now_ms + t.mess_seconds * 1000,
        burst_scale: t.mess_burst_scale,
        residue_scale: t.mess_residue_scale,
        residue_interval_ms: t.mess_residue_interval_ms,
        jitter: (now_ms as u32) | 1,
    };
    if let Ok(mut m) = MESS.lock() {
        *m = Some(mess);
        MESS_PENDING.store(true, Ordering::Release);
        tracing::info!("intimacy[mess]: started ({} s on her)", t.mess_seconds);
    }
}

/// Euler degrees `(pitch, roll, yaw)` that point an effect's +Y along `dir`.
fn aim_rot_deg(dir: Vec3) -> Vec3 {
    let horiz = (dir.x * dir.x + dir.y * dir.y).sqrt();
    if horiz < 1e-4 && dir.z.abs() < 1e-4 {
        return Vec3::ZERO;
    }
    let yaw = (-dir.x).atan2(dir.y).to_degrees();
    let pitch = dir.z.atan2(horiz).to_degrees();
    Vec3::new(pitch, 0.0, yaw)
}

/// Spawns the current candidate effect; on repeated failure moves to the next one.
unsafe fn mess_emit(m: &mut Mess, pos: Vec3, rot: Vec3, scale: f32) {
    let fx = m.effects[m.fx_idx];
    let Some(ok) = (unsafe { crate::rva::spawn_ptfx_at_coord_checked_locked(m.asset, fx, pos, rot, scale) }) else {
        return;
    };
    if ok || m.fx_blind {
        m.fx_fails = 0;
        if !m.fx_logged {
            m.fx_logged = true;
            tracing::info!(
                "intimacy[mess]: effect #{} ({fx:#010x}) {}",
                m.fx_idx + 1,
                if ok { "spawned" } else { "in use (unconfirmed)" }
            );
        }
        return;
    }
    m.fx_fails += 1;
    if m.fx_fails < MESS_FX_MAX_FAILS {
        return;
    }
    tracing::warn!("intimacy[mess]: effect #{} ({fx:#010x}) did not spawn; trying the next one", m.fx_idx + 1);
    m.fx_fails = 0;
    m.fx_idx += 1;
    if m.fx_idx >= m.effects.len() {
        tracing::warn!(
            "intimacy[mess]: none of the {} effects confirmed; using the first anyway (set [mess] effects in intimacy-tuning.ini)",
            m.effects.len()
        );
        m.fx_idx = 0;
        m.fx_blind = true;
    }
}

/// Runs the mess: streams the asset, fires the bursts, keeps the residue on her.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn pump_mess_locked(now_ms: u64) {
    let Ok(mut guard) = MESS.lock() else { return };
    let Some(m) = guard.as_mut() else {
        MESS_PENDING.store(false, Ordering::Release);
        return;
    };
    if now_ms >= m.until_ms || !crate::rva::is_ped_live(m.female) {
        tracing::info!("intimacy[mess]: ended");
        *guard = None;
        MESS_PENDING.store(false, Ordering::Release);
        return;
    }
    if !m.asset_ready {
        if unsafe { crate::rva::has_named_ptfx_asset_loaded_locked(m.asset) } {
            m.asset_ready = true;
        } else {
            if now_ms.saturating_sub(m.started_ms) >= MESS_ASSET_TIMEOUT_MS {
                tracing::warn!("intimacy[mess]: PTFX asset {:#010x} never loaded; no mess", m.asset);
                *guard = None;
                MESS_PENDING.store(false, Ordering::Release);
                return;
            }
            if m.asset_requested_ms == 0 || now_ms.saturating_sub(m.asset_requested_ms) >= 1_000 {
                m.asset_requested_ms = now_ms;
                unsafe { crate::rva::request_named_ptfx_asset_locked(m.asset) };
            }
            return;
        }
    }
    let pelvis = crate::math::joaat32("SKEL_Pelvis");
    let Some(her) = crate::rva::entity_bone_world_pos(m.female, pelvis) else { return };
    if m.bursts_left > 0 && now_ms >= m.next_burst_ms {
        m.bursts_left -= 1;
        m.next_burst_ms = now_ms + MESS_BURST_GAP_MS;
        let his = crate::rva::entity_bone_world_pos(m.male, pelvis).unwrap_or(her);
        let dir = her.sub(his);
        let from = his.add(dir.scale(0.35));
        unsafe { mess_emit(m, from, aim_rot_deg(dir), m.burst_scale) };
    }
    if now_ms >= m.next_residue_ms {
        m.next_residue_ms = now_ms + m.residue_interval_ms;
        // Small wander around her pelvis so it reads as a patch, not a point.
        m.jitter ^= m.jitter << 13;
        m.jitter ^= m.jitter >> 17;
        m.jitter ^= m.jitter << 5;
        let jx = ((m.jitter & 0xFF) as f32 / 255.0 - 0.5) * 0.08;
        let jy = (((m.jitter >> 8) & 0xFF) as f32 / 255.0 - 0.5) * 0.08;
        let at = Vec3::new(her.x + jx, her.y + jy, her.z + 0.02);
        unsafe { mess_emit(m, at, Vec3::new(-90.0, 0.0, 0.0), m.residue_scale) };
    }
}

// ---------------------------------------------------------------------------------------------
// Aftermath of a random encounter

/// The stranger picked by Quick Start for the current scene (`0` = not a random encounter).
static RANDOM_PARTNER: AtomicUsize = AtomicUsize::new(0);
/// `now_ms` at which the bystanders panic (`0` = nothing queued).
static PANIC_AT_MS: AtomicU64 = AtomicU64::new(0);
/// Most peds sent running in one panic.
const PANIC_MAX_PEDS: usize = 24;
/// Panic starts this long after the scene ends, once outfits and controls are restored.
const PANIC_DELAY_MS: u64 = 900;

/// Quick Start chose `ped`, a random stranger, as the partner.
pub fn mark_random_partner(ped: usize) {
    RANDOM_PARTNER.store(ped, Ordering::Release);
}

/// Takes (and clears) the random partner of the scene that just ended.
pub fn take_random_partner() -> usize {
    RANDOM_PARTNER.swap(0, Ordering::AcqRel)
}

/// Queues the bystander panic after Jason finishes with a random stranger.
pub fn queue_panic(now_ms: u64) {
    if crate::tuning::get().panic_radius_m <= 0.0 {
        return;
    }
    PANIC_AT_MS.store(now_ms + PANIC_DELAY_MS, Ordering::Release);
    tracing::info!("intimacy[aftermath]: bystander panic queued");
}

/// Where a ped at `pos` runs to: `dist` metres straight away from `from` (a fixed spread when
/// standing on top of it).
fn flee_target(pos: Vec3, from: Vec3, dist: f32, spread: u32) -> Vec3 {
    let mut dx = pos.x - from.x;
    let mut dy = pos.y - from.y;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.5 {
        let a = (spread % 360) as f32 * std::f32::consts::PI / 180.0;
        (dx, dy) = (a.cos(), a.sin());
    } else {
        (dx, dy) = (dx / len, dy / len);
    }
    Vec3::new(pos.x + dx * dist, pos.y + dy * dist, pos.z)
}

/// Sends everyone near the player running away from him.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn run_panic_locked() {
    let tune = crate::tuning::get();
    let Some(player) = crate::rva::local_player_ped() else { return };
    let Some(ppos) = crate::rva::entity_world_pos(player) else { return };
    let mut peds = Vec::new();
    crate::rva::for_each_live_ped(player, |ped, pos, _| {
        if pos.dist(ppos) <= tune.panic_radius_m
            && !crate::rva::is_ped_dead_or_dying(ped)
            && crate::rva::ped_current_vehicle(ped).is_none()
            && !crate::rva::is_jason_ped(ped)
            && !crate::rva::is_lucia_ped(ped)
        {
            peds.push((ped, pos));
        }
    });
    peds.sort_by(|a, b| a.1.dist(ppos).total_cmp(&b.1.dist(ppos)));
    peds.truncate(PANIC_MAX_PEDS);
    let mut sent = 0;
    for (i, &(ped, pos)) in peds.iter().enumerate() {
        let to = flee_target(pos, ppos, tune.panic_flee_m, (i as u32).wrapping_mul(137));
        unsafe {
            let _ = crate::rva::set_ped_blocking_non_temp_events_locked(ped, false);
            let _ = crate::rva::clear_ped_tasks_real_locked(ped);
            if crate::rva::task_follow_nav_mesh_to_coord_locked(ped, to, 3.0, 20_000, 2.0, crate::rva::DEFAULT_NAVMESH_FINAL_HEADING) {
                sent += 1;
            }
        }
    }
    if sent > 0 {
        crate::scene_toast("PANIC", &format!("{sent} bystander(s) ran"), 3.0);
    }
    tracing::info!("intimacy[aftermath]: {sent} of {} ped(s) within {} m sent running", peds.len(), tune.panic_radius_m);
}

/// Script-thread work is pending: a payout, a relationship boost, a new Afterglow, or an Afterglow
/// to expire.
pub fn has_script_work() -> bool {
    let panic_at = PANIC_AT_MS.load(Ordering::Acquire);
    if panic_at != 0 && crate::now_ms() >= panic_at {
        return true;
    }
    if PENDING_PAY_USD.load(Ordering::Acquire) != 0
        || PENDING_AFTERGLOW_MS.load(Ordering::Acquire) != 0
        || PENDING_RELATIONSHIP.load(Ordering::Acquire) != 0
        || MESS_PENDING.load(Ordering::Acquire)
    {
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

    if MESS_PENDING.load(Ordering::Acquire) {
        unsafe { pump_mess_locked(now_ms) };
    }

    let panic_at = PANIC_AT_MS.load(Ordering::Acquire);
    if panic_at != 0 && now_ms >= panic_at && PANIC_AT_MS.compare_exchange(panic_at, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        unsafe { run_panic_locked() };
    }

    let points = PENDING_RELATIONSHIP.swap(0, Ordering::AcqRel);
    if points != 0 {
        match unsafe { crate::rva::boost_relationship_locked(points) } {
            Some((before, after)) if after > before => {
                crate::scene_toast("RELATIONSHIP", &format!("Jason & Lucia +{} ({after})", after - before), 3.5);
                tracing::info!("intimacy[finisher]: relationship {before} -> {after}");
            }
            Some((before, _)) => tracing::info!("intimacy[finisher]: relationship already at its cap ({before})"),
            None => tracing::warn!("intimacy[finisher]: relationship boost +{points} unavailable; dropped"),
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
    fn flee_target_points_away_from_the_player() {
        let t = flee_target(Vec3::new(3.0, 4.0, 1.0), Vec3::ZERO, 40.0, 0);
        assert!((t.x - 27.0).abs() < 1e-3 && (t.y - 36.0).abs() < 1e-3 && t.z == 1.0);
        // On top of the player: still runs somewhere, the full distance.
        let t = flee_target(Vec3::ZERO, Vec3::ZERO, 40.0, 90);
        assert!((t.x.hypot(t.y) - 40.0).abs() < 1e-3);
    }

    const D: Tuning = Tuning::DEFAULT;

    #[test]
    fn finisher_speed_builds_shakes_then_crawls() {
        let t = D;
        assert!((speed_at(&t, 0, 1.0) - 1.0).abs() < 1e-6);
        let mid = speed_at(&t, t.build_ms / 2, 1.0);
        assert!(mid > 1.0 && mid < peak_speed(&t, 1.0));
        assert!((speed_at(&t, t.build_ms - 1, 1.0) - peak_speed(&t, 1.0)).abs() < 0.01);
        // Three shakes: the shared clock stays at the slow climax pace (she does not shake); only
        // his tremor swells and fades per shake.
        let cycle = t.shake_ms + t.shake_pause_ms;
        assert_eq!(tremor_at(&t, t.build_ms - 1), 0.0);
        for k in 0..u64::from(t.shake_count) {
            let s0 = t.build_ms + k * cycle;
            assert_eq!(speed_at(&t, s0, 1.0), t.climax_speed, "shake {k}");
            assert_eq!(speed_at(&t, s0 + t.shake_ms, 1.0), t.climax_speed, "pause {k}");
            assert!(tremor_at(&t, s0 + t.shake_ms / 2) > 0.99, "peak of shake {k}");
            assert_eq!(tremor_at(&t, s0 + t.shake_ms + 10), 0.0, "pause {k} is still");
        }
        // The finish: a strong shudder that dies away.
        let c = climax_at(&t);
        assert!(tremor_at(&t, c) > 1.0);
        assert!(tremor_at(&t, c + 500) < tremor_at(&t, c + 100));
        assert_eq!(tremor_at(&t, c + CLIMAX_SHUDDER_MS), 0.0);
        assert_eq!(tremor_at(&Tuning { shake_strength_deg: 0.0, ..t }, t.build_ms + 100), 0.0);
        // Recovery eases from the climax pace down to a crawl, never speeding back up.
        let rec = climax_at(&t);
        assert_eq!(rec, t.build_ms + 3 * cycle);
        assert!((speed_at(&t, rec, 1.0) - t.climax_speed).abs() < 1e-6);
        let mut prev = t.climax_speed;
        for ms in (0..=t.recovery_ms).step_by(250) {
            let v = speed_at(&t, rec + ms, 1.0);
            assert!(v <= prev + 1e-6 && v >= t.crawl_speed - 1e-6, "{ms}: {v}");
            prev = v;
        }
        assert!((speed_at(&t, t.finisher_total_ms(), 1.0) - t.crawl_speed).abs() < 1e-6);
        assert!(speed_at(&t, rec + t.recovery_ms / 2, 1.0) < 0.1, "half way it is already slow");
        assert_eq!(peak_speed(&t, 2.4), 2.5);
        assert_eq!(peak_speed(&t, 0.4), 1.6);
    }

    #[test]
    fn no_shakes_goes_straight_to_recovery() {
        let t = Tuning { shake_count: 0, ..D };
        assert_eq!(climax_at(&t), t.build_ms);
        assert!((speed_at(&t, t.build_ms, 1.0) - t.climax_speed).abs() < 1e-6);
    }

    #[test]
    fn tone_follows_the_disgusted_chance() {
        let n = 4_000u64;
        let disgusted = (0..n).filter(|&s| Tone::pick(s * 7919, 0.3) == Tone::Disgusted).count() as f32 / n as f32;
        assert!((0.25..0.35).contains(&disgusted), "{disgusted}");
        assert!((0..500).all(|s| Tone::pick(s, 0.0) == Tone::Happy));
        assert!((0..500).all(|s| Tone::pick(s, 1.0) == Tone::Disgusted));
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
    fn mess_aims_along_the_direction() {
        let r = aim_rot_deg(Vec3::new(0.0, 1.0, 0.0));
        assert!(r.x.abs() < 1e-4 && r.z.abs() < 1e-4);
        let r = aim_rot_deg(Vec3::new(1.0, 0.0, 0.0));
        assert!((r.z + 90.0).abs() < 1e-3, "east is heading -90");
        let r = aim_rot_deg(Vec3::new(0.0, 1.0, 1.0));
        assert!((r.x - 45.0).abs() < 1e-3);
        assert_eq!(aim_rot_deg(Vec3::ZERO), Vec3::ZERO);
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
    fn labels_show_the_tuned_values() {
        assert_eq!(secs_label(30), "30 s");
        assert_eq!(secs_label(120), "2 min");
        assert_eq!(PayTier::labels().len(), 4);
        assert_eq!(Afterglow::labels().len(), 4);
    }

    #[test]
    fn finisher_runs_once_and_ends_after_total() {
        cancel();
        set_finishers_enabled(true);
        assert!(begin_with(1_000, 0x10, 0x20, 1.0, D));
        assert!(!begin_with(1_000, 0x10, 0x20, 1.0, D), "already running");
        assert!(is_running());
        assert!(!tick(1_000 + D.build_ms / 2, false));
        assert!(!tick(1_000 + climax_at(&D), false), "climax is not the end");
        assert!(tick(1_000 + D.finisher_total_ms(), false));
        assert!(!is_running());
        assert_eq!(speed_override(1_000 + D.finisher_total_ms()), None);
        assert!(begin_with(50_000, 0x10, 0x20, 1.0, D));
        assert!(tick(50_001, true), "skip ends at once");
        set_finishers_enabled(false);
        assert!(!begin_with(60_000, 0x10, 0x20, 1.0, D));
        set_finishers_enabled(true);
    }
}
