//! NPCs ask nude women for sex.
//!
//! Every `check_seconds`, may pick a nude woman near the player (not dead, on foot) and the nearest
//! free man near her. He walks over and asks. An NPC woman says yes with `accept_chance`; then they
//! have sex where she stands for `min_seconds`..`max_seconds` with a doggy style, missionary,
//! blowjob or deepthroat stage, as an *ambient* scene (`crate::start_ambient_scene`): no camera,
//! controls, prompts or rewards, so the player carries on playing. When the time is up they get the
//! player's finisher (build-up, shakes, yells, mess, recovery), then her limp (his too when set)
//! and the `[hurt_anim]` game animations (`lib.rs` `tick_ambient`). Afterwards (or after a no) he
//! walks away and does not ask anyone again for `cooldown_seconds` (at least 2 minutes); she is not
//! asked again for `female_cooldown_seconds`.
//!
//! Playing a nude Lucia (`ask_player = 1`), men ask her too. The Accept prompt (Y / E, the Flirt
//! prompt slot, which only Jason uses otherwise) stays up for `prompt_seconds`. Accepting starts a
//! normal VISF scene with full controls, and he pays her (`lucia_pay_min` / `lucia_pay_max`) when
//! it is finished; letting the prompt run out or walking away is a no.
//!
//! Playing Jason with a nude Lucia beside him (`ask_jason = 1`), men ask Jason for her: the same
//! Accept prompt asks him. A yes plays the arranged scene Jason gives Lucia as Just Watch, always
//! (`arrange_scene::start_watched`, whatever *Just Watch* is set to), paid as Arrange pays; with
//! no clear spot for them he leaves. Lucia is never knocked down, held or sent running here.
//!
//! One encounter at a time (VISF binds one scene at a time); the player's own scenes always win
//! and end an ambient one. Never during the player's scene, dances, club shifts or a menu.
//!
//! Switch: `intimacy.npc_sex`. Numbers: `[npc_sex]` in Mod Settings (`extra_switches.rs`).
//! Script thread (`pump_script_thread_locked`, under `RVA_NATIVES_LOCK`): scans, walking, speech.
//! Frame thread (`tick_frame`): the prompt and starting scenes, like every other scene start.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use crate::audio;
use crate::math::Vec3;
use crate::pack::{AnimPack, OralRole};
use crate::rva;
use crate::extra_switches::Tuning;

/// Time between two steps of an encounter on the script thread.
const PUMP_EVERY_MS: u64 = 250;
/// He asks once this close to her.
const ASK_M: f32 = 1.6;
/// How long he talks before she answers.
const ASK_MS: u64 = 1_500;
/// How long the knockdown lasts before she accepts.
const KNOCKDOWN_MS: u64 = 1_500;
/// Walk-over task: re-issued this often, or when she moved this far.
const RETASK_MS: u64 = 2_000;
const RETASK_MOVED_M: f32 = 1.5;
const WALK_SPEED: f32 = 1.0;
/// Her run after the scene: a sprint, the speed the `[aftermath]` panic uses.
const RUN_SPEED: f32 = 3.0;
const WALK_TIMEOUT_MS: i32 = 30_000;
/// After a scene he leaves this long after release (the unlock and clothes restore run first).
const LEAVE_AFTER_SCENE_MS: u64 = 1_500;
/// Time given to a `[hurt_anim]` game animation before he is sent walking.
const AFTER_ANIM_ALLOW_MS: u64 = 5_000;
/// A man who cannot be tasked yet is retried this long, then let go.
const LEAVE_GRACE_MS: u64 = 5_000;
/// A scene the frame thread did not start within this long is given up.
const START_GRACE_MS: u64 = 3_000;
/// Playing Lucia, walking this far from him says no.
const PROMPT_WALK_OFF_M: f32 = 4.0;
/// Playing Jason, walking this far from the man says no (he stands at Lucia, Jason a step off).
const PROMPT_WALK_OFF_JASON_M: f32 = 6.0;

static ENABLED: AtomicBool = AtomicBool::new(true);
static NEXT_PUMP_MS: AtomicU64 = AtomicU64::new(0);
/// Peds in the current encounter, for quick checks from other features.
static INVOLVED: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
/// The Flirt prompt shows our Accept label (playing Lucia).
static PROMPT_SHOWN: AtomicBool = AtomicBool::new(false);
static PROMPT_ACCEPTED: AtomicBool = AtomicBool::new(false);
/// A scene start is waiting for the frame thread.
static START_PENDING: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<State> = Mutex::new(State::new());

// ---------------------------------------------------------------------------------------------
// State

#[derive(Clone, Copy, Debug, PartialEq)]
struct Who {
    ped: usize,
    handle: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pair {
    male: Who,
    female: Who,
    /// She is the player (Lucia).
    player: bool,
    /// She is Lucia beside the player Jason: Jason is asked for her (`ask_jason`).
    for_jason: bool,
}

impl Pair {
    /// A story protagonist this module must not hold, claim, release or send running.
    fn protagonist_her(self) -> bool {
        self.player || self.for_jason
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Idle,
    Approaching { pair: Pair, since_ms: u64, tasked_ms: u64, tasked_to: Vec3 },
    KnockingDown { pair: Pair, until_ms: u64 },
    Asking { pair: Pair, until_ms: u64 },
    Prompt { pair: Pair, until_ms: u64 },
    /// `spot`: a clear, flat place near her (standing height, see [`find_clear_spot`]).
    StartAmbient { pair: Pair, pack: usize, stage: usize, spot: Vec3, scene_ms: u64, since_ms: u64 },
    /// Both walk to `spot` (open ground a few metres from her) before [`Phase::StartAmbient`].
    ToSpot { pair: Pair, pack: usize, stage: usize, spot: Vec3, scene_ms: u64, since_ms: u64 },
    StartPlayer { pair: Pair, since_ms: u64 },
    /// Jason said yes: the arranged scene, Just Watch (`arrange_scene::start_watched`).
    StartWatched { pair: Pair, since_ms: u64 },
    InAmbient { pair: Pair },
    InPlayer { pair: Pair },
}

#[derive(Clone, Copy, Debug)]
struct Cooldown {
    who: Who,
    until_ms: u64,
}

/// A man to send walking away from `from` at `at_ms`.
#[derive(Clone, Copy, Debug)]
struct Leave {
    who: Who,
    at_ms: u64,
    from: Vec3,
    /// She sprints off after a finished scene (`run_away_meters`); he walks.
    run: bool,
}

struct State {
    phase: Phase,
    men: Vec<Cooldown>,
    women: Vec<Cooldown>,
    leaving: Vec<Leave>,
    /// NPC women to let react to the world again (their event blocking is lifted on the script thread).
    release: Vec<Who>,
    /// Peds this module made mission entities (so the game's population cleanup leaves them be
    /// while he walks over and during the scene), and those to hand back on the script thread.
    claimed: Vec<Who>,
    unclaim: Vec<Who>,
    next_check_ms: u64,
}

impl State {
    const fn new() -> Self {
        Self { phase: Phase::Idle, men: Vec::new(), women: Vec::new(), leaving: Vec::new(), release: Vec::new(), claimed: Vec::new(), unclaim: Vec::new(), next_check_ms: 0 }
    }

    /// Ends the encounter: both get their cooldown, he walks away after `leave_in_ms`.
    fn finish(&mut self, pair: Pair, now_ms: u64, t: &Tuning, leave_in_ms: u64, why: &str) {
        self.men.push(Cooldown { who: pair.male, until_ms: now_ms + t.npc_sex_cooldown_secs * 1_000 });
        self.women.push(Cooldown { who: pair.female, until_ms: now_ms + t.npc_sex_female_cooldown_secs * 1_000 });
        // Either may have been deleted by the game (`undress::hook_destroy_ped`).
        let pos = |w: Who| if live(w) { rva::entity_world_pos(w.ped) } else { None };
        let from = pos(pair.female).or_else(|| pos(pair.male)).unwrap_or(Vec3::ZERO);
        self.leaving.push(Leave { who: pair.male, at_ms: now_ms + leave_in_ms, from, run: false });
        if !pair.protagonist_her() {
            self.release.push(pair.female);
        }
        let (mut back, keep): (Vec<Who>, Vec<Who>) = self.claimed.iter().partition(|w| **w == pair.male || **w == pair.female);
        self.claimed = keep;
        self.unclaim.append(&mut back);
        self.phase = Phase::Idle;
        for slot in &INVOLVED {
            slot.store(0, Ordering::Release);
        }
        // The prompt (if up) is taken down by the next pump, which sees the phase is no longer `Prompt`.
        tracing::info!("intimacy[npc_sex]: encounter over ({why}), man {:#x} rests", pair.male.ped);
    }
}

fn on_cooldown(list: &[Cooldown], ped: usize, handle: u32) -> bool {
    list.iter().any(|c| c.who.ped == ped && c.who.handle == handle)
}

fn hide_prompt_flag() {
    PROMPT_SHOWN.store(false, Ordering::Release);
    PROMPT_ACCEPTED.store(false, Ordering::Release);
}

// ---------------------------------------------------------------------------------------------
// Public surface

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

/// `ped` is in the current encounter (walking over, asking or having sex).
pub fn is_involved(ped: usize) -> bool {
    ped != 0 && INVOLVED.iter().any(|s| s.load(Ordering::Acquire) == ped)
}

/// The Accept prompt is up on the Flirt prompt slot (Jason's Flirt prompt keeps off it).
pub fn prompt_shown() -> bool {
    PROMPT_SHOWN.load(Ordering::Acquire)
}

/// One atomic load or two: called on every natives unlock.
pub fn has_script_work() -> bool {
    (enabled() || PROMPT_SHOWN.load(Ordering::Relaxed)) && crate::now_ms() >= NEXT_PUMP_MS.load(Ordering::Acquire)
}

/// Called by `stop_ambient_scene` when the ambient scene ends, finished or cut short.
pub fn on_ambient_scene_ended(male: usize, female: usize, finished: bool) {
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Phase::InAmbient { pair } = st.phase {
        if pair.male.ped == male && pair.female.ped == female {
            let t = crate::extra_switches::get();
            // The finisher played: she (and he, when set) went limp first (`limp.rs`).
            let (her_limp, his_limp) = crate::finisher::limp_times(finished && crate::finisher::finishers_enabled());
            let wait = if finished { leave_after_scene_ms(&t, his_limp) } else { LEAVE_AFTER_SCENE_MS };
            let now = crate::now_ms();
            // She runs from him like women run from Jason after a Quick Start (`[aftermath]`).
            let from = if live(pair.male) { rva::entity_world_pos(pair.male.ped) } else { None };
            st.finish(pair, now, &t, wait, if finished { "done" } else { "cut short" });
            if let (true, false, Some(from)) = (finished && t.npc_sex_run_away_m > 0.0, pair.protagonist_her(), from) {
                st.leaving.push(Leave { who: pair.female, at_ms: now + run_after_scene_ms(&t, her_limp), from, run: true });
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Pure decisions

/// The kinds of stage NPC pairs use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Doggy,
    Missionary,
    Blowjob,
    Deepthroat,
    ProneBone
}

/// Which style a pack stage is, from its id, label and oral role. `None` for everything else
/// (69, cunnilingus, cowgirl, foreplay, ...).
pub fn classify(id: &str, label: &str, oral_role: OralRole) -> Option<Style> {
    let text = format!("{id} {label}").to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    if matches!(oral_role, OralRole::MaleToFemale | OralRole::Mutual69) || has(&["69", "cunnilingus", "fingering"]) {
        return None;
    }
    if has(&["deepthroat", "deep throat", "facefuck", "face fuck"]) {
        return Some(Style::Deepthroat);
    }
    // An oral stage with no role counts as a blowjob, as it does for scene voices.
    if oral_role == OralRole::FemaleToMale || has(&["blowjob", "oral"]) {
        return Some(Style::Blowjob);
    }
    if has(&["doggy", "from behind", "bent over"]) {
        return Some(Style::Doggy);
    }
    if has(&["prone bone", "prone", "lying down"]) {
        return Some(Style::ProneBone);
    }
    if has(&["missionary", "mating press"]) {
        return Some(Style::Missionary);
    }
    None
}

/// The styles on in `[npc_sex]`; all four when every one is off.
pub fn allowed(t: &Tuning, s: Style) -> bool {
    let any = t.npc_sex_doggy || t.npc_sex_missionary || t.npc_sex_blowjob || t.npc_sex_deepthroat;
    !any || match s {
        Style::Doggy => t.npc_sex_doggy,
        Style::Missionary => t.npc_sex_missionary,
        Style::Blowjob => t.npc_sex_blowjob,
        Style::Deepthroat => t.npc_sex_deepthroat,
        Style::ProneBone => t.npc_sex_prone_bone,
    }
}

/// Every `(pack, stage)` NPC pairs may use: free-standing packs only, allowed styles only.
fn candidate_stages(packs: &[AnimPack], usable_pack: impl Fn(&AnimPack) -> bool, t: &Tuning) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (pi, p) in packs.iter().enumerate() {
        if !usable_pack(p) {
            continue;
        }
        for (si, st) in p.stages.iter().enumerate() {
            if st.clip.actors.len() >= 2 && classify(&st.id, &st.label, st.oral_role).is_some_and(|s| allowed(t, s)) {
                out.push((pi, si));
            }
        }
    }
    out
}

/// How long after a finished scene he waits before walking away (`limp_ms` = his limp, 0 =
/// none): long enough for his limp and `[hurt_anim]` game animation (when set) to play, so the
/// walk does not cut them off. When she starts running: after her own limp / game animation.
fn run_after_scene_ms(t: &Tuning, limp_ms: u64) -> u64 {
    after_scene_wait(t.hurt_female.is_complete(), t.hurt_delay_ms, limp_ms)
}

fn leave_after_scene_ms(t: &Tuning, limp_ms: u64) -> u64 {
    after_scene_wait(t.hurt_male.is_complete(), t.hurt_delay_ms, limp_ms)
}

fn after_scene_wait(hurt_set: bool, hurt_delay_ms: u64, limp_ms: u64) -> u64 {
    let limp = crate::limp::busy_ms(limp_ms);
    let mut wait = LEAVE_AFTER_SCENE_MS.max(limp);
    if hurt_set {
        wait = wait.max(limp + hurt_delay_ms + AFTER_ANIM_ALLOW_MS);
    }
    wait
}

// ---------------------------------------------------------------------------------------------
// Area check

/// How far the pose reaches from the anchor: lying positions are about two metres long, kneeling
/// oral about one and a half. Checked in every direction, as the clip's own heading is unknown here.
fn footprint_radius(style: Style) -> f32 {
    match style {
        Style::Doggy | Style::Missionary => 1.15,
        Style::Blowjob | Style::Deepthroat => 0.75,
        Style::ProneBone => 1.15,
    }
}

/// Directions checked around a spot.
const AREA_DIRS: usize = 12;
/// Wall / prop rays at shin and chest height above the floor.
const AREA_RAY_HEIGHTS: [f32; 2] = [0.25, 0.9];
/// Head room above the spot.
const AREA_HEADROOM_M: f32 = 1.7;
/// Most the floor may rise or drop under the pose (curbs, steps, slopes).
const AREA_MAX_STEP_M: f32 = 0.2;
/// Other spots tried when hers is not clear: rings this far out, 8 directions each (nearest
/// first). Out to 6 m, so a pair by a wall or in a doorway walks to open ground instead of giving up.
const AREA_RINGS_M: [f32; 6] = [0.8, 1.6, 2.5, 3.5, 4.75, 6.0];
/// A spot farther than this from her: both walk there before the scene starts.
const WALK_TO_SPOT_M: f32 = 0.6;
/// Both within this of the spot: start.
const AT_SPOT_M: f32 = 1.0;
/// Longest walk to the spot; then the scene starts there anyway (the actors are placed on it).
const WALK_TO_SPOT_MS: u64 = 10_000;
/// Standing ped centre above the floor (the scene anchor's height, as in `adjust_anchor_for_boundaries`).
const STAND_ABOVE_FLOOR_M: f32 = 0.96;

/// The first spot near `origin` (her standing position) with room for a pose of `radius`:
/// her own spot, else one on the rings around her (up to 6 m) that she can see from where she
/// stands, on the same floor level.
/// `hit(a, b)` = a wall or prop blocks the segment; `floor(x, y, standing_z)` = floor height.
/// Returns the spot at standing height.
fn find_clear_spot(origin: Vec3, radius: f32, hit: impl Fn(Vec3, Vec3) -> bool, floor: impl Fn(f32, f32, f32) -> Option<f32>) -> Option<Vec3> {
    let her_floor = floor(origin.x, origin.y, origin.z)?;
    let up = |p: Vec3, h: f32| Vec3::new(p.x, p.y, p.z + h);
    let base = Vec3::new(origin.x, origin.y, her_floor);
    let mut tries = vec![(0.0f32, 0.0f32)];
    for r in AREA_RINGS_M {
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            tries.push((a.cos() * r, a.sin() * r));
        }
    }
    for (dx, dy) in tries {
        let (x, y) = (origin.x + dx, origin.y + dy);
        let Some(f) = floor(x, y, her_floor + STAND_ABOVE_FLOOR_M) else { continue };
        let at = Vec3::new(x, y, f);
        if (f - her_floor).abs() > AREA_MAX_STEP_M {
            continue;
        }
        if (dx != 0.0 || dy != 0.0) && hit(up(base, 0.6), up(at, 0.6)) {
            continue;
        }
        if area_clear(at, radius, &hit, &floor) {
            return Some(up(at, STAND_ABOVE_FLOOR_M));
        }
    }
    None
}

/// Room around floor point `at`: no wall or prop within `radius` at shin or chest height, nothing
/// overhead, and flat floor (within [`AREA_MAX_STEP_M`]) under the whole pose.
fn area_clear(at: Vec3, radius: f32, hit: &impl Fn(Vec3, Vec3) -> bool, floor: &impl Fn(f32, f32, f32) -> Option<f32>) -> bool {
    let up = |p: Vec3, h: f32| Vec3::new(p.x, p.y, p.z + h);
    if hit(up(at, 0.3), up(at, AREA_HEADROOM_M)) {
        return false;
    }
    for k in 0..AREA_DIRS {
        let a = k as f32 * std::f32::consts::TAU / AREA_DIRS as f32;
        let (c, s) = (a.cos(), a.sin());
        let edge = Vec3::new(at.x + c * radius, at.y + s * radius, at.z);
        if AREA_RAY_HEIGHTS.iter().any(|&h| hit(up(at, h), up(edge, h))) {
            return false;
        }
        for frac in [0.5f32, 1.0] {
            let (x, y) = (at.x + c * radius * frac, at.y + s * radius * frac);
            match floor(x, y, at.z + STAND_ABOVE_FLOOR_M) {
                Some(f) if (f - at.z).abs() <= AREA_MAX_STEP_M => {}
                _ => return false,
            }
        }
    }
    true
}

/// [`find_clear_spot`] against the live world, around her.
fn live_clear_spot(female: usize, radius: f32) -> Option<Vec3> {
    let origin = rva::entity_world_pos(female)?;
    find_clear_spot(
        origin,
        radius,
        |a, b| rva::probe_world_ray(a, b, rva::WORLD_PROBE_FLAGS_MAP_AND_PROPS).is_some(),
        rva::probe_surface_z,
    )
}

/// An arranged scene in Just Watch mode (`arrange_scene.rs`): a stage NPC pairs may use
/// (`[npc_sex]` styles, free-standing packs), a clear spot by her for it and a scene length from
/// `[npc_sex]`, all as for an NPC pair. `None` when no stage or no clear spot. Frame thread.
pub(crate) fn watch_plan(male: usize, female: usize, now_ms: u64) -> Option<(usize, usize, Vec3, u64)> {
    let t = crate::extra_switches::get();
    let (pack, stage, style) = crate::with_packs(|packs| {
        let c = candidate_stages(packs, crate::is_ambient_pack, &t);
        let (pi, si) = c[pick(c.len(), roll(male as u32, now_ms))?];
        let st = &packs[pi].stages[si];
        Some((pi, si, classify(&st.id, &st.label, st.oral_role)?))
    })
    .flatten()?;
    let spot = live_clear_spot(female, footprint_radius(style))?;
    tracing::info!("intimacy[arrange]: just watch: {style:?} at ({:.2},{:.2},{:.2})", spot.x, spot.y, spot.z);
    Some((pack, stage, spot, scene_ms(&t, roll((female as u32) ^ (male as u32).rotate_left(7), now_ms))))
}

/// Picks one of `n` with a 0..1 `roll`.
fn pick(n: usize, roll: f32) -> Option<usize> {
    (n > 0).then(|| ((roll.clamp(0.0, 0.999_9) * n as f32) as usize).min(n - 1))
}

/// Scene length for a 0..1 `roll`.
fn scene_ms(t: &Tuning, roll: f32) -> u64 {
    let (lo, hi) = (t.npc_sex_min_secs * 1_000, t.npc_sex_max_secs.max(t.npc_sex_min_secs) * 1_000);
    lo + ((hi - lo) as f32 * roll.clamp(0.0, 1.0)) as u64
}

fn roll(salt: u32, now_ms: u64) -> f32 {
    crate::witness::roll(salt, now_ms)
}

// ---------------------------------------------------------------------------------------------
// Frame thread

/// Every frame, from `tick_frame` in `lib.rs`: reads the Accept prompt and starts scenes.
pub fn tick_frame(now_ms: u64) {
    if PROMPT_SHOWN.load(Ordering::Acquire) && crate::prompt::poll_flirt_triggered() {
        PROMPT_ACCEPTED.store(true, Ordering::Release);
    }
    if !START_PENDING.load(Ordering::Acquire) {
        return;
    }
    let Ok(mut st) = STATE.try_lock() else { return };
    START_PENDING.store(false, Ordering::Release);
    let t = crate::extra_switches::get();
    match st.phase {
        Phase::StartAmbient { pair, pack, stage, spot, scene_ms, .. } => {
            if live(pair.male)
                && live(pair.female)
                && crate::start_ambient_scene(pair.male.ped, pair.female.ped, pack, stage, spot, now_ms + scene_ms)
            {
                st.phase = Phase::InAmbient { pair };
            } else {
                st.finish(pair, now_ms, &t, 0, "scene could not start");
            }
        }
        Phase::StartWatched { pair, .. } => {
            if live(pair.male)
                && live(pair.female)
                && crate::arrange_scene::start_watched(pair.male.ped, pair.female.ped, crate::rewards::ArrangeKind::JasonGivesLucia)
            {
                crate::undress::request_toast("ARRANGE", "Lucia is getting fucked - watch, then take", 3.5);
                st.phase = Phase::InAmbient { pair };
            } else {
                crate::undress::request_toast("ARRANGE", "No clear spot for them here", 3.5);
                audio::request_ambient_speech(pair.male.ped, &[audio::CTX_SIGH_LOW]);
                st.finish(pair, now_ms, &t, ASK_MS, "Jason said yes, but no clear spot to watch");
            }
        }
        Phase::StartPlayer { pair, .. } => {
            if live(pair.male) && crate::start_npc_asked_scene(pair.male.ped) {
                st.phase = Phase::InPlayer { pair };
            } else {
                st.finish(pair, now_ms, &t, 0, "scene could not start");
            }
        }
        _ => {}
    }
}

fn live(w: Who) -> bool {
    rva::is_ped_live(w.ped) && rva::entity_handle(w.ped) == Some(w.handle)
}

// ---------------------------------------------------------------------------------------------
// Script thread

/// Something else owns the player or the crowd, so no new encounter starts.
fn busy() -> bool {
    crate::is_scene_active()
        || crate::is_ambient_scene_active()
        || crate::escort::is_active_dance_or_solicit_fast()
        || crate::strip_club::is_lap_dancing_fast()
        || crate::strip_club::is_on_shift()
        || crate::native_ui::is_modal_open()
}

/// Steps the encounter and sends off men who are done.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK` (`undress::hook_unlock`).
pub unsafe fn pump_script_thread_locked(now_ms: u64) {
    NEXT_PUMP_MS.store(now_ms + PUMP_EVERY_MS, Ordering::Release);
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let t = crate::extra_switches::get();
    st.men.retain(|c| now_ms < c.until_ms);
    st.women.retain(|c| now_ms < c.until_ms);
    // KINOS: Ransom holds a hostage: no NPC Sex at all meanwhile (a running one ends as if switched off).
    let off = !enabled() || !crate::is_enabled() || crate::addon_api::npc_scenes_quiet();
    // SAFETY: same thread and lock as this function requires.
    unsafe {
        send_off_locked(&mut st, now_ms, &t);
        step_locked(&mut st, now_ms, &t, off);
    }
    let shown = matches!(st.phase, Phase::Prompt { .. });
    if !shown && PROMPT_SHOWN.swap(false, Ordering::AcqRel) {
        crate::prompt::set_flirt_prompt(None);
        PROMPT_ACCEPTED.store(false, Ordering::Release);
    }
}

/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn send_off_locked(st: &mut State, now_ms: u64, t: &Tuning) {
    for w in std::mem::take(&mut st.unclaim) {
        if live(w) {
            // SAFETY: live ped (same handle as when claimed), script thread, natives lock held.
            unsafe { rva::release_mission_entity_locked(w.ped) };
        }
    }
    for w in std::mem::take(&mut st.release) {
        if live(w) {
            // SAFETY: live ped, script thread, natives lock held.
            unsafe { rva::set_ped_blocking_non_temp_events_locked(w.ped, false) };
        }
    }
    st.leaving.retain(|l| {
        if now_ms < l.at_ms {
            return true;
        }
        if !live(l.who) {
            return false;
        }
        if now_ms > l.at_ms + LEAVE_GRACE_MS {
            // SAFETY: live ped, script thread, natives lock held. He reacts to the world again.
            unsafe { rva::set_ped_blocking_non_temp_events_locked(l.who.ped, false) };
            return false;
        }
        // She is still nude (VISF has her clothes on record), so only the outfit-free check.
        let free = if l.run { crate::witness::can_be_tasked_any_outfit(l.who.ped) } else { crate::witness::can_be_tasked(l.who.ped) };
        if !free {
            return true;
        }
        let Some(pos) = rva::entity_world_pos(l.who.ped) else { return false };
        let (dist, speed) = if l.run { (t.npc_sex_run_away_m, RUN_SPEED) } else { (t.npc_sex_walk_away_m, WALK_SPEED) };
        let to = away_from(pos, l.from, dist);
        // SAFETY: live ped, script thread, natives lock held.
        unsafe {
            rva::set_ped_blocking_non_temp_events_locked(l.who.ped, false);
            if l.run {
                let _ = rva::clear_ped_tasks_real_locked(l.who.ped);
            }
            rva::task_follow_nav_mesh_to_coord_locked(l.who.ped, to, speed, WALK_TIMEOUT_MS, 2.0, rva::DEFAULT_NAVMESH_FINAL_HEADING);
        }
        if l.run {
            tracing::info!("intimacy[npc_sex]: woman {:#x} runs {dist:.0} m away from him", l.who.ped);
        }
        false
    });
}

/// `dist` metres straight away from `from`.
fn away_from(pos: Vec3, from: Vec3, dist: f32) -> Vec3 {
    let (dx, dy) = (pos.x - from.x, pos.y - from.y);
    let len = (dx * dx + dy * dy).sqrt();
    let (dx, dy) = if len < 0.1 { (1.0, 0.0) } else { (dx / len, dy / len) };
    Vec3::new(pos.x + dx * dist, pos.y + dy * dist, pos.z)
}

/// What ended an encounter early, for the log; `None` when [`pair_ok`] holds.
fn pair_problem(pair: Pair) -> Option<&'static str> {
    if !live(pair.male) || !live(pair.female) {
        return Some(if live(pair.male) { "the game removed her" } else { "the game removed him" });
    }
    if rva::is_ped_dead_or_dying(pair.male.ped) || rva::is_ped_dead_or_dying(pair.female.ped) {
        return Some("one of them died");
    }
    if rva::ped_current_vehicle(pair.male.ped).is_some() || rva::ped_current_vehicle(pair.female.ped).is_some() {
        return Some("one of them got in a vehicle");
    }
    if pair.player && rva::local_player_ped() != Some(pair.female.ped) {
        return Some("character switch");
    }
    if pair.for_jason && !matches!(rva::active_protagonist(), Some(rva::ActiveProtagonist::Jason)) {
        return Some("character switch");
    }
    (!crate::undress::is_ped_nude(pair.female.ped)).then_some("she is dressed again")
}

/// Both still there, she is still nude and alive, he is still free; playing Lucia, she is still
/// the player.
fn pair_ok(pair: Pair) -> bool {
    if !live(pair.male) || !live(pair.female) || rva::is_ped_dead_or_dying(pair.male.ped) || rva::is_ped_dead_or_dying(pair.female.ped) {
        return false;
    }
    if rva::ped_current_vehicle(pair.male.ped).is_some() || rva::ped_current_vehicle(pair.female.ped).is_some() {
        return false;
    }
    if pair.player && rva::local_player_ped() != Some(pair.female.ped) {
        return false;
    }
    if pair.for_jason && !matches!(rva::active_protagonist(), Some(rva::ActiveProtagonist::Jason)) {
        return false;
    }
    crate::undress::is_ped_nude(pair.female.ped)
}

/// # Safety
/// Plays the aggressive knockdown action on `pair` when he reaches her.
///
/// # Safety
/// Both peds must be live; script thread, under `RVA_NATIVES_LOCK`.
unsafe fn start_knockdown_locked(pair: Pair, t: &Tuning) {
    unsafe {
        rva::task_turn_ped_to_face_entity_locked(pair.male.ped, pair.female.ped, (KNOCKDOWN_MS + 500) as i32);
        rva::clear_ped_tasks_immediately_real_locked(pair.female.ped, false);
        for (ped, anim) in [(pair.male.ped, t.hurt_male), (pair.female.ped, t.hurt_female)] {
            if anim.is_complete() && rva::does_anim_dict_exist_locked(anim.dict) {
                if !rva::has_anim_dict_loaded_locked(anim.dict) {
                    rva::request_anim_dict_locked(anim.dict);
                }
                if rva::has_anim_dict_loaded_locked(anim.dict) {
                    let _ = rva::task_scripted_anim_locked(ped, anim.dict, anim.clip, KNOCKDOWN_MS as i32, 0, 0, 0.2, 0.25);
                }
            }
        }
    }
    audio::request_ambient_speech(pair.male.ped, &[audio::CTX_GENERIC_CURSE_HIGH]);
    audio::request_ambient_speech(
        pair.female.ped,
        &[audio::CTX_PAIN_LOW, audio::CTX_SCREAM_PANIC_SHORT, audio::CTX_GENERIC_SHOCKED],
    );
    crate::slap::trigger(1.0);
}

/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn step_locked(st: &mut State, now_ms: u64, t: &Tuning, off: bool) {
    match st.phase {
        Phase::Idle => {
            if off || busy() || now_ms < st.next_check_ms {
                return;
            }
            st.next_check_ms = now_ms + t.npc_sex_check_secs * 1_000;
            if roll(0x5EED, now_ms) < t.npc_sex_approach_chance {
                // SAFETY: forwarded.
                unsafe { begin_locked(st, now_ms, t) };
            }
        }
        Phase::Approaching { pair, since_ms, tasked_ms, tasked_to } => {
            let why = if off {
                Some("switched off")
            } else if crate::is_scene_active() {
                Some("another scene started")
            } else if let Some(why) = pair_problem(pair) {
                Some(why)
            } else if now_ms > since_ms + t.npc_sex_approach_timeout_secs * 1_000 {
                Some("he never got to her (approach_timeout_secs)")
            } else {
                None
            };
            if let Some(why) = why {
                st.finish(pair, now_ms, t, 0, &format!("gave up walking over: {why}"));
                return;
            }
            let (Some(mpos), Some(fpos)) = (rva::entity_world_pos(pair.male.ped), rva::entity_world_pos(pair.female.ped)) else {
                st.finish(pair, now_ms, t, 0, "lost track");
                return;
            };
            if mpos.dist(fpos) <= ASK_M {
                if !pair.protagonist_her() || (pair.player && t.npc_sex_knockdown_player) {
                    // SAFETY: both live, script thread, lock held.
                    unsafe { start_knockdown_locked(pair, t) };
                    st.phase = Phase::KnockingDown { pair, until_ms: now_ms + KNOCKDOWN_MS };
                    tracing::info!(
                        "intimacy[npc_sex]: man {:#x} knocks down {} {:#x}",
                        pair.male.ped,
                        if pair.player { "Lucia" } else { "woman" },
                        pair.female.ped
                    );
                } else {
                    // SAFETY: both live, script thread, lock held.
                    unsafe {
                        rva::task_turn_ped_to_face_entity_locked(pair.male.ped, pair.female.ped, (ASK_MS + 1_000) as i32);
                    }
                    audio::request_ambient_speech(pair.male.ped, &[audio::CTX_GREET_FRIENDLY]);
                    st.phase = Phase::Asking { pair, until_ms: now_ms + ASK_MS };
                    tracing::info!("intimacy[npc_sex]: man {:#x} asks woman {:#x}", pair.male.ped, pair.female.ped);
                }
            } else if now_ms >= tasked_ms + RETASK_MS || fpos.dist(tasked_to) > RETASK_MOVED_M {
                // SAFETY: live ped, script thread, lock held.
                unsafe {
                    rva::task_follow_nav_mesh_to_coord_locked(pair.male.ped, fpos, t.npc_sex_approach_speed, WALK_TIMEOUT_MS, ASK_M * 0.6, rva::DEFAULT_NAVMESH_FINAL_HEADING);
                }
                st.phase = Phase::Approaching { pair, since_ms, tasked_ms: now_ms, tasked_to: fpos };
            }
        }
        Phase::KnockingDown { pair, until_ms } => {
            if off || crate::is_scene_active() || !pair_ok(pair) {
                let why = pair_problem(pair).unwrap_or(if off { "switched off" } else { "another scene started" });
                st.finish(pair, now_ms, t, 0, &format!("interrupted during knockdown: {why}"));
                return;
            }
            if now_ms < until_ms {
                return;
            }
            // SAFETY: both live, script thread, lock held.
            unsafe {
                rva::task_turn_ped_to_face_entity_locked(pair.male.ped, pair.female.ped, (ASK_MS + 1_000) as i32);
                if !pair.player {
                    rva::task_turn_ped_to_face_entity_locked(pair.female.ped, pair.male.ped, (ASK_MS + 1_000) as i32);
                }
            }
            st.phase = Phase::Asking { pair, until_ms: now_ms };
        }
        Phase::Asking { pair, until_ms } => {
            if off || crate::is_scene_active() || !pair_ok(pair) {
                let why = pair_problem(pair).unwrap_or(if off { "switched off" } else { "another scene started" });
                st.finish(pair, now_ms, t, 0, &format!("interrupted while asking: {why}"));
                return;
            }
            if now_ms < until_ms {
                return;
            }
            if pair.for_jason {
                crate::prompt::set_flirt_prompt(Some("Let Him Fuck Lucia"));
                PROMPT_ACCEPTED.store(false, Ordering::Release);
                PROMPT_SHOWN.store(true, Ordering::Release);
                crate::undress::request_toast(
                    "JASON",
                    "A man wants Lucia ass. Y / E: let him fuck (you watch). Walk away to reject.",
                    t.npc_sex_prompt_secs as f32,
                );
                st.phase = Phase::Prompt { pair, until_ms: now_ms + t.npc_sex_prompt_secs * 1_000 };
                return;
            }
            if pair.player {
                crate::prompt::set_flirt_prompt(Some("Accept His Offer"));
                PROMPT_ACCEPTED.store(false, Ordering::Release);
                PROMPT_SHOWN.store(true, Ordering::Release);
                // `request_toast` (`lang::tr`) puts in her chosen name.
                crate::undress::request_toast(
                    "LUCIA",
                    "A man gonna take your pussy. Y / E: submit. Walk away to resist.",
                    t.npc_sex_prompt_secs as f32,
                );
                st.phase = Phase::Prompt { pair, until_ms: now_ms + t.npc_sex_prompt_secs * 1_000 };
                return;
            }
            let says_yes = roll(pair.female.handle, now_ms) < t.npc_sex_accept_chance;
            let stage = says_yes
                .then(|| {
                    crate::with_packs(|packs| {
                        let c = candidate_stages(packs, crate::is_ambient_pack, t);
                        let (pi, si) = c[pick(c.len(), roll(pair.male.handle, now_ms))?];
                        let st = &packs[pi].stages[si];
                        Some((pi, si, classify(&st.id, &st.label, st.oral_role)?))
                    })
                    .flatten()
                })
                .flatten();
            // Room for them: flat floor, no wall, prop or car within reach of the pose.
            let spot = stage.and_then(|(_, _, style)| live_clear_spot(pair.female.ped, footprint_radius(style)));
            match (stage, spot) {
                (Some((pack, stage, style)), Some(spot)) => {
                    audio::request_ambient_speech(pair.female.ped, &[audio::CTX_LAUGH_INTIMATE, audio::CTX_GREET_FRIENDLY]);
                    let ms = scene_ms(t, roll(pair.female.handle ^ pair.male.handle, now_ms));
                    let away = rva::entity_world_pos(pair.female.ped).map_or(0.0, |f| f.dist(spot));
                    tracing::info!("intimacy[npc_sex]: clear spot for {style:?} at ({:.2},{:.2},{:.2}), {away:.1} m from her", spot.x, spot.y, spot.z);
                    if away > WALK_TO_SPOT_M {
                        // SAFETY: both live (checked by `pair_ok` this step), script thread, lock held.
                        unsafe {
                            rva::task_follow_nav_mesh_to_coord_locked(pair.female.ped, spot, WALK_SPEED, WALK_TIMEOUT_MS, 0.3, rva::DEFAULT_NAVMESH_FINAL_HEADING);
                            rva::task_follow_nav_mesh_to_coord_locked(pair.male.ped, spot, WALK_SPEED, WALK_TIMEOUT_MS, 0.6, rva::DEFAULT_NAVMESH_FINAL_HEADING);
                        }
                        st.phase = Phase::ToSpot { pair, pack, stage, spot, scene_ms: ms, since_ms: now_ms };
                    } else {
                        st.phase = Phase::StartAmbient { pair, pack, stage, spot, scene_ms: ms, since_ms: now_ms };
                        START_PENDING.store(true, Ordering::Release);
                    }
                }
                (Some((_, _, style)), None) => {
                    // She would, but not here: he shrugs and goes; both get their usual cooldown.
                    tracing::info!("intimacy[npc_sex]: no room for {style:?} within 6 m of her (walls, props or uneven ground); skipped");
                    audio::request_ambient_speech(pair.male.ped, &[audio::CTX_SIGH_LOW]);
                    st.finish(pair, now_ms, t, ASK_MS, "no room here");
                }
                (None, _) => {
                    if says_yes {
                        tracing::warn!("intimacy[npc_sex]: no doggy/missionary/blowjob/deepthroat/pronebone stage in the loaded packs");
                    }
                    audio::request_ambient_speech(pair.female.ped, &[audio::CTX_GET_LOST, audio::CTX_GENERIC_CURSE_HIGH]);
                    st.finish(pair, now_ms, t, ASK_MS, "she said no");
                }
            }
        }
        Phase::Prompt { pair, until_ms } => {
            if PROMPT_ACCEPTED.swap(false, Ordering::AcqRel) && !off && pair_ok(pair) && !busy() {
                hide_prompt_flag();
                crate::prompt::set_flirt_prompt(None);
                if pair.for_jason {
                    st.phase = Phase::StartWatched { pair, since_ms: now_ms };
                    tracing::info!("intimacy[npc_sex]: Jason let man {:#x} fuck Lucia (just watch)", pair.male.ped);
                } else {
                    st.phase = Phase::StartPlayer { pair, since_ms: now_ms };
                    tracing::info!("intimacy[npc_sex]: Lucia submits to man {:#x}", pair.male.ped);
                }
                START_PENDING.store(true, Ordering::Release);
                return;
            }
            // Playing Jason: he walks off from the man (Lucia follows Jason, so not her distance).
            let asked = if pair.for_jason { rva::local_player_ped().unwrap_or(0) } else { pair.female.ped };
            let walked_off = match (rva::entity_world_pos(pair.male.ped), rva::entity_world_pos(asked)) {
                (Some(m), Some(f)) => m.dist(f) > if pair.for_jason { PROMPT_WALK_OFF_JASON_M } else { PROMPT_WALK_OFF_M },
                _ => true,
            };
            if off || now_ms >= until_ms || walked_off || !pair_ok(pair) || busy() {
                audio::request_ambient_speech(pair.male.ped, &[audio::CTX_SIGH_LOW]);
                st.finish(pair, now_ms, t, 0, if pair.for_jason { "Jason said no" } else { "Lucia said no" });
            }
        }
        Phase::ToSpot { pair, pack, stage, spot, scene_ms, since_ms } => {
            if off || crate::is_scene_active() || !pair_ok(pair) {
                let why = pair_problem(pair).unwrap_or(if off { "switched off" } else { "another scene started" });
                st.finish(pair, now_ms, t, 0, &format!("interrupted on the way to the spot: {why}"));
                return;
            }
            let near = |w: Who| rva::entity_world_pos(w.ped).is_some_and(|p| p.dist(spot) <= AT_SPOT_M);
            let arrived = near(pair.male) && near(pair.female);
            if arrived || now_ms > since_ms + WALK_TO_SPOT_MS {
                tracing::info!("intimacy[npc_sex]: {} at the spot; starting", if arrived { "both" } else { "not both (10 s)" });
                st.phase = Phase::StartAmbient { pair, pack, stage, spot, scene_ms, since_ms: now_ms };
                START_PENDING.store(true, Ordering::Release);
            }
        }
        Phase::StartAmbient { pair, since_ms, .. } | Phase::StartPlayer { pair, since_ms } | Phase::StartWatched { pair, since_ms } => {
            if now_ms > since_ms + START_GRACE_MS {
                START_PENDING.store(false, Ordering::Release);
                st.finish(pair, now_ms, t, 0, "scene never started");
            }
        }
        Phase::InAmbient { .. } => {}
        Phase::InPlayer { pair } => {
            if !crate::is_scene_active() {
                let his_limp = crate::finisher::limp_times(crate::finisher::finishers_enabled()).1;
                st.finish(pair, now_ms, t, leave_after_scene_ms(t, his_limp), "Lucia's scene over");
            }
        }
    }
}

/// Picks a nude woman near the player and the nearest free man near her, and sends him over.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn begin_locked(st: &mut State, now_ms: u64, t: &Tuning) {
    let Some(player) = rva::local_player_ped() else { return };
    let Some(ppos) = rva::entity_world_pos(player) else { return };
    let ask_player = t.npc_sex_ask_player && matches!(rva::active_protagonist(), Some(rva::ActiveProtagonist::Lucia));
    let ask_jason = t.npc_sex_ask_jason && matches!(rva::active_protagonist(), Some(rva::ActiveProtagonist::Jason));

    // (who, where, she is the player, she is Lucia beside the player Jason)
    let mut women: Vec<(Who, Vec3, bool, bool)> = Vec::new();
    let mut men: Vec<(Who, Vec3)> = Vec::new();
    let mut consider = |ped: usize, pos: Vec3| {
        if pos.dist(ppos) > t.npc_sex_radius_m + t.npc_sex_approach_m || rva::is_ped_dead_or_dying(ped) || rva::ped_current_vehicle(ped).is_some() {
            return;
        }
        let Some(handle) = rva::entity_handle(ped) else { return };
        let who = Who { ped, handle };
        let is_player = ped == player;
        if rva::is_ped_female_human(ped) {
            // Her clothes may be on VISF's record (she was stripped): that does not make her busy.
            let jasons_lucia = ask_jason && !is_player && rva::is_lucia_ped(ped);
            let free = if is_player { ask_player } else { jasons_lucia || crate::witness::can_be_tasked_any_outfit(ped) };
            if free && pos.dist(ppos) <= t.npc_sex_radius_m && !on_cooldown(&st.women, ped, handle) && crate::undress::is_ped_nude(ped) {
                women.push((who, pos, is_player, jasons_lucia));
            }
        } else if !is_player
            && rva::is_ped_male_human(ped)
            && !on_cooldown(&st.men, ped, handle)
            && crate::witness::can_be_tasked(ped)
            // SAFETY: live ped, script thread, natives lock held (this whole scan is locked).
            && (t.npc_sex_police_join || !unsafe { rva::is_cop_engaged_locked(ped) })
        {
            men.push((who, pos));
        }
    };
    rva::for_each_live_ped(0, |ped, pos, _| consider(ped, pos));
    if women.is_empty() || men.is_empty() {
        return;
    }
    women.sort_by(|a, b| a.1.dist(ppos).total_cmp(&b.1.dist(ppos)));
    let Some(wi) = pick(women.len(), roll(0xF00D, now_ms)) else { return };
    let (female, fpos, player_her, for_jason) = women[wi];
    let Some(&(male, _)) = men
        .iter()
        .filter(|(m, mpos)| m.ped != female.ped && mpos.dist(fpos) <= t.npc_sex_approach_m)
        .min_by(|a, b| a.1.dist(fpos).total_cmp(&b.1.dist(fpos)))
    else {
        return;
    };
    let pair = Pair { male, female, player: player_her, for_jason };
    // He drops whatever he was doing (fleeing, fighting, phoning) and ignores the world until he
    // is sent off again (`send_off_locked`), then jogs over.
    // SAFETY: live ped read in this same locked call.
    let tasked = unsafe {
        rva::clear_ped_tasks_immediately_real_locked(male.ped, false);
        rva::set_ped_blocking_non_temp_events_locked(male.ped, true);
        if !player_her && !for_jason {
            // She stops where she is and waits for him instead of fleeing or walking off.
            rva::clear_ped_tasks_immediately_real_locked(female.ped, false);
            rva::set_ped_blocking_non_temp_events_locked(female.ped, true);
        }
        rva::task_follow_nav_mesh_to_coord_locked(male.ped, fpos, t.npc_sex_approach_speed, WALK_TIMEOUT_MS, ASK_M * 0.6, rva::DEFAULT_NAVMESH_FINAL_HEADING)
    };
    if !tasked {
        // SAFETY: as above.
        unsafe {
            rva::set_ped_blocking_non_temp_events_locked(male.ped, false);
            rva::set_ped_blocking_non_temp_events_locked(female.ped, false);
        }
        st.men.push(Cooldown { who: male, until_ms: now_ms + 30_000 });
        return;
    }
    // The game's population cleanup deletes stripped ambient women (and sometimes men) mid-scene,
    // about 40 ms after the start (`game deletes NPC scene ped` in visf.log): as mission entities
    // they are kept until `finish` hands them back.
    for w in [male, female] {
        // SAFETY: live ped read in this same locked call; the player is never claimed.
        if !((player_her || for_jason) && w == female) && unsafe { rva::claim_as_mission_entity_locked(w.ped) } {
            st.claimed.push(w);
        }
    }
    INVOLVED[0].store(male.ped, Ordering::Release);
    INVOLVED[1].store(female.ped, Ordering::Release);
    crate::vehicle_watch::on_approach(fpos, crate::now_ms());
    for anim in [t.hurt_male, t.hurt_female] {
        if anim.is_complete() && unsafe { rva::does_anim_dict_exist_locked(anim.dict) } {
            unsafe { rva::request_anim_dict_locked(anim.dict) };
        }
    }
    st.phase = Phase::Approaching { pair, since_ms: now_ms, tasked_ms: now_ms, tasked_to: fpos };
    tracing::info!(
        "intimacy[npc_sex]: man {:#x} walks over to {} {:#x} ({:.1} m, kept from cleanup: {})",
        male.ped,
        if player_her { "Lucia (player)" } else if for_jason { "Lucia (Jason's)" } else { "woman" },
        female.ped,
        rva::entity_world_pos(male.ped).map_or(0.0, |m| m.dist(fpos)),
        st.claimed.len(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_are_sorted_into_the_four_styles_from_shipped_names() {
        let c = |id, label, r| classify(id, label, r);
        assert_eq!(c("08_doggystyle_slow", "Doggystyle (Slow)", OralRole::None), Some(Style::Doggy));
        assert_eq!(c("03_missionary_slow", "Missionary (Slow)", OralRole::None), Some(Style::Missionary));
        assert_eq!(c("05_mating_press", "Mating Press", OralRole::None), Some(Style::Missionary));
        assert_eq!(c("02_kneel_oral", "Kneeling Oral", OralRole::FemaleToMale), Some(Style::Blowjob));
        assert_eq!(c("02_kneel_oral", "Kneeling Oral", OralRole::None), Some(Style::Blowjob), "no role = blowjob");
        assert_eq!(c("02_wall_deepthroat", "Wall Deepthroat", OralRole::FemaleToMale), Some(Style::Deepthroat));
        assert_eq!(c("02_table_facefuck", "Table Deepthroat", OralRole::FemaleToMale), Some(Style::Deepthroat));
    }

    #[test]
    fn oral_on_her_69_and_other_positions_are_left_out() {
        assert_eq!(classify("07_cunnilingus", "Laying Oral", OralRole::MaleToFemale), None);
        assert_eq!(classify("06_laying_oral", "69", OralRole::Mutual69), None);
        assert_eq!(classify("06_laying_oral", "69", OralRole::None), None);
        assert_eq!(classify("05_reverse_cowgirl", "Reverse Cowgirl", OralRole::None), None);
        assert_eq!(classify("01_kiss", "Standing Kiss & Foreplay", OralRole::None), None);
    }

    #[test]
    fn styles_turned_off_are_skipped_and_all_off_means_all_on() {
        let mut t = Tuning::DEFAULT;
        assert!(allowed(&t, Style::Doggy) && allowed(&t, Style::Deepthroat));
        t.npc_sex_doggy = false;
        assert!(!allowed(&t, Style::Doggy) && allowed(&t, Style::Blowjob));
        t.npc_sex_missionary = false;
        t.npc_sex_blowjob = false;
        t.npc_sex_deepthroat = false;
        assert!(allowed(&t, Style::Doggy) && allowed(&t, Style::Missionary), "all off = all on");
    }

    #[test]
    fn scenes_last_between_min_and_max_seconds() {
        let t = Tuning::DEFAULT;
        assert_eq!(scene_ms(&t, 0.0), t.npc_sex_min_secs * 1_000);
        assert_eq!(scene_ms(&t, 1.0), t.npc_sex_max_secs * 1_000);
        let mid = scene_ms(&t, 0.5);
        assert!(mid > 5_000 && mid < 10_000, "{mid}");
    }

    #[test]
    fn he_waits_for_his_after_scene_animations_before_walking_off() {
        let mut t = Tuning::DEFAULT;
        t.hurt_male = crate::extra_switches::GameAnim::NONE;
        assert_eq!(leave_after_scene_ms(&t, 0), LEAVE_AFTER_SCENE_MS, "nothing to wait for");
        assert_eq!(leave_after_scene_ms(&t, 3_000), crate::limp::busy_ms(3_000), "his limp and stand-up");
        t.hurt_male = crate::extra_switches::GameAnim { dict: 1, clip: 2, reverse: false };
        t.hurt_delay_ms = 2_000;
        assert_eq!(leave_after_scene_ms(&t, 0), 2_000 + AFTER_ANIM_ALLOW_MS);
        assert_eq!(leave_after_scene_ms(&t, 3_000), crate::limp::busy_ms(3_000) + 2_000 + AFTER_ANIM_ALLOW_MS);
    }

    /// A test world: flat floor at z = 0 (standing z ~0.96), a wall along x = `wall_x`, and a
    /// step up to `step_z` for x < `step_x`.
    fn world(wall_x: f32, step_x: f32, step_z: f32) -> (impl Fn(Vec3, Vec3) -> bool, impl Fn(f32, f32, f32) -> Option<f32>) {
        let hit = move |a: Vec3, b: Vec3| (a.x - wall_x) * (b.x - wall_x) <= 0.0;
        let floor = move |x: f32, _y: f32, _z: f32| Some(if x < step_x { step_z } else { 0.0 });
        (hit, floor)
    }

    #[test]
    fn open_ground_uses_her_own_spot() {
        let (hit, floor) = world(100.0, -100.0, 0.0);
        let at = find_clear_spot(Vec3::new(0.0, 0.0, 0.96), 1.15, hit, floor).expect("room");
        assert!(at.x.abs() < 1e-4 && at.y.abs() < 1e-4 && (at.z - 0.96).abs() < 1e-4);
    }

    #[test]
    fn next_to_a_wall_they_move_away_from_it() {
        let (hit, floor) = world(0.5, -100.0, 0.0);
        let at = find_clear_spot(Vec3::new(0.0, 0.0, 0.96), 1.15, hit, floor).expect("room further out");
        assert!(at.x <= 0.5 - 1.15, "whole pose clear of the wall, got x = {}", at.x);
    }

    #[test]
    fn a_step_under_the_pose_rules_the_spot_out() {
        let (hit, floor) = world(100.0, 0.6, 0.4);
        let at = find_clear_spot(Vec3::new(1.0, 0.0, 1.36), 0.75, hit, floor).expect("room on the upper level");
        assert!(at.x - 0.75 >= 0.6 - 1e-4 || at.x + 0.75 <= 0.6, "pose straddles the step at x = {}", at.x);
    }

    #[test]
    fn in_a_narrow_alley_they_walk_out_to_the_open_end() {
        // Walls at x = -1 and x = 1 for y < 3 (2 m wide, too narrow to lie down), open beyond.
        let hit = |a: Vec3, b: Vec3| {
            [-1.0f32, 1.0].iter().any(|&wx| {
                if (a.x - wx) * (b.x - wx) > 0.0 || (a.x - b.x).abs() < 1e-6 {
                    return false;
                }
                let y = a.y + (b.y - a.y) * (wx - a.x) / (b.x - a.x);
                y < 3.0
            })
        };
        let floor = |_: f32, _: f32, _: f32| Some(0.0);
        let at = find_clear_spot(Vec3::new(0.0, 0.0, 0.96), 1.15, hit, floor).expect("room at the alley's end");
        // Beyond the old 1.6 m reach, toward the open end, within the 6 m search.
        assert!(at.y >= 2.5 && at.y <= 6.0 + 1e-4 && at.x.abs() < 1.0, "got ({}, {})", at.x, at.y);
    }

    #[test]
    fn boxed_in_finds_nothing() {
        let hit = |_: Vec3, _: Vec3| true;
        let floor = |_: f32, _: f32, _: f32| Some(0.0);
        assert_eq!(find_clear_spot(Vec3::new(0.0, 0.0, 0.96), 0.75, hit, floor), None);
        let (hit, _) = world(100.0, -100.0, 0.0);
        assert_eq!(find_clear_spot(Vec3::new(0.0, 0.0, 0.96), 0.75, hit, |_, _, _| None), None, "no floor");
    }

    #[test]
    fn picks_stay_in_range_and_empty_lists_pick_nothing() {
        assert_eq!(pick(0, 0.5), None);
        assert_eq!(pick(4, 0.0), Some(0));
        assert_eq!(pick(4, 1.0), Some(3));
        assert_eq!(pick(4, 0.5), Some(2));
    }

    #[test]
    fn shipped_packs_offer_every_style_on_the_floor() {
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        let Ok(dirs) = std::fs::read_dir(root) else { return };
        let mut paths: Vec<_> = dirs.flatten().map(|e| e.path()).filter(|p| p.join("pack.json").is_file()).collect();
        paths.sort();
        let packs: Vec<AnimPack> = paths.iter().filter_map(|p| crate::pack::load_pack_dir(p).ok()).collect();
        let t = Tuning::DEFAULT;
        let found = candidate_stages(&packs, |p| p.anchor_type.is_empty() || p.anchor_type.eq_ignore_ascii_case("bed"), &t);
        let styles: Vec<Style> = found
            .iter()
            .filter_map(|&(p, s)| {
                let st = &packs[p].stages[s];
                classify(&st.id, &st.label, st.oral_role)
            })
            .collect();
        for want in [Style::Doggy, Style::Missionary, Style::Blowjob] {
            assert!(styles.contains(&want), "no {want:?} stage in the bed packs");
        }
    }

    #[test]
    fn a_finished_encounter_rests_both_and_sends_him_off() {
        let t = Tuning::DEFAULT;
        let mut st = State::new();
        let pair = Pair { male: Who { ped: 0x10, handle: 1 }, female: Who { ped: 0x20, handle: 2 }, player: false, for_jason: false };
        st.phase = Phase::InAmbient { pair };
        st.finish(pair, 1_000, &t, 1_500, "test");
        assert_eq!(st.phase, Phase::Idle);
        assert!(on_cooldown(&st.men, 0x10, 1) && !on_cooldown(&st.men, 0x10, 9), "handle guards reused slots");
        assert!(on_cooldown(&st.women, 0x20, 2));
        assert_eq!(st.men[0].until_ms, 1_000 + t.npc_sex_cooldown_secs * 1_000);
        assert!(st.npc_cooldown_at_least_two_minutes(&t));
        assert_eq!(st.leaving[0].at_ms, 2_500);
    }

    impl State {
        fn npc_cooldown_at_least_two_minutes(&self, t: &Tuning) -> bool {
            t.npc_sex_cooldown_secs >= 120 && self.men.iter().all(|c| c.until_ms >= 120_000)
        }
    }
}
