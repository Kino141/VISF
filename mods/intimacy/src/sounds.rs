//! Your own sounds at VISF moments (`[sounds]` in `intimacy-extras.ini`, see `extra_ini.rs`).
//!
//! Every entry names a **folder** (or one file) of `.wav` / `.mp3` files, relative to
//! `mods\intimacy\sounds\` or absolute. Each time the moment comes, the next file of that folder
//! plays: the folder is shuffled and played through without repeats, then shuffled again. An empty
//! entry turns that moment off; a folder that does not exist, or holds no `.wav` / `.mp3`, is
//! reported once in `visf.log` and stays quiet. The default folders are created (empty) on the
//! first run, so you only drop files in.
//!
//! Three kinds of entries ([`Kind`]):
//! - **One-shots** play once at a moment (a deal made, a scene starting, the climax, ...).
//! - **Loops** play one file after another while an activity lasts (twerking, pole dance, lap
//!   dance), and fade out when it ends.
//! - **Barks** mix into the scene voices: at each of an actor's voice beats, `bark_mix` is the
//!   chance a file from the folder plays instead of the game's own line ([`try_bark`]).
//!
//! Barks and climaxes are per voice (`crate::voice`): `barks_lucia` / `_jason` / `_woman` / `_man`
//! and `climax_*` the same, so each person in the scene uses their own folder whatever their role.
//! The old `barks_female` / `barks_male` / `climax_female` / `climax_male` keys feed Lucia / Jason.
//!
//! Decoding goes through Windows Media Foundation (`mfplat.dll` / `mfreadwrite.dll`, loaded at
//! run time, so the DLL still loads where they are missing) on a loader thread; playback is a
//! small stereo `waveOut` mixer on its own thread (44.1 kHz), like `slap.rs`.
//!
//! Other DLLs (e.g. Lucia Emotes) can fire a one-shot through the exported
//! `visf_sound_event("lucia_emote")`.
// PengVIn (Linux) has no audio output yet, so the mixer is unused there.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

/// Whose voice (`crate::voice::Voice`); `Voice` here is the mixer's playing sound.
use crate::voice::Voice as Speaker;

const RATE: u32 = 44_100;

// ---------------------------------------------------------------------------------------------
// Entries
// ---------------------------------------------------------------------------------------------

/// How an entry plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    OneShot,
    Loop,
    Bark,
}

/// One `[sounds]` entry: INI key, kind, default folder, comment for the INI.
struct Slot {
    key: &'static str,
    kind: Kind,
    default: &'static str,
    comment: &'static str,
}

const SLOTS: &[Slot] = &[
    Slot {
        key: "escort_accept",
        kind: Kind::OneShot,
        default: "escort_accept",
        comment: "A deal is made: Lucia's street client agrees to her price, or a WhatUp! booking\n; (Fappages escort or client, Pester date, Mandy) texts back yes.",
    },
    Slot {
        key: "twerk",
        kind: Kind::Loop,
        default: "twerk",
        comment: "While Lucia twerks: by the street for a client (LB+D-pad Down / T) or a private floor show.",
    },
    Slot {
        key: "lucia_emote",
        kind: Kind::OneShot,
        default: "lucia_emote",
        comment: "Lucia plays an emote (sent by the Lucia Emotes mod).",
    },
    Slot {
        key: "pole_dance",
        kind: Kind::Loop,
        default: "pole_dance",
        comment: "While Lucia dances on a stripper pole (club stage, apartment, for a client).",
    },
    Slot {
        key: "lap_dance",
        kind: Kind::Loop,
        default: "lap_dance",
        comment: "While Lucia gives a private lap dance (club VIP booth or apartment couch).",
    },
    Slot {
        key: "scene_start",
        kind: Kind::OneShot,
        default: "scene_start",
        comment: "A scene starts.",
    },
    Slot {
        key: "stage_change",
        kind: Kind::OneShot,
        default: "stage_change",
        comment: "Next / previous position (stage or pack) during a scene.",
    },
    Slot {
        key: "climax_lucia",
        kind: Kind::OneShot,
        default: "climax_lucia",
        comment: "Lucia finishes, or answers when her partner does (with her yell). Was climax_female.",
    },
    Slot {
        key: "climax_jason",
        kind: Kind::OneShot,
        default: "climax_jason",
        comment: "Jason finishes, or answers when his partner does (with his yell). Was climax_male.",
    },
    Slot {
        key: "climax_woman",
        kind: Kind::OneShot,
        default: "climax_woman",
        comment: "Any other woman in your scene finishes or answers (a date, a client, a stranger, ...).",
    },
    Slot {
        key: "climax_man",
        kind: Kind::OneShot,
        default: "climax_man",
        comment: "Any other man in your scene finishes or answers (a client, a stranger, ...).",
    },
    Slot {
        key: "scene_end",
        kind: Kind::OneShot,
        default: "scene_end",
        comment: "A scene ends.",
    },
    Slot {
        key: "paid",
        kind: Kind::OneShot,
        default: "paid",
        comment: "Cash comes in: a scene payout, a client, a pole show or lap dance.",
    },
    Slot {
        key: "barks_lucia",
        kind: Kind::Bark,
        default: "barks_lucia",
        comment: "Lucia's voice in a scene, whoever she is with: mixed at random with her game lines (bark_mix).\n; Was barks_female.",
    },
    Slot {
        key: "barks_jason",
        kind: Kind::Bark,
        default: "barks_jason",
        comment: "Jason's voice in a scene, whoever he is with: mixed at random with his game lines (bark_mix).\n; Was barks_male.",
    },
    Slot {
        key: "barks_woman",
        kind: Kind::Bark,
        default: "barks_woman",
        comment: "Any other woman's voice in your scene (Lucia with a woman, Jason with a woman, ...).",
    },
    Slot {
        key: "barks_man",
        kind: Kind::Bark,
        default: "barks_man",
        comment: "Any other man's voice in your scene (Jason with a man, Lucia with a man, ...).",
    },
];

/// The moments VISF code fires (index into [`SLOTS`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    EscortAccept = 0,
    Twerk = 1,
    LuciaEmote = 2,
    PoleDance = 3,
    LapDance = 4,
    SceneStart = 5,
    StageChange = 6,
    ClimaxLucia = 7,
    ClimaxJason = 8,
    ClimaxWoman = 9,
    ClimaxMan = 10,
    SceneEnd = 11,
    Paid = 12,
    BarksLucia = 13,
    BarksJason = 14,
    BarksWoman = 15,
    BarksMan = 16,
}

/// Every event, in [`SLOTS`] order.
const EVENTS: [Event; SLOT_COUNT] = [
    Event::EscortAccept,
    Event::Twerk,
    Event::LuciaEmote,
    Event::PoleDance,
    Event::LapDance,
    Event::SceneStart,
    Event::StageChange,
    Event::ClimaxLucia,
    Event::ClimaxJason,
    Event::ClimaxWoman,
    Event::ClimaxMan,
    Event::SceneEnd,
    Event::Paid,
    Event::BarksLucia,
    Event::BarksJason,
    Event::BarksWoman,
    Event::BarksMan,
];

impl Event {
    fn slot(self) -> &'static Slot {
        &SLOTS[self as usize]
    }

    /// `climax_<voice>`.
    pub const fn climax(v: Speaker) -> Self {
        match v {
            Speaker::Lucia => Self::ClimaxLucia,
            Speaker::Jason => Self::ClimaxJason,
            Speaker::Woman => Self::ClimaxWoman,
            Speaker::Man => Self::ClimaxMan,
        }
    }

    /// `barks_<voice>`.
    pub const fn barks(v: Speaker) -> Self {
        match v {
            Speaker::Lucia => Self::BarksLucia,
            Speaker::Jason => Self::BarksJason,
            Speaker::Woman => Self::BarksWoman,
            Speaker::Man => Self::BarksMan,
        }
    }
}

const SLOT_COUNT: usize = 17;
const _: () = assert!(SLOTS.len() == SLOT_COUNT);

/// Old keys from before entries were per voice. They only ever played on Lucia / Jason, so they
/// now feed those entries, unless the new key was changed from its default.
const LEGACY_KEYS: [(&str, Event); 4] = [
    ("barks_female", Event::BarksLucia),
    ("barks_male", Event::BarksJason),
    ("climax_female", Event::ClimaxLucia),
    ("climax_male", Event::ClimaxJason),
];

/// The loop entries, each with its own mixer channel (1..).
const LOOPS: [Event; 3] = [Event::Twerk, Event::PoleDance, Event::LapDance];

fn loop_channel(e: Event) -> u8 {
    LOOPS.iter().position(|&l| l == e).map_or(0, |i| i as u8 + 1)
}

// ---------------------------------------------------------------------------------------------
// Config (`[sounds]`)
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
struct Config {
    volume: f32,
    music_volume: f32,
    bark_mix: f32,
    entries: [String; SLOT_COUNT],
}

impl Default for Config {
    fn default() -> Self {
        Self {
            volume: 1.0,
            music_volume: 0.6,
            bark_mix: 0.35,
            entries: std::array::from_fn(|i| SLOTS[i].default.to_owned()),
        }
    }
}

/// Parses the `[sounds]` section of the INI text over the defaults. Returns problems for the log.
fn parse_config(text: &str) -> (Config, Vec<String>) {
    let mut c = Config::default();
    let mut problems = Vec::new();
    let mut in_sounds = false;
    let mut legacy: Vec<(Event, String)> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_sounds = name.trim().eq_ignore_ascii_case("sounds");
            continue;
        }
        if !in_sounds {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            problems.push(format!("line {}: expected key = value", n + 1));
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let v = v.trim().trim_matches('"').trim();
        let num = |v: &str| v.parse::<f32>().ok().filter(|x| x.is_finite());
        match key.as_str() {
            "volume" => match num(v) {
                Some(x) => c.volume = x.clamp(0.0, 4.0),
                None => problems.push(format!("line {}: sounds.volume: '{v}' is not a number", n + 1)),
            },
            "music_volume" => match num(v) {
                Some(x) => c.music_volume = x.clamp(0.0, 4.0),
                None => problems.push(format!("line {}: sounds.music_volume: '{v}' is not a number", n + 1)),
            },
            "bark_mix" => match num(v) {
                Some(x) => c.bark_mix = x.clamp(0.0, 1.0),
                None => problems.push(format!("line {}: sounds.bark_mix: '{v}' is not a number", n + 1)),
            },
            _ => match SLOTS.iter().position(|s| s.key == key) {
                Some(i) => c.entries[i] = v.to_owned(),
                None => match LEGACY_KEYS.iter().find(|(k, _)| *k == key) {
                    Some(&(_, e)) => legacy.push((e, v.to_owned())),
                    None => problems.push(format!("line {}: sounds.{key}: unknown key", n + 1)),
                },
            },
        }
    }
    for (e, v) in legacy {
        let i = e as usize;
        if c.entries[i] == SLOTS[i].default {
            c.entries[i] = v;
        }
    }
    (c, problems)
}

/// The `[sounds]` block of the default INI.
pub fn default_ini_section() -> String {
    let d = Config::default();
    let mut s = String::from(
        "[sounds]\n\
         ; Your own sounds at VISF moments. Each entry is a FOLDER of .wav / .mp3 files (or one file),\n\
         ; relative to mods\\intimacy\\sounds\\ or a full path. Each time, the next file in that folder\n\
         ; plays (shuffled, no repeat until all have played). Empty = off. A missing folder, or one\n\
         ; with no .wav / .mp3, is reported once in visf.log ('intimacy[sounds]') and stays quiet.\n\
         ; The default folders are created empty on the first run: drop your files in.\n\
         ; volume = one-shots and barks (0 = off, 1.0 = as recorded, up to 4.0).\n",
    );
    s.push_str(&format!("volume = {}\n", d.volume));
    s.push_str("; music_volume = the loops (twerk, pole_dance, lap_dance), which play one file after another.\n");
    s.push_str(&format!("music_volume = {}\n", d.music_volume));
    s.push_str("; bark_mix = chance (0.0 - 1.0) that a scene voice beat plays a barks_* file instead of\n; the game's own line.\n");
    s.push_str(&format!("bark_mix = {}\n", d.bark_mix));
    for slot in SLOTS {
        let kind = match slot.kind {
            Kind::OneShot => "once",
            Kind::Loop => "loop",
            Kind::Bark => "barks",
        };
        s.push_str(&format!("; [{kind}] {}\n{} = {}\n", slot.comment, slot.key, slot.default));
    }
    s
}

static CONFIG: Mutex<Option<Config>> = Mutex::new(None);
/// Bumped on every config change (the bags rescan their folders).
static CONFIG_GEN: AtomicU32 = AtomicU32::new(0);

/// Takes the `[sounds]` section from the INI text (called by `extra_ini` on every load).
pub fn load_config(text: &str) {
    let (c, problems) = parse_config(text);
    for p in &problems {
        tracing::warn!("intimacy[sounds]: {p} (ignored)");
    }
    if let Ok(mut g) = CONFIG.lock() {
        if g.as_ref() != Some(&c) {
            *g = Some(c);
            CONFIG_GEN.fetch_add(1, Ordering::AcqRel);
        }
    }
}

fn config() -> Config {
    CONFIG.lock().ok().and_then(|g| g.clone()).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// Folders (bags)
// ---------------------------------------------------------------------------------------------

fn sounds_dir() -> Option<PathBuf> {
    Some(crate::pack::packs_dir()?.parent()?.join("sounds"))
}

fn is_sound_file(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("wav") || e.eq_ignore_ascii_case("mp3"))
}

/// What an entry points to.
fn resolve_entry(entry: &str, base: Option<&Path>) -> Option<PathBuf> {
    let e = entry.trim();
    if e.is_empty() {
        return None;
    }
    let p = PathBuf::from(e);
    if p.is_absolute() {
        return Some(p);
    }
    Some(base?.join(p))
}

/// The `.wav` / `.mp3` files an entry names (sorted), or why there are none.
fn list_files(path: &Path) -> Result<Vec<PathBuf>, String> {
    if path.is_file() {
        return if is_sound_file(path) { Ok(vec![path.to_owned()]) } else { Err("is not a .wav or .mp3 file".into()) };
    }
    let rd = std::fs::read_dir(path).map_err(|_| "not found".to_owned())?;
    let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file() && is_sound_file(p)).collect();
    files.sort();
    if files.is_empty() { Err("has no .wav or .mp3 files".into()) } else { Ok(files) }
}

#[derive(Default)]
struct Bag {
    files: Vec<PathBuf>,
    order: Vec<usize>,
    next: usize,
    last: Option<usize>,
    scanned: Option<Instant>,
    scanned_gen: u32,
    reported: Option<String>,
}

const RESCAN_EVERY: Duration = Duration::from_secs(5);

impl Bag {
    fn refresh(&mut self, entry: &str, key: &str) {
        let generation = CONFIG_GEN.load(Ordering::Acquire);
        if self.scanned.is_some_and(|t| t.elapsed() < RESCAN_EVERY) && self.scanned_gen == generation {
            return;
        }
        self.scanned = Some(Instant::now());
        self.scanned_gen = generation;
        let Some(path) = resolve_entry(entry, sounds_dir().as_deref()) else {
            self.files.clear();
            self.reported = None;
            return;
        };
        match list_files(&path) {
            Ok(files) => {
                if files != self.files {
                    tracing::info!("intimacy[sounds]: {key}: {} file(s) in {}", files.len(), path.display());
                    self.files = files;
                    self.order.clear();
                    self.next = 0;
                }
                self.reported = None;
            }
            Err(why) => {
                self.files.clear();
                if self.reported.as_deref() != Some(why.as_str()) {
                    tracing::warn!("intimacy[sounds]: {key} = {entry}: {} {why}; nothing plays", path.display());
                    self.reported = Some(why);
                }
            }
        }
    }

    /// The next file (shuffled, no repeats until all played, never the same one twice in a row).
    fn pick(&mut self) -> Option<PathBuf> {
        if self.files.is_empty() {
            return None;
        }
        if self.next >= self.order.len() || self.order.len() != self.files.len() {
            self.order = (0..self.files.len()).collect();
            for i in (1..self.order.len()).rev() {
                let j = (next_rand() as usize) % (i + 1);
                self.order.swap(i, j);
            }
            if self.order.len() > 1 && self.last == Some(self.order[0]) {
                self.order.swap(0, 1);
            }
            self.next = 0;
        }
        let i = self.order[self.next];
        self.next += 1;
        self.last = Some(i);
        self.files.get(i).cloned()
    }
}

static BAGS: Mutex<Vec<Bag>> = Mutex::new(Vec::new());

/// The next file for `e`, or `None` (entry off, folder missing or empty).
fn next_file(e: Event, cfg: &Config) -> Option<PathBuf> {
    let mut bags = BAGS.lock().ok()?;
    if bags.len() != SLOT_COUNT {
        bags.clear();
        bags.resize_with(SLOT_COUNT, Bag::default);
    }
    let bag = &mut bags[e as usize];
    bag.refresh(&cfg.entries[e as usize], e.slot().key);
    bag.pick()
}

/// Every file of `e`'s folder (for preloading barks).
fn all_files(e: Event, cfg: &Config) -> Vec<PathBuf> {
    let Ok(mut bags) = BAGS.lock() else { return Vec::new() };
    if bags.len() != SLOT_COUNT {
        bags.clear();
        bags.resize_with(SLOT_COUNT, Bag::default);
    }
    let bag = &mut bags[e as usize];
    bag.refresh(&cfg.entries[e as usize], e.slot().key);
    bag.files.clone()
}

static FOLDERS_MADE: AtomicBool = AtomicBool::new(false);

/// Creates the default folders (empty) once, so the user only drops files in.
fn ensure_default_folders() {
    if FOLDERS_MADE.swap(true, Ordering::AcqRel) {
        return;
    }
    let Some(base) = sounds_dir() else { return };
    let cfg = config();
    for (i, slot) in SLOTS.iter().enumerate() {
        if cfg.entries[i] != slot.default {
            continue;
        }
        let dir = base.join(slot.default);
        if !dir.exists() {
            match std::fs::create_dir_all(&dir) {
                Ok(()) => tracing::info!("intimacy[sounds]: created {}", dir.display()),
                Err(e) => tracing::warn!("intimacy[sounds]: could not create {}: {e}", dir.display()),
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Public triggers
// ---------------------------------------------------------------------------------------------

/// Plays the next file of a one-shot entry (no-op when the entry is off or has no files).
pub fn fire(e: Event) {
    if e.slot().kind != Kind::OneShot || !crate::is_enabled() {
        return;
    }
    let cfg = config();
    if cfg.volume <= 0.0 {
        return;
    }
    if let Some(path) = next_file(e, &cfg) {
        tracing::info!("intimacy[sounds]: {} -> {}", e.slot().key, path.display());
        queue_load(LoadJob { path, gain: cfg.volume, channel: 0, play: true });
    }
}

/// Fires a one-shot by its INI key (`visf_sound_event`). `false` = unknown key or not a one-shot.
pub fn fire_by_key(key: &str) -> bool {
    let key = key.trim().to_ascii_lowercase();
    let Some(i) = SLOTS.iter().position(|s| s.key == key && s.kind == Kind::OneShot) else {
        return false;
    };
    fire(EVENTS[i]);
    true
}

/// For other DLLs (e.g. Lucia Emotes): plays the next file of the `[sounds]` one-shot named `key`
/// (`"lucia_emote"`, `"escort_accept"`, ...). Returns `false` for an unknown key.
///
/// # Safety
/// `key` is a NUL-terminated string (or null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_sound_event(key: *const std::ffi::c_char) -> bool {
    if key.is_null() {
        return false;
    }
    let s = unsafe { std::ffi::CStr::from_ptr(key) }.to_string_lossy();
    fire_by_key(&s)
}

/// A scene is starting: preloads the bark folders of these voices so [`try_bark`] can play at once.
pub fn preload_barks(voices: &[Speaker]) {
    let cfg = config();
    if cfg.bark_mix <= 0.0 || cfg.volume <= 0.0 {
        return;
    }
    for &v in voices {
        let e = Event::barks(v);
        for path in all_files(e, &cfg).into_iter().take(MAX_BARK_FILES) {
            queue_load(LoadJob { path, gain: 0.0, channel: 0, play: false });
        }
    }
}

/// Most bark files kept decoded per folder.
const MAX_BARK_FILES: usize = 48;
/// Barks longer than this are not used (they would talk over the scene).
const MAX_BARK_MS: u64 = 8_000;

/// End time (`now_ms` clock) of the bark file playing now; 0 = none. One bark at a time.
static BARK_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

/// `Some(end_ms)` while one of the user's bark files is playing.
pub fn bark_playing_until(now_ms: u64) -> Option<u64> {
    let until = BARK_UNTIL_MS.load(Ordering::Acquire);
    (until > now_ms).then_some(until)
}

/// At one of an actor's scene voice beats: with chance `bark_mix`, plays the next decoded file of
/// that voice's `barks_<voice>` folder instead of the game's line. Returns how long it plays (ms), or `None`
/// to voice the game's line (entry off, no files, not decoded yet, the roll said no,
/// or another bark file is still playing).
pub fn try_bark(voice: Speaker, now_ms: u64) -> Option<u64> {
    if bark_playing_until(now_ms).is_some() {
        return None;
    }
    let cfg = config();
    if cfg.bark_mix <= 0.0 || cfg.volume <= 0.0 {
        return None;
    }
    if (next_rand() % 10_000) as f32 >= cfg.bark_mix * 10_000.0 {
        return None;
    }
    let e = Event::barks(voice);
    let path = next_file(e, &cfg)?;
    let clip = cached(&path);
    let Some(clip) = clip else {
        // Not decoded yet: decode now, the game's line plays this time.
        queue_load(LoadJob { path, gain: 0.0, channel: 0, play: false });
        return None;
    };
    let ms = clip.duration_ms();
    if ms > MAX_BARK_MS {
        return None;
    }
    push_voice(Voice::new(clip, cfg.volume, 0));
    BARK_UNTIL_MS.store(now_ms.saturating_add(ms), Ordering::Release);
    Some(ms)
}

/// Once a frame from the game loop: keeps the loops playing while their activity lasts, and
/// creates the default folders on the first call.
pub fn tick(now_ms: u64) {
    static NEXT_MS: AtomicU64 = AtomicU64::new(0);
    if now_ms < NEXT_MS.load(Ordering::Relaxed) {
        return;
    }
    NEXT_MS.store(now_ms + 250, Ordering::Relaxed);
    ensure_default_folders();
    let paused = crate::rva::is_game_paused();
    let on = crate::is_enabled() && !paused;
    let active = [
        on && crate::escort::is_floor_dancing().is_some(),
        on && crate::escort::is_pole_dancing().is_some(),
        on && crate::strip_club::is_lap_dancing_fast(),
    ];
    let cfg = config();
    for (i, &e) in LOOPS.iter().enumerate() {
        let ch = loop_channel(e);
        if !active[i] || cfg.music_volume <= 0.0 {
            if channel_busy(ch) {
                fade_channel(ch);
                tracing::info!("intimacy[sounds]: {} stopped", e.slot().key);
            }
            continue;
        }
        if channel_busy(ch) || CHANNEL_PENDING[ch as usize].load(Ordering::Acquire) {
            continue;
        }
        if let Some(path) = next_file(e, &cfg) {
            tracing::info!("intimacy[sounds]: {} -> {}", e.slot().key, path.display());
            CHANNEL_PENDING[ch as usize].store(true, Ordering::Release);
            queue_load(LoadJob { path, gain: cfg.music_volume, channel: ch, play: true });
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Clips, cache and the loader thread
// ---------------------------------------------------------------------------------------------

/// Decoded audio: interleaved stereo `f32` at [`RATE`].
struct Clip {
    samples: Vec<f32>,
}

impl Clip {
    fn frames(&self) -> usize {
        self.samples.len() / 2
    }

    fn duration_ms(&self) -> u64 {
        self.frames() as u64 * 1_000 / u64::from(RATE)
    }
}

/// Clips shorter than this stay decoded (barks, one-shots); longer ones (music) are decoded
/// each time.
const CACHE_MAX_CLIP_SECS: usize = 20;
/// Total decoded audio kept (samples; ~96 MB of `f32`).
const CACHE_MAX_SAMPLES: usize = 24_000_000;

struct CacheEntry {
    mtime: Option<SystemTime>,
    clip: Arc<Clip>,
}

static CACHE: Mutex<Option<HashMap<PathBuf, CacheEntry>>> = Mutex::new(None);

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn cached(path: &Path) -> Option<Arc<Clip>> {
    let g = CACHE.try_lock().ok()?;
    let e = g.as_ref()?.get(path)?;
    (e.mtime == mtime(path)).then(|| e.clip.clone())
}

fn cache_put(path: &Path, clip: &Arc<Clip>) {
    if clip.frames() > CACHE_MAX_CLIP_SECS * RATE as usize {
        return;
    }
    let Ok(mut g) = CACHE.lock() else { return };
    let map = g.get_or_insert_with(HashMap::new);
    let total: usize = map.values().map(|e| e.clip.samples.len()).sum();
    if total + clip.samples.len() > CACHE_MAX_SAMPLES {
        map.clear();
    }
    map.insert(path.to_owned(), CacheEntry { mtime: mtime(path), clip: clip.clone() });
}

struct LoadJob {
    path: PathBuf,
    gain: f32,
    /// 0 = one-shot; 1.. = a loop's channel.
    channel: u8,
    /// `false` = only decode into the cache.
    play: bool,
}

static LOADER: OnceLock<Mutex<Sender<LoadJob>>> = OnceLock::new();

fn queue_load(job: LoadJob) {
    let tx = LOADER.get_or_init(|| {
        let (tx, rx) = channel::<LoadJob>();
        if let Err(e) = std::thread::Builder::new().name("visf-sounds-load".into()).spawn(move || loader_thread(rx)) {
            tracing::warn!("intimacy[sounds]: could not start the loader thread: {e}");
        }
        Mutex::new(tx)
    });
    let ch = job.channel;
    let sent = tx.lock().is_ok_and(|t| t.send(job).is_ok());
    if !sent && ch != 0 {
        CHANNEL_PENDING[ch as usize].store(false, Ordering::Release);
    }
}

fn loader_thread(rx: Receiver<LoadJob>) {
    let decoder = mf::Decoder::new();
    if decoder.is_none() {
        tracing::warn!("intimacy[sounds]: Media Foundation is not available; [sounds] stays quiet");
    }
    while let Ok(job) = rx.recv() {
        let clip = match cached(&job.path) {
            Some(c) => Some(c),
            None => match decoder.as_ref().map(|d| d.decode(&job.path)) {
                Some(Ok(c)) if c.frames() > 0 => {
                    let c = Arc::new(c);
                    cache_put(&job.path, &c);
                    Some(c)
                }
                Some(Ok(_)) => {
                    tracing::warn!("intimacy[sounds]: {} decoded to nothing", job.path.display());
                    None
                }
                Some(Err(e)) => {
                    tracing::warn!("intimacy[sounds]: {}: {e}", job.path.display());
                    None
                }
                None => None,
            },
        };
        if job.play
            && let Some(c) = clip
        {
            push_voice(Voice::new(c, job.gain, job.channel));
        }
        if job.channel != 0 {
            CHANNEL_PENDING[job.channel as usize].store(false, Ordering::Release);
        }
    }
}

/// Linear resample of interleaved stereo from `from` Hz to [`RATE`].
fn resample_stereo(src: &[f32], from: u32) -> Vec<f32> {
    if from == RATE || from == 0 || src.len() < 4 {
        return src.to_vec();
    }
    let frames_in = src.len() / 2;
    let frames_out = (frames_in as u64 * u64::from(RATE) / u64::from(from)) as usize;
    let step = f64::from(from) / f64::from(RATE);
    let mut out = Vec::with_capacity(frames_out * 2);
    for i in 0..frames_out {
        let x = i as f64 * step;
        let i0 = (x as usize).min(frames_in - 1);
        let i1 = (i0 + 1).min(frames_in - 1);
        let t = (x - i0 as f64) as f32;
        for c in 0..2 {
            let a = src[i0 * 2 + c];
            let b = src[i1 * 2 + c];
            out.push(a + (b - a) * t);
        }
    }
    out
}

/// Interleaved `channels`-channel `f32` to interleaved stereo (mono doubled, extra channels dropped).
fn to_stereo(src: &[f32], channels: usize) -> Vec<f32> {
    match channels {
        0 => Vec::new(),
        1 => src.iter().flat_map(|&s| [s, s]).collect(),
        2 => src.to_vec(),
        n => src.chunks_exact(n).flat_map(|f| [f[0], f[1]]).collect(),
    }
}

#[cfg(windows)]
mod mf {
    //! Media Foundation source-reader decoding to `f32`, with every `mf*.dll` entry point looked
    //! up at run time.

    use std::path::Path;

    use windows::Win32::Media::MediaFoundation::{
        IMFAttributes, IMFMediaType, IMFSourceReader, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
        MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
        MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MF_VERSION, MFAudioFormat_Float, MFMediaType_Audio,
        MFSTARTUP_LITE,
    };
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::{HRESULT, HSTRING, Interface};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    use super::Clip;

    type StartupFn = unsafe extern "system" fn(u32, u32) -> HRESULT;
    type CreateMediaTypeFn = unsafe extern "system" fn(*mut *mut core::ffi::c_void) -> HRESULT;
    type CreateReaderFn =
        unsafe extern "system" fn(*const u16, *mut core::ffi::c_void, *mut *mut core::ffi::c_void) -> HRESULT;

    pub struct Decoder {
        create_media_type: CreateMediaTypeFn,
        create_reader: CreateReaderFn,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn proc(dll: &str, name: &[u8]) -> Option<usize> {
        let w = wide(dll);
        let h = unsafe { LoadLibraryW(w.as_ptr()) };
        if h.is_null() {
            return None;
        }
        unsafe { GetProcAddress(h, name.as_ptr()) }.map(|f| f as usize)
    }

    impl Decoder {
        /// Loads Media Foundation and starts it on this thread (`None` when it is missing).
        pub fn new() -> Option<Self> {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let startup: StartupFn = std::mem::transmute(proc("mfplat.dll", b"MFStartup\0")?);
                let create_media_type: CreateMediaTypeFn =
                    std::mem::transmute(proc("mfplat.dll", b"MFCreateMediaType\0")?);
                let create_reader: CreateReaderFn =
                    std::mem::transmute(proc("mfreadwrite.dll", b"MFCreateSourceReaderFromURL\0")?);
                let hr = startup(MF_VERSION, MFSTARTUP_LITE);
                if hr.is_err() {
                    tracing::warn!("intimacy[sounds]: MFStartup failed ({hr:?})");
                    return None;
                }
                Some(Self { create_media_type, create_reader })
            }
        }

        /// Decodes a whole `.wav` / `.mp3` to stereo `f32` at 44.1 kHz.
        pub fn decode(&self, path: &Path) -> Result<Clip, String> {
            unsafe {
                let url = HSTRING::from(path.as_os_str());
                let mut raw = std::ptr::null_mut();
                (self.create_reader)(url.as_ptr(), std::ptr::null_mut(), &mut raw)
                    .ok()
                    .map_err(|e| format!("cannot open ({e})"))?;
                let reader = IMFSourceReader::from_raw(raw);
                let audio = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
                let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
                reader.SetStreamSelection(audio, true).map_err(|e| format!("no audio stream ({e})"))?;

                let mut mt_raw = std::ptr::null_mut();
                (self.create_media_type)(&mut mt_raw).ok().map_err(|e| format!("MFCreateMediaType ({e})"))?;
                let mt = IMFMediaType::from_raw(mt_raw);
                let attrs: IMFAttributes = mt.cast().map_err(|e| e.to_string())?;
                attrs.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(|e| e.to_string())?;
                attrs.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float).map_err(|e| e.to_string())?;
                reader.SetCurrentMediaType(audio, None, &mt).map_err(|e| format!("cannot decode to PCM ({e})"))?;
                let cur = reader.GetCurrentMediaType(audio).map_err(|e| e.to_string())?;
                let rate = cur.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(super::RATE);
                let channels = cur.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2).max(1) as usize;

                let mut pcm: Vec<f32> = Vec::new();
                loop {
                    let mut flags = 0u32;
                    let mut sample = None;
                    reader
                        .ReadSample(audio, 0, None, Some(&mut flags), None, Some(&mut sample))
                        .map_err(|e| format!("read failed ({e})"))?;
                    if flags & (MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
                        return Err("stream error".into());
                    }
                    if let Some(s) = sample {
                        let buf = s.ConvertToContiguousBuffer().map_err(|e| e.to_string())?;
                        let mut p = std::ptr::null_mut();
                        let mut len = 0u32;
                        buf.Lock(&mut p, None, Some(&mut len)).map_err(|e| e.to_string())?;
                        if !p.is_null() {
                            let n = len as usize / 4;
                            pcm.extend_from_slice(std::slice::from_raw_parts(p as *const f32, n));
                        }
                        let _ = buf.Unlock();
                    }
                    if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                        break;
                    }
                    // Hard cap: 15 minutes of audio.
                    if pcm.len() > 15 * 60 * 48_000 * channels {
                        break;
                    }
                }
                let stereo = super::to_stereo(&pcm, channels);
                Ok(Clip { samples: super::resample_stereo(&stereo, rate) })
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Mixer
// ---------------------------------------------------------------------------------------------

/// Frames per device buffer (~23 ms) and buffers queued.
const BUF_FRAMES: usize = 1_024;
const BUF_COUNT: usize = 4;
const IDLE_CLOSE: Duration = Duration::from_secs(4);
const MAX_VOICES: usize = 12;
/// Fade-out when a loop's activity ends (per frame, ~0.25 s).
const FADE_STEP: f32 = 1.0 / (RATE as f32 * 0.25);
/// Fade-in at the start of a loop file (~0.05 s) to avoid clicks.
const FADE_IN_STEP: f32 = 1.0 / (RATE as f32 * 0.05);

struct Voice {
    clip: Arc<Clip>,
    pos: usize,
    gain: f32,
    channel: u8,
    level: f32,
    fading: bool,
}

impl Voice {
    fn new(clip: Arc<Clip>, gain: f32, channel: u8) -> Self {
        Self { clip, pos: 0, gain, channel, level: if channel == 0 { 1.0 } else { 0.0 }, fading: false }
    }
}

/// PengVIn (Linux): no Media Foundation and no `waveOut` mixer yet, so `[sounds]` stays quiet.
#[cfg(not(windows))]
mod mf {
    use std::path::Path;

    use super::Clip;

    pub struct Decoder;

    impl Decoder {
        pub fn new() -> Option<Self> {
            None
        }

        pub fn decode(&self, _path: &Path) -> Result<Clip, String> {
            Err("no decoder on this platform".into())
        }
    }
}

static VOICES: Mutex<Vec<Voice>> = Mutex::new(Vec::new());
static WAKE: Condvar = Condvar::new();
static THREAD_STARTED: AtomicBool = AtomicBool::new(false);
/// Loop channels with a voice playing (index = channel; 0 unused).
static CHANNEL_BUSY: [AtomicBool; 4] = [const { AtomicBool::new(false) }; 4];
/// Loop channels with a file being decoded.
static CHANNEL_PENDING: [AtomicBool; 4] = [const { AtomicBool::new(false) }; 4];

fn channel_busy(ch: u8) -> bool {
    CHANNEL_BUSY.get(ch as usize).is_some_and(|b| b.load(Ordering::Acquire))
}

fn push_voice(v: Voice) {
    if !THREAD_STARTED.swap(true, Ordering::AcqRel)
        && let Err(e) = std::thread::Builder::new().name("visf-sounds".into()).spawn(audio_thread)
    {
        tracing::warn!("intimacy[sounds]: could not start the audio thread: {e}");
        THREAD_STARTED.store(false, Ordering::Release);
        return;
    }
    let ch = v.channel;
    if let Ok(mut voices) = VOICES.lock() {
        if ch != 0 {
            // One file at a time per loop.
            voices.retain(|x| x.channel != ch);
        }
        if voices.len() < MAX_VOICES {
            voices.push(v);
            if ch != 0 {
                CHANNEL_BUSY[ch as usize].store(true, Ordering::Release);
            }
        }
    }
    WAKE.notify_one();
}

fn fade_channel(ch: u8) {
    if let Ok(mut voices) = VOICES.lock() {
        for v in voices.iter_mut().filter(|v| v.channel == ch) {
            v.fading = true;
        }
    }
}

fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 { x } else { x.signum() * (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh()) }
}

/// Mixes the voices into `out` (interleaved stereo `i16`), drops the finished ones and updates the
/// channel flags. Returns whether anything played.
fn mix(voices: &mut Vec<Voice>, out: &mut [i16]) -> bool {
    let frames = out.len() / 2;
    let mut acc = vec![0.0f32; frames * 2];
    let any = !voices.is_empty();
    for v in voices.iter_mut() {
        let total = v.clip.frames();
        let n = total.saturating_sub(v.pos).min(frames);
        for f in 0..n {
            if v.fading {
                v.level = (v.level - FADE_STEP).max(0.0);
            } else if v.level < 1.0 {
                v.level = (v.level + FADE_IN_STEP).min(1.0);
            }
            let g = v.gain * v.level;
            let s = (v.pos + f) * 2;
            acc[f * 2] += v.clip.samples[s] * g;
            acc[f * 2 + 1] += v.clip.samples[s + 1] * g;
        }
        v.pos += n;
    }
    voices.retain(|v| v.pos < v.clip.frames() && !(v.fading && v.level <= 0.0));
    for (ch, busy) in CHANNEL_BUSY.iter().enumerate().skip(1) {
        busy.store(voices.iter().any(|v| v.channel as usize == ch), Ordering::Release);
    }
    for (o, a) in out.iter_mut().zip(acc.iter()) {
        *o = (soft_clip(*a) * 32_767.0) as i16;
    }
    any
}

#[cfg(windows)]
fn audio_thread() {
    use windows_sys::Win32::Media::Audio::{
        CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE, waveOutClose,
        waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader, waveOutWrite,
    };

    #[repr(C, align(16))]
    struct Hdr(WAVEHDR);

    let hdr_size = std::mem::size_of::<WAVEHDR>() as u32;
    loop {
        {
            let Ok(mut v) = VOICES.lock() else { return };
            while v.is_empty() {
                v = match WAKE.wait(v) {
                    Ok(g) => g,
                    Err(_) => return,
                };
            }
        }
        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 4,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut dev: HWAVEOUT = std::ptr::null_mut();
        let rc = unsafe { waveOutOpen(&mut dev, WAVE_MAPPER, &fmt, 0, 0, CALLBACK_NULL) };
        if rc != 0 {
            tracing::warn!("intimacy[sounds]: waveOutOpen failed (MMRESULT {rc}); retrying");
            if let Ok(mut v) = VOICES.lock() {
                v.clear();
            }
            for b in &CHANNEL_BUSY {
                b.store(false, Ordering::Release);
            }
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        let mut bufs: Vec<Box<[i16; BUF_FRAMES * 2]>> = (0..BUF_COUNT).map(|_| Box::new([0i16; BUF_FRAMES * 2])).collect();
        let mut hdrs: Vec<Box<Hdr>> = bufs
            .iter_mut()
            .map(|b| {
                let mut h = Box::new(Hdr(WAVEHDR::default()));
                h.0.lpData = b.as_mut_ptr().cast();
                h.0.dwBufferLength = (BUF_FRAMES * 4) as u32;
                unsafe { waveOutPrepareHeader(dev, &mut h.0, hdr_size) };
                h
            })
            .collect();
        let mut queued = [false; BUF_COUNT];
        let mut last_sound = Instant::now();
        loop {
            let mut wrote = false;
            for i in 0..BUF_COUNT {
                let flags = unsafe { std::ptr::read_volatile(std::ptr::addr_of!(hdrs[i].0.dwFlags)) };
                if queued[i] && flags & WHDR_DONE == 0 {
                    continue;
                }
                let played = match VOICES.lock() {
                    Ok(mut v) => mix(&mut v, &mut bufs[i][..]),
                    Err(_) => false,
                };
                if played {
                    last_sound = Instant::now();
                }
                let rc = unsafe { waveOutWrite(dev, &mut hdrs[i].0, hdr_size) };
                queued[i] = rc == 0;
                wrote = true;
            }
            if last_sound.elapsed() >= IDLE_CLOSE && VOICES.lock().is_ok_and(|v| v.is_empty()) {
                break;
            }
            if !wrote {
                std::thread::sleep(Duration::from_millis(3));
            }
        }
        unsafe {
            waveOutReset(dev);
            for h in &mut hdrs {
                waveOutUnprepareHeader(dev, &mut h.0, hdr_size);
            }
            waveOutClose(dev);
        }
    }
}

#[cfg(not(windows))]
fn audio_thread() {}

static RNG: AtomicU32 = AtomicU32::new(0x2545_F491);

fn next_rand() -> u32 {
    let mut x = RNG.load(Ordering::Relaxed);
    if x == 0x2545_F491 {
        // Seed from the clock on first use so each session shuffles differently.
        x ^= SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos() | 1);
    }
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    RNG.store(x, Ordering::Relaxed);
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_section_parses_back_to_the_defaults() {
        let (c, problems) = parse_config(&default_ini_section());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(c, Config::default());
    }

    #[test]
    fn entries_can_be_emptied_or_changed_and_other_sections_are_ignored() {
        let (c, problems) = parse_config(
            "[sounds]\ntwerk =\nescort_accept = C:\\Music\\deal\nvolume = 9\nbogus = 1\n[other]\ntwerk = x\n",
        );
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(c.entries[Event::Twerk as usize], "");
        assert_eq!(c.entries[Event::EscortAccept as usize], "C:\\Music\\deal");
        assert_eq!(c.volume, 4.0, "clamped");
    }

    #[test]
    fn legacy_gender_keys_feed_lucia_and_jason_unless_the_new_key_was_changed() {
        let (c, problems) = parse_config(
            "[sounds]\nbarks_male = old_m\nbarks_female = old_f\nclimax_male = cm\nbarks_lucia = barks_lucia\nbarks_jason = mine\n",
        );
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(c.entries[Event::BarksLucia as usize], "old_f", "default new key: legacy wins");
        assert_eq!(c.entries[Event::BarksJason as usize], "mine", "changed new key wins");
        assert_eq!(c.entries[Event::ClimaxJason as usize], "cm");
        assert_eq!(c.entries[Event::BarksWoman as usize], "barks_woman", "NPC voices never take legacy files");
    }

    #[test]
    fn fire_by_key_knows_only_one_shots() {
        assert!(SLOTS.iter().any(|s| s.key == "lucia_emote" && s.kind == Kind::OneShot));
        assert!(!fire_by_key("twerk"));
        assert!(!fire_by_key("nope"));
    }

    #[test]
    fn events_line_up_with_slots() {
        assert_eq!(Event::EscortAccept.slot().key, "escort_accept");
        assert_eq!(Event::LuciaEmote.slot().key, "lucia_emote");
        assert_eq!(Event::Paid.slot().key, "paid");
        assert_eq!(Event::BarksLucia.slot().key, "barks_lucia");
        assert_eq!(Event::BarksMan.slot().key, "barks_man");
        assert_eq!(Event::ClimaxWoman.slot().key, "climax_woman");
        for (i, e) in EVENTS.iter().enumerate() {
            assert_eq!(*e as usize, i);
        }
        for v in Speaker::ALL {
            assert_eq!(Event::barks(v).slot().key, format!("barks_{}", v.key()));
            assert_eq!(Event::climax(v).slot().key, format!("climax_{}", v.key()));
        }
        assert_eq!(loop_channel(Event::Twerk), 1);
        assert_eq!(loop_channel(Event::LapDance), 3);
        assert_eq!(loop_channel(Event::Paid), 0);
    }

    #[test]
    fn bag_plays_everything_before_repeating() {
        let mut b = Bag { files: (0..5).map(|i| PathBuf::from(format!("{i}.wav"))).collect(), ..Bag::default() };
        let mut seen: Vec<PathBuf> = (0..5).filter_map(|_| b.pick()).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 5);
        let last = b.last;
        let next = b.pick();
        assert_ne!(next.map(|p| b.files.iter().position(|f| *f == p)), Some(last), "no back-to-back repeat");
    }

    #[test]
    fn entry_paths_resolve_relative_to_the_sounds_folder() {
        let base = Path::new("C:\\VISF\\sounds");
        assert_eq!(resolve_entry("", Some(base)), None);
        assert_eq!(resolve_entry("  ", Some(base)), None);
        assert_eq!(resolve_entry("twerk", Some(base)), Some(base.join("twerk")));
        assert_eq!(resolve_entry("D:\\Music", Some(base)), Some(PathBuf::from("D:\\Music")));
    }

    #[test]
    fn missing_or_empty_folders_report_why() {
        let dir = std::env::temp_dir().join(format!("visf-sounds-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(list_files(&dir), Err("not found".to_owned()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert_eq!(list_files(&dir), Err("has no .wav or .mp3 files".to_owned()));
        std::fs::write(dir.join("b.MP3"), "x").unwrap();
        std::fs::write(dir.join("a.wav"), "x").unwrap();
        assert_eq!(list_files(&dir).unwrap(), vec![dir.join("a.wav"), dir.join("b.MP3")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stereo_conversion_and_resample() {
        assert_eq!(to_stereo(&[0.5, -0.5], 1), vec![0.5, 0.5, -0.5, -0.5]);
        assert_eq!(to_stereo(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], 3), vec![1.0, 2.0, 4.0, 5.0]);
        let src: Vec<f32> = (0..48_000).flat_map(|i| [i as f32, i as f32]).collect();
        let out = resample_stereo(&src, 48_000);
        assert_eq!(out.len() / 2, 44_100);
        assert_eq!(resample_stereo(&src[..8], RATE), src[..8].to_vec());
    }

    #[test]
    fn mixer_fades_a_loop_out_and_frees_its_channel() {
        let clip = Arc::new(Clip { samples: vec![0.5; RATE as usize * 4] });
        let mut voices = vec![Voice::new(clip, 1.0, 1)];
        let mut out = vec![0i16; BUF_FRAMES * 2];
        assert!(mix(&mut voices, &mut out));
        assert!(CHANNEL_BUSY[1].load(Ordering::Acquire));
        voices[0].fading = true;
        for _ in 0..20 {
            mix(&mut voices, &mut out);
        }
        assert!(voices.is_empty());
        assert!(!CHANNEL_BUSY[1].load(Ordering::Acquire));
    }
}
