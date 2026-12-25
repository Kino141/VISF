//! "Body Studio Extras" Mod Settings rows. The host saves each value in mods.ini and replays it
//! at registration, so the atomics below are the whole store.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use body_core::CharacterSlot;

use crate::sdk::{self, CValuesPush};

const GROUP: &str = "Body Studio Extras";

/// Height choices: 85% .. 115% in 1% steps.
pub const HEIGHT_MIN_PCT: usize = 85;
pub const HEIGHT_MAX_PCT: usize = 115;
const HEIGHT_DEFAULT_IDX: usize = 100 - HEIGHT_MIN_PCT;

static HEIGHT_IDX: [AtomicUsize; 4] = [
    AtomicUsize::new(HEIGHT_DEFAULT_IDX),
    AtomicUsize::new(HEIGHT_DEFAULT_IDX),
    AtomicUsize::new(HEIGHT_DEFAULT_IDX),
    AtomicUsize::new(HEIGHT_DEFAULT_IDX),
];
static LOG_HEAD_BONES: AtomicBool = AtomicBool::new(true);

fn slot_index(slot: CharacterSlot) -> usize {
    match slot {
        CharacterSlot::Mandy => 0,
        CharacterSlot::Vicky => 1,
        CharacterSlot::Lucia => 2,
        CharacterSlot::Jason => 3,
    }
}

/// Height multiplier for a character (1.0 = game default).
pub fn height_scale(slot: CharacterSlot) -> f32 {
    let idx = HEIGHT_IDX[slot_index(slot)].load(Ordering::Relaxed).min(HEIGHT_MAX_PCT - HEIGHT_MIN_PCT);
    (HEIGHT_MIN_PCT + idx) as f32 / 100.0
}

pub fn log_head_bones() -> bool {
    LOG_HEAD_BONES.load(Ordering::Relaxed)
}

extern "C" fn values_height(ctx: *mut c_void, push: CValuesPush) {
    for pct in HEIGHT_MIN_PCT..=HEIGHT_MAX_PCT {
        let s = if pct == 100 { "100% (Default)".to_owned() } else { format!("{pct}%") };
        push(ctx, s.as_ptr(), s.len());
    }
}

macro_rules! height_row {
    ($get:ident, $set:ident, $i:expr) => {
        extern "C" fn $get() -> usize {
            HEIGHT_IDX[$i].load(Ordering::Relaxed)
        }
        extern "C" fn $set(v: usize) {
            HEIGHT_IDX[$i].store(v.min(HEIGHT_MAX_PCT - HEIGHT_MIN_PCT), Ordering::Relaxed);
        }
    };
}
height_row!(get_mandy, set_mandy, 0);
height_row!(get_vicky, set_vicky, 1);
height_row!(get_lucia, set_lucia, 2);
height_row!(get_jason, set_jason, 3);

extern "C" fn get_log() -> bool {
    LOG_HEAD_BONES.load(Ordering::Relaxed)
}
extern "C" fn set_log(v: bool) {
    LOG_HEAD_BONES.store(v, Ordering::Relaxed);
}

pub fn register() {
    if !sdk::has_mod_settings_sdk() {
        return;
    }
    let help = "Scales the whole body; feet stay on the ground. Collision and camera keep the game's size.";
    sdk::register_choice(GROUP, "vi_body_extras.height_lucia", "Lucia Height", help, values_height, get_lucia, set_lucia);
    sdk::register_choice(GROUP, "vi_body_extras.height_jason", "Jason Height", help, values_height, get_jason, set_jason);
    sdk::register_choice(GROUP, "vi_body_extras.height_mandy", "Mandy Height", help, values_height, get_mandy, set_mandy);
    sdk::register_choice(GROUP, "vi_body_extras.height_vicky", "Vicky Height", help, values_height, get_vicky, set_vicky);
    sdk::register_switch(
        GROUP,
        "vi_body_extras.log_head_bones",
        "Log Head Bones (testing)",
        "Writes each character's head and face bone names to logs\\vi-body.log once, for the upcoming face sliders.",
        get_log,
        set_log,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_choices_cover_the_range_and_default_to_100() {
        assert_eq!(height_scale(CharacterSlot::Lucia), 1.0);
        set_jason(HEIGHT_MAX_PCT - HEIGHT_MIN_PCT);
        assert!((height_scale(CharacterSlot::Jason) - 1.15).abs() < 1e-6);
        set_jason(999);
        assert!((height_scale(CharacterSlot::Jason) - 1.15).abs() < 1e-6);
        set_jason(0);
        assert!((height_scale(CharacterSlot::Jason) - 0.85).abs() < 1e-6);
        set_jason(HEIGHT_DEFAULT_IDX);
    }
}
