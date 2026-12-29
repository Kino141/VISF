//! C-ABI bridge to `bbc_mods.dll` (Pause Menu > Mod Settings switch & dynamic label registration).

#![allow(dead_code)]

use std::ffi::{CString, c_char};
use std::sync::OnceLock;

#[cfg(windows)]
use windows_sys::Win32::{Foundation::HMODULE, System::LibraryLoader::{GetModuleHandleA, GetProcAddress}};
#[cfg(not(windows))] // KINOS: PengVIn (Linux): `bbc_mods.dll` is `bbc-mods/libbbc_mods.so`.
use pengvin_addon::win32::{GetModuleHandleA, GetProcAddress, HMODULE};

type SdkSetDynamicLabel = unsafe extern "C" fn(hash: u32, utf8_ptr: *const u8, utf8_len: usize);
type SdkRegisterSwitch = unsafe extern "C" fn(
    group: *const c_char,
    key: *const c_char,
    label: *const c_char,
    help: *const c_char,
    get: extern "C" fn() -> bool,
    set: extern "C" fn(bool),
);
type SdkLog = unsafe extern "C" fn(utf8_ptr: *const u8, utf8_len: usize);
/// `push(ctx, utf8_ptr, utf8_len)` adds one shown value.
pub type ValuesPush = extern "C" fn(ctx: *mut core::ffi::c_void, ptr: *const u8, len: usize);
pub type ValuesFn = extern "C" fn(ctx: *mut core::ffi::c_void, push: ValuesPush);
type SdkRegisterChoice = unsafe extern "C" fn(
    group: *const c_char,
    key: *const c_char,
    label: *const c_char,
    help: *const c_char,
    values: ValuesFn,
    get: extern "C" fn() -> usize,
    set: extern "C" fn(usize),
);

struct SdkTable {
    set_dynamic_label: SdkSetDynamicLabel,
    register_switch: SdkRegisterSwitch,
    log: Option<SdkLog>,
    register_choice: Option<SdkRegisterChoice>,
}

static SDK: OnceLock<SdkTable> = OnceLock::new();

pub fn init() -> bool {
    let hmod = unsafe { GetModuleHandleA(c"bbc_mods.dll".as_ptr() as *const u8) };
    if hmod.is_null() {
        return false;
    }
    unsafe fn sym<T>(hmod: HMODULE, name: &std::ffi::CStr) -> Option<T> {
        let p = unsafe { GetProcAddress(hmod, name.as_ptr() as *const u8) };
        p.map(|f| unsafe { core::mem::transmute_copy(&f) })
    }
    let (Some(set_dynamic_label), Some(register_switch)) = (unsafe {
        (
            sym::<SdkSetDynamicLabel>(hmod, c"bbc_sdk_set_dynamic_label"),
            sym::<SdkRegisterSwitch>(hmod, c"bbc_sdk_register_switch"),
        )
    }) else {
        return false;
    };
    let log = unsafe { sym::<SdkLog>(hmod, c"bbc_sdk_log") };
    let register_choice = unsafe { sym::<SdkRegisterChoice>(hmod, c"bbc_sdk_register_choice") };
    let _ = SDK.set(SdkTable {
        set_dynamic_label,
        register_switch,
        log,
        register_choice,
    });
    true
}

pub fn set_dynamic_label(hash: u32, text: Option<&str>) {
    let Some(sdk) = SDK.get() else {
        return;
    };
    match text {
        Some(s) => unsafe { (sdk.set_dynamic_label)(hash, s.as_ptr(), s.len()) },
        None => unsafe { (sdk.set_dynamic_label)(hash, std::ptr::null(), 0) },
    }
}

pub fn register_switch(
    group: &str,
    key: &str,
    label: &str,
    help: &str,
    get: extern "C" fn() -> bool,
    set: extern "C" fn(bool),
) {
    let Some(sdk) = SDK.get() else {
        return;
    };
    let (Ok(g), Ok(k), Ok(l), Ok(h)) = (
        CString::new(group),
        CString::new(key),
        CString::new(label),
        CString::new(help),
    ) else {
        return;
    };
    unsafe { (sdk.register_switch)(g.as_ptr(), k.as_ptr(), l.as_ptr(), h.as_ptr(), get, set) };
}

/// Registers a multi-value row; false when this `bbc_mods.dll` has no choice rows.
pub fn register_choice(
    group: &str,
    key: &str,
    label: &str,
    help: &str,
    values: ValuesFn,
    get: extern "C" fn() -> usize,
    set: extern "C" fn(usize),
) -> bool {
    let Some(f) = SDK.get().and_then(|s| s.register_choice) else {
        return false;
    };
    let (Ok(g), Ok(k), Ok(l), Ok(h)) = (
        CString::new(group),
        CString::new(key),
        CString::new(label),
        CString::new(help),
    ) else {
        return false;
    };
    unsafe { f(g.as_ptr(), k.as_ptr(), l.as_ptr(), h.as_ptr(), values, get, set) };
    true
}

pub fn bbc_log(msg: &str) {
    if let Some(sdk) = SDK.get() {
        if let Some(f) = sdk.log {
            unsafe { f(msg.as_ptr(), msg.len()) };
        }
    }
}

#[path = "../../ui_language.rs"]
pub(crate) mod language;
