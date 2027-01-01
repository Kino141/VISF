//! Face slider values for Lucia / Jason / Mandy / Vicky.
//!
//! Mod Settings rows edit the character picked in "Face: Editing"; every row reads and writes that
//! character's value. Values are kept in `mods/body_studio/kino_face.ini` (not the host's mods.ini,
//! which stores one value per row): the host's start-up replay of saved row values is ignored.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use body_core::CharacterSlot;

use super::face_sculpt::{FEATURES, PCT_MAX, PCT_STEP};
use super::guard::guard;
use crate::sdk::{self, CValuesPush};

const GROUP: &str = "Body Studio Extras";
const CHARS: [CharacterSlot; 4] = [CharacterSlot::Lucia, CharacterSlot::Jason, CharacterSlot::Mandy, CharacterSlot::Vicky];
const N: usize = FEATURES.len();
/// Marks a file written in percent; files without it hold the old -5 .. +5 steps (x 20).
const PCT_MARK: &str = "; values: percent";

static VALUES: Mutex<[[i32; N]; 4]> = Mutex::new([[0; N]; 4]);
static EDITING: AtomicUsize = AtomicUsize::new(0);
static REGISTERING: AtomicBool = AtomicBool::new(false);

fn char_index(slot: CharacterSlot) -> usize {
    CHARS.iter().position(|&c| c == slot).unwrap_or(0)
}

/// Slider values of a character, in `FEATURES` order.
pub fn values(slot: CharacterSlot) -> Vec<i32> {
    VALUES.lock().map(|v| v[char_index(slot)].to_vec()).unwrap_or_default()
}

fn file() -> PathBuf {
    crate::state::store_root().join("kino_face.ini")
}

/// `lucia.chin_length = 40` lines (percent); unknown keys are skipped, values clamped. A file
/// from before the percent sliders (no `PCT_MARK` line) holds -5 .. +5 steps: +5 is now 100 %.
pub(super) fn parse(text: &str) -> [[i32; N]; 4] {
    let mult = if text.lines().any(|l| l.trim() == PCT_MARK) { 1 } else { 20 };
    let mut out = [[0; N]; 4];
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let Some((who, key)) = k.trim().split_once('.') else { continue };
        let (Some(c), Some(f), Ok(v)) = (
            CHARS.iter().position(|c| c.id() == who),
            FEATURES.iter().position(|f| f.key == key),
            v.trim().parse::<i32>(),
        ) else {
            continue;
        };
        out[c][f] = (v.saturating_mul(mult)).clamp(-PCT_MAX, PCT_MAX);
    }
    out
}

pub(super) fn render(values: &[[i32; N]; 4]) -> String {
    let mut s = format!("; Body Studio Extras face sliders (-{PCT_MAX} .. +{PCT_MAX} %). Written by vi_body.dll.\n{PCT_MARK}\n");
    for (c, row) in CHARS.iter().zip(values) {
        for (f, &v) in FEATURES.iter().zip(row) {
            if v != 0 {
                s.push_str(&format!("{}.{} = {v}\n", c.id(), f.key));
            }
        }
    }
    s
}

fn load() {
    if let Ok(text) = std::fs::read_to_string(file())
        && let Ok(mut v) = VALUES.lock()
    {
        *v = parse(&text);
    }
}

fn save() {
    if cfg!(test) {
        return;
    }
    let Ok(v) = VALUES.lock() else { return };
    if let Err(e) = std::fs::write(file(), render(&v)) {
        tracing::warn!("vi_body [kino face]: could not save {}: {e}", file().display());
    }
}

/// One slider of a character (`f` in `FEATURES` order).
pub fn value(slot: CharacterSlot, f: usize) -> i32 {
    VALUES.lock().ok().and_then(|v| v[char_index(slot)].get(f).copied()).unwrap_or(0)
}

/// Sets one slider (percent, clamped to +-PCT_MAX) and saves the file when it changed.
pub fn set_value(slot: CharacterSlot, f: usize, v: i32) {
    if f >= N {
        return;
    }
    let v = v.clamp(-PCT_MAX, PCT_MAX);
    if let Ok(mut vals) = VALUES.lock() {
        let c = char_index(slot);
        if vals[c][f] == v {
            return;
        }
        vals[c][f] = v;
    }
    save();
}

/// Mod Settings tick of a percent value (ticks run -PCT_MAX .. +PCT_MAX in PCT_STEP).
fn to_idx(pct: i32) -> usize {
    ((pct.clamp(-PCT_MAX, PCT_MAX) + PCT_MAX + PCT_STEP / 2) / PCT_STEP) as usize
}
fn from_idx(idx: usize) -> i32 {
    (idx as i32 * PCT_STEP - PCT_MAX).clamp(-PCT_MAX, PCT_MAX)
}
const ZERO_IDX: usize = (PCT_MAX / PCT_STEP) as usize;

fn get(f: usize) -> usize {
    let c = EDITING.load(Ordering::Relaxed);
    VALUES.lock().map(|v| to_idx(v[c][f])).unwrap_or(ZERO_IDX)
}

fn set(f: usize, idx: usize) {
    if REGISTERING.load(Ordering::Relaxed) {
        return;
    }
    let c = EDITING.load(Ordering::Relaxed).min(CHARS.len() - 1);
    set_value(CHARS[c], f, from_idx(idx));
}

extern "C" fn values_steps(ctx: *mut c_void, push: CValuesPush) {
    for v in (-PCT_MAX..=PCT_MAX).step_by(PCT_STEP as usize) {
        let s = if v == 0 { "0% (Default)".to_owned() } else { format!("{v:+}%") };
        push(ctx, s.as_ptr(), s.len());
    }
}

extern "C" fn values_chars(ctx: *mut c_void, push: CValuesPush) {
    for c in CHARS {
        let s = c.display_name();
        push(ctx, s.as_ptr(), s.len());
    }
}
extern "C" fn get_editing() -> usize {
    EDITING.load(Ordering::Relaxed)
}
extern "C" fn set_editing(v: usize) {
    EDITING.store(v.min(CHARS.len() - 1), Ordering::Relaxed);
}

macro_rules! row_fns {
    ($($get:ident $set:ident $i:literal),* $(,)?) => {
        $(
            extern "C" fn $get() -> usize { guard("face row get", ZERO_IDX, || get($i)) }
            extern "C" fn $set(v: usize) { guard("face row set", (), || set($i, v)) }
        )*
        const ROW_FNS: [(extern "C" fn() -> usize, extern "C" fn(usize)); N] = [$(($get, $set)),*];
    };
}
row_fns!(
    g0 s0 0, g1 s1 1, g2 s2 2, g3 s3 3, g4 s4 4, g5 s5 5, g6 s6 6, g7 s7 7,
    g8 s8 8, g9 s9 9, g10 s10 10, g11 s11 11, g12 s12 12, g13 s13 13, g14 s14 14, g15 s15 15,
    g16 s16 16, g17 s17 17, g18 s18 18, g19 s19 19, g20 s20 20, g21 s21 21, g22 s22 22, g23 s23 23,
    g24 s24 24, g25 s25 25, g26 s26 26, g27 s27 27, g28 s28 28, g29 s29 29, g30 s30 30, g31 s31 31,
    g32 s32 32, g33 s33 33, g34 s34 34, g35 s35 35, g36 s36 36, g37 s37 37, g38 s38 38, g39 s39 39,
    g40 s40 40, g41 s41 41, g42 s42 42, g43 s43 43, g44 s44 44, g45 s45 45, g46 s46 46, g47 s47 47,
);

/// Keys for the host's row registry: built once and leaked (rows live for the whole session).
fn row_key(f: usize) -> &'static str {
    Box::leak(format!("vi_body_extras.face_{}", FEATURES[f].key).into_boxed_str())
}

pub fn register() {
    load();
    if !sdk::has_mod_settings_sdk() {
        return;
    }
    REGISTERING.store(true, Ordering::Relaxed);
    sdk::register_choice(
        GROUP,
        "vi_body_extras.face_editing",
        "Face: Editing",
        "Which character the face rows below change. Each character keeps their own values.",
        values_chars,
        get_editing,
        set_editing,
    );
    for (f, (g, s)) in ROW_FNS.iter().enumerate() {
        sdk::register_choice(GROUP, row_key(f), FEATURES[f].label, FEATURES[f].help, values_steps, *g, *s);
    }
    REGISTERING.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(k: &str) -> usize {
        FEATURES.iter().position(|f| f.key == k).unwrap()
    }

    #[test]
    fn ini_round_trips_and_clamps() {
        let mut v = [[0; N]; 4];
        v[0][0] = 35;
        v[1][7] = -PCT_MAX;
        let text = render(&v);
        assert_eq!(parse(&text), v);
        let junk = parse(&format!("{PCT_MARK}\nlucia.chin_length = 900\nnobody.chin_length = 1\nlucia.nose = 2\nvicky.ear_size=-40\n"));
        assert_eq!(junk[0][key("chin_length")], PCT_MAX);
        assert_eq!(junk[3][key("ear_size")], -40);
    }

    #[test]
    fn old_step_files_become_percent() {
        let old = parse("; Body Studio Extras face sliders (-5 .. +5). Written by vi_body.dll.\nlucia.chin_length = 5\njason.ear_angle = -2\n");
        assert_eq!(old[0][key("chin_length")], 100);
        assert_eq!(old[1][key("ear_angle")], -40);
    }

    #[test]
    fn ticks_map_to_percent() {
        assert_eq!(from_idx(ZERO_IDX), 0);
        assert_eq!(from_idx(0), -PCT_MAX);
        assert_eq!(to_idx(PCT_MAX), (2 * PCT_MAX / PCT_STEP) as usize);
        assert_eq!(to_idx(12), to_idx(10));
        assert_eq!(N, ROW_FNS.len());
    }

    #[test]
    fn rows_edit_the_picked_character() {
        set_editing(1);
        set(2, to_idx(40));
        assert_eq!(values(CharacterSlot::Jason)[2], 40);
        assert_eq!(values(CharacterSlot::Lucia)[2], 0);
        assert_eq!(get(2), to_idx(40));
        set(2, ZERO_IDX);
        set_editing(0);
    }
}
