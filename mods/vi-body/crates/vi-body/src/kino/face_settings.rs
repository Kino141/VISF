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

use super::face_sculpt::{FEATURES, STEP_MAX};
use super::guard::guard;
use crate::sdk::{self, CValuesPush};

const GROUP: &str = "Body Studio Extras";
const CHARS: [CharacterSlot; 4] = [CharacterSlot::Lucia, CharacterSlot::Jason, CharacterSlot::Mandy, CharacterSlot::Vicky];
const N: usize = 12;
const _: () = assert!(FEATURES.len() == N, "add a row_fns! entry per feature");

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

/// `lucia.chin_length = 2` lines; unknown keys and out-of-range values are skipped.
pub(super) fn parse(text: &str) -> [[i32; N]; 4] {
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
        out[c][f] = v.clamp(-STEP_MAX, STEP_MAX);
    }
    out
}

pub(super) fn render(values: &[[i32; N]; 4]) -> String {
    let mut s = String::from("; Body Studio Extras face sliders (-5 .. +5). Written by vi_body.dll.\n");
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

/// Sets one slider (clamped to -5..+5) and saves the file when it changed.
pub fn set_value(slot: CharacterSlot, f: usize, v: i32) {
    if f >= N {
        return;
    }
    let v = v.clamp(-STEP_MAX, STEP_MAX);
    if let Ok(mut vals) = VALUES.lock() {
        let c = char_index(slot);
        if vals[c][f] == v {
            return;
        }
        vals[c][f] = v;
    }
    save();
}

fn get(f: usize) -> usize {
    let c = EDITING.load(Ordering::Relaxed);
    VALUES.lock().map(|v| (v[c][f] + STEP_MAX) as usize).unwrap_or(STEP_MAX as usize)
}

fn set(f: usize, idx: usize) {
    if REGISTERING.load(Ordering::Relaxed) {
        return;
    }
    let c = EDITING.load(Ordering::Relaxed).min(CHARS.len() - 1);
    set_value(CHARS[c], f, idx as i32 - STEP_MAX);
}

extern "C" fn values_steps(ctx: *mut c_void, push: CValuesPush) {
    for v in -STEP_MAX..=STEP_MAX {
        let s = if v == 0 { "0 (Default)".to_owned() } else { format!("{v:+}") };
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
            extern "C" fn $get() -> usize { guard("face row get", STEP_MAX as usize, || get($i)) }
            extern "C" fn $set(v: usize) { guard("face row set", (), || set($i, v)) }
        )*
        const ROW_FNS: [(extern "C" fn() -> usize, extern "C" fn(usize)); N] = [$(($get, $set)),*];
    };
}
row_fns!(
    g0 s0 0, g1 s1 1, g2 s2 2, g3 s3 3, g4 s4 4, g5 s5 5,
    g6 s6 6, g7 s7 7, g8 s8 8, g9 s9 9, g10 s10 10, g11 s11 11,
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

    #[test]
    fn ini_round_trips_and_ignores_junk() {
        let mut v = [[0; N]; 4];
        v[0][0] = 3;
        v[1][7] = -5;
        let text = render(&v);
        assert_eq!(parse(&text), v);
        let junk = parse("lucia.chin_length = 9\nnobody.chin_length = 1\nlucia.nose = 2\nvicky.ear_size=-2\n");
        assert_eq!(junk[0][0], STEP_MAX);
        assert_eq!(junk[3][6], -2);
    }

    #[test]
    fn rows_edit_the_picked_character() {
        set_editing(1);
        set(2, (STEP_MAX + 4) as usize);
        assert_eq!(values(CharacterSlot::Jason)[2], 4);
        assert_eq!(values(CharacterSlot::Lucia)[2], 0);
        assert_eq!(get(2), (STEP_MAX + 4) as usize);
        set(2, STEP_MAX as usize);
        set_editing(0);
    }
}
