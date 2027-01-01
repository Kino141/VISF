//! Lucia's stage show while playing Jason: in any supported strip club, with Lucia near, Jason
//! looks at a stage pole, the Delights Cabaret cage or the NINE1NINE sky stage and sends her up. She gets the same choices as on her own shift:
//! - the clock-in modal (`Clock In (Stage Lingerie)` / `Clock In (Keep Current Outfit)` / `Not Now`);
//! - on stage, `[Y/E] Next Pole Move`, `[X/G] Strip / Restore Outfit` (clothed -> topless -> nude)
//!   and `[B] Stop Lucia`.
//!
//! The pole prompt shows only while Jason holds LT and looks at the pole (like talking to people),
//! and the pole scan runs only then. The *Lucia Stage Show* switch turns all of it off.
//!
//! At the cage she and the club's cage dancer play upstream's paired cage poses together; on the
//! sky stage (which cannot be walked to) she walks to its foot and is put up on it, the way her own
//! shift does, and plays her twerk moves; she is put back down when the show ends.
//!
//! Each pole move plays once, then she stands for *Pause Between Moves* and starts the next.
//! Up to *Watching Men* men walk to the stage edge, play make-it-rain clips and throw bills. Every
//! *Tip Every* she earns a stage tip into the wallet (upstream's shift formula, scaled to *Tip
//! Amount*). The tip gets *Jason Hypes Her* extra while Jason is within *Hype Range* of the pole.
//! The show runs until Jason leaves the club. Then she gets dressed, the men go back to what they
//! were doing, the shift summary shows, and she runs after him on foot and rejoins him.
//!
//! The on-stage prompts show only while Jason is within *Hype Range*. Further away, Jason's own
//! club prompts (lap dances, VIP) work as usual.
//!
//! **Shift mode** (`lucia_shift.dll`, [`start_shift_locked`]): the add-on that sends Lucia to work
//! a club shift starts the same show when Jason walks into her club. She is put straight on the
//! spot in her stage lingerie (no prompt, no modal), tips go to [`take_shift_tips`] for the
//! add-on to pay into her own wallet instead of Jason's, and when Jason leaves she stays where she
//! is (no summary, no run after him); [`shift_end_reason`] tells the add-on why the show ended.
//!
//! Everything runs on the script thread with the natives lock held (`undress::fork_pump`), the
//! same place upstream drives the stage crowd. The pole placement, move list, crowd spots and tip
//! formula are upstream's (`escort.rs`, `strip_club.rs`), shared with `pub(crate)`.
//! (Kino141 fork addition.)

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use crate::escort::{self, NativeDanceMove, POLE_MOVES};
use crate::extra_switches::{self, Tuning};
use crate::math::{Vec3, joaat32};
use crate::native_ui::KitchenChoice;
use crate::pack::StripLevel;
use crate::rva::{self, ANIM_FLAG_EXTRACT_INITIAL_OFFSET, ANIM_FLAG_NOT_INTERRUPTABLE, ANIM_FLAG_OVERRIDE_PHYSICS};
use crate::rva::{ANIM_FLAG_USE_KINEMATIC_PHYSICS, TASK_ID_SCRIPTED_ANIM};
use crate::strip_club::{self, CLUB_VENUES, CROWD_RAIN_CLIPS, MAX_STAGE_CROWD};
use crate::undress;

const PED_HALF_HEIGHT: f32 = 0.965;
/// How far away Lucia may be for the prompt to show.
const LUCIA_NEAR_M: f32 = 15.0;
/// How often the idle check runs while Jason is not in a club with Lucia.
const IDLE_CHECK_MS: u64 = 600;
/// How often the pole scan runs while LT is held (it casts ~100 rays).
const POLE_SCAN_MS: u64 = 500;
/// The pole as an aim target: radius around its axis and half height around its centre.
const POLE_AIM_RADIUS_M: f32 = 0.45;
const POLE_AIM_HALF_H_M: f32 = 2.2;
/// How far from the cage centre Jason may look at it from.
const CAGE_LOOK_M: f32 = 9.0;
const MODAL_TIMEOUT_MS: u64 = 60_000;
const WALK_TIMEOUT_MS: u64 = 15_000;
const WALK_RETASK_MS: u64 = 3_000;
const DICT_TIMEOUT_MS: u64 = 5_000;
/// A move counts as ended once the scripted-anim task is gone this long after dispatch.
const MOVE_MIN_MS: u64 = 500;
/// A move longer than this is cut (looping poses play one cycle, but a clip that never reports
/// an end must not stall the show).
const MOVE_MAX_MS: u64 = 90_000;
/// Jason must be outside the club this long before the show ends (doorway flicker).
const LEFT_CLUB_MS: u64 = 1_500;
const RUN_SPEED: f32 = 3.0;
const RUN_RETASK_MS: u64 = 2_000;
/// She has caught up within this distance.
const CAUGHT_UP_M: f32 = 4.0;
const RUN_TIMEOUT_MS: u64 = 90_000;
const RECRUIT_EVERY_MS: u64 = 1_500;
const CROWD_ARRIVE_M: f32 = 1.55;
const CROWD_WALK_TIMEOUT_MS: u64 = 25_000;
const CROWD_CLIP_SWAP_MS: u64 = 7_500;
/// Upstream's hype steps per tip (`strip_club.rs`), doubled while Jason hypes her.
const HYPE_STEP: u32 = 6;
const HYPE_START: u32 = 25;
/// Upstream's tip formula tops out at this, at full hype, 4 men, nude.
const UPSTREAM_TOP_TIP: u32 = 75;
/// Shift mode: how far from Jason (who just walked in) a stage pole may be.
const SHIFT_POLE_REACH_M: f32 = 45.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outfit {
    StageLingerie,
    KeepCurrent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Strip {
    Clothed,
    TopOff,
    Nude,
}

impl Strip {
    fn next(self) -> Self {
        match self {
            Strip::Clothed => Strip::TopOff,
            Strip::TopOff => Strip::Nude,
            Strip::Nude => Strip::Clothed,
        }
    }
    /// Upstream's `outfit_stage` for the tip formula.
    fn stage(self) -> u8 {
        match self {
            Strip::Clothed => 0,
            Strip::TopOff => 1,
            Strip::Nude => 2,
        }
    }
}

/// What she performs at.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Pole,
    /// Delights Cabaret's cage, with the club's cage dancer as her partner; she stands at `stand`.
    Cage { partner: usize, stand: Vec3, yaw: f32 },
    /// NINE1NINE's sky stage: she is put at `stand` from its foot `base`.
    SkyStage { stand: Vec3, yaw: f32, base: Vec3 },
}

/// NINE1NINE sky stage: `(dict, clip, label)`, solo clips played in place (no pole, no partner).
/// Standing Twerk and the four sexy hip-hop dances (verified by the lucia-emotes catalog,
/// `tools-kinos/intimacy/anim_hashes.csv`). A clip this game build lacks is skipped and logged.
const SKY_STAGE_MOVES: &[(&str, &str, &str)] = &[
    ("scripted@non_interactive_events@ped_twerk@showoff_twerk", "1f_standing_loop_ped_00", "Standing Twerk"),
    ("ambient@scenarios@stand@dance@hiphop@sexy@low@female_a@average@base", "base", "Sexy Hip-Hop (Low)"),
    ("ambient@scenarios@stand@dance@hiphop@sexy@med@female_a@average@base", "base", "Sexy Hip-Hop (Med)"),
    ("ambient@scenarios@stand@dance@hiphop@sexy@high@female_a@average@base", "base", "Sexy Hip-Hop (High)"),
    ("ambient@scenarios@stand@dance@hiphop@sexy@max@female_a@average@base", "base", "Sexy Hip-Hop (Max)"),
];

impl Spot {
    fn moves(self) -> usize {
        match self {
            Spot::Pole => POLE_MOVES.len(),
            Spot::Cage { .. } => strip_club::LUCIA_CAGE_MOVES.len(),
            Spot::SkyStage { .. } => SKY_STAGE_MOVES.len(),
        }
    }
    /// Lucia's `(dict, clip, label)` for move `idx`.
    fn anim(self, idx: usize) -> (u32, u32, &'static str) {
        match self {
            Spot::Pole => {
                let mv = POLE_MOVES[idx % POLE_MOVES.len()];
                (mv.resolved_dict_hash(), joaat32(mv.clip), mv.label)
            }
            Spot::Cage { .. } => {
                let (c, label) = strip_club::LUCIA_CAGE_MOVES[idx % strip_club::LUCIA_CAGE_MOVES.len()];
                (joaat32(strip_club::CAGE_DICTS[0]), joaat32(c), label)
            }
            Spot::SkyStage { .. } => {
                let (d, c, label) = SKY_STAGE_MOVES[idx % SKY_STAGE_MOVES.len()];
                (joaat32(d), joaat32(c), label)
            }
        }
    }
    fn send_label(self) -> &'static str {
        match self {
            Spot::Pole => "Send Lucia to the Pole",
            Spot::Cage { .. } => "Send Lucia to the Cage",
            Spot::SkyStage { .. } => "Send Lucia on Stage",
        }
    }
    fn next_label(self) -> &'static str {
        match self {
            Spot::Pole => "Next Pole Move",
            Spot::Cage { .. } => "Next Cage Dance",
            Spot::SkyStage { .. } => "Next Dance",
        }
    }
    fn word(self) -> &'static str {
        match self {
            Spot::Pole => "pole",
            Spot::Cage { .. } => "cage",
            Spot::SkyStage { .. } => "sky stage",
        }
    }
}

/// Where the show is: a stage pole, the cage or the sky stage.
#[derive(Clone, Copy, Debug)]
struct Pole {
    kind: Spot,
    pos: Vec3,
    floor_z: f32,
    /// Ped-centre height of the club's main floor (NaN = unknown: upstream's spots fall back to
    /// just below the stage).
    club_floor_z: f32,
    interior: i32,
    venue: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum MoveState {
    /// Streaming the move's dictionary.
    Loading { since_ms: u64 },
    Playing { since_ms: u64 },
    /// Standing after a move; the next starts at `until_ms`.
    Resting { until_ms: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Idle,
    /// The clock-in modal is open.
    Modal { since_ms: u64 },
    /// She walks to the pole.
    Walking { since_ms: u64, tasked_ms: u64 },
    Dancing { move_idx: usize, state: MoveState },
    /// Jason left the club: she runs after him.
    Running { since_ms: u64, tasked_ms: u64 },
}

#[derive(Clone, Copy, Debug)]
struct Man {
    ped: usize,
    slot: usize,
    since_ms: u64,
    arrived: bool,
    /// Turned to face her; the clip starts after.
    turned_ms: u64,
    clip: usize,
    clip_ms: u64,
}

struct Show {
    phase: Phase,
    lucia: usize,
    pole: Option<Pole>,
    outfit: Outfit,
    strip: Strip,
    hype: u32,
    tips_usd: u32,
    tips: u32,
    crowd: Vec<Man>,
    slots: [Vec3; MAX_STAGE_CROWD],
    next_tip_ms: u64,
    next_recruit_ms: u64,
    left_club_ms: u64,
    /// Lucia was in Jason's group; she is put back when she catches up.
    regroup: bool,
    /// She was put up on the sky stage from here; she is put back when the show ends.
    ground_return: Option<Vec3>,
    /// Restore the stage lingerie after a restore-all (the undress restore runs first).
    reapply_lingerie_ms: u64,
    rain_variant: usize,
    last_scan_ms: u64,
    scanned: Option<Pole>,
    /// Stage poles found this session: `(venue, seed it was found from, the pole)`. `None` = that
    /// seed had no pole near it (so it is not probed again).
    poles: Vec<(usize, Vec3, Option<PoleSpot>)>,
    /// The last idle gate logged (only changes are logged).
    idle_reason: &'static str,
    /// The prompts last applied (primary, secondary, cancel).
    shown: (Option<&'static str>, Option<&'static str>, Option<&'static str>),
    /// Started by `lucia_shift.dll` ([`start_shift_locked`]).
    shift: bool,
}

impl Show {
    const fn new() -> Self {
        Self {
            phase: Phase::Idle,
            lucia: 0,
            pole: None,
            outfit: Outfit::StageLingerie,
            strip: Strip::Clothed,
            hype: HYPE_START,
            tips_usd: 0,
            tips: 0,
            crowd: Vec::new(),
            slots: [Vec3::ZERO; MAX_STAGE_CROWD],
            next_tip_ms: 0,
            next_recruit_ms: 0,
            left_club_ms: 0,
            regroup: false,
            ground_return: None,
            reapply_lingerie_ms: 0,
            rain_variant: 0,
            last_scan_ms: 0,
            scanned: None,
            poles: Vec::new(),
            idle_reason: "",
            shown: (None, None, None),
            shift: false,
        }
    }
}

static SHOW: Mutex<Show> = Mutex::new(Show::new());
/// Jason is in a club with Lucia near, or the show runs: pump every frame.
static ARMED: AtomicBool = AtomicBool::new(false);
/// Our prompts are on screen: Jason's patron prompts stand down (`strip_club.rs`).
static OWNS_PROMPTS: AtomicBool = AtomicBool::new(false);
static NEXT_IDLE_CHECK_MS: AtomicU64 = AtomicU64::new(0);
/// Up to four men in the stage crowd (for `witness::can_be_tasked`).
static CROWD: [AtomicUsize; MAX_STAGE_CROWD] = [const { AtomicUsize::new(0) }; MAX_STAGE_CROWD];
/// Shift mode: tip dollars not yet taken by the add-on ([`take_shift_tips`]).
static SHIFT_TIPS: AtomicU32 = AtomicU32::new(0);
/// Shift mode: why the last shift show ended ([`shift_end`]), until the add-on reads it.
static SHIFT_END: AtomicU32 = AtomicU32::new(shift_end::NONE);
/// A shift show is on (starting, walking or dancing).
static SHIFT_ON: AtomicBool = AtomicBool::new(false);
/// Lucia Shift (`lucia_shift.dll`) has her on a shift, from the send until it is over
/// ([`set_shift_busy`]).
static ADDON_SHIFT: AtomicBool = AtomicBool::new(false);
/// Jason was told this shift that Lucia is at work, not free for his stage show.
static AT_WORK_TOLD: AtomicBool = AtomicBool::new(false);

/// What Lucia is busy with. Jason's own stage show and a Lucia Shift never run together: each
/// refuses to start while the other is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub(crate) enum LuciaBusy {
    Free = 0,
    /// Jason's own stage show (from the clock-in modal until it is over).
    StageShow = 1,
    /// A Lucia Shift, the whole shift (on the pole, hidden away, coming back).
    Shift = 2,
}

fn busy_of(st: &Show, addon_shift: bool) -> LuciaBusy {
    if addon_shift {
        LuciaBusy::Shift
    } else if st.phase != Phase::Idle && !st.shift {
        LuciaBusy::StageShow
    } else {
        LuciaBusy::Free
    }
}

/// What Lucia is busy with now.
pub(crate) fn lucia_busy() -> LuciaBusy {
    let addon_shift = ADDON_SHIFT.load(Ordering::Acquire);
    SHOW.try_lock().map_or(if addon_shift { LuciaBusy::Shift } else { LuciaBusy::Free }, |st| busy_of(&st, addon_shift))
}

/// Lucia Shift marks her shift on (`on`) or over. A shift is not marked while Jason's stage show
/// runs. Returns what she was busy with before.
pub(crate) fn set_shift_busy(on: bool) -> LuciaBusy {
    let before = lucia_busy();
    if on && before == LuciaBusy::StageShow {
        return before;
    }
    if ADDON_SHIFT.swap(on, Ordering::AcqRel) != on {
        tracing::info!("intimacy[lucia_stage]: Lucia busy: {:?}", if on { LuciaBusy::Shift } else { LuciaBusy::Free });
    }
    if !on {
        AT_WORK_TOLD.store(false, Ordering::Release);
    }
    before
}

/// [`shift_end_reason`] codes.
pub mod shift_end {
    pub const NONE: u32 = 0;
    /// Jason left the club: the shift goes on.
    pub const LEFT_CLUB: u32 = 1;
    /// Jason pressed Stop Lucia: he takes her off the shift.
    pub const STOPPED: u32 = 2;
    /// Anything else (Lucia gone, the switch off, Jason not the player).
    pub const OTHER: u32 = 3;
}

/// [`start_shift_locked`] results.
pub mod shift_start {
    /// The show is starting.
    pub const STARTED: i32 = 1;
    /// Not now (Jason not in that club yet, no free spot found): try again later.
    pub const NOT_YET: i32 = 0;
    /// Refused: the Lucia Stage Show switch is off, another show runs, or a bad club.
    pub const REFUSED: i32 = -1;
}

/// The pump has work this frame.
pub(crate) fn has_script_work() -> bool {
    ARMED.load(Ordering::Acquire)
        || crate::look_target::held()
        || crate::now_ms() >= NEXT_IDLE_CHECK_MS.load(Ordering::Acquire)
}

/// Our prompts are on screen: Jason's patron offers wait.
pub(crate) fn owns_prompts() -> bool {
    OWNS_PROMPTS.load(Ordering::Acquire)
}

/// `ped` stands in the stage crowd.
/// Jason's own (not shift) show has `ped` on the stage and took her out of his group for it (she
/// goes back in when the show ends): to an add-on she is still in his group.
pub(crate) fn holds_out_of_group(ped: usize) -> bool {
    SHOW.try_lock().is_ok_and(|st| {
        ped != 0 && st.lucia == ped && st.regroup && !st.shift && st.phase != Phase::Idle
    })
}

pub(crate) fn is_in_crowd(ped: usize) -> bool {
    ped != 0 && CROWD.iter().any(|c| c.load(Ordering::Acquire) == ped)
}

/// The stage tip in dollars. Upstream's shift formula gives $15..$75 from hype, watchers and how
/// undressed she is; it is scaled so its top is `top_usd`. `hyped`: Jason is close, so the
/// tip gets `bonus` extra (0.5 = +50%).
pub(crate) fn stage_tip_usd(hype: u32, watching: usize, strip_stage: u8, top_usd: u32, hyped: bool, bonus: f32) -> u32 {
    let base = strip_club::compute_stage_tip_usd(hype, watching, strip_stage);
    let scaled = base as f32 * top_usd as f32 / UPSTREAM_TOP_TIP as f32;
    let tip = if hyped { scaled * (1.0 + bonus.max(0.0)) } else { scaled };
    tip.round().max(0.0) as u32
}

/// Hype after one tip: upstream's step, doubled while Jason hypes her, capped at 100.
fn next_hype(hype: u32, hyped: bool) -> u32 {
    (hype + if hyped { HYPE_STEP * 2 } else { HYPE_STEP }).min(100)
}

/// The move after `idx` of `count`, wrapping.
fn next_move(idx: usize, count: usize) -> usize {
    (idx + 1) % count.max(1)
}

/// Jason has been out of the club long enough to end the show. `outside_since` is 0 while he is
/// inside.
fn left_club(outside_since: u64, now: u64) -> bool {
    outside_since != 0 && now.saturating_sub(outside_since) >= LEFT_CLUB_MS
}

fn toast(title: &str, body: &str) {
    undress::request_toast(title, body, 3.0);
}

fn set_crowd_registry(crowd: &[Man]) {
    for (i, c) in CROWD.iter().enumerate() {
        c.store(crowd.get(i).map_or(0, |m| m.ped), Ordering::Release);
    }
}

fn usable(ped: usize) -> bool {
    rva::is_ped_live(ped) && !rva::is_ped_dead_or_dying(ped) && rva::ped_current_vehicle(ped).is_none()
}

fn find_lucia(player: usize, ppos: Vec3) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    rva::for_each_live_ped(player, |ped, pos, _| {
        let d = pos.dist(ppos);
        // A Lucia an add-on has (`lucia_shift.dll`: at work, hidden) is not offered.
        if d <= LUCIA_NEAR_M
            && rva::is_lucia_ped(ped)
            && usable(ped)
            && !crate::addon_api::is_claimed(ped)
            && best.is_none_or(|b| d < b.1)
        {
            best = Some((ped, d));
        }
    });
    best.map(|b| b.0)
}

/// A stage pole within `reach_m` of Jason in a supported club.
fn scan_pole(st: &mut Show, player: usize, ppos: Vec3, reach_m: f32) -> Option<Pole> {
    let venue = strip_club::detect_current_club_venue(ppos)?;
    let v = &CLUB_VENUES[venue];
    // Club stage poles are part of the interior, not props: start from where poles are known to be
    // (the club's verified list) and where its stage dancers stand, then pin each down once with
    // upstream's physical brass-pole probe. Lucia's own shift does the same from the same seeds.
    let club_z = v.main_floor_ped_z.unwrap_or(ppos.z);
    let mut seeds: Vec<Vec3> = v.stage_poles.to_vec();
    rva::for_each_live_ped(player, |ped, pos, _| {
        if pos.dist_2d(ppos) <= reach_m + 2.5
            && !rva::is_lucia_ped(ped)
            && rva::is_ped_female_human(ped)
            && strip_club::is_stage_dancer_pos(v, pos, club_z, 0)
        {
            seeds.push(pos);
        }
    });
    let mut best: Option<(Vec3, f32, f32)> = None;
    for seed in seeds {
        if seed.dist_2d(ppos) > reach_m + 2.5 {
            continue;
        }
        let known = st.poles.iter().find(|(vi, s, p)| *vi == venue && (s.dist_2d(seed) < 0.6 || p.is_some_and(|(c, _)| c.dist_2d(seed) < 0.9)));
        let found = match known {
            Some(&(_, _, p)) => p,
            None => {
                let p = probe_pole_near(seed);
                tracing::info!("intimacy[lucia_stage]: pole probe at seed ({:.2},{:.2},{:.2}) -> {p:?}", seed.x, seed.y, seed.z);
                st.poles.push((venue, seed, p));
                p
            }
        };
        if let Some((c, floor)) = found {
            let d = c.dist_2d(ppos);
            if d <= reach_m && best.is_none_or(|b| d < b.2) {
                best = Some((c, floor, d));
            }
        }
    }
    let (pos, floor_z, _) = best?;
    let jason_below = ppos.z - PED_HALF_HEIGHT < floor_z - 0.25;
    let club_floor_z = CLUB_VENUES[venue].main_floor_ped_z.unwrap_or(if jason_below { ppos.z } else { f32::NAN });
    Some(Pole { kind: Spot::Pole, pos, floor_z, club_floor_z, interior: rva::get_interior_at_coords(ppos), venue })
}

/// The cage or the sky stage, when Jason looks at it (LT) in that club. Fixed places: no scan.
fn fixed_spot(player: usize, ppos: Vec3, venue: usize) -> Option<Pole> {
    let v = &CLUB_VENUES[venue];
    let club_floor_z = v.main_floor_ped_z.unwrap_or(ppos.z);
    let interior = rva::get_interior_at_coords(ppos);
    if v.id == "delights_cabaret" {
        let c = strip_club::DELIGHTS_CAGE_CENTER;
        if ppos.dist_2d(c) <= CAGE_LOOK_M && crate::look_target::lt_on_column(c, 1.4, 2.0) {
            let partner = cage_dancer(player, c)?;
            let ppos_partner = rva::entity_world_pos(partner)?;
            let stand = cage_stand(c, ppos_partner);
            let yaw = rva::entity_yaw(partner);
            return Some(Pole { kind: Spot::Cage { partner, stand, yaw }, pos: c, floor_z: c.z - PED_HALF_HEIGHT, club_floor_z, interior, venue });
        }
    }
    if v.id == "nine1nine" {
        let c = strip_club::NINE1NINE_STAGE_DANCE_POS;
        if ppos.z < c.z
            && ppos.dist_2d(c) <= strip_club::NINE1NINE_STAGE_PROMPT_RADIUS_M + 3.0
            && crate::look_target::lt_on_column(c, 1.5, 2.5)
        {
            let base = Vec3::new(c.x, c.y, ppos.z);
            let kind = Spot::SkyStage { stand: c, yaw: strip_club::NINE1NINE_STAGE_DANCE_YAW_RAD, base };
            return Some(Pole { kind, pos: c, floor_z: c.z - PED_HALF_HEIGHT, club_floor_z, interior, venue });
        }
    }
    None
}

/// The club's cage dancer: the woman nearest the cage centre, inside it (upstream's own test).
fn cage_dancer(player: usize, c: Vec3) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    rva::for_each_live_ped(player, |ped, pos, _| {
        let d = pos.dist_2d(c);
        if d <= strip_club::DELIGHTS_CAGE_PROMPT_RADIUS_M
            && (pos.z - c.z).abs() <= 1.6
            && !rva::is_lucia_ped(ped)
            && rva::is_ped_female_human(ped)
            && usable(ped)
            && best.is_none_or(|b| d < b.1)
        {
            best = Some((ped, d));
        }
    });
    best.map(|b| b.0)
}

/// Where Lucia stands in the cage: opposite the club's dancer across the centre, at most 1.5 m out.
pub(crate) fn cage_stand(centre: Vec3, partner: Vec3) -> Vec3 {
    let (dx, dy) = (centre.x - partner.x, centre.y - partner.y);
    let len = (dx * dx + dy * dy).sqrt();
    let (ox, oy) = if len < 0.2 { (0.8, 0.0) } else { let k = len.min(1.5) / len; (dx * k, dy * k) };
    Vec3::new(centre.x + ox, centre.y + oy, centre.z)
}

/// A pinned-down stage pole: `(centre, deck_z)`.
type PoleSpot = (Vec3, f32);

/// The brass pole near `seed` (a ped-centre spot on the stage): `(centre, deck_z)`.
fn probe_pole_near(seed: Vec3) -> Option<PoleSpot> {
    let deck = escort::probe_stage_deck_floor_z(seed.x, seed.y, seed.z).unwrap_or(seed.z - PED_HALF_HEIGHT);
    for (ox, oy) in [(0.0f32, 0.0f32), (0.85, 0.0), (-0.85, 0.0), (0.0, 0.85), (0.0, -0.85)] {
        let origin = Vec3::new(seed.x + ox, seed.y + oy, deck + PED_HALF_HEIGHT);
        if let Some((c, floor, _, _)) = escort::probe_physical_stage_brass_pole(origin, deck)
            && c.dist_2d(seed) <= 1.6
        {
            return Some((Vec3::new(c.x, c.y, floor + 1.4), floor));
        }
    }
    None
}

/// Shows the wanted prompts (only on a change: the native prompt is rebuilt on each call).
fn apply_prompts(st: &mut Show, want: (Option<&'static str>, Option<&'static str>, Option<&'static str>)) {
    if st.shown == want {
        return;
    }
    if crate::prompt::set_escort_prompts(want.0, want.1, want.2) {
        if want.0.is_some() || want.1.is_some() || want.2.is_some() {
            crate::prompt::reset_escort_latches();
        }
        st.shown = want;
        OWNS_PROMPTS.store(want != (None, None, None), Ordering::Release);
    }
}

/// Runs the show for one frame.
///
/// # Safety
/// Script thread, with the natives lock held (`undress::fork_pump`).
pub(crate) unsafe fn pump_script_thread_locked(now: u64) {
    let Ok(mut st) = SHOW.lock() else { return };
    let t = extra_switches::get();
    let player = rva::local_player_ped().filter(|&p| rva::is_jason_ped(p) && !rva::is_ped_dead_or_dying(p));
    let Some((player, ppos)) = player.and_then(|p| rva::entity_world_pos(p).map(|pos| (p, pos))) else {
        if st.phase != Phase::Idle {
            unsafe { end_show(&mut st, now, "Jason is not the player", false) };
        }
        apply_prompts(&mut st, (None, None, None));
        disarm(now);
        return;
    };
    if !t.stage_enabled {
        // Switched off: end any show and hand her back where she stands.
        match st.phase {
            Phase::Idle => {}
            Phase::Running { .. } => unsafe { hand_back(&mut st) },
            _ => unsafe { end_show(&mut st, now, "Lucia Stage Show switched off", false) },
        }
        apply_prompts(&mut st, (None, None, None));
        disarm(now);
        return;
    }
    match st.phase {
        Phase::Idle => unsafe { idle(&mut st, &t, player, ppos, now) },
        Phase::Modal { since_ms } => unsafe { modal(&mut st, player, ppos, since_ms, now) },
        Phase::Running { since_ms, tasked_ms } => unsafe { running(&mut st, player, ppos, since_ms, tasked_ms, now) },
        Phase::Walking { .. } | Phase::Dancing { .. } => unsafe { on_stage(&mut st, &t, player, ppos, now) },
    }
}

/// Logs why the pole prompt is (not) showing, once per change.
fn log_idle(st: &mut Show, reason: &'static str) {
    if st.idle_reason != reason {
        st.idle_reason = reason;
        tracing::info!("intimacy[lucia_stage]: in a club as Jason: {reason}");
    }
}

fn disarm(now: u64) {
    ARMED.store(false, Ordering::Release);
    NEXT_IDLE_CHECK_MS.store(now + IDLE_CHECK_MS, Ordering::Release);
}

unsafe fn idle(st: &mut Show, t: &Tuning, player: usize, ppos: Vec3, now: u64) {
    // Nothing is scanned until Jason holds LT.
    if !crate::look_target::held() {
        st.scanned = None;
        apply_prompts(st, (None, None, None));
        disarm(now);
        return;
    }
    let venue = strip_club::detect_current_club_venue(ppos);
    let lucia = find_lucia(player, ppos);
    let at_work = ADDON_SHIFT.load(Ordering::Acquire);
    if at_work && venue.is_some() && !AT_WORK_TOLD.swap(true, Ordering::AcqRel) {
        toast("STAGE SHOW", "Lucia is at work");
    }
    let reason = if at_work {
        "Lucia is at work (Lucia Shift)"
    } else if rva::ped_current_vehicle(player).is_some() {
        "Jason is in a vehicle"
    } else if crate::is_scene_active() {
        "a scene is running"
    } else if crate::native_ui::is_modal_open() {
        "a modal is open"
    } else if venue.is_none() {
        "not in a supported club"
    } else if lucia.is_none() {
        "Lucia is not within 15 m"
    } else {
        ""
    };
    let lucia = lucia.filter(|_| reason.is_empty());
    let Some(lucia) = lucia else {
        if venue.is_some() {
            log_idle(st, reason);
        }
        st.scanned = None;
        apply_prompts(st, (None, None, None));
        disarm(now);
        return;
    };
    ARMED.store(true, Ordering::Release);
    if let Some(v) = venue
        && let Some(spot) = fixed_spot(player, ppos, v)
    {
        log_idle(st, "prompt shown (cage / sky stage)");
        apply_prompts(st, (Some(spot.kind.send_label()), None, None));
        if crate::prompt::poll_escort_triggered().0 {
            unsafe { open_clock_in(st, lucia, spot, now) };
        }
        return;
    }
    if venue.is_some_and(|v| CLUB_VENUES[v].id == "delights_cabaret")
        && ppos.dist_2d(strip_club::DELIGHTS_CAGE_CENTER) <= CAGE_LOOK_M
        && crate::look_target::lt_on_column(strip_club::DELIGHTS_CAGE_CENTER, 1.4, 2.0)
    {
        log_idle(st, "looking at the cage, but no cage dancer is in it");
    }
    if st.scanned.is_none_or(|p| p.pos.dist_2d(ppos) > t.stage_prompt_m) && now.saturating_sub(st.last_scan_ms) >= POLE_SCAN_MS {
        st.last_scan_ms = now;
        st.scanned = scan_pole(st, player, ppos, t.stage_prompt_m);
    }
    let Some(pole) = st.scanned else {
        log_idle(st, "no stage pole within Pole Prompt Distance");
        apply_prompts(st, (None, None, None));
        return;
    };
    if !crate::look_target::lt_on_column(pole.pos, POLE_AIM_RADIUS_M, POLE_AIM_HALF_H_M) {
        log_idle(st, "holding LT, not looking at the pole");
        apply_prompts(st, (None, None, None));
        return;
    }
    log_idle(st, "prompt shown");
    apply_prompts(st, (Some(pole.kind.send_label()), None, None));
    if crate::prompt::poll_escort_triggered().0 {
        unsafe { open_clock_in(st, lucia, pole, now) };
    }
}

unsafe fn open_clock_in(st: &mut Show, lucia: usize, pole: Pole, now: u64) {
    st.lucia = lucia;
    st.pole = Some(pole);
    apply_prompts(st, (None, None, None));
    crate::native_ui::open_club_clockin_modal(CLUB_VENUES[pole.venue].name);
    st.phase = Phase::Modal { since_ms: now };
    tracing::info!(
        "intimacy[lucia_stage]: clock-in modal at {} {} ({:.2},{:.2},{:.2}) floor_z={:.2} lucia={lucia:#x} spot={:?}",
        CLUB_VENUES[pole.venue].name,
        pole.kind.word(),
        pole.pos.x,
        pole.pos.y,
        pole.pos.z,
        pole.floor_z,
        pole.kind
    );
}

unsafe fn modal(st: &mut Show, player: usize, ppos: Vec3, since_ms: u64, now: u64) {
    let choice = crate::native_ui::take_club_clockin_choice();
    let outfit = match choice {
        Some(KitchenChoice::Bikini) => Outfit::StageLingerie,
        Some(KitchenChoice::Nude) => Outfit::KeepCurrent,
        Some(KitchenChoice::Decline) => {
            st.phase = Phase::Idle;
            return;
        }
        None => {
            // No modal after a moment = another one was up and ours never opened.
            let age = now.saturating_sub(since_ms);
            if age > MODAL_TIMEOUT_MS || (age > 3_000 && !crate::native_ui::is_modal_open()) {
                st.phase = Phase::Idle;
            }
            return;
        }
    };
    let (Some(pole), lucia) = (st.pole, st.lucia) else {
        st.phase = Phase::Idle;
        return;
    };
    if !usable(lucia) {
        toast("STAGE SHOW", "Lucia is not here");
        st.phase = Phase::Idle;
        return;
    }
    unsafe { clock_in(st, player, ppos, pole, outfit, now) };
}

/// Starts the show at `pole` (Lucia = `st.lucia`): clears the spot, takes her from Jason's group,
/// dresses her and sends her there.
unsafe fn clock_in(st: &mut Show, player: usize, ppos: Vec3, pole: Pole, outfit: Outfit, now: u64) {
    let lucia = st.lucia;
    st.outfit = outfit;
    st.strip = Strip::Clothed;
    st.hype = HYPE_START;
    st.tips_usd = 0;
    st.tips = 0;
    st.crowd.clear();
    set_crowd_registry(&st.crowd);
    st.slots = strip_club::compute_crowd_watch_slots(pole.pos, pole.floor_z, pole.club_floor_z);
    // The club's own dancer on this pole steps off (Lucia's shift clears the stage the same way).
    let mut dancers = Vec::new();
    rva::for_each_live_ped(player, |ped, pos, _| {
        if pole.kind == Spot::Pole
            && ped != lucia && !rva::is_lucia_ped(ped) && rva::is_ped_female_human(ped) && pos.dist_2d(pole.pos) <= 1.2 && (pos.z - PED_HALF_HEIGHT - pole.floor_z).abs() <= 0.6 {
            dancers.push(ped);
        }
    });
    for ped in dancers {
        let ok = rva::dismiss_ambient_ped_native(ped);
        tracing::info!("intimacy[lucia_stage]: club dancer {ped:#x} leaves the pole ok={ok}");
    }
    if let Spot::Cage { partner, .. } = pole.kind {
        unsafe { rva::set_ped_blocking_non_temp_events_locked(partner, true) };
    }
    st.ground_return = None;
    st.next_tip_ms = 0;
    st.next_recruit_ms = now;
    st.left_club_ms = 0;
    st.reapply_lingerie_ms = 0;
    unsafe {
        // In shift mode the add-on keeps her out of Jason's group itself.
        st.regroup = !st.shift
            && rva::get_ped_group_index_locked(player).is_some_and(|g| rva::is_ped_in_group_of_locked(lucia, &g, false));
        if st.regroup {
            rva::remove_ped_from_group_locked(lucia);
        }
        rva::clear_ped_tasks_real_locked(lucia);
        rva::set_ped_blocking_non_temp_events_locked(lucia, true);
        rva::request_named_ptfx_asset_locked(strip_club::PTFX_ASSET_ANM_PAPER);
        for c in CROWD_RAIN_CLIPS {
            let dh = joaat32(c.dict);
            if rva::does_anim_dict_exist_locked(dh) {
                rva::request_anim_dict_locked(dh);
            }
        }
    }
    if outfit == Outfit::StageLingerie {
        undress::request_strip(lucia, StripLevel::StageLingerie, true);
    }
    unsafe { walk_to_spot(st, pole) };
    st.phase = Phase::Walking { since_ms: now, tasked_ms: now };
    ARMED.store(true, Ordering::Release);
    tracing::info!(
        "intimacy[lucia_stage]: clocked in ({outfit:?}) at {}, Jason at ({:.1},{:.1},{:.1}), regroup={}",
        CLUB_VENUES[pole.venue].name,
        ppos.x,
        ppos.y,
        ppos.z,
        st.regroup
    );
}

/// Shift mode (`lucia_shift.dll`): starts the show for `lucia` in club `venue` (a
/// [`CLUB_VENUES`] index) while Jason is in it. She is put straight on the cage (Delights
/// Cabaret, when its dancer is in), the sky stage (NINE1NINE) or the stage pole nearest Jason,
/// in her stage lingerie. [`shift_start`] codes.
///
/// # Safety
/// Script thread, with the natives lock held.
pub(crate) unsafe fn start_shift_locked(lucia: usize, venue: usize, now: u64) -> i32 {
    let Ok(mut st) = SHOW.lock() else { return shift_start::NOT_YET };
    let t = extra_switches::get();
    // Jason's own show runs ([`LuciaBusy::StageShow`]): Lucia Shift does not start then.
    if venue >= CLUB_VENUES.len() || !t.stage_enabled || st.phase != Phase::Idle {
        return shift_start::REFUSED;
    }
    let player = rva::local_player_ped().filter(|&p| rva::is_jason_ped(p) && !rva::is_ped_dead_or_dying(p));
    let Some((player, ppos)) = player.and_then(|p| rva::entity_world_pos(p).map(|pos| (p, pos))) else {
        return shift_start::NOT_YET;
    };
    if !rva::is_ped_live(lucia) || rva::is_ped_dead_or_dying(lucia) || strip_club::detect_current_club_venue(ppos) != Some(venue) {
        return shift_start::NOT_YET;
    }
    let v = &CLUB_VENUES[venue];
    let club_floor_z = v.main_floor_ped_z.unwrap_or(ppos.z);
    let interior = rva::get_interior_at_coords(ppos);
    let mut spot = None;
    if v.id == "delights_cabaret" {
        let c = strip_club::DELIGHTS_CAGE_CENTER;
        if let Some(partner) = cage_dancer(player, c)
            && let Some(pp) = rva::entity_world_pos(partner)
        {
            let kind = Spot::Cage { partner, stand: cage_stand(c, pp), yaw: rva::entity_yaw(partner) };
            spot = Some(Pole { kind, pos: c, floor_z: c.z - PED_HALF_HEIGHT, club_floor_z, interior, venue });
        }
    } else if v.id == "nine1nine" {
        let c = strip_club::NINE1NINE_STAGE_DANCE_POS;
        let base = Vec3::new(c.x, c.y, club_floor_z);
        let kind = Spot::SkyStage { stand: c, yaw: strip_club::NINE1NINE_STAGE_DANCE_YAW_RAD, base };
        spot = Some(Pole { kind, pos: c, floor_z: c.z - PED_HALF_HEIGHT, club_floor_z, interior, venue });
    }
    if spot.is_none() && now.saturating_sub(st.last_scan_ms) >= POLE_SCAN_MS {
        st.last_scan_ms = now;
        spot = scan_pole(&mut st, player, ppos, SHIFT_POLE_REACH_M);
    }
    let Some(pole) = spot else {
        return shift_start::NOT_YET;
    };
    st.shift = true;
    st.lucia = lucia;
    st.pole = Some(pole);
    SHIFT_END.store(shift_end::NONE, Ordering::Release);
    SHIFT_ON.store(true, Ordering::Release);
    // Straight to where she starts (out of sight when Jason walks in: no walk across the club).
    if let Some(lpos) = rva::entity_world_pos(lucia) {
        let (to, yaw, _) = walk_target(pole, lpos);
        unsafe {
            rva::clear_ped_tasks_real_locked(lucia);
            rva::set_entity_coords_locked(lucia, to, yaw);
        }
    }
    unsafe { clock_in(&mut st, player, ppos, pole, Outfit::StageLingerie, now) };
    tracing::info!(
        "intimacy[lucia_stage]: shift show at {} {} for lucia={lucia:#x}",
        v.name,
        pole.kind.word()
    );
    shift_start::STARTED
}

/// Shift mode: a shift show is on.
pub(crate) fn shift_show_on() -> bool {
    SHIFT_ON.load(Ordering::Acquire)
}

/// Shift mode: the tip dollars earned since the last call (they are not paid to Jason).
pub(crate) fn take_shift_tips() -> u32 {
    SHIFT_TIPS.swap(0, Ordering::AcqRel)
}

/// Shift mode: why the last shift show ended ([`shift_end`]); reading it clears it.
pub(crate) fn shift_end_reason() -> u32 {
    SHIFT_END.swap(shift_end::NONE, Ordering::AcqRel)
}

/// Shift mode: the add-on ends the shift show now (Lucia stays where she is, in her stage outfit).
///
/// # Safety
/// Script thread, with the natives lock held.
pub(crate) unsafe fn stop_shift_locked(now: u64) {
    let Ok(mut st) = SHOW.lock() else { return };
    if st.shift && st.phase != Phase::Idle {
        unsafe { end_show(&mut st, now, "shift ended by the add-on", false) };
    }
}

/// Where she stands for move `idx`.
fn stand_for(pole: Pole, lucia_pos: Vec3, mv: NativeDanceMove) -> (Vec3, f32) {
    let (stand, yaw, _, _) = escort::compute_pole_transforms_live(pole.pos, pole.floor_z, lucia_pos, mv);
    (Vec3::new(stand.x, stand.y, pole.floor_z + PED_HALF_HEIGHT), yaw)
}

/// Where she walks to, its heading, and how close counts as there.
fn walk_target(pole: Pole, lucia_pos: Vec3) -> (Vec3, f32, f32) {
    match pole.kind {
        Spot::Pole => {
            let (stand, yaw) = stand_for(pole, lucia_pos, POLE_MOVES[0]);
            (stand, yaw, 0.6)
        }
        Spot::Cage { stand, yaw, .. } => (stand, yaw, 0.6),
        // The platform cannot be walked to: its foot, as near as the navmesh gets.
        Spot::SkyStage { yaw, base, .. } => (base, yaw, 3.0),
    }
}

unsafe fn walk_to_spot(st: &mut Show, pole: Pole) {
    let Some(lpos) = rva::entity_world_pos(st.lucia) else { return };
    let (to, yaw, near) = walk_target(pole, lpos);
    let ok = unsafe { rva::task_follow_nav_mesh_to_coord_locked(st.lucia, to, 1.4, -1, near * 0.5, yaw) };
    tracing::info!("intimacy[lucia_stage]: Lucia walks to the {} ({:.1} m) tasked={ok}", pole.kind.word(), lpos.dist(to));
}

/// She is there: the cage puts her exactly on her spot, the sky stage puts her up on it.
unsafe fn arrive(st: &mut Show, pole: Pole) {
    let lucia = st.lucia;
    match pole.kind {
        Spot::Pole => {}
        Spot::Cage { stand, yaw, .. } => unsafe {
            rva::clear_ped_tasks_real_locked(lucia);
            rva::set_entity_coords_locked(lucia, stand, yaw);
        },
        Spot::SkyStage { stand, yaw, .. } => unsafe {
            st.ground_return = rva::entity_world_pos(lucia);
            rva::clear_ped_tasks_real_locked(lucia);
            rva::set_entity_coords_locked(lucia, stand, yaw);
            tracing::info!("intimacy[lucia_stage]: Lucia put up on the sky stage from {:?}", st.ground_return);
        },
    }
}

/// Stops move `idx` on her (and the cage partner).
unsafe fn stop_move(st: &Show, pole: Pole, idx: usize) {
    let (dict, clip, _) = pole.kind.anim(idx);
    unsafe {
        if usable(st.lucia) {
            rva::stop_anim_task_locked(st.lucia, dict, clip, 0.35);
        }
        if let Spot::Cage { partner, .. } = pole.kind
            && usable(partner)
        {
            rva::stop_anim_task_locked(partner, joaat32(strip_club::CAGE_DICTS[1]), clip, 0.35);
        }
    }
}

unsafe fn on_stage(st: &mut Show, t: &Tuning, player: usize, ppos: Vec3, now: u64) {
    let Some(pole) = st.pole else {
        st.phase = Phase::Idle;
        return;
    };
    let lucia = st.lucia;
    if !usable(lucia) {
        unsafe { end_show(st, now, "Lucia is gone", false) };
        return;
    }
    // Jason left the club: the only way the show ends on its own.
    let inside = rva::get_interior_at_coords(ppos) == pole.interior;
    if inside {
        st.left_club_ms = 0;
    } else if st.left_club_ms == 0 {
        st.left_club_ms = now;
    }
    if left_club(st.left_club_ms, now) {
        unsafe { end_show(st, now, "Jason left the club", true) };
        return;
    }
    let near = inside && ppos.dist_2d(pole.pos) <= t.stage_hype_range_m;
    let dancing = matches!(st.phase, Phase::Dancing { .. });
    let primary = if dancing { Some(pole.kind.next_label()) } else { None };
    let want = if near { (primary, Some("Strip / Restore Outfit"), Some("Stop Lucia")) } else { (None, None, None) };
    apply_prompts(st, want);
    let (p_next, p_strip, p_stop) = if near { crate::prompt::poll_escort_triggered() } else { (false, false, false) };
    if p_stop {
        unsafe { end_show(st, now, "stopped by Jason", false) };
        return;
    }
    if p_strip {
        cycle_outfit(st, now);
    }
    if st.reapply_lingerie_ms != 0 && now >= st.reapply_lingerie_ms {
        st.reapply_lingerie_ms = 0;
        undress::request_strip(lucia, StripLevel::StageLingerie, true);
    }
    match st.phase {
        Phase::Walking { since_ms, tasked_ms } => {
            let lpos = rva::entity_world_pos(lucia).unwrap_or(pole.pos);
            let (to, _, near_m) = walk_target(pole, lpos);
            if lpos.dist_2d(to) <= near_m || now.saturating_sub(since_ms) >= WALK_TIMEOUT_MS {
                unsafe { arrive(st, pole) };
                st.phase = Phase::Dancing { move_idx: 0, state: MoveState::Loading { since_ms: now } };
            } else if now.saturating_sub(tasked_ms) >= WALK_RETASK_MS
                && !rva::is_ped_task_active(lucia, rva::TASK_ID_CONTROL_MOVEMENT)
            {
                unsafe { walk_to_spot(st, pole) };
                st.phase = Phase::Walking { since_ms, tasked_ms: now };
            }
        }
        Phase::Dancing { move_idx, state } => {
            let state = if p_next {
                unsafe { stop_move(st, pole, move_idx) };
                st.phase = Phase::Dancing { move_idx: next_move(move_idx, pole.kind.moves()), state: MoveState::Loading { since_ms: now } };
                None
            } else {
                Some(state)
            };
            if let Some(state) = state {
                unsafe { step_move(st, t, pole, move_idx, state, now) };
            }
            unsafe { crowd_and_tips(st, t, player, pole, near, now) };
        }
        _ => {}
    }
}

fn cycle_outfit(st: &mut Show, now: u64) {
    st.strip = st.strip.next();
    let lucia = st.lucia;
    match st.strip {
        Strip::Clothed => {
            undress::request_restore_ped(lucia);
            if st.outfit == Outfit::StageLingerie {
                st.reapply_lingerie_ms = now + 500;
                toast("OUTFIT", "Stage outfit restored");
            } else {
                toast("OUTFIT", "Outfit restored");
            }
        }
        Strip::TopOff => {
            undress::request_strip(lucia, StripLevel::Top, true);
            toast("OUTFIT", "Top removed");
        }
        Strip::Nude => {
            undress::request_strip(lucia, StripLevel::Full, true);
            toast("OUTFIT", "Full nude");
        }
    }
}

unsafe fn step_move(st: &mut Show, t: &Tuning, pole: Pole, idx: usize, state: MoveState, now: u64) {
    let lucia = st.lucia;
    let count = pole.kind.moves();
    let (dict, clip, label) = pole.kind.anim(idx);
    let partner_dict = joaat32(strip_club::CAGE_DICTS[1]);
    let skip = |st: &mut Show, why: &str| {
        tracing::warn!("intimacy[lucia_stage]: move '{label}' skipped: {why}");
        st.phase = Phase::Dancing { move_idx: next_move(idx, count), state: MoveState::Loading { since_ms: now } };
    };
    match state {
        MoveState::Loading { since_ms } => unsafe {
            if !rva::has_current_script_handler_locked() {
                return;
            }
            if !rva::does_anim_dict_exist_locked(dict) {
                return skip(st, "dictionary missing");
            }
            rva::request_anim_dict_locked(dict);
            let partner = match pole.kind {
                Spot::Cage { partner, .. } if usable(partner) && rva::does_anim_dict_exist_locked(partner_dict) => {
                    rva::request_anim_dict_locked(partner_dict);
                    Some(partner)
                }
                _ => None,
            };
            if !rva::has_anim_dict_loaded_locked(dict) || partner.is_some_and(|_| !rva::has_anim_dict_loaded_locked(partner_dict)) {
                if now.saturating_sub(since_ms) > DICT_TIMEOUT_MS {
                    skip(st, "dictionary did not load");
                }
                return;
            }
            let clip_ptr = rva::get_anim_clip_locked(dict, clip);
            if clip_ptr == 0 {
                return skip(st, "clip missing");
            }
            // The cage partner copies the move only when her dictionary (`dancer_b`) has it too.
            let partner = partner.filter(|_| {
                let has = rva::get_anim_clip_locked(partner_dict, clip) != 0;
                if !has {
                    tracing::info!("intimacy[lucia_stage]: cage partner has no '{label}'; she keeps her dance");
                }
                has
            });
            if pole.kind != Spot::Pole {
                // Cage and sky stage: in place, where she was put. Never LOOPING (plays once).
                let ok = rva::task_scripted_anim_locked(lucia, dict, clip, -1, 0, 0, 0.28, 0.35).is_some();
                let partner_ok = partner.map(|p| rva::task_scripted_anim_locked(p, partner_dict, clip, -1, 0, 0, 0.28, 0.35).is_some());
                if ok {
                    tracing::info!("intimacy[lucia_stage]: {} move {idx} '{label}' (partner: {partner_ok:?})", pole.kind.word());
                    st.phase = Phase::Dancing { move_idx: idx, state: MoveState::Playing { since_ms: now } };
                } else {
                    skip(st, "TASK_SCRIPTED_ANIMATION refused");
                }
                return;
            }
            let mv = POLE_MOVES[idx % POLE_MOVES.len()];
            let lpos = rva::entity_world_pos(lucia).unwrap_or(pole.pos);
            let (_, stand_yaw) = stand_for(pole, lpos, mv);
            let mover = rva::clip_initial_mover_pos_locked(clip_ptr);
            let (origin, yaw, extract) = escort::compute_native_pole_origin(pole.pos, pole.floor_z, stand_yaw, Vec3::ZERO, mover, mv);
            // Never LOOPING: each move plays once and its end is seen when the task goes.
            let flags = ANIM_FLAG_OVERRIDE_PHYSICS
                | ANIM_FLAG_USE_KINEMATIC_PHYSICS
                | ANIM_FLAG_NOT_INTERRUPTABLE
                | if extract { ANIM_FLAG_EXTRACT_INITIAL_OFFSET } else { 0 };
            if rva::task_scripted_anim_at_origin_locked(lucia, dict, clip, -1, flags, 0, 0.30, 0.35, origin, yaw).is_some() {
                tracing::info!(
                    "intimacy[lucia_stage]: move {} '{}' ({} / {}) extract={extract} origin=({:.2},{:.2},{:.2})",
                    idx,
                    mv.label,
                    mv.dict,
                    mv.clip,
                    origin.x,
                    origin.y,
                    origin.z
                );
                st.phase = Phase::Dancing { move_idx: idx, state: MoveState::Playing { since_ms: now } };
            } else {
                skip(st, "TASK_SCRIPTED_ANIMATION refused");
            }
        },
        MoveState::Playing { since_ms } => {
            let age = now.saturating_sub(since_ms);
            let ended = age >= MOVE_MIN_MS && !unsafe { rva::is_script_task_active_locked(lucia, TASK_ID_SCRIPTED_ANIM) };
            if ended || age >= MOVE_MAX_MS {
                if !ended {
                    unsafe { stop_move(st, pole, idx) };
                }
                tracing::info!("intimacy[lucia_stage]: move '{label}' ended after {age} ms; next in {} ms", t.stage_pause_ms);
                st.phase = Phase::Dancing { move_idx: idx, state: MoveState::Resting { until_ms: now + t.stage_pause_ms } };
            }
        }
        MoveState::Resting { until_ms } => {
            if now >= until_ms {
                st.phase = Phase::Dancing { move_idx: next_move(idx, count), state: MoveState::Loading { since_ms: now } };
            }
        }
    }
}

unsafe fn crowd_and_tips(st: &mut Show, t: &Tuning, player: usize, pole: Pole, hyped: bool, now: u64) {
    let lucia = st.lucia;
    // Men who died, got in a car or were taken by something else leave the crowd.
    let before = st.crowd.len();
    st.crowd.retain(|m| usable(m.ped));
    let want = (t.stage_men as usize).min(MAX_STAGE_CROWD);
    while st.crowd.len() > want {
        if let Some(m) = st.crowd.pop() {
            unsafe { release(m) };
        }
    }
    if st.crowd.len() < want && now >= st.next_recruit_ms {
        st.next_recruit_ms = now + RECRUIT_EVERY_MS;
        if let Some(slot) = (0..MAX_STAGE_CROWD).find(|s| !st.crowd.iter().any(|m| m.slot == *s)) {
            let mut best: Option<(usize, f32)> = None;
            rva::for_each_live_ped(player, |ped, pos, _| {
                let d = pos.dist(pole.pos);
                if d <= strip_club::STAGE_CROWD_SCAN_RADIUS_M
                    && ped != lucia
                    && rva::is_ped_male_human(ped)
                    && !is_in_crowd(ped)
                    && crate::witness::can_be_tasked_any_outfit(ped)
                    && rva::get_interior_at_coords(pos) == pole.interior
                    && strip_club::is_patron_on_lower_floor(pos.z, pole.floor_z, pole.club_floor_z)
                    && best.is_none_or(|b| d < b.1)
                {
                    best = Some((ped, d));
                }
            });
            if let Some((ped, d)) = best {
                let spot = st.slots[slot];
                let face = (pole.pos.y - spot.y).atan2(pole.pos.x - spot.x) - std::f32::consts::FRAC_PI_2;
                let ok = unsafe {
                    rva::clear_ped_tasks_real_locked(ped);
                    rva::set_ped_blocking_non_temp_events_locked(ped, true);
                    rva::task_follow_nav_mesh_to_coord_locked(ped, spot, 1.15, -1, 0.85, face)
                };
                if ok {
                    st.crowd.push(Man { ped, slot, since_ms: now, arrived: false, turned_ms: 0, clip: slot, clip_ms: 0 });
                    tracing::info!("intimacy[lucia_stage]: man {ped:#x} walks to stage spot {slot} ({d:.1} m)");
                } else {
                    unsafe { rva::set_ped_blocking_non_temp_events_locked(ped, false) };
                }
            }
        }
    }
    if st.crowd.len() != before || st.crowd.len() != CROWD.iter().filter(|c| c.load(Ordering::Acquire) != 0).count() {
        set_crowd_registry(&st.crowd);
    }
    let mut dropped = Vec::new();
    for m in &mut st.crowd {
        let Some(pos) = rva::entity_world_pos(m.ped) else { continue };
        if !m.arrived {
            if pos.dist(st.slots[m.slot]) <= CROWD_ARRIVE_M {
                m.arrived = true;
                m.turned_ms = now;
                unsafe { rva::task_turn_ped_to_face_entity_locked(m.ped, lucia, 4_000) };
            } else if now.saturating_sub(m.since_ms) > CROWD_WALK_TIMEOUT_MS {
                dropped.push(*m);
            }
            continue;
        }
        let first = m.clip_ms == 0 && now.saturating_sub(m.turned_ms) >= 1_200;
        if first || (m.clip_ms != 0 && now.saturating_sub(m.clip_ms) >= CROWD_CLIP_SWAP_MS) {
            let c = &CROWD_RAIN_CLIPS[m.clip % CROWD_RAIN_CLIPS.len()];
            let (dh, ch) = (joaat32(c.dict), joaat32(c.clip));
            if unsafe { rva::has_anim_dict_loaded_locked(dh) && rva::get_anim_clip_locked(dh, ch) != 0 }
                && unsafe { rva::task_scripted_anim_locked(m.ped, dh, ch, -1, 1, 0, 0.28, 0.35) }.is_some()
            {
                m.clip = m.clip.wrapping_add(1);
            } else {
                unsafe { rva::request_anim_dict_locked(dh) };
            }
            m.clip_ms = now;
        }
    }
    if !dropped.is_empty() {
        st.crowd.retain(|m| !dropped.iter().any(|d| d.ped == m.ped));
        for m in dropped {
            unsafe { release(m) };
        }
        set_crowd_registry(&st.crowd);
    }
    // Tips while at least one man watches.
    let watching = st.crowd.iter().filter(|m| m.arrived).count();
    if watching == 0 {
        st.next_tip_ms = 0;
        return;
    }
    if st.next_tip_ms == 0 {
        st.next_tip_ms = now + t.stage_tip_every_ms;
        return;
    }
    if now < st.next_tip_ms {
        return;
    }
    st.next_tip_ms = now + t.stage_tip_every_ms;
    st.hype = next_hype(st.hype, hyped);
    let tip = stage_tip_usd(st.hype, watching, st.strip.stage(), t.stage_tip_usd, hyped, t.stage_hype_bonus);
    let title = if hyped { "STAGE TIP (JASON HYPED)" } else { "STAGE TIP" };
    if st.shift {
        // Her own earnings: the add-on pays them into her wallet.
        SHIFT_TIPS.fetch_add(tip, Ordering::AcqRel);
        st.tips_usd += tip;
        st.tips += 1;
        undress::request_toast(title, &format!("+${tip} for Lucia  (hype {}%, {watching} watching)", st.hype), 2.5);
    } else if unsafe { crate::rewards::credit_locked(tip, "lucia_stage", now) }.is_some() {
        st.tips_usd += tip;
        st.tips += 1;
        undress::request_toast(title, &format!("+${tip}  (hype {}%, {watching} watching)", st.hype), 2.5);
    }
    unsafe { throw_bills(st, pole) };
}

unsafe fn throw_bills(st: &mut Show, pole: Pole) {
    if !unsafe { rva::has_named_ptfx_asset_loaded_locked(strip_club::PTFX_ASSET_ANM_PAPER) } {
        unsafe { rva::request_named_ptfx_asset_locked(strip_club::PTFX_ASSET_ANM_PAPER) };
        return;
    }
    let top = Vec3::new(pole.pos.x, pole.pos.y, pole.floor_z + 1.55);
    let fx = strip_club::FX_CASH_RAIN_VARIANTS[st.rain_variant % strip_club::FX_CASH_RAIN_VARIANTS.len()];
    st.rain_variant = st.rain_variant.wrapping_add(1);
    let mut thrown = false;
    for m in st.crowd.iter().filter(|m| m.arrived).take(2) {
        if let Some(hand) = strip_club::patron_hand_throw_origin(m.ped, top) {
            let rot = strip_club::compute_cash_throw_rot_deg(hand, top);
            thrown |= unsafe { rva::spawn_ptfx_at_coord_locked(strip_club::PTFX_ASSET_ANM_PAPER, fx, hand, rot, 1.15) };
        }
    }
    if thrown {
        let above = Vec3::new(pole.pos.x, pole.pos.y, pole.floor_z + 2.10);
        unsafe { rva::spawn_ptfx_at_coord_locked(strip_club::PTFX_ASSET_ANM_PAPER, strip_club::FX_CASH_FALLING, above, Vec3::ZERO, 1.10) };
    }
}

unsafe fn release(m: Man) {
    if rva::is_ped_live(m.ped) {
        unsafe {
            if m.clip_ms != 0 {
                let c = &CROWD_RAIN_CLIPS[m.clip.wrapping_sub(1) % CROWD_RAIN_CLIPS.len()];
                rva::stop_anim_task_locked(m.ped, joaat32(c.dict), joaat32(c.clip), 0.35);
            }
            rva::clear_ped_tasks_real_locked(m.ped);
            rva::set_ped_blocking_non_temp_events_locked(m.ped, false);
        }
    }
}

/// Ends the show: she stops, gets dressed, the men leave, the summary shows. `run_after`: Jason
/// left, so she runs after him; otherwise she is handed back at once.
unsafe fn end_show(st: &mut Show, now: u64, why: &str, run_after: bool) {
    let lucia = st.lucia;
    if let (Phase::Dancing { move_idx, .. }, Some(pole)) = (st.phase, st.pole) {
        unsafe { stop_move(st, pole, move_idx) };
    }
    if let Some(Pole { kind: Spot::Cage { partner, .. }, .. }) = st.pole
        && rva::is_ped_live(partner)
    {
        unsafe { rva::set_ped_blocking_non_temp_events_locked(partner, false) };
    }
    for m in std::mem::take(&mut st.crowd) {
        unsafe { release(m) };
    }
    set_crowd_registry(&st.crowd);
    apply_prompts(st, (None, None, None));
    let was_on_stage = matches!(st.phase, Phase::Walking { .. } | Phase::Dancing { .. });
    if st.shift {
        let code = match why {
            "Jason left the club" => shift_end::LEFT_CLUB,
            "stopped by Jason" => shift_end::STOPPED,
            _ => shift_end::OTHER,
        };
        SHIFT_END.store(code, Ordering::Release);
        SHIFT_ON.store(false, Ordering::Release);
    }
    // Shift mode: she keeps her stage outfit (the add-on dresses her when the shift is over).
    if was_on_stage && usable(lucia) && !st.shift {
        undress::request_restore_ped(lucia);
    }
    if was_on_stage && usable(lucia) {
        unsafe { rva::clear_ped_tasks_real_locked(lucia) };
        // Down from the sky stage, where she went up.
        if let Some(back) = st.ground_return.take() {
            unsafe { rva::set_entity_coords_locked(lucia, back, rva::entity_yaw(lucia)) };
        }
    }
    st.reapply_lingerie_ms = 0;
    if was_on_stage && !st.shift {
        let body = if st.tips == 0 {
            "Lucia's stage show: no tips".to_owned()
        } else {
            format!("Lucia's stage show: ${} from {} tips", st.tips_usd, st.tips)
        };
        undress::request_toast("SHIFT SUMMARY", &body, 5.0);
    }
    tracing::info!("intimacy[lucia_stage]: show ended ({why}): ${} from {} tips (shift={})", st.tips_usd, st.tips, st.shift);
    if run_after && usable(lucia) && !st.shift {
        st.phase = Phase::Running { since_ms: now, tasked_ms: 0 };
    } else {
        unsafe { hand_back(st) };
    }
}

/// She is Jason's companion again.
unsafe fn hand_back(st: &mut Show) {
    let lucia = st.lucia;
    if usable(lucia) {
        unsafe {
            rva::set_ped_blocking_non_temp_events_locked(lucia, false);
            if st.regroup
                && let Some(player) = rva::local_player_ped()
                && let Some(g) = rva::get_ped_group_index_locked(player)
            {
                rva::set_ped_as_group_member_locked(lucia, &g);
            }
        }
    }
    st.regroup = false;
    st.shift = false;
    st.phase = Phase::Idle;
    st.pole = None;
    st.scanned = None;
}

unsafe fn running(st: &mut Show, _player: usize, ppos: Vec3, since_ms: u64, tasked_ms: u64, now: u64) {
    let lucia = st.lucia;
    let Some(lpos) = rva::entity_world_pos(lucia).filter(|_| usable(lucia)) else {
        unsafe { hand_back(st) };
        return;
    };
    if lpos.dist(ppos) <= CAUGHT_UP_M || now.saturating_sub(since_ms) >= RUN_TIMEOUT_MS {
        tracing::info!("intimacy[lucia_stage]: Lucia caught up ({:.1} m) after {} ms", lpos.dist(ppos), now - since_ms);
        unsafe {
            rva::clear_ped_tasks_real_locked(lucia);
            hand_back(st);
        }
        return;
    }
    if tasked_ms == 0 || now.saturating_sub(tasked_ms) >= RUN_RETASK_MS {
        unsafe { rva::task_follow_nav_mesh_to_coord_locked(lucia, ppos, RUN_SPEED, -1, CAUGHT_UP_M * 0.6, rva::DEFAULT_NAVMESH_FINAL_HEADING) };
        st.phase = Phase::Running { since_ms, tasked_ms: now };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lucia_does_one_thing_at_a_time() {
        let mut st = Show::new();
        assert_eq!(busy_of(&st, false), LuciaBusy::Free);
        assert_eq!(busy_of(&st, true), LuciaBusy::Shift);
        // Jason's show, from the clock-in modal on.
        st.phase = Phase::Modal { since_ms: 0 };
        assert_eq!(busy_of(&st, false), LuciaBusy::StageShow);
        // Her shift on the pole is the shift, not Jason's show.
        st.shift = true;
        assert_eq!(busy_of(&st, false), LuciaBusy::Free);
        assert_eq!(busy_of(&st, true), LuciaBusy::Shift);
    }

    #[test]
    fn the_top_tip_is_the_setting_and_lower_tips_scale_down_to_a_fifth() {
        assert_eq!(stage_tip_usd(100, 4, 2, 75, false, 0.5), 75);
        assert_eq!(stage_tip_usd(100, 4, 2, 250, false, 0.5), 250);
        assert_eq!(stage_tip_usd(100, 4, 2, 1000, false, 0.5), 1000);
        // Upstream's floor is $15 of $75.
        assert_eq!(stage_tip_usd(0, 1, 0, 75, false, 0.5), 15);
        assert_eq!(stage_tip_usd(0, 1, 0, 250, false, 0.5), 50);
    }

    #[test]
    fn jason_hyping_adds_the_bonus_and_builds_hype_twice_as_fast() {
        assert_eq!(stage_tip_usd(100, 4, 2, 100, true, 0.5), 150);
        assert_eq!(stage_tip_usd(100, 4, 2, 100, true, 0.0), 100);
        assert_eq!(stage_tip_usd(100, 4, 2, 100, true, 3.0), 400);
        assert_eq!(next_hype(25, false), 31);
        assert_eq!(next_hype(25, true), 37);
        assert_eq!(next_hype(95, true), 100);
    }

    #[test]
    fn moves_cycle_through_every_pole_move_then_wrap() {
        let mut idx = 0;
        let mut seen = vec![false; POLE_MOVES.len()];
        for _ in 0..POLE_MOVES.len() {
            seen[idx] = true;
            idx = next_move(idx, POLE_MOVES.len());
        }
        assert!(seen.iter().all(|s| *s));
        assert_eq!(idx, 0);
    }

    #[test]
    fn she_stands_opposite_the_cage_dancer_at_most_one_and_a_half_metres_out() {
        let c = Vec3::new(10.0, 20.0, 8.0);
        let s = cage_stand(c, Vec3::new(9.0, 20.0, 8.0));
        assert!((s.x - 11.0).abs() < 1e-4 && (s.y - 20.0).abs() < 1e-4 && s.z == 8.0);
        let far = cage_stand(c, Vec3::new(10.0, 16.0, 8.0));
        assert!((far.y - 21.5).abs() < 1e-4);
        // A dancer right on the centre: a fixed side.
        let mid = cage_stand(c, c);
        assert!((mid.x - 10.8).abs() < 1e-4);
        assert_eq!(next_move(2, 3), 0);
        assert_eq!(next_move(0, 0), 0);
    }

    #[test]
    fn the_show_ends_only_after_jason_has_been_outside_a_moment() {
        assert!(!left_club(0, 10_000));
        assert!(!left_club(9_000, 10_000));
        assert!(left_club(8_500, 10_000));
    }

    #[test]
    fn outfit_cycles_clothed_topless_nude_and_back() {
        assert_eq!(Strip::Clothed.next(), Strip::TopOff);
        assert_eq!(Strip::TopOff.next(), Strip::Nude);
        assert_eq!(Strip::Nude.next(), Strip::Clothed);
        assert_eq!(Strip::Nude.stage(), 2);
    }
}
