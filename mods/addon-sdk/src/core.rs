//! The BBC Mods core (`bbc_mods.dll` / `bbc-mods/libbbc_mods.so`) and its `bbc_sdk_*` exports.

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::sync::OnceLock;

#[cfg(not(windows))]
use pengvin_addon::win32::{GetModuleHandleA, GetProcAddress};
#[cfg(windows)]
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

/// The core's module handle (as `usize`; 0 = not loaded).
fn module() -> usize {
    static M: OnceLock<usize> = OnceLock::new();
    *M.get_or_init(|| unsafe { GetModuleHandleA(c"bbc_mods.dll".as_ptr().cast()) as usize })
}

/// The address of the core's export `name`, if it has one.
pub fn sym(name: &CStr) -> Option<*const c_void> {
    let m = module();
    if m == 0 {
        return None;
    }
    unsafe { GetProcAddress(m as _, name.as_ptr().cast()) }.map(|f| f as *const c_void)
}

/// Looks up `$name` once and casts it to `$ty`; `None` if the core lacks it.
#[macro_export]
macro_rules! core_fn {
    ($name:literal, $ty:ty) => {{
        static F: ::std::sync::OnceLock<Option<usize>> = ::std::sync::OnceLock::new();
        F.get_or_init(|| $crate::core::sym(unsafe { ::std::ffi::CStr::from_bytes_with_nul_unchecked(concat!($name, "\0").as_bytes()) }).map(|p| p as usize))
            .map(|p| unsafe { ::std::mem::transmute::<usize, $ty>(p) })
    }};
}

pub type Push = extern "C" fn(*mut c_void, *const u8, usize);
pub type Values = extern "C" fn(*mut c_void, Push);
pub type Frame = extern "C" fn();

/// The core is loaded and has the base SDK.
pub fn present() -> bool {
    module() != 0 && sym(c"bbc_sdk_register_switch").is_some()
}

static NAME: OnceLock<&'static str> = OnceLock::new();

/// Sets the prefix of this mod's log lines (once, from its init).
pub fn set_name(name: &'static str) {
    let _ = NAME.set(name);
}

/// A line in the core's log (`bbc-mods.log` / PengVIn's VISF log), as `<mod>: msg`.
pub fn log(msg: &str) {
    if let Some(f) = core_fn!("bbc_sdk_log", unsafe extern "C" fn(*const u8, usize)) {
        let line = format!("{}: {msg}", NAME.get().copied().unwrap_or("addon"));
        unsafe { f(line.as_ptr(), line.len()) };
    }
}

fn leak(s: &str) -> *const c_char {
    CString::new(s).unwrap_or_default().into_raw()
}

pub fn register_switch(group: &str, key: &str, label: &str, help: &str, get: extern "C" fn() -> bool, set: extern "C" fn(bool)) {
    type F = unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, *const c_char, extern "C" fn() -> bool, extern "C" fn(bool));
    if let Some(f) = core_fn!("bbc_sdk_register_switch", F) {
        unsafe { f(leak(group), leak(key), leak(label), leak(help), get, set) };
    }
}

pub fn register_choice(group: &str, key: &str, label: &str, help: &str, values: Values, get: extern "C" fn() -> usize, set: extern "C" fn(usize)) {
    type F = unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, *const c_char, Values, extern "C" fn() -> usize, extern "C" fn(usize));
    if let Some(f) = core_fn!("bbc_sdk_register_choice", F) {
        unsafe { f(leak(group), leak(key), leak(label), leak(help), values, get, set) };
    }
}

#[allow(clippy::too_many_arguments)]
pub fn register_slider(
    group: &str,
    key: &str,
    label: &str,
    help: &str,
    min: i32,
    max: i32,
    step: i32,
    suffix: &str,
    get: extern "C" fn() -> i32,
    set: extern "C" fn(i32),
) {
    type F = unsafe extern "C" fn(
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        i32,
        i32,
        i32,
        *const c_char,
        bool,
        i32,
        extern "C" fn() -> i32,
        extern "C" fn(i32),
    );
    if let Some(f) = core_fn!("bbc_sdk_register_slider", F) {
        unsafe { f(leak(group), leak(key), leak(label), leak(help), min, max, step, leak(suffix), false, 0, get, set) };
    }
}

/// The folder that holds `mods.ini` (`bbc_sdk_config_dir_v1`); this mod's `.ini` goes there.
pub fn config_dir() -> Option<PathBuf> {
    let f = core_fn!("bbc_sdk_config_dir_v1", unsafe extern "C" fn(*mut u8, usize) -> usize)?;
    let mut buf = vec![0u8; 1024];
    let n = unsafe { f(buf.as_mut_ptr(), buf.len()) };
    if n == 0 {
        return None;
    }
    if n > buf.len() {
        buf.resize(n, 0);
        if unsafe { f(buf.as_mut_ptr(), buf.len()) } != n {
            return None;
        }
    }
    buf.truncate(n);
    String::from_utf8(buf).ok().map(PathBuf::from)
}

/// Runs `cb` on every script frame (script thread, natives lock held). The frame bus opens once
/// VISF is up; until then this retries in the background.
pub fn join_script_frame(cb: Frame) {
    type F = unsafe extern "C" fn(Option<Frame>) -> i32;
    let Some(f) = core_fn!("bbc_sdk_script_frame_v1", F) else {
        log("this BBC Mods core has no script frame (bbc_sdk_script_frame_v1): the mod stays off");
        return;
    };
    if unsafe { f(Some(cb)) } == 0 {
        return;
    }
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(250));
            match unsafe { f(Some(cb)) } {
                0 => break,
                -2 => {}
                e => {
                    log(&format!("could not join the script frame ({e})"));
                    break;
                }
            }
        }
    });
}
