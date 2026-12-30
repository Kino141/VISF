//! Linux (PengVIn) glue for the separate BBC mods (Kino141 fork). Its [`win32`] look-alikes also
//! serve the core's own crates (intimacy, undress-wardrobe) on Linux; they need no host.
//!
//! On Windows each mod is a `mods\*.dll` that `bbc_mods.dll` starts with `bbc_mod_init(base,
//! tls_index)`, and it finds the core with `GetModuleHandleA("bbc_mods.dll")` +
//! `GetProcAddress`. On PengVIn each mod is its own `<title.mods>/<mod>/` folder whose
//! `mod.toml` says `requires = ["bbc-mods"]`, so PengVIn loads the core first. This crate gives
//! such a mod:
//! - [`addon_mod!`]: its `pengvin_mod_entry`, which keeps the PengVIn host and then calls the
//!   mod's own `bbc_mod_init(base, tls_index)`, as on Windows;
//! - [`win32`]: look-alikes of the few Win32 calls the mods make (same names and argument
//!   types as `windows-sys`), so their Windows code only gains a `#[cfg]` pair on its `use`
//!   lines. `GetModuleHandleA("bbc_mods.dll")` opens `bbc-mods/libbbc_mods.so`.

use std::ffi::{CString, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::OnceLock;

pub use pengvin_mod;
use pengvin_mod::Host;

pub mod win32;

#[cfg(feature = "glibc-wrap")]
pub mod glibc_compat;

static HOST: OnceLock<Host> = OnceLock::new();

/// This mod's PengVIn host (set by [`addon_mod!`] before the mod's init runs).
pub fn host() -> Option<Host> {
    HOST.get().copied()
}

#[doc(hidden)]
pub fn set_host(h: Host) {
    let _ = HOST.set(h);
}

/// The title's image base (`0` before init).
pub fn title_base() -> usize {
    host().map_or(0, |h| h.title_base())
}

static CORE: OnceLock<usize> = OnceLock::new();

/// `dlopen` handle of the BBC Mods core, `<title.mods>/bbc-mods/libbbc_mods.so` (null if it
/// is not there). PengVIn loaded it already (`requires`), so this returns that same copy.
pub fn core_handle() -> *mut c_void {
    *CORE.get_or_init(|| {
        let Some(h) = host() else { return 0 };
        let Some(root) = Path::new(h.mod_dir()).parent() else { return 0 };
        let lib = root.join("bbc-mods").join("libbbc_mods.so");
        let Ok(c) = CString::new(lib.as_os_str().as_bytes()) else { return 0 };
        // SAFETY: a library path; NOLOAD only finds the copy PengVIn has open. Failing that,
        // a plain open of the same file returns that copy too (glibc matches by file).
        unsafe {
            let mut p = libc::dlopen(c.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD);
            if p.is_null() {
                p = libc::dlopen(c.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            }
            p as usize
        }
    }) as *mut c_void
}

/// The title's TLS slot index, from its PE TLS directory (`AddressOfIndex`); as the core does.
pub fn title_tls_index(h: &Host) -> Option<u32> {
    let base = h.title_base();
    let m = h.memory();
    // SAFETY: guarded reads inside the mapped title image.
    unsafe {
        if m.read_val::<u16>(base)? != 0x5A4D {
            return None;
        }
        let pe = base + m.read_val::<u32>(base + 0x3C)? as usize;
        if m.read_val::<u32>(pe)? != 0x0000_4550 || m.read_val::<u16>(pe + 0x18)? != 0x020B {
            return None;
        }
        let tls_rva = m.read_val::<u32>(pe + 0x18 + 0x70 + 9 * 8)? as usize;
        if tls_rva == 0 {
            return None;
        }
        let index_va = m.read_val::<u64>(base + tls_rva + 0x10)? as usize;
        if index_va == 0 {
            return None;
        }
        m.read_val::<u32>(index_va)
    }
}

/// `<title.mods>/.pengvin/logs/<name>`, where PengVIn keeps every mod's log (the Windows mods
/// write `logs\\<name>` beside the launcher).
pub fn log_file(name: &str) -> std::path::PathBuf {
    let dir = host()
        .and_then(|h| Path::new(h.data_dir()).parent()?.parent().map(|p| p.join("logs")))
        .unwrap_or_else(|| std::path::PathBuf::from("logs"));
    let _ = std::fs::create_dir_all(&dir);
    dir.join(name)
}

/// Logs through this mod's PengVIn log.
pub fn log(msg: &str) {
    if let Some(h) = host() {
        h.log(pengvin_mod::LogLevel::Info, msg);
    }
}

/// Mirrors the Mod Settings rows this mod registered with the core into this mod's own section
/// of Settings > PengVIn > Mods (the core's `visf_pengvin_bridge_v1`; an older core has none and
/// the rows stay in VISF's pause menu only). Returns how many rows. [`addon_mod!`] calls it after
/// the mod's init, inside `pengvin_mod_entry`, where PengVIn allows registering settings.
pub fn bridge_rows(h: &Host) -> u32 {
    let core = core_handle();
    if core.is_null() {
        return 0;
    }
    // SAFETY: a symbol lookup in the loaded core; the signature is the core's export.
    unsafe {
        let f = libc::dlsym(core, c"visf_pengvin_bridge_v1".as_ptr());
        if f.is_null() {
            log("this BBC Mods core has no visf_pengvin_bridge_v1: settings show in the pause menu only");
            return 0;
        }
        let f: unsafe extern "C" fn(*const pengvin_mod::config::ConfigApi) -> u32 = std::mem::transmute(f);
        let cfg = h.config();
        f(cfg.raw())
    }
}

/// Declares the mod's `pengvin_mod_entry`: keeps the host, checks the core is loaded, then
/// calls `$init(title_base, tls_index)` (the mod's Windows `bbc_mod_init`).
///
/// `addon_mod!("ragdoll", bbc_mod_init);`
#[macro_export]
macro_rules! addon_mod {
    ($name:literal, $init:path) => {
        struct __VisfAddon;

        impl $crate::pengvin_mod::NativeMod for __VisfAddon {
            fn init(h: $crate::pengvin_mod::Host) -> ::core::result::Result<Self, ::std::string::String> {
                $crate::set_host(h);
                let base = h.title_base();
                if base == 0 {
                    return Err(::std::format!("{}: PengVIn gave no title image base", $name));
                }
                if $crate::core_handle().is_null() {
                    return Err(::std::format!(
                        "{}: the BBC Mods core is not loaded (install bbc-mods/ and enable BBC Mods (VISF))",
                        $name
                    ));
                }
                let tls = $crate::title_tls_index(&h).unwrap_or(0);
                $init(base, tls);
                $crate::bridge_rows(&h);
                Ok(Self)
            }
        }

        $crate::pengvin_mod::declare_mod!(__VisfAddon);
    };
}
