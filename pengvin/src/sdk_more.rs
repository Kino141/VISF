//! The rest of the `bbc_sdk_*` / `visf_*` C SDK that the Windows `bbc_mods.dll` exports
//! (`payload/src/lib.rs`), so the Linux builds of the separate mods (VI-Body, Car Wardrobe,
//! ragdoll, ...) find every entry they look up. Same bodies as on Windows; only
//! `bbc_sdk_hook_enabled_v1` differs (BBCVIHook does not exist on PengVIn).
//! (Kino141 fork addition.)

use std::ffi::{CStr, c_char};

fn leak_cstr(p: *const c_char) -> Option<&'static str> {
    if p.is_null() {
        return None;
    }
    let s = unsafe { CStr::from_ptr(p) }.to_str().ok()?;
    Some(Box::leak(s.to_owned().into_boxed_str()))
}

fn addon_str<'a>(p: *const u8, len: usize) -> Option<&'a str> {
    (!p.is_null())
        .then(|| unsafe { std::slice::from_raw_parts(p, len) })
        .and_then(|b| std::str::from_utf8(b).ok())
}

/// BBCVIHook (Luau scripts, Windows plugin DLLs) has no PengVIn build: always off.
#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_hook_enabled_v1() -> bool {
    false
}

#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_renderer_v1(cb: Option<intimacy::bbc_video::Frame>) -> i32 {
    intimacy::bbc_video::connect(cb) as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_map_events_v1(f: Option<extern "C" fn(u32, u32) -> i32>) -> i32 {
    intimacy::map_events(f) as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_stream_v1(callback: Option<intimacy::texture_stream::Lookup>) -> i32 {
    intimacy::connect_textures(callback) as i32
}

/// # Safety
/// `rows` points at `count` rows (see `intimacy::bbc_pose::update`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bbc_sdk_pose_v1(
    op: u32,
    ped: usize,
    owner: u64,
    channel: u32,
    rows: *const intimacy::bbc_pose::Row,
    count: u32,
) -> i32 {
    unsafe { intimacy::bbc_pose::update(op, ped, owner, channel, rows, count) }
}

#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_pose_pass_v1(
    listener: Option<intimacy::pose_event::Listener>,
) -> Option<intimacy::pose_event::Evaluate> {
    intimacy::pose_event::register(listener)
}

/// # Safety
/// As `intimacy::sdk_notice`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bbc_sdk_notice_v1(op: u32, token: u32, data: *const u8) -> i32 {
    unsafe { intimacy::sdk_notice(op, token, data) }
}

#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_pause_v1(op: u32, slot: u32, generation: u32) -> i32 {
    bbc_mods::pause_entries::pause_request(op, slot, generation)
}

#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_tile_v1(op: u32, id: u32, icon: u64) -> i32 {
    intimacy::client_tile(op, id, icon)
}

#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_phone_v1(op: u32, arg: u32) -> i32 {
    intimacy::phone_request(op, arg)
}

#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_frame_release_v1(f: Option<bbc_mods::frame::ReleaseFn>) -> bool {
    bbc_mods::frame::ready() && f.is_some_and(bbc_mods::frame::register_release)
}

#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_script_frame_v1(f: Option<bbc_mods::frame::Callback>) -> i32 {
    if !bbc_mods::frame::ready() {
        return -2;
    }
    if f.is_some_and(bbc_mods::frame::subscribe) { 0 } else { -1 }
}

#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_ui_language() -> u8 {
    bbc_mods::lang::mode()
}

/// # Safety
/// As on Windows: `input` readable for `len` bytes, a non-null `output` writable for `capacity`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bbc_sdk_translate_utf8(
    input: *const u8,
    len: usize,
    output: *mut u8,
    capacity: usize,
) -> usize {
    if input.is_null() || len == 0 || len > isize::MAX as usize { // KINOS: no language gate, names are swapped in every language
        return 0;
    }
    let Ok(original) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(input, len) }) else {
        return 0;
    };
    let text = bbc_mods::lang::tr(original);
    if text == original {
        return 0;
    }
    if !output.is_null() && text.len() <= capacity {
        unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), output, text.len()) };
    }
    text.len()
}

/// # Safety
/// Strings are NUL-terminated; the callbacks live as long as the process.
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bbc_sdk_register_slider(
    group: *const c_char,
    key: *const c_char,
    label: *const c_char,
    help: *const c_char,
    min: i32,
    max: i32,
    step: i32,
    suffix: *const c_char,
    has_legacy_on: bool,
    legacy_on: i32,
    get: extern "C" fn() -> i32,
    set: extern "C" fn(i32),
) {
    let (Some(group), Some(key), Some(label), Some(help), Some(suffix)) =
        (leak_cstr(group), leak_cstr(key), leak_cstr(label), leak_cstr(help), leak_cstr(suffix))
    else {
        return;
    };
    let legacy_on = has_legacy_on.then_some(legacy_on);
    bbc_mods::switches::register_c_slider(group, key, label, help, min, max, step, suffix, legacy_on, get, set);
}

// VISF add-on services (`ragdoll`), see `intimacy/src/addon_api.rs`.

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_lt_held_v1() -> bool {
    intimacy::addon_api::lt_held()
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_lt_ped_v1(reach_m: f32) -> usize {
    intimacy::addon_api::lt_ped(reach_m)
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_y_prompt_v1(label: *const u8, len: usize) -> bool {
    intimacy::addon_api::y_prompt(addon_str(label, len))
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_y_pressed_v1() -> bool {
    intimacy::addon_api::y_pressed()
}

/// # Safety
/// `buf` is null or writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_why_not_v1(buf: *mut u8, cap: usize) -> usize {
    if buf.is_null() {
        return 0;
    }
    intimacy::addon_api::why_not(unsafe { std::slice::from_raw_parts_mut(buf, cap) })
}

/// # Safety
/// `out` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_ped_ref_v1(ped: usize, out: *mut [u64; 2]) -> bool {
    match intimacy::addon_api::ped_ref(ped) {
        Some(r) if !out.is_null() => {
            unsafe { *out = r.0 };
            true
        }
        _ => false,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_toast_v1(title: *const u8, tlen: usize, body: *const u8, blen: usize, secs: f32) {
    if let (Some(t), Some(b)) = (addon_str(title, tlen), addon_str(body, blen)) {
        intimacy::addon_api::toast(t, b, secs)
    }
}

include!("../../payload/src/addon_world.rs");

/// Synchronous component handoff from Body Studio (VI-Body).
#[unsafe(no_mangle)]
pub extern "C" fn visf_contact_drawable_v1(handler: usize, category: u32, item: u32, drawable: usize) {
    intimacy::receive_drawable(handler, category, item, drawable);
}
