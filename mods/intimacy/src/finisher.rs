//! Scene finishers and completion rewards.
//!
//! 1. **Finisher:** pressing *End Scene* no longer cuts the scene off. The male partner (always
//!    `actor0`, whether the player is Jason or Lucia) finishes first: the rhythm builds up, he
//!    shakes three times (fast bursts with a grunt each), finishes with a yell, she yells back
//!    (usually happy, sometimes disgusted), and the pair recover, the motion easing down to a
//!    crawl with slow breathing sighs, before the scene ends normally. Pressing *End Scene* again
//!    skips straight to the end. Toggle: `intimacy.finishers`.
//! 2. **Money after a finished scene** ([`scene_money`], all ranges in `intimacy-tuning.ini`, each
//!    growing with scene length, through the same Wallet calls the escort and club payouts use):
//!    - **Jason pays** (`[jason_pays]`): Pester dates, flirt pickups and Mandy. Fappages escorts
//!      already charge their ad rate; scenes with Lucia are free.
//!    - **Quick Start** (`[quick_start]`, [`mark_quick_start`]): an encounter started with the Quick
//!      Start hotkey with anyone else pays the player a small amount, Jason or Lucia.
//!      With `[jason_pays] enabled = 0`, free encounters pay *him* instead (**Jason's Cut**,
//!      `intimacy.jason_pay` tiers), as before.
//!    - **Lucia earns** (`[lucia_earns]`) from every Pester date and Fappages man.
//!    - **Arranged scenes** (`[arrange]`, [`mark_arranged`]): Jason is paid for giving Lucia to a
//!      client; Lucia is paid for offering a woman to Jason.
//!    - Escort jobs, strip-club VIP and Mandy mission scenes keep their own money flows.
//! 3. **Afterglow:** a finished scene makes the player invincible for a short time
//!    (`CHealthData::SetInvincible`, the writer behind `SET_ENTITY_INVINCIBLE`). It is only cleared
//!    if we set it, so mission or other mods' invincibility is left alone. Choice:
//!    `intimacy.afterglow`.
//! 4. **Relationship:** a finished scene between Jason and Lucia raises the game's Jason/Lucia
//!    relationship score (`relationship_boost` points, through the game's own score setter).
//! 6. **Aftermath (Jason, random encounters):** after a finished Quick Start scene with a random
//!    stranger, everyone nearby panics and runs from him, as if he had fired a gun. See
//!    [`queue_panic`].
//! 5. **Mess:** as he finishes, a short white burst from his hips toward her, then for `[mess]
//!    seconds` (default 60) slow white drops that cling to her pelvis, run down and fall off
//!    (`style = drip`), following her even after the scene ends; `style = spray` keeps the old
//!    re-sprayed patch. Only one-shot particle spawns at a point are available (the blood / bruise
//!    decal system only paints red), so a drop is one tiny liquid particle re-emitted lower and
//!    lower. See [`start_mess`] and [`drop_offset`].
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
    /// Ambient NPC scene (`npc_sex.rs`): no toasts, the player isn't in it.
    quiet: bool,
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
    begin_with(now_ms, male, female, base_speed, crate::tuning::get(), false)
}

/// The same finisher for an ambient NPC scene (`npc_sex.rs`): every beat, yell and the mess, but
/// no toasts.
pub fn begin_quiet(now_ms: u64, male: usize, female: usize, base_speed: f32) -> bool {
    begin_with(now_ms, male, female, base_speed, crate::tuning::get(), true)
}

fn begin_with(now_ms: u64, male: usize, female: usize, base_speed: f32, tune: Tuning, quiet: bool) -> bool {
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
        quiet,
    });
    RUNNING.store(true, Ordering::Release);
    tracing::info!(
        "intimacy[finisher]: started{} (base speed {base_speed:.2}x, {} shake(s), {} ms, her tone {tone:?})",
        if quiet { " for an NPC pair" } else { "" },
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
        if crate::audio::ped_is_jason(run.male) {
            crate::sounds::fire(crate::sounds::Event::ClimaxMale);
        }
        let how = match run.tone {
            Tone::Happy => "she loved it",
            Tone::Disgusted => "she's disgusted",
        };
        if !run.quiet {
            crate::scene_toast("INTIMACY", &format!("He finished - {how}"), 3.0);
        }
        start_mess(now_ms, run.female, &t);
        tracing::info!("intimacy[finisher]: climax (male ped {:#x}, her tone {:?})", run.male, run.tone);
    }
    let (yell, follow) = run.tone.female_lines();
    // Her mouth on him (oral stage): her answer, its follow-up and her breath stay silent.
    let her_mouth_busy = crate::audio::ped_mouth_busy(run.female);
    if !run.female_yelled && elapsed >= climax + t.partner_yell_delay_ms {
        run.female_yelled = true;
        if her_mouth_busy {
            tracing::info!("intimacy[finisher]: her answer skipped (mouth busy on an oral stage)");
        } else {
            crate::audio::request_ambient_speech(run.female, &yell);
            if crate::audio::ped_is_lucia(run.female) {
                crate::sounds::fire(crate::sounds::Event::ClimaxFemale);
            }
        }
    }
    if !skip && !run.female_toned && elapsed >= climax + t.partner_yell_delay_ms + FEMALE_TONE_FOLLOW_MS {
        run.female_toned = true;
        if !her_mouth_busy {
            crate::audio::request_ambient_speech(run.female, &follow);
        }
    }
    if !skip && !run.male_breathed && elapsed >= climax + t.male_breath_ms {
        run.male_breathed = true;
        crate::audio::request_ambient_speech(run.male, &[CTX_SIGH_LOW]);
    }
    if !skip && !run.female_breathed && elapsed >= climax + t.female_breath_ms {
        run.female_breathed = true;
        if !her_mouth_busy {
            crate::audio::request_ambient_speech(run.female, &[CTX_SIGH_LOW, CTX_SIGH_HIGH]);
        }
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
    if let Some(kind) = c.arranged {
        return match kind {
            ArrangeKind::JasonGivesLucia => earn(t.arrange_lucia_pay, "LUCIA'S CLIENT PAID"),
            ArrangeKind::LuciaOffersGirl => earn(t.arrange_girl_pay, "JASON'S GIRL PAID"),
        };
    }
    if c.jason_and_lucia {
        return Money::None;
    }
    // A man asked a nude Lucia and she said yes: he pays her (`[npc_sex] lucia_pay_*`).
    if c.npc_asked && !c.player_is_jason {
        return earn(t.npc_sex_lucia_pay, "HE PAID LUCIA");
    }
    // Quick Start with anyone who has no money flow of their own: a small take for the player.
    if c.quick_start && c.companion.is_none() && !c.paid_or_mission {
        return if c.player_is_jason {
            earn(t.quick_jason_pay, "JASON'S TIP")
        } else {
            earn(t.quick_lucia_pay, "LUCIA'S TIP")
        };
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
    match scene_money(&tune, tier, &c, now_ms ^ c.scene_ms.rotate_left(17)) {
        Money::Earn(usd, title) => {
            if let Ok(mut t) = PENDING_PAY_TITLE.lock() {
                *t = title;
            }
            PENDING_PAY_USD.fetch_add(usd, Ordering::AcqRel);
            tracing::info!("intimacy[finisher]: queued +${usd} ({title}, {} s scene)", c.scene_ms / 1000);
        }
        Money::Pay(usd) => {
            PENDING_CHARGE_USD.fetch_add(usd, Ordering::AcqRel);
            tracing::info!("intimacy[finisher]: queued -${usd} (Jason pays her, {} s scene)", c.scene_ms / 1000);
        }
        Money::None => tracing::info!("intimacy[finisher]: no money for this scene ({c:?})"),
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
// Mess (white patch stuck on her, drops running off it)

/// Give up when the asset has not streamed in by then.
const MESS_ASSET_TIMEOUT_MS: u64 = 6_000;
/// An effect that reports failure this many times in a row is skipped for the next candidate.
const MESS_FX_MAX_FAILS: u8 = 3;

#[derive(Clone, Debug)]
struct Mess {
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
    next_residue_ms: u64,
    until_ms: u64,
    residue_scale: f32,
    residue_interval_ms: u64,
    jitter: u32,
    drip: bool,
    drip_scale: f32,
    drip_interval_ms: u64,
    drip_fall_m: f32,
    drip_hang_ms: u64,
    next_drip_ms: u64,
    drops: Vec<Drop>,
    /// He finished in her mouth (oral stage): the mess goes on her face, else between her legs.
    oral: bool,
    /// Particle tint (`[mess] color_*`, red < 0 = off) and opacity (`[mess] alpha`, < 0 = off).
    tint: [f32; 3],
    alpha: f32,
    /// Where he finished on her, in world space at the climax (`true` = her mouth).
    spot_at_climax: Option<(Vec3, bool)>,
    /// That spot in her body frame, worked out on the first pump.
    spot_local: Option<(Vec3, bool)>,
    spot_resolved: bool,
    stick_scale: f32,
    stick_interval_ms: u64,
    next_stick_ms: u64,
    /// Her bone the patch is attached to, and the point on it (bone space): see [`mess_anchor`].
    anchor: (u32, Vec3),
}

/// Where the patch sticks: her chin on an oral stage, her anus on an anal stage, else her vagina
/// (the verified `fr1` points in `SKEL_Pelvis` space that the scene's penetration aim uses).
fn mess_anchor(oral: bool, anal: bool) -> (u32, Vec3, &'static str) {
    use crate::skeleton::{BM_CHIN_TAG, FR1_ANAL_IN_PELVIS, FR1_VAGINA_IN_PELVIS, SKEL_PELVIS_TAG};
    if oral {
        (BM_CHIN_TAG, Vec3::ZERO, "face")
    } else if anal {
        (SKEL_PELVIS_TAG, FR1_ANAL_IN_PELVIS, "anus")
    } else {
        (SKEL_PELVIS_TAG, FR1_VAGINA_IN_PELVIS, "vagina")
    }
}

/// An orthonormal frame on her body built from three bone positions, so a point fixed on her skin
/// can be followed with nothing but `GetEntityBonePosition` (which works during the scene and after
/// it). Pelvic: pelvis, spine (up), thighs (side). Oral: head, neck (up), collarbones (side).
#[derive(Clone, Copy, Debug, PartialEq)]
struct BodyFrame {
    origin: Vec3,
    x: Vec3,
    y: Vec3,
    z: Vec3,
}

impl BodyFrame {
    /// From an origin, a rough up vector and a rough side vector (`None` if degenerate).
    fn from_axes(origin: Vec3, up: Vec3, side: Vec3) -> Option<Self> {
        if side.len_sq() < 1e-6 || up.len_sq() < 1e-6 {
            return None;
        }
        let x = side.normalize();
        let z = up.sub(x.scale(up.dot(x)));
        if z.len_sq() < 1e-6 {
            return None;
        }
        let z = z.normalize();
        let y = z.cross(x);
        Some(Self { origin, x, y, z })
    }

    fn of(ped: usize, oral: bool) -> Option<Self> {
        let b = |n: &str| crate::rva::entity_bone_world_pos(ped, crate::math::joaat32(n));
        if oral {
            let head = b("SKEL_Head")?;
            Self::from_axes(head, head.sub(b("SKEL_Neck0")?), b("SKEL_R_Clavicle")?.sub(b("SKEL_L_Clavicle")?))
        } else {
            let pelvis = b("SKEL_Pelvis")?;
            Self::from_axes(pelvis, b("SKEL_Spine2")?.sub(pelvis), b("SKEL_R_Thigh")?.sub(b("SKEL_L_Thigh")?))
        }
    }

    fn to_local(&self, w: Vec3) -> Vec3 {
        let d = w.sub(self.origin);
        Vec3::new(d.dot(self.x), d.dot(self.y), d.dot(self.z))
    }

    fn to_world(&self, l: Vec3) -> Vec3 {
        self.origin.add(self.x.scale(l.x)).add(self.y.scale(l.y)).add(self.z.scale(l.z))
    }
}

/// Farthest a captured spot may sit from its frame origin (else it was not on her).
const SPOT_MAX_DIST_M: f32 = 0.45;
/// `FB_Jaw` bone tag (same verified value as `skeleton.rs`).
const FB_JAW_TAG: u32 = 0x067C_5ECA;

/// Her mouth (jaw bone) on oral stages, else her vulva: halfway between her hip joints (the thigh
/// bones' origins), which sits on the body's midline at the crotch.
fn fallback_spot(female: usize, oral: bool) -> Option<Vec3> {
    if oral {
        return crate::rva::entity_bone_world_pos(female, FB_JAW_TAG);
    }
    let b = |n: &str| crate::rva::entity_bone_world_pos(female, crate::math::joaat32(n));
    Some(midpoint(b("SKEL_L_Thigh")?, b("SKEL_R_Thigh")?))
}

fn midpoint(a: Vec3, b: Vec3) -> Vec3 {
    a.add(b).scale(0.5)
}

/// One falling drop: where it formed (world) and when.
#[derive(Clone, Copy, Debug)]
struct Drop {
    at: Vec3,
    born_ms: u64,
    next_emit_ms: u64,
}

/// Most drops in the air at once.
const MAX_DROPS: usize = 3;
/// A drop is re-drawn this often while it clings and falls.
const DROP_EMIT_EVERY_MS: u64 = 45;
/// Fall acceleration of a drop (m/s^2): well below gravity, so it slides off thick and slow.
const DROP_ACCEL: f32 = 2.6;

/// How far below where it formed a drop is `age_ms` after forming: it clings for `hang_ms`
/// (sagging 1 cm), then accelerates down. `None` once it has fallen `fall_m` (gone).
fn drop_offset(age_ms: u64, hang_ms: u64, fall_m: f32) -> Option<f32> {
    if age_ms < hang_ms {
        return Some(0.01 * age_ms as f32 / hang_ms.max(1) as f32);
    }
    let t = (age_ms - hang_ms) as f32 / 1000.0;
    let d = 0.01 + 0.5 * DROP_ACCEL * t * t;
    (d < fall_m).then_some(d)
}

static MESS: Mutex<Option<Mess>> = Mutex::new(None);
static MESS_PENDING: AtomicBool = AtomicBool::new(false);

/// Starts the mess as he finishes (a new one replaces any still running).
fn start_mess(now_ms: u64, female: usize, t: &Tuning) {
    if t.mess_seconds == 0 || female == 0 {
        return;
    }
    let effects = t.mess_effects();
    if effects.is_empty() {
        return;
    }
    // Oral when her mouth is on him this stage (blowjob, 69) or the penis is at her mouth.
    let contact = crate::skeleton::contact_point_world();
    let oral = crate::audio::ped_mouth_busy(female) || contact.is_some_and(|(_, mouth)| mouth);
    let (bone, offset, place) = mess_anchor(oral, crate::skeleton::is_anal_stage());
    let mess = Mess {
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
        next_residue_ms: now_ms,
        until_ms: now_ms + t.mess_seconds * 1000,
        residue_scale: t.mess_residue_scale,
        residue_interval_ms: t.mess_residue_interval_ms,
        jitter: (now_ms as u32) | 1,
        drip: t.mess_drip,
        drip_scale: t.drip_scale,
        drip_interval_ms: t.drip_interval_ms,
        drip_fall_m: t.drip_fall_m,
        drip_hang_ms: t.drip_hang_ms,
        // First drop once the patch has formed.
        next_drip_ms: now_ms + 600,
        drops: Vec::new(),
        oral,
        tint: t.mess_color,
        alpha: t.mess_alpha,
        // Only a contact point of the same kind (mouth on an oral stage, else her entrance).
        spot_at_climax: contact.filter(|&(_, mouth)| mouth == oral),
        spot_local: None,
        spot_resolved: false,
        stick_scale: t.stick_scale,
        stick_interval_ms: t.stick_interval_ms,
        next_stick_ms: now_ms,
        anchor: (bone, offset),
    };
    if let Ok(mut m) = MESS.lock() {
        *m = Some(mess);
        MESS_PENDING.store(true, Ordering::Release);
        tracing::info!(
            "intimacy[mess]: started ({} s, stuck on her {place})",
            t.mess_seconds
        );
    }
}

/// Spawns one particle attached to her anchor bone, `jitter` metres off the point (bone space), so
/// it moves with her. Falls back to the world position `her` if the bone cannot be used.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn mess_emit_on_her(m: &mut Mess, jitter: Vec3, scale: f32, her: Option<Vec3>) {
    let fx = m.effects[m.fx_idx];
    let (bone, at) = m.anchor;
    unsafe { crate::rva::set_next_ptfx_tint_locked(m.tint, m.alpha) };
    // SAFETY: forwarded; `m.female` was checked live this pump.
    if unsafe { crate::rva::spawn_ptfx_on_entity_bone_locked(m.asset, fx, m.female, bone, at.add(jitter), Vec3::ZERO, scale) } {
        return;
    }
    if let Some(her) = her {
        unsafe { mess_emit(m, her.add(jitter), Vec3::new(-90.0, 0.0, 0.0), scale) };
    }
}

/// Spawns the current candidate effect; on repeated failure moves to the next one.
unsafe fn mess_emit(m: &mut Mess, pos: Vec3, rot: Vec3, scale: f32) {
    let fx = m.effects[m.fx_idx];
    // The game resets the tint after every spawn, so it is set again for each one.
    unsafe { crate::rva::set_next_ptfx_tint_locked(m.tint, m.alpha) };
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
    if !m.spot_resolved {
        m.spot_resolved = true;
        let oral = m.oral;
        let in_frame = |w: Vec3| {
            let l = BodyFrame::of(m.female, oral)?.to_local(w);
            (l.len_sq() <= SPOT_MAX_DIST_M * SPOT_MAX_DIST_M).then_some((l, oral))
        };
        // Where he was on her; else her mouth (jaw) or her vulva (between the hip joints).
        let from_contact = m.spot_at_climax.and_then(|(w, _)| in_frame(w));
        m.spot_local = from_contact.or_else(|| fallback_spot(m.female, oral).and_then(in_frame));
        tracing::info!(
            "intimacy[mess]: on her {}",
            match (m.spot_local, from_contact.is_some()) {
                (Some((l, true)), c) => format!("face ({}, head frame {:.3},{:.3},{:.3})", if c { "his contact" } else { "jaw" }, l.x, l.y, l.z),
                (Some((l, false)), c) => format!("vaginal area ({}, pelvis frame {:.3},{:.3},{:.3})", if c { "his contact" } else { "between her hips" }, l.x, l.y, l.z),
                (None, _) => "- no spot found (bones unreadable); nothing shown".to_owned(),
            }
        );
    }
    // The spot on her body in world space (for the falling drops and the fallback).
    let her = m.spot_local.and_then(|(l, oral)| BodyFrame::of(m.female, oral).map(|f| f.to_world(l)));
    if m.drip {
        if m.stick_interval_ms != 0 && now_ms >= m.next_stick_ms {
            m.next_stick_ms = now_ms + m.stick_interval_ms;
            let j = next_jitter(m);
            let jx = ((j & 0xFF) as f32 / 255.0 - 0.5) * 0.02;
            let jy = (((j >> 8) & 0xFF) as f32 / 255.0 - 0.5) * 0.02;
            let scale = m.stick_scale;
            unsafe { mess_emit_on_her(m, Vec3::new(jx, jy, 0.0), scale, her) };
        }
        if let Some(her) = her {
            unsafe { pump_drips(m, now_ms, her) };
        }
        return;
    }
    if now_ms >= m.next_residue_ms {
        m.next_residue_ms = now_ms + m.residue_interval_ms;
        // Small wander around her pelvis so it reads as a patch, not a point.
        m.jitter ^= m.jitter << 13;
        m.jitter ^= m.jitter >> 17;
        m.jitter ^= m.jitter << 5;
        // Tighter on her face than between her legs.
        let spread = if m.oral { 0.04 } else { 0.08 };
        let jx = ((m.jitter & 0xFF) as f32 / 255.0 - 0.5) * spread;
        let jy = (((m.jitter >> 8) & 0xFF) as f32 / 255.0 - 0.5) * spread;
        let scale = m.residue_scale;
        unsafe { mess_emit_on_her(m, Vec3::new(jx, jy, 0.0), scale, her) };
    }
}

/// Next value of the mess's xorshift jitter.
fn next_jitter(m: &mut Mess) -> u32 {
    m.jitter ^= m.jitter << 13;
    m.jitter ^= m.jitter >> 17;
    m.jitter ^= m.jitter << 5;
    m.jitter
}

/// Forms new drops on her and draws the falling ones.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn pump_drips(m: &mut Mess, now_ms: u64, her: Vec3) {
    if now_ms >= m.next_drip_ms && m.drops.len() < MAX_DROPS {
        let j = next_jitter(m);
        // On the stuck patch (a few cm around the spot); the next one 70-130% of the interval later.
        let jx = ((j & 0xFF) as f32 / 255.0 - 0.5) * 0.04;
        let jy = (((j >> 8) & 0xFF) as f32 / 255.0 - 0.5) * 0.04;
        let at = Vec3::new(her.x + jx, her.y + jy, her.z - 0.01);
        m.drops.push(Drop { at, born_ms: now_ms, next_emit_ms: now_ms });
        let spread = 0.7 + 0.6 * ((j >> 16) & 0xFF) as f32 / 255.0;
        m.next_drip_ms = now_ms + (m.drip_interval_ms as f32 * spread) as u64;
    }
    let (hang, fall, scale) = (m.drip_hang_ms, m.drip_fall_m, m.drip_scale);
    let mut emits = Vec::new();
    m.drops.retain_mut(|d| {
        let Some(dz) = drop_offset(now_ms.saturating_sub(d.born_ms), hang, fall) else { return false };
        if now_ms >= d.next_emit_ms {
            d.next_emit_ms = now_ms + DROP_EMIT_EVERY_MS;
            emits.push(Vec3::new(d.at.x, d.at.y, d.at.z - dz));
        }
        true
    });
    for at in emits {
        // Aimed straight down so the particle trails under the drop.
        unsafe { mess_emit(m, at, Vec3::new(-90.0, 0.0, 0.0), scale) };
    }
}

// ---------------------------------------------------------------------------------------------
// After-scene game animations (`[getup]` female_* / male_*, `[hurt_anim]`)

/// One queued after-scene animation.
#[derive(Clone, Copy, Debug)]
struct AfterAnimReq {
    ped: usize,
    /// For the log, e.g. "female getup".
    who: &'static str,
    anim: crate::tuning::GameAnim,
    not_before_ms: u64,
    requested: bool,
    /// Gives up after this (dictionary never streamed in).
    deadline_ms: u64,
}

static AFTER_ANIMS: Mutex<Vec<AfterAnimReq>> = Mutex::new(Vec::new());
static AFTER_ANIMS_PENDING: AtomicBool = AtomicBool::new(false);
const AFTER_ANIM_STREAM_TIMEOUT_MS: u64 = 5_000;
/// Game get-ups start this long after the scene ends: after the actors are unlocked (their tasks
/// cleared ~220 ms after the clothing restore), so nothing cancels them.
const GAME_GETUP_DELAY_MS: u64 = 450;

/// Per actor (female, male): the `[getup]` dictionary last looked up on the script thread
/// (low 32 bits), bit 32 = it exists. `u64::MAX` = not looked up yet.
static GETUP_DICT_SEEN: [AtomicU64; 2] = [AtomicU64::new(u64::MAX), AtomicU64::new(u64::MAX)];
static GETUP_DICT_CHECKED_MS: AtomicU64 = AtomicU64::new(0);
/// Missing dictionaries are looked up again this often (one may only be known once the game has
/// loaded far enough).
const GETUP_DICT_RECHECK_MS: u64 = 5_000;

fn getup_dict_exists(i: usize, dict: u32) -> bool {
    let v = GETUP_DICT_SEEN[i].load(Ordering::Acquire);
    v != u64::MAX && v as u32 == dict && v & (1 << 32) != 0
}

/// `true` when a `[getup]` game animation is complete for either actor AND its dictionary exists in
/// the game: the built-in get-up clip is then skipped and the game's plays after the scene
/// instead. A dictionary that is missing (or not looked up yet) leaves the built-in clip on.
pub fn game_getup_configured() -> bool {
    let t = crate::tuning::get();
    (t.getup_female.is_complete() && getup_dict_exists(0, t.getup_female.dict))
        || (t.getup_male.is_complete() && getup_dict_exists(1, t.getup_male.dict))
}

/// Looks up the `[getup]` dictionaries (when they change, and missing ones every few seconds).
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn check_getup_dicts_locked(now_ms: u64) {
    let t = crate::tuning::get();
    let due = now_ms.saturating_sub(GETUP_DICT_CHECKED_MS.load(Ordering::Relaxed)) >= GETUP_DICT_RECHECK_MS;
    for (i, who, a) in [(0, "female", t.getup_female), (1, "male", t.getup_male)] {
        if !a.is_complete() {
            continue;
        }
        let v = GETUP_DICT_SEEN[i].load(Ordering::Acquire);
        let same = v != u64::MAX && v as u32 == a.dict;
        if same && (v & (1 << 32) != 0 || !due) {
            continue;
        }
        let exists = unsafe { crate::rva::does_anim_dict_exist_locked(a.dict) };
        GETUP_DICT_SEEN[i].store(u64::from(a.dict) | (u64::from(exists) << 32), Ordering::Release);
        if !same {
            tracing::info!(
                "intimacy[getup]: {who} [getup] dictionary {:#010x} {}",
                a.dict,
                if exists { "found: the game get-up replaces the built-in clip" } else { "not found: the built-in clip plays" }
            );
        }
    }
    if due {
        GETUP_DICT_CHECKED_MS.store(now_ms, Ordering::Relaxed);
    }
}

/// Queues the game animations for a scene that just ended (`male` = actor0, `female` = actor1):
/// the `[getup]` ones when `with_getup`, then the `[hurt_anim]` ones. Complete entries play;
/// half-filled ones are only looked up (the log says what each hash is); empty ones are ignored.
pub fn queue_after_scene_anims(now_ms: u64, male: usize, female: usize, with_getup: bool) {
    let t = crate::tuning::get();
    let mut list = Vec::new();
    if with_getup {
        list.push((female, "female getup", t.getup_female, GAME_GETUP_DELAY_MS));
        list.push((male, "male getup", t.getup_male, GAME_GETUP_DELAY_MS));
    }
    list.push((female, "female hurt", t.hurt_female, t.hurt_delay_ms));
    list.push((male, "male hurt", t.hurt_male, t.hurt_delay_ms));
    let Ok(mut q) = AFTER_ANIMS.lock() else { return };
    // Only these two peds' old entries: another pair's animations (an NPC pair right after the
    // player's scene, or the other way round) keep playing.
    q.retain(|r| r.ped != male && r.ped != female);
    for (ped, who, anim, delay) in list {
        if ped == 0 || (!anim.is_complete() && !anim.is_partial()) {
            continue;
        }
        let at = now_ms + delay;
        q.push(AfterAnimReq { ped, who, anim, not_before_ms: at, requested: false, deadline_ms: at + AFTER_ANIM_STREAM_TIMEOUT_MS });
    }
    if !q.is_empty() {
        AFTER_ANIMS_PENDING.store(true, Ordering::Release);
        tracing::info!("intimacy[anim]: {} after-scene animation entr(ies) queued", q.len());
    }
}

/// Streams and plays the queued after-scene animations, logging what each hash turned out to be.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn pump_after_anims_locked(now_ms: u64) {
    let Ok(mut q) = AFTER_ANIMS.lock() else { return };
    q.retain_mut(|r| {
        if now_ms < r.not_before_ms {
            return true;
        }
        let a = r.anim;
        if !crate::rva::is_ped_live(r.ped) {
            return false;
        }
        if !r.requested {
            r.requested = true;
            // Say what each hash is, so a hash of unknown kind can be put in the right slot.
            let is_dict = |h: u32| h != 0 && unsafe { crate::rva::does_anim_dict_exist_locked(h) };
            let kind = |h: u32| {
                if h == 0 {
                    "empty"
                } else if is_dict(h) {
                    "is a dictionary"
                } else {
                    "is not a dictionary (a clip?)"
                }
            };
            tracing::info!(
                "intimacy[anim]: {}: dict {:#010x} {} | clip {:#010x} {}",
                r.who,
                a.dict,
                kind(a.dict),
                a.clip,
                kind(a.clip)
            );
            if !a.is_complete() {
                tracing::info!(
                    "intimacy[anim]: {}: needs both a dictionary and a clip; not used (playing as normal)",
                    r.who
                );
                return false;
            }
            if !is_dict(a.dict) {
                tracing::warn!("intimacy[anim]: {}: dictionary {:#010x} not found; skipped", r.who, a.dict);
                return false;
            }
            unsafe { crate::rva::request_anim_dict_locked(a.dict) };
        }
        if !unsafe { crate::rva::has_anim_dict_loaded_locked(a.dict) } {
            if now_ms >= r.deadline_ms {
                tracing::warn!("intimacy[anim]: {}: dictionary {:#010x} never loaded; skipped", r.who, a.dict);
                return false;
            }
            return true;
        }
        if unsafe { crate::rva::get_anim_clip_locked(a.dict, a.clip) } == 0 {
            tracing::warn!(
                "intimacy[anim]: {}: clip {:#010x} is not in dictionary {:#010x}; skipped",
                r.who,
                a.clip,
                a.dict
            );
            return false;
        }
        let (phase, rate) = if a.reverse { (1.0, -1.0) } else { (0.0, 1.0) };
        let ok = unsafe {
            crate::rva::task_scripted_anim_phase_locked(r.ped, a.dict, a.clip, -1, 0, 0, 0.2, 0.5, phase, rate)
        }
        .is_some();
        tracing::info!(
            "intimacy[anim]: {}: playing {:#010x}/{:#010x}{} on ped {:#x} (ok={ok})",
            r.who,
            a.dict,
            a.clip,
            if a.reverse { " in reverse" } else { "" },
            r.ped
        );
        false
    });
    if q.is_empty() {
        AFTER_ANIMS_PENDING.store(false, Ordering::Release);
    }
}

// ---------------------------------------------------------------------------------------------
// Aftermath of a random encounter

/// The stranger picked by Quick Start for the current scene (`0` = not a random encounter).
static RANDOM_PARTNER: AtomicUsize = AtomicUsize::new(0);
/// `now_ms` at which the bystanders panic (`0` = nothing queued).
static PANIC_AT_MS: AtomicU64 = AtomicU64::new(0);
/// Most peds sent running in one panic.
const PANIC_MAX_PEDS: usize = 5;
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
        || PENDING_CHARGE_USD.load(Ordering::Acquire) != 0
        || PENDING_AFTERGLOW_MS.load(Ordering::Acquire) != 0
        || PENDING_RELATIONSHIP.load(Ordering::Acquire) != 0
        || MESS_PENDING.load(Ordering::Acquire)
    {
        return true;
    }
    if AFTER_ANIMS_PENDING.load(Ordering::Acquire) {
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
                let title = PENDING_PAY_TITLE.lock().map_or("PAID", |t| *t);
                crate::scene_toast(title, &format!("+${usd}"), 3.5);
                crate::sounds::fire(crate::sounds::Event::Paid);
                tracing::info!(
                    "intimacy[finisher]: credited +${usd} (Wallet {} -> {})",
                    r.before.sp_96f2,
                    r.after_immediate.sp_96f2
                );
            }
            None => tracing::warn!("intimacy[finisher]: add_player_cash_locked(+${usd}) failed; payout dropped"),
        }
    }

    let owed = PENDING_CHARGE_USD.swap(0, Ordering::AcqRel);
    if owed != 0 {
        match unsafe { crate::rva::remove_player_cash_locked(owed) } {
            Some(r) if r.deducted_usd > 0 => {
                crate::scene_toast("PAID HER", &format!("-${}", r.deducted_usd), 3.5);
                tracing::info!("intimacy[finisher]: Jason paid ${} of ${owed} (Wallet {} -> {})", r.deducted_usd, r.before.sp_96f2, r.after_immediate.sp_96f2);
            }
            Some(_) => {
                crate::scene_toast("PAID HER", "Wallet empty - she left unpaid", 3.5);
                tracing::info!("intimacy[finisher]: Jason owed ${owed} but the Wallet is empty");
            }
            None => tracing::warn!("intimacy[finisher]: remove_player_cash_locked(-${owed}) failed; charge dropped"),
        }
    }

    if MESS_PENDING.load(Ordering::Acquire) {
        unsafe { pump_mess_locked(now_ms) };
    }

    if AFTER_ANIMS_PENDING.load(Ordering::Acquire) {
        unsafe { pump_after_anims_locked(now_ms) };
    }

    unsafe { check_getup_dicts_locked(now_ms) };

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
    #[test]
    fn mess_sticks_to_her_face_anus_or_vagina() {
        use crate::skeleton::{BM_CHIN_TAG, FR1_ANAL_IN_PELVIS, FR1_VAGINA_IN_PELVIS, SKEL_PELVIS_TAG};
        assert_eq!(mess_anchor(true, true).0, BM_CHIN_TAG, "oral wins");
        let (b, o, _) = mess_anchor(false, true);
        assert!(b == SKEL_PELVIS_TAG && o.x == FR1_ANAL_IN_PELVIS.x && o.y == FR1_ANAL_IN_PELVIS.y);
        let (b, o, p) = mess_anchor(false, false);
        assert!(b == SKEL_PELVIS_TAG && o.x == FR1_VAGINA_IN_PELVIS.x && p == "vagina");
    }

    use super::*;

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
        }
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
        assert_eq!(scene_money(&t, PayTier::Off, &Completion { jason_and_lucia: true, ..q(true) }, 7), Money::None);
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
    fn body_frame_round_trips_and_follows_the_body() {
        let f = BodyFrame::from_axes(Vec3::new(1.0, 2.0, 1.0), Vec3::new(0.0, 0.1, 1.0), Vec3::new(1.0, 0.0, 0.05)).unwrap();
        for v in [f.x, f.y, f.z] {
            assert!((v.len_sq() - 1.0).abs() < 1e-5);
        }
        assert!(f.x.dot(f.y).abs() < 1e-5 && f.x.dot(f.z).abs() < 1e-5 && f.y.dot(f.z).abs() < 1e-5);
        let p = Vec3::new(1.1, 2.15, 0.9);
        let back = f.to_world(f.to_local(p));
        assert!(back.dist(p) < 1e-5);
        // She turns 90 degrees and moves: the spot turns and moves with her.
        let turned = BodyFrame::from_axes(
            Vec3::new(5.0, 5.0, 1.0),
            Vec3::new(0.0, 0.1, 1.0).rotate_z(std::f32::consts::FRAC_PI_2),
            Vec3::new(1.0, 0.0, 0.05).rotate_z(std::f32::consts::FRAC_PI_2),
        )
        .unwrap();
        let moved = turned.to_world(f.to_local(p));
        let expect = Vec3::new(5.0, 5.0, 1.0).add(p.sub(f.origin).rotate_z(std::f32::consts::FRAC_PI_2));
        assert!(moved.dist(expect) < 1e-4, "{moved:?} vs {expect:?}");
        assert!(BodyFrame::from_axes(Vec3::ZERO, Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0)).is_none());
    }

    #[test]
    fn drops_cling_then_fall_faster_and_end() {
        assert_eq!(drop_offset(0, 350, 0.35), Some(0.0));
        let hang_end = drop_offset(349, 350, 0.35).unwrap();
        assert!(hang_end <= 0.01, "barely sags while it clings");
        let a = drop_offset(450, 350, 0.35).unwrap();
        let b = drop_offset(550, 350, 0.35).unwrap();
        let c = drop_offset(650, 350, 0.35).unwrap();
        assert!(b - a < c - b, "accelerates");
        // 0.35 m at 2.6 m/s^2 takes ~0.5 s after the hang.
        assert!(drop_offset(350 + 450, 350, 0.35).is_some());
        assert_eq!(drop_offset(350 + 600, 350, 0.35), None);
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
        assert!(begin_with(1_000, 0x10, 0x20, 1.0, D, false));
        assert!(!begin_with(1_000, 0x10, 0x20, 1.0, D, false), "already running");
        assert!(is_running());
        assert!(!tick(1_000 + D.build_ms / 2, false));
        assert!(!tick(1_000 + climax_at(&D), false), "climax is not the end");
        assert!(tick(1_000 + D.finisher_total_ms(), false));
        assert!(!is_running());
        assert_eq!(speed_override(1_000 + D.finisher_total_ms()), None);
        assert!(begin_with(50_000, 0x10, 0x20, 1.0, D, false));
        assert!(tick(50_001, true), "skip ends at once");
        set_finishers_enabled(false);
        assert!(!begin_with(60_000, 0x10, 0x20, 1.0, D, false));
        set_finishers_enabled(true);
    }
}
