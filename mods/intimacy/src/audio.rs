//! Native in-game 3D ped vocalization / sexual moan & breathing scheduler.
//!
//! Uses the game's real `audSpeechAudioEntity` playback pipeline verified in `game_scarlett_master.exe` (1.0.2.1):
//! - `audSpeechInitParams::ctor` (`0x1407D1E30`, max touched offset `+0x1CC`, 16-byte aligned)
//! - `audSpeechInitParams::SetSpeechParams` (`0x142A9E610`, `SPEECH_PARAMS_FORCE = 0xF85DD899`)
//! - `PlayPedSpeech(CPed*, &params, &out_handle) -> i32` (`0x141799F00` -> `0x140A60AF0` -> `0x140E80F90`)
//!   - Return codes `0x4B..=0x4F` (`75..=79`) mean the request was accepted. Wave preparation can still fail.
//! - `SpeechHandle::Resolve` (`0x1451DC190`), `StopSpeechHandle` (`0x140D87A10`), `SpeechHandle::dtor` (`0x14068ADE0`)
//! - `audSpeechInitParams::dtor` (`0x1403C9020` + `0x144D9C130` heap buffer free when `word [params + 0xE2] != 0`)
//!
//! Native audio banks verified in `audio.rpf/sfx/core.speech.vofx.rpf/`:
//! - `lucia_01..04.awc` (voice `LUCIA = 0x2FE5AF54`, verified at `0x142A9786E`):
//!   `moan_intimate` (`0x07FBCDF1`, 8 takes), `kiss` (`0x7C110FCA`, 8 takes), `laugh_intimate` (`0x3EC00302`, 12 takes).
//! - `jason_01..04.awc` (voice `JASON = 0x257E5BAC`, verified at `0x142A97854`):
//!   `moan_intimate` (`0x07FBCDF1`, 8 takes), `kiss` (`0x7C110FCA`, 12 takes), `sigh_low` (`0x0DD631DF`), `sigh_high` (`0xB588D0FC`).
//!
//! Timer isolation during Phase B (Pipework scene paused):
//! `mandy_sink::hook_compute_speech_timer_id` (`0x142A9B750`) checks `is_intimacy_speech_context(*(u32*)(params + 0x130))`
//! and returns `Timer[0]` (unpaused) ONLY for these intimacy vocalizations while keeping Pipework mission dialogue
//! frozen on `Timer[6]`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use crate::pack::OralRole;
use crate::voice::Voice;
use crate::rva::{
    RVA_PLAY_PED_SPEECH, RVA_SPEECH_GET_BANK_ID, RVA_SPEECH_GET_WAVE_SLOT,
    RVA_SPEECH_HANDLE_CTOR, RVA_SPEECH_HANDLE_DTOR, RVA_SPEECH_HANDLE_RESOLVE, RVA_SPEECH_INIT_PARAMS_CTOR,
    RVA_SPEECH_INIT_PARAMS_DTOR, RVA_SPEECH_LOAD_BANK, RVA_SPEECH_RELEASE_BANK, RVA_SPEECH_REQUEST_BANK,
    RVA_SPEECH_SET_PARAMS, RVA_SPEECH_SOUND_VTABLE_DUMMY, RVA_SPEECH_SOUND_VTABLE_WAVE, RVA_STOP_SPEECH_HANDLE,
    RVA_SYS_MEM_FREE, base, is_ped_live, is_valid_ptr, rd, speech_api_verified,
};

/// Un-finalized RAGE `atPartialStringHash` (lowercase ASCII, namespace `0x12` at `0x142AAAA18`).
/// `[audSpeechInitParams + 0x130]` MUST store the partial hash because `0x1451A75E0`, `0x141FC0750`,
/// and `0x1412B7BD0` apply the JOAAT finalizer themselves and binary-search `.dat` context tables by
/// the partial hash (`0x1451A79E1`).
#[inline]
pub const fn partial_joaat(s: &str) -> u32 {
    let bytes = s.as_bytes();
    let mut h: u32 = 0;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let c = if b >= b'A' && b <= b'Z' { b + 32 } else if b == b'\\' { b'/' } else { b };
        h = h.wrapping_add(c as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h
}

/// Verified native in-game speech/VOFX partial context hashes (`atPartialStringHash(lower)`).
pub const CTX_MOAN_INTIMATE: u32 = partial_joaat("moan_intimate"); // 0x273A_9A3C (final 0x07FB_CDF1)
pub const CTX_KISS: u32 = partial_joaat("kiss"); // 0xB792_0F83 (final 0x7C11_0FCA)
pub const CTX_LAUGH_INTIMATE: u32 = partial_joaat("laugh_intimate"); // 0xBFAF_2EE6 (final 0x3EC0_0302)
pub const CTX_SIGH_LOW: u32 = partial_joaat("sigh_low"); // 0xA253_938A (final 0x0DD6_31DF)
pub const CTX_SIGH_HIGH: u32 = partial_joaat("sigh_high"); // 0xCFAB_0C82 (final 0xB588_D0FC)

/// DAT18 maps both panic contexts to the generic female VOFX set. The character banks
/// contain the pain cues. The engine switch also names `whimper`, absent from these tables.
pub const CTX_SCREAM_PANIC_SHORT: u32 = partial_joaat("scream_panic_short"); // 0x95AA_02B5
pub const CTX_SCREAM_PANIC: u32 = partial_joaat("scream_panic"); // 0x2AA9_9E7A
pub const CTX_PAIN_LOW: u32 = partial_joaat("pain_low"); // 0x1C69_7DB4
pub const CTX_PAIN_MEDIUM: u32 = partial_joaat("pain_medium"); // 0xAA3D_1DD9
pub const CTX_WHIMPER: u32 = partial_joaat("whimper"); // 0x60C3_A8E7

/// Verified native in-game ambient speech partial context hashes from `audio.rpf` `Schema 18` voice tables:
/// - `GREET_FRIENDLY` (554 voices): warm greeting / flirty acceptance
/// - `GET_LOST` (162 voices): direct dismissal / rejection
/// - `GENERIC_CURSE_HIGH` (561 voices): harsh rejection / insult
/// - `GENERIC_SHOCKED` (611 voices): surprised pushback
pub const CTX_GREET_FRIENDLY: u32 = partial_joaat("greet_friendly"); // 0x9123_729A
pub const CTX_GET_LOST: u32 = partial_joaat("get_lost"); // 0xD9AC_CC72
pub const CTX_GENERIC_CURSE_HIGH: u32 = partial_joaat("generic_curse_high"); // 0xD24F_F087
pub const CTX_GENERIC_SHOCKED: u32 = partial_joaat("generic_shocked"); // 0x080A_D4ED

/// Verified VOFX voice-bank hashes (`audio.rpf` `DAT18` SPC table `blob[14]`):
/// Regular dialogue voices (`lucia = 0x2FE5_AF54`, `jason = 0x257E_5BAC`) do NOT contain VOFX;
/// `moan_intimate`, `kiss`, `laugh_intimate`, `sigh_low`, and `sigh_high` live in the 4 VOFX voice
/// banks per character (`lucia_01..04`, `jason_01..04`, 2 takes per bank = 8 takes each).
pub const VOICE_LUCIA_VOFX: [u32; 4] = [
    0xACC5_032E, // joaat("lucia_01")
    0x2CB1_8305, // joaat("lucia_02")
    0xA2F0_6F81, // joaat("lucia_03")
    0x9094_CACA, // joaat("lucia_04")
];
pub const VOICE_JASON_VOFX: [u32; 4] = [
    0x6A3D_6867, // joaat("jason_01")
    0x3B9F_8B2C, // joaat("jason_02")
    0x1582_BEF3, // joaat("jason_03")
    0xE7E0_63B3, // joaat("jason_04")
];

/// Verified `SpeechParams` preset hash (`0x1403DA5D6`, `0x14413940F`).
const SPEECH_PARAMS_FORCE: u32 = 0xF85D_D899;

/// Verified `audSpeechInitParams` field offsets (`0x142AAA9E0`, `0x1407D1E30`, `0x140E80FC8`, `0x142A9ACBB`).
const OFF_PARAMS_PINNED_SLOT: usize = 0x48; // `0x1407D1E75` sets `0x1FFFF`; copied to `[live + 0x1EC]` -> `PrepCheck2` (`0x142A94480`)
const OFF_PARAMS_COLLISION_MASK: usize = 0x80; // `0x1407D2078` sets `0xFF`; `0` avoids `rc=0x1f` (`0x142A90741`) on paused Pipework lines
const OFF_PARAMS_BUF_PTR: usize = 0xD8;
const OFF_PARAMS_BUF_FLAG: usize = 0xE2;
const OFF_PARAMS_VOICE_HASH: usize = 0x118;
const OFF_PARAMS_SUB_DTOR: usize = 0x120;
const OFF_PARAMS_CONTEXT_HASH: usize = 0x130;
const OFF_PARAMS_SCRIPT_FLAG: usize = 0x19B;
const OFF_PARAMS_ALLOW_REPEAT_A: usize = 0x1A2;
const OFF_PARAMS_ALLOW_REPEAT_B: usize = 0x1A8;
const OFF_PARAMS_SKIP_PROB_ROLL: usize = 0x1B4; // `0x142A9ACBB`: skips random probability roll (`rc=0x3b`)

const INVALID_SLOT_HANDLE: u32 = 0x1FFFF;

/// Stable-address wave slot request registered with `RVA_SPEECH_REQUEST_BANK` (`0x14582DFC0`) and
/// streamed into RAM via `RVA_SPEECH_LOAD_BANK` (`0x14585F530`, reads `[+0x08]` slot_handle & `[+0x10]` bank_id).
/// `0x141417716` stores the raw pointer to this struct in the wave slot's listener array, so instances
/// MUST live in `PINNED_BANK_REFS` at fixed static addresses and only be accessed on the main thread.
#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct BankSlotRef {
    pad0: u64,        // +0x00
    slot_handle: u32, // +0x08 (filled by RVA_SPEECH_REQUEST_BANK)
    pad1: u32,        // +0x0C
    bank_id: u32,     // +0x10 (read by RVA_SPEECH_LOAD_BANK = 0x14585F530)
    pad2: u32,        // +0x14
    pad3: u64,        // +0x18
}

impl BankSlotRef {
    const fn empty() -> Self {
        Self { pad0: 0, slot_handle: INVALID_SLOT_HANDLE, pad1: 0, bank_id: u32::MAX, pad2: 0, pad3: 0 }
    }
}

/// Verified `atArray<u32>` flags wrapper passed as `r8` to `0x14582DFC0` (`0x142A94839`, `0x141E003B6`).
#[repr(C)]
struct BankFlagsArray {
    ptr: *const u32,
    count_cap: u32, // `0x0002_0001` (count=1, cap=2)
    pad: u32,
}

/// `bit 0 = SPEECH_VOCALIZATIONS_BANK_SPECIFIC` (`0x14582E0CA`), `bit 1 = SPEECH_VOCALIZATIONS_BANK_GENERIC` (`0x14582E2A9`).
static PIN_BANK_FLAGS_VALUE: u32 = 3;

/// Banks per character inside `PINNED_BANK_VOICES` (`[0..4]` = Lucia, `[4..8]` = Jason).
const BANKS_PER_VOICE: usize = 4;
/// The dedicated panic slot must stay outside both ordinary voice rotations.
const PANIC_BANK: usize = 2 * BANKS_PER_VOICE;
const NUM_PINNED_BANKS: usize = PANIC_BANK + 1;

/// The pinned VOFX banks kept resident in `SPEECH_VOCALIZATIONS_BANK_SPECIFIC` / `GENERIC` for the scene:
/// `[0..4]` = Lucia (`lucia_01..04`), `[4..8]` = Jason (`jason_01..04`). If the engine has fewer free
/// vocalization wave slots, the extra requests return `INVALID_SLOT_HANDLE` and are skipped.
const PINNED_BANK_VOICES: [u32; NUM_PINNED_BANKS] = [
    VOICE_LUCIA_VOFX[0],
    VOICE_LUCIA_VOFX[1],
    VOICE_LUCIA_VOFX[2],
    VOICE_LUCIA_VOFX[3],
    VOICE_JASON_VOFX[0],
    VOICE_JASON_VOFX[1],
    VOICE_JASON_VOFX[2],
    VOICE_JASON_VOFX[3],
    0x5F45_3047, // joaat("vofx_set_female_neutral_01"), 14 short and 18 long takes
];
const PINNED_BANK_NAMES: [&str; NUM_PINNED_BANKS] = [
    "lucia_01", "lucia_02", "lucia_03", "lucia_04", "jason_01", "jason_02", "jason_03", "jason_04",
    "vofx_set_female_neutral_01",
];

/// Slot capacity is limited. Cover each voice before requesting alternate takes.
const PIN_ORDER: [usize; NUM_PINNED_BANKS] = [0, 4, PANIC_BANK, 1, 5, 2, 6, 3, 7];

/// Main-thread-only fixed-address bank slot refs (never moved while registered with the wave slot!).
static mut PINNED_BANK_REFS: [BankSlotRef; NUM_PINNED_BANKS] = [BankSlotRef::empty(); NUM_PINNED_BANKS];

fn is_panic(ctx: u32) -> bool {
    matches!(ctx, CTX_SCREAM_PANIC_SHORT | CTX_SCREAM_PANIC)
}

/// `PlayPedSpeech` (`0x141799F00` -> `0x140E80F90`) success return range (`0x144C0D557`).
#[inline]
pub const fn is_play_speech_ok(rc: i32) -> bool {
    rc >= 0x4B && rc <= 0x4F
}

/// Returns `true` if `ctx_hash` is one of our intimacy vocalization contexts, used by
/// `mandy_sink::hook_compute_speech_timer_id` to route intimacy moans onto unpaused `Timer[0]`
/// while keeping Pipework mission dialogue paused on `Timer[6]`.
#[inline]
pub fn is_intimacy_speech_context(ctx_hash: u32) -> bool {
    matches!(ctx_hash, CTX_MOAN_INTIMATE | CTX_KISS | CTX_LAUGH_INTIMATE | CTX_SIGH_LOW | CTX_SIGH_HIGH)
        || is_intense_context(ctx_hash)
}

/// Screams and grunts borrowed from the game's pain vocal system for climactic beats.
/// Only routed onto unpaused `Timer[0]` while a scene is live (`SCENE_VOCALS_LIVE`) so ambient NPC
/// panic screams elsewhere keep their normal timer behavior.
#[inline]
pub fn is_intense_context(ctx_hash: u32) -> bool {
    (is_panic(ctx_hash) || matches!(ctx_hash, CTX_PAIN_LOW | CTX_PAIN_MEDIUM))
        && SCENE_VOCALS_LIVE.load(Ordering::Relaxed)
}

#[inline]
pub const fn context_name(ctx_hash: u32) -> &'static str {
    match ctx_hash {
        CTX_MOAN_INTIMATE => "moan_intimate",
        CTX_KISS => "kiss",
        CTX_LAUGH_INTIMATE => "laugh_intimate",
        CTX_SIGH_LOW => "sigh_low",
        CTX_SIGH_HIGH => "sigh_high",
        CTX_SCREAM_PANIC_SHORT => "scream_panic_short",
        CTX_SCREAM_PANIC => "scream_panic",
        CTX_PAIN_LOW => "pain_low",
        CTX_PAIN_MEDIUM => "pain_medium",
        _ => "unknown",
    }
}

/// User-selectable vocal intensity (Mod Settings -> Intimacy -> "Vocal Intensity").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VocalIntensity {
    /// Original behavior: moans, kisses, sighs and laughs only.
    Soft = 0,
    /// Occasional screams and grunts that build up with scene heat.
    Normal = 1,
    /// Frequent screams and grunts, shorter cooldowns.
    Wild = 2,
}

impl VocalIntensity {
    pub const fn labels() -> [&'static str; 3] {
        ["Soft (moans only)", "Normal (screams build up)", "Wild (frequent screams)"]
    }
    pub const fn from_idx(i: usize) -> Self {
        match i {
            0 => Self::Soft,
            2 => Self::Wild,
            _ => Self::Normal,
        }
    }
    const fn chance_mul(self) -> f32 {
        match self {
            Self::Soft => 0.0,
            Self::Normal => 1.0,
            Self::Wild => 2.1,
        }
    }
    const fn cooldown_mul(self) -> f32 {
        match self {
            Self::Soft | Self::Normal => 1.0,
            Self::Wild => 0.55,
        }
    }
}

static VOCAL_INTENSITY: AtomicU32 = AtomicU32::new(VocalIntensity::Normal as u32);
static SCENE_VOCALS_LIVE: AtomicBool = AtomicBool::new(false);

pub fn vocal_intensity_idx() -> usize {
    VOCAL_INTENSITY.load(Ordering::Relaxed) as usize
}

pub fn set_vocal_intensity_idx(i: usize) {
    VOCAL_INTENSITY.store(VocalIntensity::from_idx(i) as u32, Ordering::Relaxed);
}

#[inline]
fn vocal_intensity() -> VocalIntensity {
    VocalIntensity::from_idx(vocal_intensity_idx())
}

/// One intense vocal cue: context, selection weight, and the scene heat required before it can fire.
#[derive(Clone, Copy)]
struct IntenseCue {
    ctx: u32,
    weight: u32,
    min_heat: f32,
}

const FEMALE_INTENSE: [IntenseCue; 4] = [
    IntenseCue { ctx: CTX_SCREAM_PANIC_SHORT, weight: 45, min_heat: 0.0 },
    IntenseCue { ctx: CTX_PAIN_MEDIUM, weight: 30, min_heat: 0.0 },
    IntenseCue { ctx: CTX_PAIN_LOW, weight: 15, min_heat: 0.25 },
    IntenseCue { ctx: CTX_SCREAM_PANIC, weight: 10, min_heat: 0.6 },
];
const MALE_INTENSE: [IntenseCue; 2] = [
    IntenseCue { ctx: CTX_PAIN_LOW, weight: 60, min_heat: 0.0 },
    IntenseCue { ctx: CTX_PAIN_MEDIUM, weight: 40, min_heat: 0.35 },
];
const MAX_INTENSE_CUES: usize = 4;

/// How an intense cue is voiced. A route that fails twice in a row (excluding collisions) is dropped
/// for the rest of the scene.
/// - `VofxPinned`: the character's VOFX voice through an already-resident pinned bank slot.
/// - `VofxStream`: the character's VOFX voice, letting the engine pick & stream the bank for this context.
/// - `NativeVoice`: the ped's own in-game voice (`voice_hash = 0`), i.e. the game's pain/scream bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IntenseRoute {
    VofxPinned = 0,
    VofxStream = 1,
    NativeVoice = 2,
}
const ROUTES: [IntenseRoute; 3] = [IntenseRoute::VofxPinned, IntenseRoute::VofxStream, IntenseRoute::NativeVoice];
const ROUTE_MAX_FAILS: u8 = 2;

#[derive(Clone, Copy)]
struct IntenseRoutes {
    consecutive_fails: [[u8; 3]; MAX_INTENSE_CUES],
    fails: [[u16; 3]; MAX_INTENSE_CUES],
    oks: [[u16; 3]; MAX_INTENSE_CUES],
}

impl IntenseRoutes {
    const fn new() -> Self {
        Self {
            consecutive_fails: [[0; 3]; MAX_INTENSE_CUES],
            fails: [[0; 3]; MAX_INTENSE_CUES],
            oks: [[0; 3]; MAX_INTENSE_CUES],
        }
    }
    fn first_live_route(&self, cue: usize, pinned_ready: bool) -> Option<IntenseRoute> {
        ROUTES.iter().copied().find(|&r| {
            (r != IntenseRoute::VofxPinned || pinned_ready)
                && self.consecutive_fails[cue][r as usize] < ROUTE_MAX_FAILS
        })
    }
    fn mark_fail(&mut self, cue: usize, route: IntenseRoute) {
        let f = &mut self.fails[cue][route as usize];
        *f = f.saturating_add(1);
        let streak = &mut self.consecutive_fails[cue][route as usize];
        *streak = streak.saturating_add(1);
    }
    fn mark_ok(&mut self, cue: usize, route: IntenseRoute) {
        self.consecutive_fails[cue][route as usize] = 0;
        let o = &mut self.oks[cue][route as usize];
        *o = o.saturating_add(1);
    }
}

/// Accepted request awaiting evidence of playback. Retain the bank until the attempt resolves.
#[derive(Clone, Copy)]
struct PendingVerify {
    ctx: u32,
    bank: Option<usize>,
    intense: Option<(usize, IntenseRoute)>,
    at_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VocalMood {
    ForeplayKiss,
    Oral,
    SlowSex,
    FastSex,
}

impl VocalMood {
    pub fn classify(stage_id: &str, stage_label: &str, oral_mouth_open: f32) -> Self {
        if oral_mouth_open > 0.3 {
            return Self::Oral;
        }
        let s = format!("{} {}", stage_id.to_ascii_lowercase(), stage_label.to_ascii_lowercase());
        if s.contains("oral") || s.contains("blowjob") {
            Self::Oral
        } else if s.contains("kiss") || s.contains("foreplay") {
            Self::ForeplayKiss
        } else if s.contains("fast") || s.contains("press") || s.contains("cowgirl") {
            Self::FastSex
        } else {
            Self::SlowSex
        }
    }
}

/// Verified size: `0x140E815B2` reads `ymm1` from `[params + 0x1E9..+0x209]` and `0x142A9CBA0`
/// writes `[params + 0x1F0]`, so we allocate `0x240` bytes (16-byte aligned, zeroed).
#[repr(C, align(16))]
struct SpeechInitParams([u8; 0x240]);

#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
struct SpeechHandle([u64; 2]);

struct AudioState {
    active: bool,
    pending_stop: bool,
    banks_pinned: bool,
    banks_ready_logged: bool,
    banks_pin_ms: u64,
    pinned_ok: [bool; NUM_PINNED_BANKS],
    bank_status: [i32; NUM_PINNED_BANKS],
    /// Last confirmed VOFX bank per actor. Requests and rejected attempts never change this.
    last_bank: [usize; 2],
    /// Scene arousal `0.0..=1.0`: builds during sex/oral, cools during foreplay; scales scream odds.
    heat: f32,
    heat_ms: u64,
    last_intense_ms: [u64; 2],
    routes: [IntenseRoutes; 2],
    verify: [Option<PendingVerify>; 2],
    intense_ok: u64,
    intense_fail: u64,
    actor0: usize,
    actor1: usize,
    mood: VocalMood,
    oral_role: OralRole,
    speed: f32,
    next_actor0_ms: u64,
    next_actor1_ms: u64,
    handle0: SpeechHandle,
    handle1: SpeechHandle,
    probe0_at_ms: u64,
    probe1_at_ms: u64,
    probed0: u32,
    probed1: u32,
    rng: u64,
    played_ok: u64,
    played_fail: u64,
    logged_ok0: u32,
    logged_ok1: u32,
    last_fail_log_ms: u64,
    /// Per actor (`[0]` male, `[1]` female): where their scene vocals come from.
    voice_src: [VoiceSource; 2],
    /// Per actor (slot = role, not gender): their voice (`crate::voice`). Lucia / Jason get their
    /// `lucia_0x` / `jason_0x` VOFX in either slot; everyone else speaks in their own voice. Gendered
    /// choices (contexts, screams, cooldowns) follow this, never the slot.
    voice: [Voice; 2],
    /// The player is in the scene: only then do the user's `[sounds] barks_*` files play (they are
    /// not positional, so an NPC pair across the street must not use them).
    player_scene: bool,
    /// Rejected / accepted VOFX-override lines per actor this scene.
    vofx_rejects: [u8; 2],
    vofx_oks: [u32; 2],
    /// Own-voice failures per context (indexes into [`own_voice_contexts`]).
    own_fail: [[u8; OWN_VOICE_MAX]; 2],
    own_silent_logged: [bool; 2],
}

/// Where an actor's scene vocals come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VoiceSource {
    /// The protagonists' intimate VOFX banks (`lucia_0x` / `jason_0x`) forced onto the ped.
    Vofx,
    /// The ped's own in-game voice (`voice_hash = 0`). Generic NPC partners (dates, bootycall and
    /// pester matches, club girls, escort clients) reject the VOFX override with `rc=0xE`, so they
    /// switch here and moan/sigh/whimper in their own voice instead of staying silent.
    Own,
}

/// VOFX lines a ped must reject (with no success) before it switches to its own voice.
const VOFX_REJECTS_BEFORE_OWN: u8 = 3;
/// Own-voice context failures before that context is skipped for the rest of the scene.
const OWN_CTX_MAX_FAILS: u8 = 2;
const OWN_VOICE_MAX: usize = 6;
const OWN_VOICE_FEMALE: [u32; OWN_VOICE_MAX] =
    [CTX_MOAN_INTIMATE, CTX_SIGH_HIGH, CTX_WHIMPER, CTX_SIGH_LOW, CTX_PAIN_LOW, CTX_LAUGH_INTIMATE];
const OWN_VOICE_MALE: [u32; OWN_VOICE_MAX] =
    [CTX_MOAN_INTIMATE, CTX_SIGH_LOW, CTX_PAIN_LOW, CTX_SIGH_HIGH, CTX_PAIN_MEDIUM, CTX_LAUGH_INTIMATE];

const fn own_voice_contexts(is_female: bool) -> &'static [u32; OWN_VOICE_MAX] {
    if is_female { &OWN_VOICE_FEMALE } else { &OWN_VOICE_MALE }
}

/// Own-voice contexts to try this beat: `picked` first (when it is one of them and still live), then
/// the other live ones starting at `rot`. At most 3.
fn own_voice_attempts(is_female: bool, picked: u32, fails: &[u8; OWN_VOICE_MAX], rot: usize) -> Vec<(usize, u32)> {
    let ctxs = own_voice_contexts(is_female);
    let live = |i: usize| fails[i] < OWN_CTX_MAX_FAILS;
    let mut out: Vec<(usize, u32)> = Vec::with_capacity(3);
    if let Some(i) = ctxs.iter().position(|&c| c == picked).filter(|&i| live(i)) {
        out.push((i, picked));
    }
    for k in 0..OWN_VOICE_MAX {
        let i = (rot + k) % OWN_VOICE_MAX;
        if out.len() >= 3 {
            break;
        }
        if live(i) && !out.iter().any(|&(j, _)| j == i) {
            out.push((i, ctxs[i]));
        }
    }
    out
}

impl AudioState {
    const fn new() -> Self {
        Self {
            active: false,
            pending_stop: false,
            banks_pinned: false,
            banks_ready_logged: false,
            banks_pin_ms: 0,
            pinned_ok: [false; NUM_PINNED_BANKS],
            bank_status: [-1; NUM_PINNED_BANKS],
            last_bank: [usize::MAX; 2],
            heat: 0.0,
            heat_ms: 0,
            last_intense_ms: [0; 2],
            routes: [IntenseRoutes::new(); 2],
            verify: [None; 2],
            intense_ok: 0,
            intense_fail: 0,
            actor0: 0,
            actor1: 0,
            mood: VocalMood::ForeplayKiss,
            oral_role: OralRole::None,
            speed: 1.0,
            next_actor0_ms: 0,
            next_actor1_ms: 0,
            handle0: SpeechHandle([0, 0]),
            handle1: SpeechHandle([0, 0]),
            probe0_at_ms: 0,
            probe1_at_ms: 0,
            probed0: 0,
            probed1: 0,
            rng: 0x9E37_79B9_7F4A_7C15,
            played_ok: 0,
            played_fail: 0,
            logged_ok0: 0,
            logged_ok1: 0,
            last_fail_log_ms: 0,
            voice_src: [VoiceSource::Vofx; 2],
            voice: [Voice::Jason, Voice::Lucia],
            player_scene: true,
            vofx_rejects: [0; 2],
            vofx_oks: [0; 2],
            own_fail: [[0; OWN_VOICE_MAX]; 2],
            own_silent_logged: [false; 2],
        }
    }

    #[inline]
    fn next_u32(&mut self) -> u32 {
        self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.rng >> 32) as u32
    }

    #[inline]
    fn rand_range_ms(&mut self, lo: u64, hi: u64) -> u64 {
        if hi <= lo {
            return lo;
        }
        lo + (u64::from(self.next_u32()) % (hi - lo + 1))
    }

    /// Is the actor in `slot` being eaten out / blown this stage (receiving oral)?
    /// `MaleToFemale` = actor0 gives to actor1; `FemaleToMale` = actor1 gives to actor0.
    fn receives_oral(&self, slot1: bool) -> bool {
        match self.oral_role {
            OralRole::MaleToFemale => slot1,
            OralRole::FemaleToMale => !slot1,
            OralRole::Mutual69 => false,
            OralRole::None => !slot1 && self.mood == VocalMood::Oral,
        }
    }

    #[inline]
    fn voice_female(&self, slot1: bool) -> bool {
        self.voice[usize::from(slot1)].is_female()
    }

    /// The next line and the gap after it for the actor in `slot1`: the contexts and pacing follow
    /// the actor's voice (a woman's moans, a man's sighs), oral reactions follow their role.
    fn pick_context_and_delay(&mut self, slot1: bool) -> (u32, u64) {
        let is_female = self.voice_female(slot1);
        let receiving = self.receives_oral(slot1);
        let roll = self.next_u32() % 100;
        let inv_spd = (1.0 / self.speed.clamp(0.4, 2.5)) as f64;
        let scale = |ms: u64| ((ms as f64) * inv_spd).clamp(650.0, 6500.0) as u64;
        match (self.mood, is_female) {
            (VocalMood::ForeplayKiss, true) => {
                let ctx = if roll < 68 {
                    CTX_MOAN_INTIMATE
                } else if roll < 90 {
                    CTX_KISS
                } else {
                    CTX_LAUGH_INTIMATE
                };
                let d = self.rand_range_ms(950, 1650);
                (ctx, scale(d))
            }
            (VocalMood::ForeplayKiss, false) => {
                let ctx = if roll < 42 {
                    CTX_MOAN_INTIMATE
                } else if roll < 76 {
                    CTX_KISS
                } else {
                    CTX_SIGH_LOW
                };
                let d = self.rand_range_ms(1900, 3000);
                (ctx, scale(d))
            }
            (VocalMood::Oral, true) => {
                if receiving {
                    // Female receiving cunnilingus / facesitting: unobstructed lead moans!
                    let ctx = if roll < 92 { CTX_MOAN_INTIMATE } else { CTX_LAUGH_INTIMATE };
                    let d = self.rand_range_ms(850, 1450);
                    (ctx, scale(d))
                } else {
                    // Consistent breathy female reactions while kneeling (not a 3.5s silence gap)
                    let ctx = if roll < 88 { CTX_MOAN_INTIMATE } else { CTX_KISS };
                    let d = self.rand_range_ms(1450, 2350);
                    (ctx, scale(d))
                }
            }
            (VocalMood::Oral, false) => {
                if !receiving {
                    // Male giving oral: softer, less frequent low breaths/kisses.
                    let ctx = if roll < 55 { CTX_KISS } else { CTX_SIGH_LOW };
                    let d = self.rand_range_ms(2200, 3400);
                    (ctx, scale(d))
                } else {
                    // Male lead reactions while receiving oral
                    let ctx = if roll < 65 {
                        CTX_MOAN_INTIMATE
                    } else if roll < 85 {
                        CTX_SIGH_LOW
                    } else {
                        CTX_SIGH_HIGH
                    };
                    let d = self.rand_range_ms(1350, 2250);
                    (ctx, scale(d))
                }
            }
            (VocalMood::SlowSex, true) => {
                let ctx = if roll < 90 {
                    CTX_MOAN_INTIMATE
                } else if roll < 96 {
                    CTX_LAUGH_INTIMATE
                } else {
                    CTX_KISS
                };
                let d = self.rand_range_ms(950, 1650);
                (ctx, scale(d))
            }
            (VocalMood::SlowSex, false) => {
                let ctx = if roll < 65 {
                    CTX_MOAN_INTIMATE
                } else if roll < 86 {
                    CTX_SIGH_LOW
                } else {
                    CTX_SIGH_HIGH
                };
                let d = self.rand_range_ms(2000, 3100);
                (ctx, scale(d))
            }
            (VocalMood::FastSex, true) => {
                let ctx = CTX_MOAN_INTIMATE;
                let d = self.rand_range_ms(750, 1200);
                (ctx, scale(d))
            }
            (VocalMood::FastSex, false) => {
                let ctx = if roll < 75 { CTX_MOAN_INTIMATE } else { CTX_SIGH_HIGH };
                let d = self.rand_range_ms(1500, 2400);
                (ctx, scale(d))
            }
        }
    }

    /// Picks one of the character's pinned VOFX banks: prefers fully loaded (`st=3`) banks, then any
    /// pinned bank, then the first two (original behavior), never repeating the previous bank when
    /// another candidate exists, so consecutive moans cycle through all 8 takes.
    fn pick_pinned_voice(&mut self, slot1: bool, slots: &[u32; NUM_PINNED_BANKS]) -> usize {
        let actor_slot = usize::from(slot1);
        let base_idx = bank_base(self.voice[actor_slot]);
        let last = self.last_bank[actor_slot];
        let mut cands = [0usize; BANKS_PER_VOICE];
        let mut n = 0;
        for (offset, &handle) in slots[base_idx..base_idx + BANKS_PER_VOICE].iter().enumerate() {
            if handle != INVALID_SLOT_HANDLE {
                cands[n] = base_idx + offset;
                n += 1;
            }
        }
        if n == 0 {
            for i in base_idx..base_idx + BANKS_PER_VOICE {
                if self.pinned_ok[i] {
                    cands[n] = i;
                    n += 1;
                }
            }
        }
        if n == 0 {
            cands[0] = base_idx;
            cands[1] = base_idx + 1;
            n = 2;
        }
        let mut idx = cands[(self.next_u32() as usize) % n];
        if n > 1 && idx == last {
            let pos = cands[..n].iter().position(|&c| c == idx).unwrap_or(0);
            idx = cands[(pos + 1 + (self.next_u32() as usize) % (n - 1)) % n];
        }
        idx
    }

    /// Advances scene heat by elapsed real time. Builds fastest in fast sex, slower in slow sex/oral,
    /// cools during foreplay/kissing. Scaled by playback speed.
    fn update_heat(&mut self, now_ms: u64) {
        if self.heat_ms == 0 {
            self.heat_ms = now_ms;
            return;
        }
        let dt = (now_ms.saturating_sub(self.heat_ms).min(250) as f32) / 1000.0;
        self.heat_ms = now_ms;
        let spd = self.speed.clamp(0.4, 2.5);
        let rate = match self.mood {
            VocalMood::FastSex => spd / 55.0,
            VocalMood::SlowSex => spd / 110.0,
            VocalMood::Oral if self.oral_role == OralRole::MaleToFemale => spd / 80.0,
            VocalMood::Oral => spd / 180.0,
            VocalMood::ForeplayKiss => -1.0 / 45.0,
        };
        self.heat = (self.heat + rate * dt).clamp(0.0, 1.0);
    }

    /// The actor's mouth is on their partner (giving oral, or 69): they make no voice lines.
    /// Actor1 gives on `FemaleToMale` and on oral stages with no role (blowjob by default);
    /// actor0 on `MaleToFemale` (also a woman eating another woman out).
    /// A stage's `oral_role` counts whatever its label says.
    fn mouth_busy(&self, slot1: bool) -> bool {
        match self.oral_role {
            OralRole::Mutual69 => true,
            OralRole::MaleToFemale => !slot1,
            OralRole::FemaleToMale => slot1,
            OralRole::None => slot1 && self.mood == VocalMood::Oral,
        }
    }

    /// Probability (`0.0..=1.0`) that this actor's next beat is an intense cue instead of a moan.
    fn intense_chance(&self, slot1: bool, intensity: VocalIntensity) -> f32 {
        let h = self.heat;
        let spd_boost = (0.75 + 0.25 * self.speed.clamp(0.4, 2.5)).clamp(0.85, 1.4);
        let is_female = self.voice_female(slot1);
        let base = match (self.mood, is_female) {
            (VocalMood::ForeplayKiss, _) => 0.0,
            // Only the one receiving oral screams; the giver's mouth is busy.
            (VocalMood::Oral, _) if !self.receives_oral(slot1) => 0.0,
            (VocalMood::Oral, true) => 0.06 + 0.16 * h,
            (VocalMood::Oral, false) => 0.03 + 0.05 * h,
            (VocalMood::SlowSex, true) => 0.03 + 0.09 * h,
            (VocalMood::SlowSex, false) => 0.02 + 0.04 * h,
            (VocalMood::FastSex, true) => 0.10 + 0.22 * h,
            (VocalMood::FastSex, false) => 0.05 + 0.10 * h,
        };
        (base * spd_boost * intensity.chance_mul()).clamp(0.0, 0.85)
    }

    /// Minimum gap between two intense cues for one actor.
    fn intense_cooldown_ms(&self, slot1: bool, intensity: VocalIntensity) -> u64 {
        let base = if self.voice_female(slot1) { 3800.0 } else { 6500.0 };
        let inv_spd = 1.0 / self.speed.clamp(0.4, 2.5);
        (base * inv_spd.clamp(0.6, 1.6) * intensity.cooldown_mul()) as u64
    }

    /// Prefer an untried cue in list order on Wild's opening beat. On later beats use weights.
    fn pick_intense_cue(
        &mut self,
        slot1: bool,
        slots: &[u32; NUM_PINNED_BANKS],
        opening: bool,
    ) -> Option<(usize, IntenseRoute)> {
        let voice = self.voice[usize::from(slot1)];
        let cues = intense_cues(voice.is_female());
        let routes = &self.routes[usize::from(slot1)];
        let start = bank_base(voice);
        let character_ready = slots[start..start + BANKS_PER_VOICE].iter().any(|&h| h != INVALID_SLOT_HANDLE);
        let mut live = [None; MAX_INTENSE_CUES];
        let mut total = 0;
        for (i, c) in cues.iter().enumerate() {
            if self.heat < c.min_heat {
                continue;
            }
            let ready = if is_panic(c.ctx) { slots[PANIC_BANK] != INVALID_SLOT_HANDLE } else { character_ready };
            let Some(route) = routes.first_live_route(i, ready) else { continue };
            if opening && routes.fails[i] == [0; 3] {
                return Some((i, route));
            }
            live[i] = Some(route);
            total += c.weight;
        }
        if total == 0 {
            return None;
        }
        let mut roll = self.next_u32() % total;
        for (i, c) in cues.iter().enumerate() {
            let Some(route) = live[i] else { continue };
            if roll < c.weight {
                return Some((i, route));
            }
            roll -= c.weight;
        }
        None
    }
}

#[inline]
fn intense_cues(is_female: bool) -> &'static [IntenseCue] {
    if is_female { &FEMALE_INTENSE } else { &MALE_INTENSE }
}

#[inline]
fn intense_cue(is_female: bool, cue: usize) -> IntenseCue {
    intense_cues(is_female)[cue]
}

/// First pinned bank of a voice's VOFX set (`[0..4]` Lucia, `[4..8]` Jason). Generic voices map
/// to their gender's set, though they speak in their own voice and never use it.
#[inline]
const fn bank_base(v: Voice) -> usize {
    if v.is_female() { 0 } else { BANKS_PER_VOICE }
}

pub static ORIG_STOP_LIVE_SPEECH: AtomicUsize = AtomicUsize::new(0);
static STOP_OBSERVER_LOGGED: AtomicU32 = AtomicU32::new(0);

static STATE: Mutex<AudioState> = Mutex::new(AudioState::new());
static AUDIO_ENABLED: AtomicBool = AtomicBool::new(true);
/// Lock-free vocalization pulse timestamps & contexts for `face.rs` real-time lip/eye/brow sync.
static LAST_VOCAL_MS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
static LAST_VOCAL_CTX: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];

#[allow(dead_code)]
pub fn set_enabled(on: bool) {
    AUDIO_ENABLED.store(on, Ordering::Relaxed);
}

/// Returns `(envelope 0.0..=1.0, partial_ctx_hash)` for an actor's active vocalization pulse
/// so `face.rs` can modulate mouth parting, eye flutter, and brow lift in sync with live moans.
#[inline]
pub fn vocal_pulse(actor_idx: usize, now_ms: u64) -> (f32, u32) {
    if actor_idx > 1 {
        return (0.0, 0);
    }
    let t0 = LAST_VOCAL_MS[actor_idx].load(Ordering::Acquire);
    if t0 == 0 || now_ms < t0 {
        return (0.0, 0);
    }
    let dt = now_ms.saturating_sub(t0);
    let ctx = LAST_VOCAL_CTX[actor_idx].load(Ordering::Relaxed);
    // Screams hold the mouth open longer than a short moan.
    let (rise, release) = if is_panic(ctx) {
        (110u64, 1500u64)
    } else {
        (160u64, 890u64)
    };
    if dt >= rise + release {
        return (0.0, 0);
    }
    let env = if dt < rise {
        // Smooth rise into the vocalization peak
        let u = dt as f32 / rise as f32;
        u * u * (3.0 - 2.0 * u)
    } else {
        // Natural breathy release
        let u = ((dt - rise) as f32 / release as f32).clamp(0.0, 1.0);
        let s = 1.0 - u;
        s * s
    };
    (env, ctx)
}

/// Arms native vocalizations when an intimacy scene starts.
pub fn start_scene_audio(
    actor0: usize,
    actor1: usize,
    stage_id: &str,
    stage_label: &str,
    oral_mouth_open: f32,
    oral_role: OralRole,
    speed: f32,
    now_ms: u64,
) {
    let mood = VocalMood::classify(stage_id, stage_label, oral_mouth_open);
    if let Ok(mut s) = STATE.lock() {
        s.active = true;
        s.pending_stop = false;
        s.actor0 = actor0;
        s.actor1 = actor1;
        s.mood = mood;
        s.oral_role = oral_role;
        s.speed = speed.clamp(0.4, 2.5);
        s.rng ^= now_ms.wrapping_mul(0x517C_C1B7_2722_0A95);
        // Fire female vocalization as soon as the pinned VOFX banks finish loading (~60-80ms),
        // with Jason answering cleanly ~0.85s later.
        s.next_actor1_ms = now_ms.saturating_add(120);
        s.next_actor0_ms = now_ms.saturating_add(950);
        s.played_ok = 0;
        s.played_fail = 0;
        s.logged_ok0 = 0;
        s.logged_ok1 = 0;
        s.probe0_at_ms = 0;
        s.probe1_at_ms = 0;
        s.probed0 = 0;
        s.probed1 = 0;
        s.banks_ready_logged = false;
        s.banks_pin_ms = now_ms;
        s.last_fail_log_ms = 0;
        s.last_bank = [usize::MAX; 2];
        s.heat = 0.0;
        s.heat_ms = 0;
        s.last_intense_ms = [now_ms; 2];
        s.routes = [IntenseRoutes::new(); 2];
        s.verify = [None; 2];
        s.intense_ok = 0;
        s.intense_fail = 0;
        // Voices come from the central cast (`crate::voice`): Lucia / Jason get their VOFX in
        // either slot (Lucia with a woman is actor1, Jason with a man is actor0); everyone else
        // uses their own voice, gendered by the game, not by the slot.
        let cast = crate::voice::scene_cast()
            .filter(|c| c.peds == [actor0, actor1])
            .unwrap_or_else(|| crate::voice::set_scene_cast(actor0, actor1));
        s.voice = cast.voices;
        s.player_scene = cast.has_player();
        s.voice_src = s.voice.map(|v| if v.is_protagonist() { VoiceSource::Vofx } else { VoiceSource::Own });
        let describe = |v: Voice| match v {
            Voice::Lucia => "Lucia VOFX",
            Voice::Jason => "Jason VOFX",
            Voice::Woman => "own voice (woman)",
            Voice::Man => "own voice (man)",
        };
        tracing::info!(
            "intimacy[audio]: voices: actor0 {}, actor1 {} (player in scene: {})",
            describe(s.voice[0]),
            describe(s.voice[1]),
            s.player_scene
        );
        s.vofx_rejects = [0; 2];
        s.vofx_oks = [0; 2];
        s.own_fail = [[0; OWN_VOICE_MAX]; 2];
        s.own_silent_logged = [false; 2];
    }
    SCENE_VOCALS_LIVE.store(true, Ordering::Relaxed);
    LAST_VOCAL_MS[0].store(0, Ordering::Relaxed);
    LAST_VOCAL_MS[1].store(0, Ordering::Relaxed);
    LAST_VOCAL_CTX[0].store(0, Ordering::Relaxed);
    LAST_VOCAL_CTX[1].store(0, Ordering::Relaxed);
    STOP_OBSERVER_LOGGED.store(0, Ordering::Relaxed);
    tracing::info!(
        "intimacy[audio]: armed native 3D ped vocalizations (mood={mood:?}, speed={speed:.2}x, intensity={:?}, api_verified={})",
        vocal_intensity(),
        speech_api_verified()
    );
}

/// Updates mood/pacing when switching positions mid-scene (cuts stale vocalizations smoothly on next tick).
pub fn update_stage(
    stage_id: &str,
    stage_label: &str,
    oral_mouth_open: f32,
    oral_role: OralRole,
    speed: f32,
    now_ms: u64,
) {
    let mood = VocalMood::classify(stage_id, stage_label, oral_mouth_open);
    if let Ok(mut s) = STATE.lock() {
        if !s.active {
            return;
        }
        let mood_changed = s.mood != mood || s.oral_role != oral_role;
        s.mood = mood;
        s.oral_role = oral_role;
        s.speed = speed.clamp(0.4, 2.5);
        // Pull actor1 in promptly on any position change (never leave her waiting out a stale 2-3s timer).
        let cap1 = now_ms.saturating_add(220);
        if s.next_actor1_ms > cap1 {
            s.next_actor1_ms = cap1;
        }
        if mood_changed {
            let cap0 = now_ms.saturating_add(950);
            if s.next_actor0_ms > cap0 {
                s.next_actor0_ms = cap0;
            }
        }
    }
}

/// Updates playback speed scalar when the user adjusts speed (`+`/`-` or `LB+D-Pad Up/Down`).
pub fn update_speed(speed: f32) {
    if let Ok(mut s) = STATE.lock() {
        s.speed = speed.clamp(0.4, 2.5);
    }
}

/// Requests immediate clean stop of all active intimacy vocalizations on the main/script thread.
pub fn request_stop_scene_audio() {
    if let Ok(mut s) = STATE.lock() {
        if s.active || s.banks_pinned || s.handle0.0[0] != 0 || s.handle1.0[0] != 0 {
            s.active = false;
            s.pending_stop = true;
        }
    }
}

/// Returns `true` if `tick_on_main_thread` has active vocalizations or a pending stop to drain.
pub fn has_work() -> bool {
    STATE.try_lock().map(|s| s.active || s.pending_stop).unwrap_or(false)
}

/// Resolve only on the script thread. Never treat the raw handle as a live speech pointer.
unsafe fn resolve_live_speech(b: usize, handle: &SpeechHandle) -> Option<usize> {
    if handle.0[0] == 0 {
        return None;
    }
    unsafe {
        let resolve: unsafe extern "win64" fn(u64) -> usize = std::mem::transmute(b + RVA_SPEECH_HANDLE_RESOLVE);
        let live = resolve(handle.0[0]);
        is_valid_ptr(live).then_some(live)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Playback {
    Preparing,
    Playing,
    Finished,
    Cancelled,
    Failed,
}

fn stopped_playback(reason: u32) -> Playback {
    match reason {
        0 => Playback::Cancelled,
        1 => Playback::Finished,
        _ => Playback::Failed,
    }
}

/// Use the same state, sound type and start flag as the live speech diagnostics below.
/// A live handle alone can still be loading or playing a silent dummy.
unsafe fn playback_status(b: usize, handle: &SpeechHandle, pending: PendingVerify) -> Playback {
    unsafe {
        let Some(live) = resolve_live_speech(b, handle) else {
            // OnLiveDestroyed clears the handle and writes the stop reason in the low word.
            return if handle.0[0] == 0 { stopped_playback(handle.0[1] as u32) } else { Playback::Failed };
        };
        live_playback_status(b, live, pending)
    }
}

unsafe fn live_playback_status(b: usize, live: usize, pending: PendingVerify) -> Playback {
    unsafe {
        match rd::<u32>(live + 0x214) {
            Some(6) => stopped_playback(rd::<u32>(live + 0x218).unwrap_or(0)),
            // The live build can go straight from preparing (2) to a started wave (5).
            Some(state @ (4 | 5)) => {
                let Some(sound) = rd::<usize>(live + 0x1C8).filter(|&p| is_valid_ptr(p)) else {
                    return Playback::Preparing;
                };
                let vt = rd::<usize>(sound);
                if vt == Some(b + RVA_SPEECH_SOUND_VTABLE_DUMMY) {
                    Playback::Failed
                } else if vt == Some(b + RVA_SPEECH_SOUND_VTABLE_WAVE)
                    && rd::<u8>(sound + 0xA8D).unwrap_or(0) & 1 != 0
                {
                    if pending.intense.is_some() {
                        let ctx = rd::<u32>(sound + 0xA3C).unwrap_or(0);
                        let voice = rd::<u32>(sound + 0xA30).unwrap_or(0);
                        let wave = rd::<u32>(sound + 0xA38).unwrap_or(0);
                        tracing::info!(
                            "intimacy[audio]: INTENSE wave '{}' requested='{}' state={state} voice={voice:#x} wave={wave:#x}",
                            context_name(ctx), context_name(pending.ctx)
                        );
                        if ctx != pending.ctx {
                            return Playback::Failed;
                        }
                    }
                    Playback::Playing
                } else {
                    Playback::Preparing
                }
            }
            _ => Playback::Preparing,
        }
    }
}

/// Stops any live speech instance referenced by `handle` and releases the handle cleanly.
unsafe fn stop_and_release_handle(b: usize, handle: &mut SpeechHandle) {
    if handle.0[0] != 0 {
        unsafe {
            let resolve: unsafe extern "win64" fn(u64) -> usize = std::mem::transmute(b + RVA_SPEECH_HANDLE_RESOLVE);
            let live = resolve(handle.0[0]);
            if is_valid_ptr(live) {
                let stop: unsafe extern "win64" fn(usize, u32) = std::mem::transmute(b + RVA_STOP_SPEECH_HANDLE);
                stop(live, 0);
            }
            let dtor: unsafe extern "win64" fn(*mut SpeechHandle) = std::mem::transmute(b + RVA_SPEECH_HANDLE_DTOR);
            dtor(handle as *mut SpeechHandle);
        }
    }
    handle.0 = [0, 0];
}

/// Queries `audWaveSlot::GetLoadStatus()` (`vtable + 0x30`, verified at `0x14585F590`):
/// `0 = Empty`, `1 = Failed`, `2 = Loading`, `3 = Loaded`, or `-1` if handle/slot is invalid.
unsafe fn slot_load_status(b: usize, slot_handle: u32) -> i32 {
    if slot_handle == INVALID_SLOT_HANDLE {
        return -1;
    }
    unsafe {
        let get_slot: unsafe extern "win64" fn(u32) -> usize = std::mem::transmute(b + RVA_SPEECH_GET_WAVE_SLOT);
        let slot = get_slot(slot_handle);
        if !is_valid_ptr(slot) {
            return -1;
        }
        let Some(vt) = rd::<usize>(slot).filter(|&p| is_valid_ptr(p)) else { return -1 };
        let Some(fn_ptr) = rd::<usize>(vt + 0x30).filter(|&p| is_valid_ptr(p)) else { return -1 };
        let get_status: unsafe extern "win64" fn(usize) -> i32 = std::mem::transmute(fn_ptr);
        get_status(slot)
    }
}

/// Formats a `LiveSpeech*` snapshot safely (no dereference of `inner_handle`) for live diagnostics.
unsafe fn log_live_snapshot(b: usize, prefix: &str, live: usize) {
    unsafe {
        let state = rd::<u32>(live + 0x214).unwrap_or(0);
        let bmode = rd::<u32>(live + 0x1F8).unwrap_or(0);
        let stype = rd::<u32>(live + 0x1F4).unwrap_or(0);
        let pslot = rd::<u32>(live + 0x1EC).unwrap_or(INVALID_SLOT_HANDLE);
        let wslot = rd::<u32>(live + 0xA0).unwrap_or(INVALID_SLOT_HANDLE);
        let wslot_st = slot_load_status(b, wslot);
        let snd = rd::<usize>(live + 0x1C8).unwrap_or(0);
        if is_valid_ptr(snd) {
            let vt = rd::<usize>(snd).unwrap_or(0);
            let kind = if vt == b + RVA_SPEECH_SOUND_VTABLE_WAVE {
                "Wave(Type2)"
            } else if vt == b + RVA_SPEECH_SOUND_VTABLE_DUMMY {
                "Dummy(Type3)"
            } else {
                "Other"
            };
            let tid = rd::<u32>(snd + 0xA84).unwrap_or(0);
            let flags = rd::<u8>(snd + 0xA8D).unwrap_or(0);
            let bank = rd::<u32>(snd + 0xA1C).unwrap_or(0);
            let voice = rd::<u32>(snd + 0xA30).unwrap_or(0);
            let wave_hash = rd::<u32>(snd + 0xA38).unwrap_or(0);
            let ctx = rd::<u32>(snd + 0xA3C).unwrap_or(0);
            let var = rd::<u32>(snd + 0xA40).unwrap_or(0);
            let inner_h = rd::<u32>(snd + 0x1C8).unwrap_or(0);
            tracing::info!(
                "intimacy[audio]: {prefix} '{}' state={state} bmode={bmode} stype={stype} kind={kind} started={} flags_d={flags:#x} timer={tid} bank={bank:#x} voice={voice:#x} var={var} wave={wave_hash:#x} inner_h={inner_h:#x} pslot={pslot:#x} wslot={wslot:#x}(st={wslot_st})",
                context_name(ctx),
                flags & 1
            );
        } else {
            tracing::info!(
                "intimacy[audio]: {prefix} state={state} bmode={bmode} stype={stype} snd=0 pslot={pslot:#x} wslot={wslot:#x}(st={wslot_st})"
            );
        }
    }
}

/// Read-only observer detour of `StopLiveSpeech(live_speech: usize, reason: u32)` (`0x1409A11B0`).
/// Logs the exact engine stop `reason` (`1=State5/IsPlaying=false`, `3=InitFail`, `4=PrepareFail`,
/// `5=DelayedPlayFail`, `6=SpeechPlay/PrePlayFail`, `0xb=PriorityEvict`, `0=ExplicitStop`) and live
/// state strictly for our 5 intimacy vocalization contexts before calling `orig(live, reason)`.
pub extern "win64" fn hook_stop_live_speech(live: usize, reason: u32) {
    // Only log unexpected early stops (`reason != 1`); `reason == 1` is normal wave completion.
    if reason != 1 {
        let b = base();
        if b != 0 && is_valid_ptr(live) {
            unsafe {
                let pre_state = rd::<u32>(live + 0x214).unwrap_or(6);
                if pre_state != 6 {
                    let snd = rd::<usize>(live + 0x1C8).unwrap_or(0);
                    if is_valid_ptr(snd) {
                        let ctx = rd::<u32>(snd + 0xA3C).unwrap_or(0);
                        if is_intimacy_speech_context(ctx) {
                            let n = STOP_OBSERVER_LOGGED.fetch_add(1, Ordering::Relaxed);
                            if n < 6 {
                                let tag = format!("STOP(reason={reason:#x}/{reason})");
                                log_live_snapshot(b, &tag, live);
                            }
                        }
                    }
                }
            }
        }
    }
    let orig_addr = ORIG_STOP_LIVE_SPEECH.load(Ordering::Acquire);
    if orig_addr != 0 {
        let orig: extern "win64" fn(usize, u32) = unsafe { std::mem::transmute(orig_addr) };
        orig(live, reason);
    }
}

/// Logs the live post-`0x4b` progression of a speech handle (`[live + 0x214]` state `1..6`,
/// `SoundType2` Wave vs `SoundType3` Dummy vtable, `[sound + 0xA84]` timer_id, `[sound + 0xA8D]` started flag).
/// When `handle.0[0] == 0`, reads `handle.0[1]` written by `SpeechHandle_OnLiveDestroyed` (`0x1408DDE10`):
/// low 32 bits = exact `stop_reason`, high 32 bits = `stop_time_ms`.
unsafe fn log_live_handle_probe(b: usize, label: &str, handle: &SpeechHandle) {
    if handle.0[0] == 0 {
        let stop_reason = (handle.0[1] & 0xFFFF_FFFF) as u32;
        let stop_time_ms = (handle.0[1] >> 32) as u32;
        tracing::info!(
            "intimacy[audio]: probe {label} handle=0 (cleared: stop_reason={stop_reason:#x}/{stop_reason}, stop_t={stop_time_ms})"
        );
        return;
    }
    unsafe {
        let resolve: unsafe extern "win64" fn(u64) -> usize = std::mem::transmute(b + RVA_SPEECH_HANDLE_RESOLVE);
        let live = resolve(handle.0[0]);
        if !is_valid_ptr(live) {
            let raw_live = handle.0[0] as usize;
            let raw_reason = if is_valid_ptr(raw_live) { rd::<u32>(raw_live + 0x218).unwrap_or(0) } else { 0 };
            tracing::info!(
                "intimacy[audio]: probe {label} live=0 (state=6 stopped, reason={raw_reason:#x}/{raw_reason})"
            );
            return;
        }
        let tag = format!("probe {label}");
        log_live_snapshot(b, &tag, live);
    }
}

/// Allocates wave slots via `RVA_SPEECH_REQUEST_BANK` (`0x14582DFC0`) AND triggers real AWC bank
/// streaming into RAM via `RVA_SPEECH_LOAD_BANK` (`0x14585F530`, matching `0x141E00454` & `0x144127196`)
/// for both characters and, when enabled, the separate generic panic voice.
unsafe fn pin_vofx_banks_on_main_thread(b: usize, pinned_ok: &mut [bool; NUM_PINNED_BANKS], bank_status: &mut [i32; NUM_PINNED_BANKS]) {
    unsafe {
        let get_bank_id: unsafe extern "win64" fn(*mut u32, *const u32, *const u32) =
            std::mem::transmute(b + RVA_SPEECH_GET_BANK_ID);
        let request_bank: unsafe extern "win64" fn(*mut BankSlotRef, u32, *const BankFlagsArray) -> u32 =
            std::mem::transmute(b + RVA_SPEECH_REQUEST_BANK);
        let load_bank: unsafe extern "win64" fn(*mut BankSlotRef) = std::mem::transmute(b + RVA_SPEECH_LOAD_BANK);
        let include_panic = vocal_intensity() != VocalIntensity::Soft;
        let flags_arr = BankFlagsArray {
            ptr: &raw const PIN_BANK_FLAGS_VALUE,
            count_cap: 0x0002_0001,
            pad: 0,
        };
        let mut summary = String::new();
        for (n, &i) in PIN_ORDER.iter().enumerate() {
            if i == PANIC_BANK && !include_panic {
                pinned_ok[i] = false;
                bank_status[i] = -1;
                continue;
            }
            let ctx = if i == PANIC_BANK { CTX_SCREAM_PANIC_SHORT } else { CTX_MOAN_INTIMATE };
            let voice = PINNED_BANK_VOICES[i];
            let mut bank_id: u32 = u32::MAX;
            get_bank_id(&mut bank_id, &voice, &ctx);
            let slot_ref = (&raw mut PINNED_BANK_REFS[i]) as *mut BankSlotRef;
            // Never trust a handle left over from a previous scene: a failed request must read as failed.
            (*slot_ref).slot_handle = INVALID_SLOT_HANDLE;
            (*slot_ref).bank_id = bank_id;
            let rc = if bank_id < 0xFFFF_FFFD {
                request_bank(slot_ref, bank_id, &flags_arr)
            } else {
                2
            };
            let handle = (*slot_ref).slot_handle;
            let ok = handle != INVALID_SLOT_HANDLE;
            if ok {
                load_bank(slot_ref);
            }
            let st = if ok { slot_load_status(b, handle) } else { -1 };
            pinned_ok[i] = ok;
            bank_status[i] = st;
            if n > 0 {
                summary.push_str(", ");
            }
            summary.push_str(&format!("{}(bank={bank_id:#x},rc={rc},slot={handle:#x},st={st})", PINNED_BANK_NAMES[i]));
        }
        tracing::info!("intimacy[audio]: pinned & loading VOFX wave banks -> {summary}");
    }
}

/// Polls load status on all pinned VOFX wave slots (`3 = Loaded`). Re-triggers `RVA_SPEECH_LOAD_BANK`
/// if a slot is still `0 = Empty`, and returns `(lucia_ready, jason_ready, all_ready)`.
unsafe fn poll_vofx_bank_status(b: usize, pinned_ok: &[bool; NUM_PINNED_BANKS], bank_status: &mut [i32; NUM_PINNED_BANKS]) -> (bool, bool, bool) {
    unsafe {
        let load_bank: unsafe extern "win64" fn(*mut BankSlotRef) = std::mem::transmute(b + RVA_SPEECH_LOAD_BANK);
        for i in 0..NUM_PINNED_BANKS {
            if !pinned_ok[i] {
                bank_status[i] = -1;
                continue;
            }
            let slot_ref = (&raw mut PINNED_BANK_REFS[i]) as *mut BankSlotRef;
            let handle = (*slot_ref).slot_handle;
            let mut st = slot_load_status(b, handle);
            if st == 0 {
                load_bank(slot_ref);
                st = slot_load_status(b, handle);
            }
            bank_status[i] = st;
        }
    }
    let lucia_ready = voice_bank_ready(bank_status, true);
    let jason_ready = voice_bank_ready(bank_status, false);
    let all_ready = (0..NUM_PINNED_BANKS).all(|i| !pinned_ok[i] || bank_status[i] == 3);
    (lucia_ready, jason_ready, all_ready)
}

/// `true` if at least one of the character's pinned VOFX banks is fully loaded (`st=3`).
#[inline]
fn voice_bank_ready(bank_status: &[i32; NUM_PINNED_BANKS], is_female: bool) -> bool {
    let base_idx = if is_female { 0 } else { BANKS_PER_VOICE };
    bank_status[base_idx..base_idx + BANKS_PER_VOICE].contains(&3)
}

/// Releases all pinned VOFX wave slots (`0x14068AE90`) cleanly back to the Xbox title when the scene stops.
unsafe fn release_vofx_banks_on_main_thread(b: usize, pinned_ok: &mut [bool; NUM_PINNED_BANKS], bank_status: &mut [i32; NUM_PINNED_BANKS]) {
    unsafe {
        let release_bank: unsafe extern "win64" fn(*mut BankSlotRef) =
            std::mem::transmute(b + RVA_SPEECH_RELEASE_BANK);
        for i in 0..NUM_PINNED_BANKS {
            let slot_ref = (&raw mut PINNED_BANK_REFS[i]) as *mut BankSlotRef;
            if (*slot_ref).slot_handle != INVALID_SLOT_HANDLE {
                release_bank(slot_ref);
            }
            (*slot_ref).slot_handle = INVALID_SLOT_HANDLE;
            (*slot_ref).bank_id = u32::MAX;
            pinned_ok[i] = false;
            bank_status[i] = -1;
        }
    }
}

/// Triggers a single native 3D ped vocalization via `PlayPedSpeech` (`0x141799F00`).
/// Must be called ONLY on the main/script thread (`hook_scr_update_all`).
unsafe fn play_ped_vocalization(
    b: usize,
    ped: usize,
    context_hash: u32,
    voice_hash: u32,
    pinned_slot_handle: u32,
    handle: &mut SpeechHandle,
) -> i32 {
    if !is_ped_live(ped) {
        return -1;
    }
    unsafe {
        let params_ctor: unsafe extern "win64" fn(*mut u8) -> *mut u8 =
            std::mem::transmute(b + RVA_SPEECH_INIT_PARAMS_CTOR);
        let set_params: unsafe extern "win64" fn(*mut u8, u32) = std::mem::transmute(b + RVA_SPEECH_SET_PARAMS);
        let play_ped_speech: unsafe extern "win64" fn(usize, *mut u8, *mut SpeechHandle) -> i32 =
            std::mem::transmute(b + RVA_PLAY_PED_SPEECH);
        let params_sub_dtor: unsafe extern "win64" fn(*mut u8) = std::mem::transmute(b + RVA_SPEECH_INIT_PARAMS_DTOR);
        let sys_free: unsafe extern "win64" fn(usize) = std::mem::transmute(b + RVA_SYS_MEM_FREE);
        let handle_ctor: unsafe extern "win64" fn(*mut SpeechHandle) = std::mem::transmute(b + RVA_SPEECH_HANDLE_CTOR);

        // Release any previous handle slot before initiating a new line.
        if handle.0[0] != 0 {
            stop_and_release_handle(b, handle);
        }
        handle_ctor(handle as *mut SpeechHandle);

        let mut params = SpeechInitParams([0u8; 0x240]);
        let p = params.0.as_mut_ptr();
        params_ctor(p);
        set_params(p, SPEECH_PARAMS_FORCE);

        // Populate verified `audSpeechInitParams` fields (`0x142AAA9E0`, `0x144123170`, `0x1407D2078`).
        // Bind our resident `st=3` wave slot directly into `[+0x48]` (`[live + 0x1EC]` -> `PrepCheck2` `0x142A94480`).
        if pinned_slot_handle != INVALID_SLOT_HANDLE {
            (p.add(OFF_PARAMS_PINNED_SLOT) as *mut u32).write_unaligned(pinned_slot_handle);
        }
        // Clear the `[+0x80]` collision bitmask (`ctor` sets `0xFF`) so Mandy's moans play simultaneously
        // without hitting `rc=0x1f` (`0x142A90741`) against her paused Pipework line on Run #1.
        *p.add(OFF_PARAMS_COLLISION_MASK) = 0;
        (p.add(OFF_PARAMS_CONTEXT_HASH) as *mut u32).write_unaligned(context_hash);
        if voice_hash != 0 {
            (p.add(OFF_PARAMS_VOICE_HASH) as *mut u32).write_unaligned(voice_hash);
        }
        // Keep `[+0x197]` at Rockstar's default `1` so `ComputeSpeechTimerId` (`0x142A9B750`) stays on
        // unpaused `Timer[0]` via `mandy_sink::hook_compute_speech_timer_id` (and preserves `[snd+0xA8D]` bit 7).
        *p.add(OFF_PARAMS_SCRIPT_FLAG) = 1;
        // Allow repeating the same context across consecutive beats (randomizes across the pinned banks/takes),
        // and bypass the per-context probability roll (`0x142A9ACBB`, which otherwise rejects `sigh_low` with `0x3b`).
        *p.add(OFF_PARAMS_ALLOW_REPEAT_A) = 0;
        *p.add(OFF_PARAMS_ALLOW_REPEAT_B) = 0;
        *p.add(OFF_PARAMS_SKIP_PROB_ROLL) = 1;

        let rc = play_ped_speech(ped, p, handle as *mut SpeechHandle);

        // Exact destructor sequence verified at `0x140E80FC8..0x140E80FF1`.
        params_sub_dtor(p.add(OFF_PARAMS_SUB_DTOR));
        if rd::<u16>(p as usize + OFF_PARAMS_BUF_FLAG).unwrap_or(0) != 0 {
            if let Some(buf) = rd::<usize>(p as usize + OFF_PARAMS_BUF_PTR).filter(|&ptr| is_valid_ptr(ptr)) {
                sys_free(buf);
            }
        }

        rc
    }
}

struct OneShotSpeechReq {
    ped: usize,
    contexts: [u32; 3],
    count: usize,
    queued_ms: u64,
}

/// A one-shot (finisher yell) waits at most this long for the scene voices to go quiet.
const ONE_SHOT_MAX_WAIT_MS: u64 = 4_000;

static ONE_SHOT_QUEUE: Mutex<Vec<OneShotSpeechReq>> = Mutex::new(Vec::new());
static ONE_SHOT_HANDLE: Mutex<SpeechHandle> = Mutex::new(SpeechHandle([0, 0]));

/// `ped` is a scene actor whose mouth is on their partner this stage (see `mouth_busy`).
pub fn ped_mouth_busy(ped: usize) -> bool {
    let Ok(s) = STATE.lock() else { return false };
    if !s.active || ped == 0 {
        return false;
    }
    (ped == s.actor0 && s.mouth_busy(false)) || (ped == s.actor1 && s.mouth_busy(true))
}

/// Queues a native one-shot ambient speech line on `ped` (using `ped`'s own native in-game voice,
/// `voice_hash = 0`), trying each verified `Schema 18` partial context hash in `contexts` in order
/// on the main thread (`tick_on_main_thread`).
pub fn request_ambient_speech(ped: usize, contexts: &[u32]) {
    if ped == 0 || contexts.is_empty() || !AUDIO_ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let mut arr = [0u32; 3];
    let n = contexts.len().min(3);
    arr[..n].copy_from_slice(&contexts[..n]);
    if let Ok(mut q) = ONE_SHOT_QUEUE.lock() {
        if q.len() >= 8 {
            q.remove(0);
        }
        q.push(OneShotSpeechReq { ped, contexts: arr, count: n, queued_ms: crate::now_ms() });
    }
}

/// One voice at a time: is a one-shot line still playing, or waiting its turn?
fn one_shot_busy(b: usize) -> bool {
    let queued = ONE_SHOT_QUEUE.try_lock().map_or(true, |q| !q.is_empty());
    queued || ONE_SHOT_HANDLE.try_lock().map_or(true, |h| unsafe { resolve_live_speech(b, &h).is_some() })
}

fn drain_one_shot_speech_on_main_thread(b: usize, now_ms: u64) {
    let Ok(mut h) = ONE_SHOT_HANDLE.try_lock() else { return };
    let queued_ms = {
        let Ok(q) = ONE_SHOT_QUEUE.try_lock() else { return };
        let Some(r) = q.first() else { return };
        r.queued_ms
    };
    // Wait its turn: until the last one-shot, both actors' scene lines and any bark file are done
    // (or it has waited `ONE_SHOT_MAX_WAIT_MS`).
    let waited_out = now_ms.saturating_sub(queued_ms) >= ONE_SHOT_MAX_WAIT_MS;
    let busy = unsafe { resolve_live_speech(b, &h).is_some() }
        || crate::sounds::bark_playing_until(now_ms).is_some()
        || STATE.try_lock().map_or(true, |s| unsafe {
            resolve_live_speech(b, &s.handle0).is_some() || resolve_live_speech(b, &s.handle1).is_some()
        });
    if busy && !waited_out {
        return;
    }
    let req = {
        let Ok(mut q) = ONE_SHOT_QUEUE.try_lock() else { return };
        if q.is_empty() {
            return;
        }
        q.remove(0)
    };
    if !is_ped_live(req.ped) {
        return;
    }
    for &ctx in &req.contexts[..req.count] {
        let rc = unsafe { play_ped_vocalization(b, req.ped, ctx, 0, INVALID_SLOT_HANDLE, &mut h) };
        if is_play_speech_ok(rc) {
            tracing::info!(
                "intimacy[audio]: one-shot ambient PlayPedSpeech ok (ped={:#x}, ctx={ctx:#010x}, rc={rc:#x})",
                req.ped
            );
            return;
        }
    }
    tracing::debug!(
        "intimacy[audio]: one-shot ambient PlayPedSpeech had no bank hit for ped={:#x} (tried {} contexts)",
        req.ped,
        req.count
    );
}

/// Runs once per frame on the main/script thread (`mandy_sink::hook_scr_update_all`).
/// Drains pending stops immediately and triggers rhythm-paced native vocalizations for both actors.
pub fn tick_on_main_thread(now_ms: u64) {
    let b = base();
    if b == 0 || !speech_api_verified() {
        return;
    }
    drain_one_shot_speech_on_main_thread(b, now_ms);
    let Ok(mut s) = STATE.try_lock() else {
        return;
    };

    if s.pending_stop || (!s.active && (s.banks_pinned || s.handle0.0[0] != 0 || s.handle1.0[0] != 0)) {
        unsafe {
            let st = &mut *s;
            // Record results already available at scene exit without issuing another sound.
            for female in [false, true] {
                if let Some(pending) = st.verify[usize::from(female)] {
                    let status = playback_status(b, actor_handle(st, female), pending);
                    settle_playback(st, female, status, now_ms);
                }
            }
            stop_and_release_handle(b, &mut st.handle0);
            stop_and_release_handle(b, &mut st.handle1);
            if st.banks_pinned {
                release_vofx_banks_on_main_thread(b, &mut st.pinned_ok, &mut st.bank_status);
                st.banks_pinned = false;
            }
        }
        s.pending_stop = false;
        s.banks_ready_logged = false;
        s.verify = [None; 2];
        for ms in &LAST_VOCAL_MS {
            ms.store(0, Ordering::Relaxed);
        }
        SCENE_VOCALS_LIVE.store(false, Ordering::Relaxed);
        tracing::info!(
            "intimacy[audio]: stopped native vocalizations & released VOFX banks cleanly (played_ok={}, played_fail={}, intense_ok={}, intense_fail={}, routes: {})",
            s.played_ok,
            s.played_fail,
            s.intense_ok,
            s.intense_fail,
            intense_route_summary(&s)
        );
        return;
    }

    if !s.active || !AUDIO_ENABLED.load(Ordering::Relaxed) {
        return;
    }

    // Reserve the scene's VOFX banks on the first main-thread tick.
    if !s.banks_pinned {
        let mut pinned_ok = s.pinned_ok;
        let mut bank_status = s.bank_status;
        unsafe { pin_vofx_banks_on_main_thread(b, &mut pinned_ok, &mut bank_status) };
        s.pinned_ok = pinned_ok;
        s.bank_status = bank_status;
        s.banks_pinned = true;
        s.banks_pin_ms = now_ms;
    }

    // Poll wave-slot load completion (`3 = Loaded`) until all pinned banks are resident in RAM.
    let (mut lucia_ready, mut jason_ready) = (voice_bank_ready(&s.bank_status, true), voice_bank_ready(&s.bank_status, false));
    if !s.banks_ready_logged {
        let pinned_ok = s.pinned_ok;
        let mut bank_status = s.bank_status;
        let (lr, jr, all_ready) = unsafe { poll_vofx_bank_status(b, &pinned_ok, &mut bank_status) };
        s.bank_status = bank_status;
        lucia_ready = lr;
        jason_ready = jr;
        let elapsed = now_ms.saturating_sub(s.banks_pin_ms);
        if all_ready || elapsed >= 2500 {
            s.banks_ready_logged = true;
            let summary = (0..NUM_PINNED_BANKS)
                .map(|i| format!("{}=st{}", PINNED_BANK_NAMES[i], s.bank_status[i]))
                .collect::<Vec<_>>()
                .join(", ");
            tracing::info!("intimacy[audio]: VOFX banks ready (+{elapsed}ms) -> {summary}");
        }
    }
    let pin_timeout_ok = now_ms.saturating_sub(s.banks_pin_ms) >= 2500;

    // Inspect the first three accepted requests per actor again after ~200ms.
    if s.probe1_at_ms != 0 && now_ms >= s.probe1_at_ms {
        s.probe1_at_ms = 0;
        unsafe { log_live_handle_probe(b, "actor1", &s.handle1) };
    }
    if s.probe0_at_ms != 0 && now_ms >= s.probe0_at_ms {
        s.probe0_at_ms = 0;
        unsafe { log_live_handle_probe(b, "actor0", &s.handle0) };
    }

    s.update_heat(now_ms);

    // Check accepted requests every frame so a failed load can fall back before the next beat.
    let ready_for = |v: Voice| if v.is_female() { lucia_ready } else { jason_ready };
    let (ready0, ready1) = (ready_for(s.voice[0]), ready_for(s.voice[1]));
    if s.actor1 != 0 && (s.verify[1].is_some() || ((ready1 || pin_timeout_ok) && now_ms >= s.next_actor1_ms)) {
        unsafe { tick_actor(b, &mut s, true, now_ms) };
    }

    // Actor 0 (Jason / male partner — pinned `jason_01..04` native VOFX)
    if s.actor0 != 0 && (s.verify[0].is_some() || ((ready0 || pin_timeout_ok) && now_ms >= s.next_actor0_ms)) {
        unsafe { tick_actor(b, &mut s, false, now_ms) };
    }
}

#[inline]
fn actor_handle(st: &mut AudioState, slot1: bool) -> &mut SpeechHandle {
    if slot1 { &mut st.handle1 } else { &mut st.handle0 }
}

#[inline]
fn set_next_beat(st: &mut AudioState, slot1: bool, at_ms: u64) {
    if slot1 {
        st.next_actor1_ms = at_ms;
    } else {
        st.next_actor0_ms = at_ms;
    }
}

/// A rejected request and a later preparation failure both count once against the same route.
fn record_failure(st: &mut AudioState, slot: usize, intense: Option<(usize, IntenseRoute)>) {
    st.played_fail += 1;
    if let Some((cue, route)) = intense {
        st.routes[slot].mark_fail(cue, route);
        st.intense_fail += 1;
    }
}

/// Returns true only when a failed intense request needs an ordinary replacement this frame.
fn settle_playback(st: &mut AudioState, slot1: bool, status: Playback, now_ms: u64) -> bool {
    let slot = usize::from(slot1);
    if status == Playback::Preparing {
        return false;
    }
    let Some(v) = st.verify[slot].take() else { return false };
    if v.intense.is_some() && matches!(status, Playback::Cancelled | Playback::Failed) {
        tracing::info!(
            "intimacy[audio]: actor{slot} INTENSE '{}' {status:?} before playback (+{}ms)",
            context_name(v.ctx), now_ms.saturating_sub(v.at_ms)
        );
    }
    if status == Playback::Cancelled {
        return false;
    }
    if status == Playback::Failed {
        record_failure(st, slot, v.intense);
        tracing::debug!(
            "intimacy[audio]: '{}' failed before playback (+{}ms)",
            context_name(v.ctx),
            now_ms.saturating_sub(v.at_ms)
        );
        return v.intense.is_some();
    }

    // A short line can finish between ticks. Count it once without animating it after the fact.
    let started_ms = if status == Playback::Playing { now_ms } else { v.at_ms };
    if status == Playback::Playing {
        LAST_VOCAL_CTX[slot].store(v.ctx, Ordering::Relaxed);
        LAST_VOCAL_MS[slot].store(started_ms, Ordering::Release);
    }
    if let Some(bank) = v.bank.filter(|&i| i != PANIC_BANK) {
        st.last_bank[slot] = bank;
    }
    if let Some((cue, route)) = v.intense {
        st.routes[slot].mark_ok(cue, route);
        st.last_intense_ms[slot] = started_ms;
        st.intense_ok += 1;
        if st.intense_ok <= 8 {
            tracing::info!(
                "intimacy[audio]: actor{slot} INTENSE '{}' via {route:?} ({status:?}, heat={:.2})",
                context_name(v.ctx), st.heat
            );
        }
    }
    st.played_ok += 1;
    let logged = if slot1 { &mut st.logged_ok1 } else { &mut st.logged_ok0 };
    if *logged < 6 {
        *logged += 1;
        tracing::info!("intimacy[audio]: actor{slot} PLAYED '{}' ({status:?}, bank={:?})", context_name(v.ctx), v.bank);
    }
    false
}

fn select_intense_beat(
    st: &mut AudioState,
    slot1: bool,
    now_ms: u64,
    slots: &[u32; NUM_PINNED_BANKS],
    intensity: VocalIntensity,
) -> Option<(usize, IntenseRoute)> {
    let slot = usize::from(slot1);
    let first_beat = if slot1 { st.logged_ok1 == 0 } else { st.logged_ok0 == 0 };
    let elapsed = now_ms.saturating_sub(st.last_intense_ms[slot]);
    let cooldown = st.intense_cooldown_ms(slot1, intensity);
    let chance = st.intense_chance(slot1, intensity);
    if first_beat || elapsed < cooldown || chance <= 0.0 {
        return None;
    }
    // Wild should be audible even in a short scene. Keep the opening ordinary beat, stage
    // exclusions and minimum gap. Bound later dry spells at the next beat after two gaps.
    let wild = intensity == VocalIntensity::Wild;
    let opening = wild && st.routes[slot].oks == [[0; 3]; MAX_INTENSE_CUES];
    let due = opening || (wild && elapsed >= 2 * cooldown);
    if !due && (st.next_u32() % 10_000) as f32 >= chance * 10_000.0 {
        return None;
    }
    st.pick_intense_cue(slot1, slots, opening)
}

/// At most one intense request and one ordinary request per beat. A collision consumes the beat
/// without changing the bank history or penalizing the route.
fn schedule_beat(
    st: &mut AudioState,
    slot1: bool,
    now_ms: u64,
    fallback: bool,
    slots: &[u32; NUM_PINNED_BANKS],
    mut play: impl FnMut(u32, u32, u32, &mut SpeechHandle) -> i32,
) {
    let slot = usize::from(slot1);
    let mut intense = if fallback { None } else { select_intense_beat(st, slot1, now_ms, slots, vocal_intensity()) };
    loop {
        let (ctx, delay) = if let Some((cue, _)) = intense {
            let ctx = intense_cue(st.voice_female(slot1), cue).ctx;
            let hold = if ctx == CTX_SCREAM_PANIC { 1800 } else { 1100 };
            (ctx, st.pick_context_and_delay(slot1).1.max(hold))
        } else {
            let (ctx, delay) = st.pick_context_and_delay(slot1);
            let first = slot1 && st.logged_ok1 == 0;
            (if first { CTX_MOAN_INTIMATE } else { ctx }, delay)
        };
        let route = intense.map(|(_, route)| route);
        let (bank, voice, handle) = if st.voice_src[slot] == VoiceSource::Own || route == Some(IntenseRoute::NativeVoice) {
            (None, 0, INVALID_SLOT_HANDLE)
        } else {
            let idx = if is_panic(ctx) { PANIC_BANK } else { st.pick_pinned_voice(slot1, slots) };
            let handle = if route == Some(IntenseRoute::VofxStream) { INVALID_SLOT_HANDLE } else { slots[idx] };
            (Some(idx), PINNED_BANK_VOICES[idx], handle)
        };
        let rc = play(ctx, voice, handle, actor_handle(st, slot1));
        if let Some(route) = route {
            tracing::info!(
                "intimacy[audio]: actor{slot} INTENSE request '{}' via {route:?} voice={voice:#x} slot={handle:#x} rc={rc:#x}",
                context_name(ctx)
            );
        }
        if is_play_speech_ok(rc) {
            st.vofx_oks[slot] += 1;
            st.verify[slot] = Some(PendingVerify { ctx, bank, intense, at_ms: now_ms });
            set_next_beat(st, slot1, now_ms.saturating_add(delay));
            return;
        }
        if rc == 0x1F {
            set_next_beat(st, slot1, now_ms.saturating_add(450));
            return;
        }

        record_failure(st, slot, intense);
        if intense.take().is_some() {
            continue;
        }
        if st.voice_src[slot] == VoiceSource::Vofx && st.vofx_oks[slot] == 0 {
            st.vofx_rejects[slot] = st.vofx_rejects[slot].saturating_add(1);
            if st.vofx_rejects[slot] >= VOFX_REJECTS_BEFORE_OWN {
                let label = if slot1 { "actor1" } else { "actor0" };
                st.voice_src[slot] = VoiceSource::Own;
                set_next_beat(st, slot1, now_ms.saturating_add(150));
                tracing::info!(
                    "intimacy[audio]: {label} rejects the VOFX voice override (last rc={rc:#x}) -> using the ped's own voice"
                );
                return;
            }
        }
        set_next_beat(st, slot1, now_ms.saturating_add(delay));
        if now_ms.saturating_sub(st.last_fail_log_ms) >= 3000 {
            st.last_fail_log_ms = now_ms;
            tracing::warn!("intimacy[audio]: actor{slot} '{}' failed (voice={voice:#x}, rc={rc:#x})", context_name(ctx));
        }
        return;
    }
}

/// Silence after one of the user's bark files before either actor speaks again.
const BARK_GAP_MS: u64 = 250;
/// How often an actor waiting for the other to finish a line checks again.
const TURN_POLL_MS: u64 = 200;

/// Main-thread adapter for the native handle and fixed-address bank slots.
unsafe fn tick_actor(b: usize, st: &mut AudioState, slot1: bool, now_ms: u64) {
    let slot = usize::from(slot1);
    let due = if slot1 { st.next_actor1_ms } else { st.next_actor0_ms };
    let mut fallback = false;
    if let Some(pending) = st.verify[slot] {
        let status = unsafe { playback_status(b, actor_handle(st, slot1), pending) };
        fallback = settle_playback(st, slot1, status, now_ms);
        if status == Playback::Preparing || (!fallback && now_ms < due) {
            return;
        }
    }
    // A failed dummy may still have a live handle. The replacement releases it before playing.
    if !fallback && unsafe { resolve_live_speech(b, actor_handle(st, slot1)) }.is_some() {
        set_next_beat(st, slot1, now_ms.saturating_add(if slot1 { 160 } else { 180 }));
        return;
    }
    // Mouth on the partner (blowjob, eating her out, 69): this actor stays quiet.
    if st.mouth_busy(slot1) {
        set_next_beat(st, slot1, now_ms.saturating_add(TURN_POLL_MS * 2));
        return;
    }
    // One bark at a time: while one of the user's bark files plays, neither actor speaks.
    if let Some(until) = crate::sounds::bark_playing_until(now_ms) {
        set_next_beat(st, slot1, until.saturating_add(BARK_GAP_MS));
        return;
    }
    // ... and the game's lines take turns too: wait while the other actor is speaking, or a
    // finisher yell is playing or waiting to.
    if unsafe { resolve_live_speech(b, actor_handle(st, !slot1)).is_some() } || one_shot_busy(b) {
        set_next_beat(st, slot1, now_ms.saturating_add(TURN_POLL_MS));
        return;
    }

    let first_beat = if slot1 { st.logged_ok1 == 0 } else { st.logged_ok0 == 0 };
    if !first_beat && st.player_scene {
        // `[sounds] barks_<voice>` (barks_lucia / _jason / _woman / _man, by this actor's voice):
        // some beats play one of the user's files instead of the game's line.
        if let Some(ms) = crate::voice::try_bark(st.voice[slot], now_ms) {
            let (_, gap) = st.pick_context_and_delay(slot1);
            set_next_beat(st, slot1, now_ms.saturating_add(ms).saturating_add(gap.min(1_500)));
            return;
        }
    }

    let ped = if slot1 { st.actor1 } else { st.actor0 };
    if st.voice_src[slot] == VoiceSource::Own {
        let (ctx, delay) = st.pick_context_and_delay(slot1);
        unsafe { tick_actor_own_voice(b, st, slot1, ped, ctx, delay, now_ms) };
        return;
    }
    let slots = std::array::from_fn(|i| {
        if st.bank_status[i] == 3 { unsafe { PINNED_BANK_REFS[i].slot_handle } } else { INVALID_SLOT_HANDLE }
    });
    schedule_beat(st, slot1, now_ms, fallback, &slots, |ctx, voice, pinned_slot, h| unsafe {
        play_ped_vocalization(b, ped, ctx, voice, pinned_slot, h)
    });

    // Keep the first three diagnostic probes independent of the success counters.
    let (probed, probe_at) = if slot1 {
        (&mut st.probed1, &mut st.probe1_at_ms)
    } else {
        (&mut st.probed0, &mut st.probe0_at_ms)
    };
    if st.verify[slot].is_some() && *probed < 3 {
        *probed += 1;
        *probe_at = now_ms.saturating_add(220);
        let tag = if slot1 { "actor1@t0" } else { "actor0@t0" };
        unsafe { log_live_handle_probe(b, tag, actor_handle(st, slot1)) };
    }
}

/// One beat in the ped's own voice: tries up to three of its live contexts (the scheduler's pick
/// first) until one plays; contexts that keep failing are skipped for the rest of the scene.
unsafe fn tick_actor_own_voice(b: usize, st: &mut AudioState, slot1: bool, ped: usize, picked: u32, delay: u64, now_ms: u64) {
    let slot = usize::from(slot1);
    let label = if slot1 { "actor1" } else { "actor0" };
    let rot = st.next_u32() as usize % OWN_VOICE_MAX;
    let attempts = own_voice_attempts(st.voice[slot].is_female(), picked, &st.own_fail[slot], rot);
    if attempts.is_empty() {
        if !st.own_silent_logged[slot] {
            st.own_silent_logged[slot] = true;
            tracing::warn!("intimacy[audio]: {label}'s own voice has none of the scene contexts; staying quiet");
        }
        set_next_beat(st, slot1, now_ms.saturating_add(10_000));
        return;
    }
    for (i, ctx) in attempts {
        let rc = unsafe { play_ped_vocalization(b, ped, ctx, 0, INVALID_SLOT_HANDLE, actor_handle(st, slot1)) };
        if is_play_speech_ok(rc) {
            st.own_fail[slot][i] = 0;
            st.verify[slot] = Some(PendingVerify { ctx, bank: None, intense: None, at_ms: now_ms });
            set_next_beat(st, slot1, now_ms.saturating_add(delay));
            return;
        }
        st.played_fail += 1;
        if rc == 0x1F {
            // Collision with another live line: retry shortly, nothing is wrong with the context.
            set_next_beat(st, slot1, now_ms.saturating_add(450));
            return;
        }
        st.own_fail[slot][i] = st.own_fail[slot][i].saturating_add(1);
        tracing::debug!("intimacy[audio]: {label} own voice '{}' rc={rc:#x}", context_name(ctx));
    }
    set_next_beat(st, slot1, now_ms.saturating_add(delay.max(600)));
}

/// One-line summary of which intense cue routes worked this scene (`ok/fail` per route).
fn intense_route_summary(st: &AudioState) -> String {
    let mut out = String::new();
    for slot in [1usize, 0] {
        let cues = intense_cues(st.voice[slot].is_female());
        for (i, c) in cues.iter().enumerate() {
            let r = &st.routes[slot];
            if ROUTES.iter().all(|&rt| r.oks[i][rt as usize] == 0 && r.fails[i][rt as usize] == 0) {
                continue;
            }
            if !out.is_empty() {
                out.push_str("; ");
            }
            out.push_str(&format!(
                "{}:{} pinned={}/{} stream={}/{} native={}/{}",
                st.voice[slot].key(),
                context_name(c.ctx),
                r.oks[i][0],
                r.fails[i][0],
                r.oks[i][1],
                r.fails[i][1],
                r.oks[i][2],
                r.fails[i][2]
            ));
        }
    }
    if out.is_empty() { "none attempted".to_owned() } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_voice_attempts_prefer_the_pick_and_skip_dead_contexts() {
        let mut fails = [0u8; OWN_VOICE_MAX];
        let a = own_voice_attempts(true, CTX_WHIMPER, &fails, 0);
        assert_eq!(a.len(), 3);
        assert_eq!(a[0], (2, CTX_WHIMPER));
        assert!(!a[1..].iter().any(|&(i, _)| i == 2), "no duplicates");
        // A pick outside the list (e.g. kiss) just uses the live list.
        let a = own_voice_attempts(true, CTX_KISS, &fails, 4);
        assert_eq!(a.iter().map(|&(i, _)| i).collect::<Vec<_>>(), vec![4, 5, 0]);
        fails[0] = OWN_CTX_MAX_FAILS;
        fails[2] = OWN_CTX_MAX_FAILS;
        let a = own_voice_attempts(true, CTX_MOAN_INTIMATE, &fails, 0);
        assert!(a.iter().all(|&(i, _)| i != 0 && i != 2));
        let dead = [OWN_CTX_MAX_FAILS; OWN_VOICE_MAX];
        assert!(own_voice_attempts(false, CTX_MOAN_INTIMATE, &dead, 0).is_empty());
    }

    #[test]
    fn mood_classification_matches_all_stage_types() {
        assert_eq!(VocalMood::classify("01_kiss_foreplay", "Standing Kiss & Foreplay", 0.0), VocalMood::ForeplayKiss);
        assert_eq!(VocalMood::classify("02_kneel_oral", "Kneeling Oral", 1.0), VocalMood::Oral);
        assert_eq!(VocalMood::classify("03_missionary_slow", "Missionary (Slow)", 0.0), VocalMood::SlowSex);
        assert_eq!(VocalMood::classify("04_missionary_fast", "Missionary (Fast)", 0.0), VocalMood::FastSex);
        assert_eq!(VocalMood::classify("05_mating_press", "Mating Press", 0.0), VocalMood::FastSex);
        assert_eq!(VocalMood::classify("06_cowgirl", "Cowgirl", 0.0), VocalMood::FastSex);
        assert_eq!(VocalMood::classify("08_doggystyle_slow", "Doggystyle (Slow)", 0.0), VocalMood::SlowSex);
        assert_eq!(VocalMood::classify("09_doggystyle_fast", "Doggystyle (Fast)", 0.0), VocalMood::FastSex);
        assert_eq!(VocalMood::classify("10_spooning", "Spooning Embrace", 0.0), VocalMood::SlowSex);
    }

    #[test]
    fn timer0_allowlist_covers_only_intimacy_contexts() {
        assert!(is_intimacy_speech_context(CTX_MOAN_INTIMATE));
        assert!(is_intimacy_speech_context(CTX_KISS));
        assert!(is_intimacy_speech_context(CTX_LAUGH_INTIMATE));
        assert!(is_intimacy_speech_context(CTX_SIGH_LOW));
        assert!(is_intimacy_speech_context(CTX_SIGH_HIGH));
        assert!(!is_intimacy_speech_context(0));
        assert!(!is_intimacy_speech_context(0x1234_5678));
    }

    #[test]
    fn partial_context_hashes_match_finalized_joaat() {
        fn finalize(mut h: u32) -> u32 {
            h = h.wrapping_add(h << 3);
            h ^= h >> 11;
            h.wrapping_add(h << 15)
        }
        assert_eq!(CTX_MOAN_INTIMATE, 0x273A_9A3C);
        assert_eq!(finalize(CTX_MOAN_INTIMATE), 0x07FB_CDF1);
        assert_eq!(CTX_KISS, 0xB792_0F83);
        assert_eq!(finalize(CTX_KISS), 0x7C11_0FCA);
        assert_eq!(CTX_LAUGH_INTIMATE, 0xBFAF_2EE6);
        assert_eq!(finalize(CTX_LAUGH_INTIMATE), 0x3EC0_0302);
        assert_eq!(CTX_SIGH_LOW, 0xA253_938A);
        assert_eq!(finalize(CTX_SIGH_LOW), 0x0DD6_31DF);
        assert_eq!(CTX_SIGH_HIGH, 0xCFAB_0C82);
        assert_eq!(finalize(CTX_SIGH_HIGH), 0xB588_D0FC);

        // Verify all 8 VOFX voice bank hashes match finalized joaat("lucia_01..04") / joaat("jason_01..04")
        let lucia_names = ["lucia_01", "lucia_02", "lucia_03", "lucia_04"];
        let jason_names = ["jason_01", "jason_02", "jason_03", "jason_04"];
        for (i, nm) in lucia_names.iter().enumerate() {
            assert_eq!(VOICE_LUCIA_VOFX[i], finalize(partial_joaat(nm)));
        }
        for (i, nm) in jason_names.iter().enumerate() {
            assert_eq!(VOICE_JASON_VOFX[i], finalize(partial_joaat(nm)));
        }
        assert_eq!(PINNED_BANK_VOICES[PANIC_BANK], finalize(partial_joaat("vofx_set_female_neutral_01")));
    }

    #[test]
    fn intense_context_hashes_match_engine_switch_constants() {
        // Immediates at 0x142AA7F56 / 0x142AA7F5E / 0x142A8FA06 / 0x142A8FA12.
        assert_eq!(CTX_SCREAM_PANIC_SHORT, 0x95AA_02B5);
        assert_eq!(CTX_SCREAM_PANIC, 0x2AA9_9E7A);
        assert_eq!(CTX_PAIN_MEDIUM, 0xAA3D_1DD9);
        assert_eq!(CTX_PAIN_LOW, 0x1C69_7DB4);
    }

    #[test]
    fn intense_contexts_only_on_timer0_while_scene_live() {
        SCENE_VOCALS_LIVE.store(false, Ordering::Relaxed);
        assert!(!is_intimacy_speech_context(CTX_SCREAM_PANIC));
        SCENE_VOCALS_LIVE.store(true, Ordering::Relaxed);
        assert!(is_intimacy_speech_context(CTX_SCREAM_PANIC));
        assert!(is_intimacy_speech_context(CTX_PAIN_MEDIUM));
        SCENE_VOCALS_LIVE.store(false, Ordering::Relaxed);
    }

    #[test]
    fn heat_builds_in_sex_and_cools_in_foreplay() {
        let mut s = AudioState::new();
        s.mood = VocalMood::FastSex;
        s.speed = 1.0;
        s.update_heat(1);
        for t in 1..=400u64 {
            s.update_heat(1 + t * 250);
        }
        assert!(s.heat > 0.9, "heat={}", s.heat);
        s.mood = VocalMood::ForeplayKiss;
        for t in 401..=800u64 {
            s.update_heat(1 + t * 250);
        }
        assert!(s.heat < 0.1, "heat={}", s.heat);
    }

    #[test]
    fn no_screams_while_mouth_busy_or_soft() {
        let mut s = AudioState::new();
        s.heat = 1.0;
        s.mood = VocalMood::Oral;
        s.oral_role = OralRole::FemaleToMale;
        assert_eq!(s.intense_chance(true, VocalIntensity::Normal), 0.0);
        s.oral_role = OralRole::Mutual69;
        assert_eq!(s.intense_chance(true, VocalIntensity::Wild), 0.0);
        assert_eq!(s.intense_chance(false, VocalIntensity::Wild), 0.0);
        s.mood = VocalMood::ForeplayKiss;
        assert_eq!(s.intense_chance(true, VocalIntensity::Normal), 0.0);
        s.mood = VocalMood::FastSex;
        assert_eq!(s.intense_chance(true, VocalIntensity::Soft), 0.0);
        assert!(s.intense_chance(true, VocalIntensity::Normal) > s.intense_chance(false, VocalIntensity::Normal));
    }

    #[test]
    fn dead_routes_fall_through_and_cues_exhaust() {
        let mut r = IntenseRoutes::new();
        assert_eq!(r.first_live_route(0, true), Some(IntenseRoute::VofxPinned));
        r.mark_fail(0, IntenseRoute::VofxPinned);
        r.mark_fail(0, IntenseRoute::VofxPinned);
        assert_eq!(r.first_live_route(0, true), Some(IntenseRoute::VofxStream));
        r.mark_fail(0, IntenseRoute::VofxStream);
        r.mark_ok(0, IntenseRoute::VofxStream);
        r.mark_fail(0, IntenseRoute::VofxStream);
        assert_eq!(r.first_live_route(0, true), Some(IntenseRoute::VofxStream));
        r.mark_fail(0, IntenseRoute::VofxStream);
        assert_eq!(r.first_live_route(0, true), Some(IntenseRoute::NativeVoice));
        assert_eq!(r.fails[0][IntenseRoute::VofxStream as usize], 3);
        assert_eq!(r.first_live_route(1, true), Some(IntenseRoute::VofxPinned));
        let mut r2 = IntenseRoutes::new();
        for rt in ROUTES {
            r2.mark_fail(1, rt);
            r2.mark_fail(1, rt);
        }
        assert_eq!(r2.first_live_route(1, true), None);
    }

    #[test]
    fn pinned_voice_rotation_avoids_repeats() {
        let mut s = AudioState::new();
        let slots = std::array::from_fn(|i| i as u32);
        for i in 0..64 {
            let female = i % 2 == 0;
            let slot = usize::from(female);
            let last = s.last_bank[slot];
            schedule_beat(&mut s, female, i, true, &slots, |_, v, h, _| {
                let idx = h as usize;
                assert_eq!(idx < BANKS_PER_VOICE, female);
                assert_eq!(v, PINNED_BANK_VOICES[idx]);
                assert_ne!(idx, last);
                0x4B
            });
            assert_eq!(s.last_bank[slot], last);
            settle_playback(&mut s, female, Playback::Finished, i + 1);
            assert_ne!(s.last_bank[slot], last);
        }
    }

    // Seed 77 rolls an intense beat followed by the first female cue at full heat.
    fn ready_actor() -> AudioState {
        let mut s = AudioState::new();
        s.mood = VocalMood::FastSex;
        s.heat = 1.0;
        s.logged_ok1 = 1;
        s.rng = 77;
        s
    }

    const TWO_BANKS: [u32; NUM_PINNED_BANKS] = [
        11, 12, INVALID_SLOT_HANDLE, INVALID_SLOT_HANDLE,
        INVALID_SLOT_HANDLE, INVALID_SLOT_HANDLE, INVALID_SLOT_HANDLE, INVALID_SLOT_HANDLE,
        19, // Dedicated panic voice, separate from the two ordinary banks.
    ];

    #[test]
    fn wild_opens_on_the_first_eligible_beat_and_respects_cooldowns_and_exclusions() {
        let mut s = AudioState::new();
        s.mood = VocalMood::SlowSex;
        s.last_intense_ms[1] = 40_000;
        let intensity = VocalIntensity::Wild;
        let gap = s.intense_cooldown_ms(true, intensity);
        let now = 40_000 + gap;
        let pick = |s: &mut AudioState, ms| select_intense_beat(s, true, ms, &TWO_BANKS, intensity);
        assert_eq!(pick(&mut s, now), None);
        s.logged_ok1 = 1;
        assert_eq!(pick(&mut s, now - 1), None);
        s.mood = VocalMood::ForeplayKiss;
        assert_eq!(pick(&mut s, now), None);
        s.mood = VocalMood::Oral;
        s.oral_role = OralRole::Mutual69;
        assert_eq!(pick(&mut s, now), None);
        s.mood = VocalMood::SlowSex;
        assert_eq!(select_intense_beat(&mut s, true, now, &TWO_BANKS, VocalIntensity::Soft), None);
        for seed in 0..128 {
            s.rng = seed;
            let (cue, route) = pick(&mut s, now).unwrap();
            assert_eq!((FEMALE_INTENSE[cue].ctx, route), (CTX_SCREAM_PANIC_SHORT, IntenseRoute::VofxPinned));
        }
        // If the generic bank fails, try a distinct cue in a character bank on the next beat.
        s.routes[1].mark_fail(0, IntenseRoute::VofxPinned);
        let (cue, route) = pick(&mut s, now + 1200).unwrap();
        assert_eq!((FEMALE_INTENSE[cue].ctx, route), (CTX_PAIN_MEDIUM, IntenseRoute::VofxPinned));
        s.routes[1].mark_ok(cue, route);
        s.last_intense_ms[1] = now + 1250;
        assert_eq!(pick(&mut s, now + 1250 + gap - 1), None);
        assert!(pick(&mut s, now + 1250 + 2 * gap).is_some());
    }

    #[test]
    fn a_ready_character_slot_cannot_play_a_panic_cue() {
        let mut s = ready_actor();
        let mut slots = TWO_BANKS;
        slots[PANIC_BANK] = INVALID_SLOT_HANDLE;
        schedule_beat(&mut s, true, 100_000, false, &slots, |ctx, voice, h, _| {
            assert_eq!(ctx, CTX_SCREAM_PANIC_SHORT);
            assert_eq!((voice, h), (PINNED_BANK_VOICES[PANIC_BANK], INVALID_SLOT_HANDLE));
            0x4B
        });
        assert_eq!(s.verify[1].unwrap().intense, Some((0, IntenseRoute::VofxStream)));
        settle_playback(&mut s, true, Playback::Finished, 100_100);
        assert_eq!(s.last_bank[1], usize::MAX);
    }

    #[test]
    fn state_five_requires_a_started_wave_with_the_requested_context() {
        let pending = PendingVerify {
            ctx: CTX_SCREAM_PANIC_SHORT,
            bank: Some(PANIC_BANK),
            intense: Some((0, IntenseRoute::VofxPinned)),
            at_ms: 100_000,
        };
        // Reproduce the live trace with test-owned buffers. No engine calls.
        let mut live = [0u8; 0x220];
        let mut sound = [0u8; 0xA90];
        live[0x1C8..0x1D0].copy_from_slice(&(sound.as_ptr() as usize).to_ne_bytes());
        sound[..8].copy_from_slice(&RVA_SPEECH_SOUND_VTABLE_WAVE.to_ne_bytes());
        sound[0xA3C..0xA40].copy_from_slice(&pending.ctx.to_ne_bytes());
        let status = |live: &[u8]| unsafe { live_playback_status(0, live.as_ptr() as usize, pending) };
        live[0x214..0x218].copy_from_slice(&2u32.to_ne_bytes());
        assert_eq!(status(&live), Playback::Preparing);
        for state in [5u32, 4] {
            live[0x214..0x218].copy_from_slice(&state.to_ne_bytes());
            sound[0xA8D] = 0;
            assert_eq!(status(&live), Playback::Preparing);
            sound[0xA8D] = 0xD9;
            assert_eq!(status(&live), Playback::Playing);
        }
        live[0x214..0x218].copy_from_slice(&5u32.to_ne_bytes());
        sound[0xA3C..0xA40].copy_from_slice(&CTX_MOAN_INTIMATE.to_ne_bytes());
        assert_eq!(status(&live), Playback::Failed);
        sound[..8].copy_from_slice(&RVA_SPEECH_SOUND_VTABLE_DUMMY.to_ne_bytes());
        assert_eq!(status(&live), Playback::Failed);
        std::hint::black_box(sound);
    }

    #[test]
    fn preparation_failure_replaces_the_cue_without_a_false_pulse_or_cooldown() {
        let mut s = ready_actor();
        let now = 100_000;
        s.last_bank[1] = 0;
        schedule_beat(&mut s, true, now, false, &TWO_BANKS, |ctx, voice, h, _| {
            assert_eq!((ctx, voice, h), (CTX_SCREAM_PANIC_SHORT, PINNED_BANK_VOICES[PANIC_BANK], 19));
            0x4B
        });
        assert!(!settle_playback(&mut s, true, Playback::Preparing, now + 10));
        assert!(s.verify[1].is_some());
        assert!(s.next_actor1_ms > now + 45);
        let fallback = settle_playback(&mut s, true, stopped_playback(4), now + 45);
        assert!(fallback);
        assert_eq!(vocal_pulse(1, now + 110), (0.0, 0));
        assert_eq!((s.played_ok, s.played_fail, s.intense_ok, s.intense_fail), (0, 1, 0, 1));
        assert_eq!((s.last_intense_ms[1], s.last_bank[1]), (0, 0));
        assert_eq!(s.routes[1].fails[0][0], 1);

        s.rng = 77;
        schedule_beat(&mut s, true, now + 45, fallback, &TWO_BANKS, |ctx, _, h, _| {
            assert_eq!((ctx, h), (CTX_MOAN_INTIMATE, 12));
            0x4B
        });
        assert!(!settle_playback(&mut s, true, Playback::Playing, now + 60));
        assert_eq!(vocal_pulse(1, now + 220), (1.0, CTX_MOAN_INTIMATE));
        assert_eq!((s.played_ok, s.intense_ok, s.last_bank[1]), (1, 0, 1));
        LAST_VOCAL_MS[1].store(0, Ordering::Relaxed);
        LAST_VOCAL_CTX[1].store(0, Ordering::Relaxed);
    }

    #[test]
    fn rejected_attempt_does_not_advance_rotation_or_repeat_the_previous_bank() {
        let mut s = ready_actor();
        s.last_bank[1] = 0;
        let mut calls = Vec::new();
        schedule_beat(&mut s, true, 100_000, false, &TWO_BANKS, |ctx, _, h, _| {
            calls.push((ctx, h));
            if calls.len() == 1 { 3 } else { 0x4B }
        });
        assert_eq!(calls, [(CTX_SCREAM_PANIC_SHORT, 19), (CTX_MOAN_INTIMATE, 12)]);
        assert_eq!(s.last_bank[1], 0);
        settle_playback(&mut s, true, stopped_playback(1), 100_200);
        assert_eq!((s.last_bank[1], s.intense_fail, s.played_ok), (1, 1, 1));
    }

    #[test]
    fn missing_slots_skip_pinned_and_reach_native_on_third_attempt() {
        let mut s = ready_actor();
        let mut slots = [INVALID_SLOT_HANDLE; NUM_PINNED_BANKS];
        slots[BANKS_PER_VOICE] = 13; // A ready bank for the other actor doesn't count.
        let mut requests = Vec::new();
        for i in 0..3 {
            s.rng = 77;
            let now = 100_000 + i * 5000;
            schedule_beat(&mut s, true, now, false, &slots, |ctx, voice, h, _| {
                if ctx == CTX_SCREAM_PANIC_SHORT {
                    requests.push((voice == 0, h));
                    if voice != 0 { return 3; }
                }
                0x4B
            });
            settle_playback(&mut s, true, Playback::Finished, now + 200);
        }
        assert_eq!(requests, [(false, INVALID_SLOT_HANDLE), (false, INVALID_SLOT_HANDLE), (true, INVALID_SLOT_HANDLE)]);
        assert_eq!(s.routes[1].fails[0], [0, 2, 0]);
        assert_eq!(s.routes[1].oks[0], [0, 0, 1]);
        assert_eq!(s.routes[1].first_live_route(0, true), Some(IntenseRoute::VofxPinned));
    }

    #[test]
    fn confirmed_cue_can_later_fail_over_and_counts_once() {
        let mut s = ready_actor();
        let mut requests = Vec::new();
        for i in 0..4 {
            s.rng = 77;
            let now = 100_000 + i * 5000;
            schedule_beat(&mut s, true, now, false, &TWO_BANKS, |ctx, _, h, _| {
                assert_eq!(ctx, CTX_SCREAM_PANIC_SHORT);
                requests.push(h);
                0x4B
            });
            let failed = i == 1 || i == 2;
            let status = if failed { Playback::Failed } else { Playback::Finished };
            assert_eq!(settle_playback(&mut s, true, status, now + 100), failed);
            assert!(!settle_playback(&mut s, true, status, now + 101));
        }
        assert!(requests[..3].iter().all(|&h| h != INVALID_SLOT_HANDLE));
        assert_eq!(requests[3], INVALID_SLOT_HANDLE);
        assert_eq!((s.intense_ok, s.intense_fail, s.last_intense_ms[1]), (2, 2, 115_000));
        assert_eq!(s.routes[1].fails[0], [2, 0, 0]);
        assert_eq!(s.routes[1].oks[0], [1, 1, 0]);
    }

    #[test]
    fn collisions_and_cancellations_do_not_consume_a_route_or_bank() {
        let mut s = ready_actor();
        schedule_beat(&mut s, true, 100_000, false, &TWO_BANKS, |_, _, _, _| 0x1F);
        assert_eq!(s.next_actor1_ms, 100_450);
        assert!(s.verify[1].is_none());
        s.rng = 77;
        schedule_beat(&mut s, true, 100_450, false, &TWO_BANKS, |_, _, _, _| 0x4B);
        assert!(!settle_playback(&mut s, true, stopped_playback(0), 100_500));
        assert_eq!((s.last_bank[1], s.last_intense_ms[1]), (usize::MAX, 0));
        assert_eq!((s.played_ok, s.played_fail, s.intense_ok, s.intense_fail), (0, 0, 0, 0));
        assert_eq!(intense_route_summary(&s), "none attempted");
    }

    #[test]
    fn play_speech_ok_range_matches_binary() {
        assert!(!is_play_speech_ok(0x4A));
        assert!(is_play_speech_ok(0x4B));
        assert!(is_play_speech_ok(0x4F));
        assert!(!is_play_speech_ok(0x50));
        assert!(!is_play_speech_ok(-1));
    }
}
