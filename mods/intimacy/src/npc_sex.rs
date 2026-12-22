//! NPCs ask nude women for sex.
//!
//! Every `check_seconds`, may pick a nude woman near the player (not dead, on foot) and the nearest
//! free man near her. He walks over and asks. An NPC woman says yes with `accept_chance`; then they
//! have sex where she stands for `min_seconds`..`max_seconds` with a doggy style, missionary,
//! blowjob or deepthroat stage, as an *ambient* scene (`crate::start_ambient_scene`): no camera,
//! controls, prompts or rewards, so the player carries on playing. When the time is up they get the
//! player's finisher (build-up, shakes, yells, mess, recovery) and get-up, plus the `[getup]` /
//! `[hurt_anim]` game animations (`lib.rs` `tick_ambient`). Afterwards (or after a no) he
//! walks away and does not ask anyone again for `cooldown_seconds` (at least 2 minutes); she is not
//! asked again for `female_cooldown_seconds`.
//!
//! Playing a nude Lucia (`ask_player = 1`), men ask her too. The Accept prompt (Y / E, the Flirt
//! prompt slot, which only Jason uses otherwise) stays up for `prompt_seconds`. Accepting starts a
//! normal VISF scene with full controls, and he pays her (`lucia_pay_min` / `lucia_pay_max`) when
//! it is finished; letting the prompt run out or walking away is a no.
//!
//! One encounter at a time (VISF binds one scene at a time); the player's own scenes always win
//! and end an ambient one. Never during the player's scene, dances, club shifts or a menu.
//!
//! Switch: `intimacy.npc_sex`. Numbers: `[npc_sex]` in `intimacy-tuning.ini`.
//! Script thread (`pump_script_thread_locked`, under `RVA_NATIVES_LOCK`): scans, walking, speech.
//! Frame thread (`tick_frame`): the prompt and starting scenes, like every other scene start.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use crate::audio;
use crate::math::Vec3;
use crate::pack::{AnimPack, OralRole};
use crate::rva;
use crate::tuning::Tuning;

/// Time between two steps of an encounter on the script thread.
const PUMP_EVERY_MS: u64 = 250;
/// He asks once this close to her.
const ASK_M: f32 = 1.6;
/// How long he talks before she answers.
const ASK_MS: u64 = 1_500;
/// Walk-over task: re-issued this often, or when she moved this far.
const RETASK_MS: u64 = 2_000;
const RETASK_MOVED_M: f32 = 1.5;
const WALK_SPEED: f32 = 1.0;
const WALK_TIMEOUT_MS: i32 = 30_000;
/// After a scene he leaves this long after release (the unlock and clothes restore run first).
const LEAVE_AFTER_SCENE_MS: u64 = 1_500;
/// Time given to a `[getup]` / `[hurt_anim]` game animation before he is sent walking.
const AFTER_ANIM_ALLOW_MS: u64 = 5_000;
/// A man who cannot be tasked yet is retried this long, then let go.
const LEAVE_GRACE_MS: u64 = 5_000;
/// A scene the frame thread did not start within this long is given up.
const START_GRACE_MS: u64 = 3_000;
/// Playing Lucia, walking this far from him says no.
const PROMPT_WALK_OFF_M: f32 = 4.0;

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
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Idle,
    Approaching { pair: Pair, since_ms: u64, tasked_ms: u64, tasked_to: Vec3 },
    Asking { pair: Pair, until_ms: u64 },
    Prompt { pair: Pair, until_ms: u64 },
    StartAmbient { pair: Pair, pack: usize, stage: usize, scene_ms: u64, since_ms: u64 },
    StartPlayer { pair: Pair, since_ms: u64 },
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
}

struct State {
    phase: Phase,
    men: Vec<Cooldown>,
    women: Vec<Cooldown>,
    leaving: Vec<Leave>,
    next_check_ms: u64,
}

impl State {
    const fn new() -> Self {
        Self { phase: Phase::Idle, men: Vec::new(), women: Vec::new(), leaving: Vec::new(), next_check_ms: 0 }
    }

    /// Ends the encounter: both get their cooldown, he walks away after `leave_in_ms`.
    fn finish(&mut self, pair: Pair, now_ms: u64, t: &Tuning, leave_in_ms: u64, why: &str) {
        self.men.push(Cooldown { who: pair.male, until_ms: now_ms + t.npc_sex_cooldown_secs * 1_000 });
        self.women.push(Cooldown { who: pair.female, until_ms: now_ms + t.npc_sex_female_cooldown_secs * 1_000 });
        // Either may have been deleted by the game (`undress::hook_destroy_ped`).
        let pos = |w: Who| if live(w) { rva::entity_world_pos(w.ped) } else { None };
        let from = pos(pair.female).or_else(|| pos(pair.male)).unwrap_or(Vec3::ZERO);
        self.leaving.push(Leave { who: pair.male, at_ms: now_ms + leave_in_ms, from });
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

/// The Flirt prompt shows this module's Accept label right now.
pub fn owns_flirt_prompt() -> bool {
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
            let t = crate::tuning::get();
            let wait = if finished { leave_after_scene_ms(&t) } else { LEAVE_AFTER_SCENE_MS };
            st.finish(pair, crate::now_ms(), &t, wait, if finished { "done" } else { "cut short" });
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

/// How long after a finished scene he waits before walking away: long enough for his `[getup]`
/// and `[hurt_anim]` game animations (when set) to play, so the walk does not cut them off.
fn leave_after_scene_ms(t: &Tuning) -> u64 {
    let mut wait = LEAVE_AFTER_SCENE_MS;
    if t.getup_male.is_complete() {
        wait = wait.max(450 + AFTER_ANIM_ALLOW_MS);
    }
    if t.hurt_male.is_complete() {
        wait = wait.max(t.hurt_delay_ms + AFTER_ANIM_ALLOW_MS);
    }
    wait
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
    let t = crate::tuning::get();
    match st.phase {
        Phase::StartAmbient { pair, pack, stage, scene_ms, .. } => {
            if live(pair.male) && live(pair.female) && crate::start_ambient_scene(pair.male.ped, pair.female.ped, pack, stage, now_ms + scene_ms) {
                st.phase = Phase::InAmbient { pair };
            } else {
                st.finish(pair, now_ms, &t, 0, "scene could not start");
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
    let t = crate::tuning::get();
    st.men.retain(|c| now_ms < c.until_ms);
    st.women.retain(|c| now_ms < c.until_ms);
    let off = !enabled() || !crate::is_enabled();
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
    st.leaving.retain(|l| {
        if now_ms < l.at_ms {
            return true;
        }
        if !live(l.who) || now_ms > l.at_ms + LEAVE_GRACE_MS {
            return false;
        }
        if !crate::witness::can_be_tasked(l.who.ped) {
            return true;
        }
        let Some(pos) = rva::entity_world_pos(l.who.ped) else { return false };
        let to = away_from(pos, l.from, t.npc_sex_walk_away_m);
        // SAFETY: live ped, script thread, natives lock held.
        unsafe {
            rva::task_follow_nav_mesh_to_coord_locked(l.who.ped, to, WALK_SPEED, WALK_TIMEOUT_MS, 2.0, rva::DEFAULT_NAVMESH_FINAL_HEADING);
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
    crate::undress::is_ped_nude(pair.female.ped)
}

/// # Safety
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
            if off || crate::is_scene_active() || !pair_ok(pair) || now_ms > since_ms + t.npc_sex_approach_timeout_secs * 1_000 {
                st.finish(pair, now_ms, t, 0, "gave up walking over");
                return;
            }
            let (Some(mpos), Some(fpos)) = (rva::entity_world_pos(pair.male.ped), rva::entity_world_pos(pair.female.ped)) else {
                st.finish(pair, now_ms, t, 0, "lost track");
                return;
            };
            if mpos.dist(fpos) <= ASK_M {
                // SAFETY: both live, script thread, lock held.
                unsafe {
                    rva::task_turn_ped_to_face_entity_locked(pair.male.ped, pair.female.ped, (ASK_MS + 1_000) as i32);
                    if !pair.player {
                        rva::task_turn_ped_to_face_entity_locked(pair.female.ped, pair.male.ped, (ASK_MS + 1_000) as i32);
                    }
                }
                audio::request_ambient_speech(pair.male.ped, &[audio::CTX_GREET_FRIENDLY]);
                st.phase = Phase::Asking { pair, until_ms: now_ms + ASK_MS };
                tracing::info!("intimacy[npc_sex]: man {:#x} asks woman {:#x}", pair.male.ped, pair.female.ped);
            } else if now_ms >= tasked_ms + RETASK_MS || fpos.dist(tasked_to) > RETASK_MOVED_M {
                // SAFETY: live ped, script thread, lock held.
                unsafe {
                    rva::task_follow_nav_mesh_to_coord_locked(pair.male.ped, fpos, WALK_SPEED, WALK_TIMEOUT_MS, ASK_M * 0.6, rva::DEFAULT_NAVMESH_FINAL_HEADING);
                }
                st.phase = Phase::Approaching { pair, since_ms, tasked_ms: now_ms, tasked_to: fpos };
            }
        }
        Phase::Asking { pair, until_ms } => {
            if off || crate::is_scene_active() || !pair_ok(pair) {
                st.finish(pair, now_ms, t, 0, "interrupted while asking");
                return;
            }
            if now_ms < until_ms {
                return;
            }
            if pair.player {
                crate::prompt::set_flirt_prompt(Some("Accept His Offer"));
                PROMPT_ACCEPTED.store(false, Ordering::Release);
                PROMPT_SHOWN.store(true, Ordering::Release);
                let name = crate::tuning::names().lucia;
                crate::undress::request_toast(
                    &name.to_uppercase(),
                    &format!("A man asks {name} for sex. Y / E: accept. Walk away to say no."),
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
                        pick(c.len(), roll(pair.male.handle, now_ms)).map(|i| c[i])
                    })
                    .flatten()
                })
                .flatten();
            match stage {
                Some((pack, stage)) => {
                    audio::request_ambient_speech(pair.female.ped, &[audio::CTX_LAUGH_INTIMATE, audio::CTX_GREET_FRIENDLY]);
                    let ms = scene_ms(t, roll(pair.female.handle ^ pair.male.handle, now_ms));
                    st.phase = Phase::StartAmbient { pair, pack, stage, scene_ms: ms, since_ms: now_ms };
                    START_PENDING.store(true, Ordering::Release);
                }
                None => {
                    if says_yes {
                        tracing::warn!("intimacy[npc_sex]: no doggy/missionary/blowjob/deepthroat stage in the loaded packs");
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
                st.phase = Phase::StartPlayer { pair, since_ms: now_ms };
                START_PENDING.store(true, Ordering::Release);
                tracing::info!("intimacy[npc_sex]: Lucia accepted man {:#x}", pair.male.ped);
                return;
            }
            let walked_off = match (rva::entity_world_pos(pair.male.ped), rva::entity_world_pos(pair.female.ped)) {
                (Some(m), Some(f)) => m.dist(f) > PROMPT_WALK_OFF_M,
                _ => true,
            };
            if off || now_ms >= until_ms || walked_off || !pair_ok(pair) || busy() {
                audio::request_ambient_speech(pair.male.ped, &[audio::CTX_SIGH_LOW]);
                st.finish(pair, now_ms, t, 0, "Lucia said no");
            }
        }
        Phase::StartAmbient { pair, since_ms, .. } | Phase::StartPlayer { pair, since_ms } => {
            if now_ms > since_ms + START_GRACE_MS {
                START_PENDING.store(false, Ordering::Release);
                st.finish(pair, now_ms, t, 0, "scene never started");
            }
        }
        Phase::InAmbient { .. } => {}
        Phase::InPlayer { pair } => {
            if !crate::is_scene_active() {
                st.finish(pair, now_ms, t, leave_after_scene_ms(t), "Lucia's scene over");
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

    let mut women: Vec<(Who, Vec3, bool)> = Vec::new();
    let mut men: Vec<(Who, Vec3)> = Vec::new();
    let mut consider = |ped: usize, pos: Vec3| {
        if pos.dist(ppos) > t.npc_sex_radius_m + t.npc_sex_approach_m || rva::is_ped_dead_or_dying(ped) || rva::ped_current_vehicle(ped).is_some() {
            return;
        }
        let Some(handle) = rva::entity_handle(ped) else { return };
        let who = Who { ped, handle };
        let is_player = ped == player;
        if rva::is_ped_female_human(ped) {
            let free = if is_player { ask_player } else { crate::witness::can_be_tasked(ped) };
            if free && pos.dist(ppos) <= t.npc_sex_radius_m && !on_cooldown(&st.women, ped, handle) && crate::undress::is_ped_nude(ped) {
                women.push((who, pos, is_player));
            }
        } else if !is_player && rva::is_ped_male_human(ped) && !on_cooldown(&st.men, ped, handle) && crate::witness::can_be_tasked(ped) {
            men.push((who, pos));
        }
    };
    rva::for_each_live_ped(0, |ped, pos, _| consider(ped, pos));
    if women.is_empty() || men.is_empty() {
        return;
    }
    women.sort_by(|a, b| a.1.dist(ppos).total_cmp(&b.1.dist(ppos)));
    let Some(wi) = pick(women.len(), roll(0xF00D, now_ms)) else { return };
    let (female, fpos, player_her) = women[wi];
    let Some(&(male, _)) = men
        .iter()
        .filter(|(m, mpos)| m.ped != female.ped && mpos.dist(fpos) <= t.npc_sex_approach_m)
        .min_by(|a, b| a.1.dist(fpos).total_cmp(&b.1.dist(fpos)))
    else {
        return;
    };
    let pair = Pair { male, female, player: player_her };
    // SAFETY: live ped read in this same locked call.
    if !unsafe {
        rva::task_follow_nav_mesh_to_coord_locked(male.ped, fpos, WALK_SPEED, WALK_TIMEOUT_MS, ASK_M * 0.6, rva::DEFAULT_NAVMESH_FINAL_HEADING)
    } {
        st.men.push(Cooldown { who: male, until_ms: now_ms + 30_000 });
        return;
    }
    INVOLVED[0].store(male.ped, Ordering::Release);
    INVOLVED[1].store(female.ped, Ordering::Release);
    st.phase = Phase::Approaching { pair, since_ms: now_ms, tasked_ms: now_ms, tasked_to: fpos };
    tracing::info!(
        "intimacy[npc_sex]: man {:#x} walks over to {} {:#x} ({:.1} m)",
        male.ped,
        if player_her { "Lucia (player)" } else { "woman" },
        female.ped,
        rva::entity_world_pos(male.ped).map_or(0.0, |m| m.dist(fpos)),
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
        t.hurt_male = crate::tuning::GameAnim::NONE;
        t.getup_male = t.hurt_male;
        assert_eq!(leave_after_scene_ms(&t), LEAVE_AFTER_SCENE_MS, "nothing to wait for");
        t.hurt_male = crate::tuning::GameAnim { dict: 1, clip: 2, reverse: false };
        t.hurt_delay_ms = 2_000;
        assert_eq!(leave_after_scene_ms(&t), 2_000 + AFTER_ANIM_ALLOW_MS);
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
        let pair = Pair { male: Who { ped: 0x10, handle: 1 }, female: Who { ped: 0x20, handle: 2 }, player: false };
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
