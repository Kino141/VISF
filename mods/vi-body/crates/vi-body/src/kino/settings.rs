//! "Body Studio Extras" Mod Settings switches. The host saves each value in mods.ini and replays
//! it at registration, so the atomics below are the whole store. (The face rows are in
//! `face_settings.rs`.)

use std::sync::atomic::{AtomicBool, Ordering};

use crate::sdk;

const GROUP: &str = "Body Studio Extras";

// Off by default: a dump is ~600 lines written on the script tick each time a skeleton is rebuilt,
// enough to hitch the game.
static LOG_HEAD_BONES: AtomicBool = AtomicBool::new(false);

pub fn log_head_bones() -> bool {
    LOG_HEAD_BONES.load(Ordering::Relaxed)
}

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
    sdk::register_switch(
        GROUP,
        "vi_body_extras.log_head_bones",
        "Log Head Bones (testing)",
        "Writes each character's head and face bone names to logs\\vi-body.log once.",
        get_log,
        set_log,
    );
}
