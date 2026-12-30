//! A mod's own settings: `<mod>.ini` beside `mods.ini`, its own Mod Settings tab, and (PengVIn) its
//! own section of Settings > PengVIn > Mods.
//!
//! - The `.ini` is the mod's file: one `[section]`, a comment above each key saying what it does
//!   and its range. Saving the file applies it within a second, also while the game runs.
//! - Mod Settings rows show and change the same values; a change rewrites the `.ini` at once.
//! - First start (no `.ini` yet): the values come from `mods.ini` under each row's old key (where
//!   the setting lived while the feature was part of intimacy), else the defaults, and the `.ini`
//!   is written. The core also keeps a copy in `mods.ini` under those keys; the `.ini` wins.
//! - PengVIn keeps its own copy of the launcher rows and applies it at start, so on Linux edit the
//!   `.ini` while the game runs (or use the launcher) for a change to stick.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::SystemTime;

use crate::core::{self, Push};

pub enum Kind {
    /// 1 = on, 0 = off.
    Switch { default: bool },
    /// A whole number from `min` to `max` in `step`s.
    Slider { min: i32, max: i32, step: i32, suffix: &'static str, default: i32 },
    /// One of `words`, stored as its index.
    Choice { words: &'static [&'static str], default: usize },
}

pub struct Row {
    /// Key in the mod's `.ini`.
    pub key: &'static str,
    /// Key in `mods.ini` (Mod Settings' own store): the old intimacy key, so values carry over.
    pub mods_ini_key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: Kind,
}

pub struct Table {
    /// Mod Settings tab (and PengVIn label prefix).
    pub tab: &'static str,
    /// `witness.ini`.
    pub file: &'static str,
    /// `[witness]`.
    pub section: &'static str,
    /// First comment line of the file.
    pub title: &'static str,
    pub rows: &'static [Row],
}

/// Most rows a mod can have.
pub const MAX_ROWS: usize = 32;

static TABLE: OnceLock<&'static Table> = OnceLock::new();
#[allow(clippy::declare_interior_mutable_const)]
const ZERO: AtomicI32 = AtomicI32::new(0);
static VALUES: [AtomicI32; MAX_ROWS] = [ZERO; MAX_ROWS];
/// Registering or reloading: a value set now is not written back to the file.
static QUIET: AtomicBool = AtomicBool::new(true);
/// The file's modified time as last read or written by us.
static SEEN: Mutex<Option<SystemTime>> = Mutex::new(None);

impl Kind {
    fn default_value(&self) -> i32 {
        match *self {
            Kind::Switch { default } => i32::from(default),
            Kind::Slider { default, .. } => default,
            Kind::Choice { default, .. } => default as i32,
        }
    }

    /// `v` made valid for this row.
    pub fn normalize(&self, v: i32) -> i32 {
        match *self {
            Kind::Switch { .. } => i32::from(v != 0),
            Kind::Slider { min, max, step, .. } => {
                let v = v.clamp(min, max.max(min));
                let step = step.max(1);
                (min + ((v - min) + step / 2) / step * step).min(max.max(min))
            }
            Kind::Choice { words, .. } => v.clamp(0, words.len().saturating_sub(1) as i32),
        }
    }

    /// The value for an `.ini` word; `None` if it does not read.
    pub fn parse(&self, s: &str) -> Option<i32> {
        let s = s.trim();
        match *self {
            Kind::Switch { .. } => match s.to_ascii_lowercase().as_str() {
                "1" | "on" | "true" | "yes" => Some(1),
                "0" | "off" | "false" | "no" => Some(0),
                _ => None,
            },
            Kind::Slider { .. } => s.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v.round() as i32),
            Kind::Choice { words, .. } => words
                .iter()
                .position(|w| w.eq_ignore_ascii_case(s))
                .map(|i| i as i32)
                .or_else(|| s.parse::<i32>().ok()),
        }
        .map(|v| self.normalize(v))
    }

    fn word(&self, v: i32) -> String {
        match *self {
            Kind::Choice { words, .. } => words.get(v.max(0) as usize).copied().unwrap_or("").to_owned(),
            _ => v.to_string(),
        }
    }

    fn range_note(&self) -> String {
        match *self {
            Kind::Switch { default } => format!("1 = on, 0 = off; default {}", i32::from(default)),
            Kind::Slider { min, max, step, suffix, default } => {
                let unit = suffix.trim();
                let unit = if unit.is_empty() { String::new() } else { format!(" {unit}") };
                format!("{min} to {max}{unit}, steps of {step}; default {default}")
            }
            Kind::Choice { words, default } => format!("one of: {}; default {}", words.join(", "), words.get(default).copied().unwrap_or("")),
        }
    }
}

fn table() -> Option<&'static Table> {
    TABLE.get().copied()
}

/// The current value of row `i` (switch 0/1, slider number, choice index).
pub fn get(i: usize) -> i32 {
    VALUES.get(i).map_or(0, |v| v.load(Ordering::Relaxed))
}

/// Row `i` is a switch that is on.
pub fn on(i: usize) -> bool {
    get(i) != 0
}

/// Sets row `i` (normalized) and, unless loading, rewrites the `.ini`.
pub fn set(i: usize, v: i32) {
    let Some(t) = table() else { return };
    let Some(row) = t.rows.get(i) else { return };
    let v = row.kind.normalize(v);
    let old = VALUES[i].swap(v, Ordering::Relaxed);
    if old != v && !QUIET.load(Ordering::Acquire) {
        core::log(&format!("{} = {}", row.key, row.kind.word(v)));
        save();
    }
}

/// The mod's `.ini` path.
pub fn path() -> Option<PathBuf> {
    Some(core::config_dir()?.join(table()?.file))
}

fn text(t: &Table) -> String {
    let mut out = format!(
        "; {}\n; Read again when you save this file (within a second, also while the game runs).\n; Mod Settings > {} shows and changes the same values.\n\n[{}]\n",
        t.title, t.tab, t.section
    );
    for (i, row) in t.rows.iter().enumerate() {
        let help = if row.help.is_empty() { String::new() } else { format!(" {}", row.help) };
        out.push_str(&format!("; {}:{help} ({})\n{} = {}\n", row.label, row.kind.range_note(), row.key, row.kind.word(get(i))));
    }
    out
}

fn modified(p: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(p).ok()?.modified().ok()
}

/// Rewrites the `.ini` from the current values.
pub fn save() {
    let (Some(t), Some(p)) = (table(), path()) else { return };
    let tmp = p.with_extension("ini.tmp");
    let ok = std::fs::write(&tmp, text(t)).is_ok() && std::fs::rename(&tmp, &p).is_ok();
    if !ok {
        core::log(&format!("could not write {}", p.display()));
        return;
    }
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = modified(&p);
}

/// `key = value` pairs of `[section]` (and of lines before any section).
pub fn parse_ini<'a>(text: &'a str, section: &str) -> Vec<(&'a str, &'a str)> {
    let mut inside = true;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = name.trim().eq_ignore_ascii_case(section);
            continue;
        }
        if !inside {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let v = v.split(';').next().unwrap_or("").trim();
            out.push((k.trim(), v));
        }
    }
    out
}

/// Applies the `.ini`; returns whether it had every row.
fn load() -> bool {
    let (Some(t), Some(p)) = (table(), path()) else { return true };
    let Ok(text) = std::fs::read_to_string(&p) else { return false };
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = modified(&p);
    let pairs = parse_ini(&text, t.section);
    let mut complete = true;
    QUIET.store(true, Ordering::Release);
    for (i, row) in t.rows.iter().enumerate() {
        match pairs.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case(row.key)) {
            Some((_, v)) => match row.kind.parse(v) {
                Some(v) => {
                    if VALUES[i].swap(v, Ordering::Relaxed) != v {
                        core::log(&format!("{}: {} = {}", t.file, row.key, row.kind.word(v)));
                    }
                }
                None => core::log(&format!("{}: {} = {v:?} does not read; kept {}", t.file, row.key, row.kind.word(get(i)))),
            },
            None => complete = false,
        }
    }
    QUIET.store(false, Ordering::Release);
    complete
}

fn watch() {
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let Some(p) = path() else { continue };
            let now = modified(&p);
            let seen = *SEEN.lock().unwrap_or_else(|e| e.into_inner());
            if now.is_some() && now != seen {
                load();
            }
        }
    });
}

// ---- Mod Settings rows: one C callback per row index -------------------------------------------

extern "C" fn get_b<const I: usize>() -> bool {
    on(I)
}
extern "C" fn set_b<const I: usize>(v: bool) {
    set(I, i32::from(v));
}
extern "C" fn get_i<const I: usize>() -> i32 {
    get(I)
}
extern "C" fn set_i<const I: usize>(v: i32) {
    set(I, v);
}
extern "C" fn get_u<const I: usize>() -> usize {
    get(I).max(0) as usize
}
extern "C" fn set_u<const I: usize>(v: usize) {
    set(I, v.min(i32::MAX as usize) as i32);
}
extern "C" fn words<const I: usize>(ctx: *mut c_void, push: Push) {
    if let Some(Kind::Choice { words, .. }) = table().and_then(|t| t.rows.get(I)).map(|r| &r.kind) {
        for w in *words {
            push(ctx, w.as_ptr(), w.len());
        }
    }
}

type Fns = (extern "C" fn() -> bool, extern "C" fn(bool), extern "C" fn() -> i32, extern "C" fn(i32), extern "C" fn() -> usize, extern "C" fn(usize), core::Values);

macro_rules! fns {
    ($($i:literal)*) => {
        [$((get_b::<$i>, set_b::<$i>, get_i::<$i>, set_i::<$i>, get_u::<$i>, set_u::<$i>, words::<$i> as core::Values)),*]
    };
}

static FNS: [Fns; MAX_ROWS] = fns!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31);

/// Sets the defaults, registers every row in Mod Settings (the core applies its `mods.ini` copy),
/// then applies the mod's `.ini`, writing it if it is missing or lacks a row, and watches it.
/// Call once from the mod's init.
pub fn install(t: &'static Table) {
    assert!(t.rows.len() <= MAX_ROWS, "too many rows");
    if TABLE.set(t).is_err() {
        return;
    }
    QUIET.store(true, Ordering::Release);
    for (i, row) in t.rows.iter().enumerate() {
        VALUES[i].store(row.kind.default_value(), Ordering::Relaxed);
    }
    for (i, row) in t.rows.iter().enumerate() {
        let (gb, sb, gi, si, gu, su, w) = FNS[i];
        match row.kind {
            Kind::Switch { .. } => core::register_switch(t.tab, row.mods_ini_key, row.label, row.help, gb, sb),
            Kind::Slider { min, max, step, suffix, .. } => {
                core::register_slider(t.tab, row.mods_ini_key, row.label, row.help, min, max, step, suffix, gi, si)
            }
            Kind::Choice { .. } => core::register_choice(t.tab, row.mods_ini_key, row.label, row.help, w, gu, su),
        }
    }
    let complete = load();
    QUIET.store(false, Ordering::Release);
    match path() {
        Some(p) if !complete => {
            save();
            core::log(&format!("wrote {}", p.display()));
        }
        Some(p) => core::log(&format!("settings from {}", p.display())),
        None => core::log("no config folder from the core (bbc_sdk_config_dir_v1): settings are in mods.ini only"),
    }
    watch();
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLIDER: Kind = Kind::Slider { min: 500, max: 30_000, step: 250, suffix: " ms", default: 4_000 };

    #[test]
    fn sliders_clamp_and_snap_to_their_steps() {
        assert_eq!(SLIDER.normalize(4_100), 4_000);
        assert_eq!(SLIDER.normalize(4_130), 4_250);
        assert_eq!(SLIDER.normalize(10), 500);
        assert_eq!(SLIDER.normalize(99_999), 30_000);
        assert_eq!(SLIDER.parse(" 4000.4 "), Some(4_000));
        assert_eq!(SLIDER.parse("lots"), None);
    }

    #[test]
    fn switches_and_choices_read_words() {
        let sw = Kind::Switch { default: true };
        assert_eq!(sw.parse("Off"), Some(0));
        assert_eq!(sw.parse("1"), Some(1));
        assert_eq!(sw.parse("maybe"), None);
        let ch = Kind::Choice { words: &["drip", "spray"], default: 0 };
        assert_eq!(ch.parse("SPRAY"), Some(1));
        assert_eq!(ch.parse("7"), Some(1));
        assert_eq!(ch.word(0), "drip");
    }

    #[test]
    fn ini_reads_only_its_section_and_drops_comments() {
        let text = "; top\nfree = 1\n[other]\nradius = 99\n[Witness]\nradius = 18 ; metres\n# no\nlook_ms=4000\n";
        assert_eq!(parse_ini(text, "witness"), vec![("free", "1"), ("radius", "18"), ("look_ms", "4000")]);
    }
}
