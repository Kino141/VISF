//! OS layer: the few things the mods need from the operating system or the host, so the same
//! gameplay code builds as a Windows DLL (LARP / VODKA, via `xinput1_4.dll`) and as a native
//! Linux `.so` (PengVIn's native mod ABI).
//!
//! - Memory: region queries and writes to protected pages (`VirtualQuery` / `VirtualProtect` on
//!   Windows, `/proc/self/maps` / `mprotect` on Linux, or the host's guarded writer when given).
//! - Input: key state by Win32 virtual-key code, window focus, and an XInput-shaped controller
//!   snapshot. Windows asks the OS; on Linux the host (PengVIn) registers its own pollers through
//!   [`set_input_backend`] and feeds mouse buttons through [`set_mouse_buttons`].
//! - Paths: the folder holding `mods.ini` / `intimacy-keys.ini`, and the `.panim` packs folder.
//!   Windows derives them from the launcher executable; PengVIn sets them from the mod's own
//!   `data_dir` / `mod_dir` with [`set_config_root`] / [`set_packs_dir`].
//!
//! The title's own code is Win64 on both hosts: every call into it, and every hook it calls,
//! is declared `extern "win64"` (on Windows x64 that is the same as `"system"` and `"C"`).

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

// ---------------------------------------------------------------------------------------------
// Paths

static CONFIG_ROOT: OnceLock<PathBuf> = OnceLock::new();
static PACKS_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Sets the folder holding `mods.ini` and `intimacy-keys.ini` (once; later calls are ignored).
pub fn set_config_root(dir: PathBuf) {
    let _ = CONFIG_ROOT.set(dir);
}

/// The folder set by [`set_config_root`], if any (else callers use the launcher folder).
pub fn config_root() -> Option<PathBuf> {
    CONFIG_ROOT.get().cloned()
}

static HOST_EXE: OnceLock<Option<PathBuf>> = OnceLock::new();

/// The runner executable as the mods should see it. Use this in place of `current_exe()`.
///
/// When this DLL sits in a folder named `mods` (VODKA's and Suspect's mod loaders), the result is
/// `<parent of mods>\<exe name>`, so every `exe.parent()` lookup lands on the folder that holds
/// `mods\` and the `.ini` files. VODKA: the same as `current_exe()`. Suspect: its exe runs from
/// `Suspect\native\native\` but loads mods from `Suspect\mods\`, so this gives `Suspect\`.
/// Anywhere else (LARP's `bin\`, PengVIn) it is `current_exe()`.
pub fn host_exe() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let pinned = HOST_EXE.get_or_init(|| {
        let dir = self_module_dir()?;
        if !dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("mods")) {
            return None;
        }
        Some(dir.parent()?.join(exe.file_name()?))
    });
    Ok(pinned.clone().unwrap_or(exe))
}

/// Folder of the DLL that holds this code.
#[cfg(windows)]
fn self_module_dir() -> Option<PathBuf> {
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleFileNameW, GetModuleHandleExW,
    };
    let mut hmod = std::ptr::null_mut();
    let ok = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            self_module_dir as *const () as *const u16,
            &mut hmod,
        )
    };
    if ok == 0 || hmod.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(hmod, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    PathBuf::from(String::from_utf16_lossy(&buf[..n])).parent().map(PathBuf::from)
}

#[cfg(not(windows))]
fn self_module_dir() -> Option<PathBuf> {
    None
}

/// Sets the folder holding the drop-in `.panim` packs (once; later calls are ignored).
pub fn set_packs_dir(dir: PathBuf) {
    let _ = PACKS_DIR.set(dir);
}

/// The folder set by [`set_packs_dir`], if any (searched before every other candidate).
pub fn packs_dir() -> Option<PathBuf> {
    PACKS_DIR.get().cloned()
}

// ---------------------------------------------------------------------------------------------
// Memory

/// Access rights of the committed region containing an address range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Access {
    pub read: bool,
    pub write: bool,
    pub exec: bool,
}

/// Guarded writer the host may provide (PengVIn's `memory.write`): `(addr, bytes) -> written`.
pub type WriterFn = fn(addr: usize, data: &[u8]) -> bool;

static WRITER: AtomicUsize = AtomicUsize::new(0);

/// Registers the host's guarded memory writer, tried before the OS fallback in [`write_protected`].
pub fn set_writer(writer: WriterFn) {
    WRITER.store(writer as usize, Ordering::Release);
}

fn host_writer() -> Option<WriterFn> {
    let p = WRITER.load(Ordering::Acquire);
    // SAFETY: only ever stored from a `WriterFn` in `set_writer`.
    (p != 0).then(|| unsafe { std::mem::transmute::<usize, WriterFn>(p) })
}

/// Returns the access rights shared by every page of `addr..addr + len`, or `None` if any page
/// is not committed (or the range wraps).
pub fn query(addr: usize, len: usize) -> Option<Access> {
    let end = addr.checked_add(len.max(1))?;
    os::query(addr, end)
}

/// Writes `data` at `addr`, lifting page protection for the write and restoring it afterwards.
///
/// # Safety
/// `addr..addr + data.len()` must be memory the caller may change (title code or data), and no
/// thread may be executing the bytes being replaced.
pub unsafe fn write_protected(addr: usize, data: &[u8]) -> Result<(), String> {
    if data.is_empty() {
        return Ok(());
    }
    if let Some(w) = host_writer()
        && w(addr, data)
    {
        return Ok(());
    }
    unsafe { os::write_protected(addr, data) }
}

// ---------------------------------------------------------------------------------------------
// Input

/// XInput-shaped controller snapshot (same layout and masks as `XINPUT_GAMEPAD`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XPad {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub thumb_lx: i16,
    pub thumb_ly: i16,
    pub thumb_rx: i16,
    pub thumb_ry: i16,
}

/// Host pollers for Linux hosts (PengVIn): key state by Win32 VK code, window focus, and a
/// controller snapshot for slot `0..4` (`None` when disconnected).
#[derive(Clone, Copy)]
pub struct InputBackend {
    pub key_down: fn(vk: u8) -> bool,
    pub window_focused: fn() -> bool,
    pub pad: fn(slot: u32) -> Option<XPad>,
}

static INPUT: OnceLock<InputBackend> = OnceLock::new();
/// Mouse buttons held (bit 0 left, 1 right, 2 middle, 3 back/X1, 4 forward/X2).
static MOUSE_BUTTONS: AtomicU8 = AtomicU8::new(0);

/// Registers the host's input pollers (once; later calls are ignored).
pub fn set_input_backend(backend: InputBackend) {
    let _ = INPUT.set(backend);
}

/// Records the mouse buttons the host reports (bit 0 left, 1 right, 2 middle, 3 X1, 4 X2).
pub fn set_mouse_buttons(bits: u8) {
    MOUSE_BUTTONS.store(bits, Ordering::Relaxed);
}

/// Win32 VK code of each mouse button bit in [`set_mouse_buttons`].
#[cfg(not(windows))]
const MOUSE_VKS: [u8; 5] = [0x01, 0x02, 0x04, 0x05, 0x06];

/// True while the key (Win32 virtual-key code, mouse buttons included) is held.
pub fn key_down(vk: u8) -> bool {
    if vk == 0 || vk == 0xFF {
        return false;
    }
    os::key_down(vk)
}

/// True while the game window has keyboard focus.
pub fn window_focused() -> bool {
    os::window_focused()
}

/// Controller snapshot for slot `0..4`, or `None` when that slot has no controller.
pub fn pad(slot: u32) -> Option<XPad> {
    os::pad(slot)
}

/// XInput `wButtons` masks.
pub mod xbtn {
    pub const DPAD_UP: u16 = 0x0001;
    pub const DPAD_DOWN: u16 = 0x0002;
    pub const DPAD_LEFT: u16 = 0x0004;
    pub const DPAD_RIGHT: u16 = 0x0008;
    pub const START: u16 = 0x0010;
    pub const BACK: u16 = 0x0020;
    pub const LTHUMB: u16 = 0x0040;
    pub const RTHUMB: u16 = 0x0080;
    pub const LB: u16 = 0x0100;
    pub const RB: u16 = 0x0200;
    pub const A: u16 = 0x1000;
    pub const B: u16 = 0x2000;
    pub const X: u16 = 0x4000;
    pub const Y: u16 = 0x8000;
}

/// Converts a `-1.0..=1.0` stick axis to XInput's `i16` range.
pub fn axis_to_i16(v: f32) -> i16 {
    let v = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
    (v * 32767.0).round() as i16
}

/// Converts a `0.0..=1.0` trigger to XInput's `u8` range.
pub fn trigger_to_u8(v: f32) -> u8 {
    let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    (v * 255.0).round() as u8
}

// ---------------------------------------------------------------------------------------------
// Windows

#[cfg(windows)]
mod os {
    use super::{Access, XPad};
    use std::sync::OnceLock;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
        PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_PROTECTION_FLAGS, PAGE_READONLY,
        PAGE_READWRITE, PAGE_WRITECOPY, VirtualProtect, VirtualQuery,
    };

    pub(super) fn query(mut addr: usize, end: usize) -> Option<Access> {
        let mut acc: Option<Access> = None;
        while addr < end {
            let mut mbi = std::mem::MaybeUninit::<MEMORY_BASIC_INFORMATION>::zeroed();
            let got = unsafe {
                VirtualQuery(addr as *const _, mbi.as_mut_ptr(), std::mem::size_of::<MEMORY_BASIC_INFORMATION>())
            };
            if got == 0 {
                return None;
            }
            let mbi = unsafe { mbi.assume_init() };
            if mbi.State != MEM_COMMIT || (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0 {
                return None;
            }
            let p = mbi.Protect;
            let here = Access {
                read: p & (PAGE_READONLY | PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READ
                    | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY)
                    != 0,
                write: p & (PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY) != 0,
                exec: p & (PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY) != 0,
            };
            acc = Some(match acc {
                None => here,
                Some(a) => Access { read: a.read && here.read, write: a.write && here.write, exec: a.exec && here.exec },
            });
            let next = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
            if next <= addr {
                return None;
            }
            addr = next;
        }
        acc
    }

    pub(super) unsafe fn write_protected(addr: usize, data: &[u8]) -> Result<(), String> {
        let mut old: PAGE_PROTECTION_FLAGS = 0;
        if unsafe { VirtualProtect(addr as *const _, data.len(), PAGE_EXECUTE_READWRITE, &mut old) } == 0 {
            return Err(format!("VirtualProtect failed at {addr:#x}"));
        }
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), addr as *mut u8, data.len()) };
        let mut ignored: PAGE_PROTECTION_FLAGS = 0;
        unsafe { VirtualProtect(addr as *const _, data.len(), old, &mut ignored) };
        Ok(())
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetAsyncKeyState(vk: i32) -> i16;
        fn GetForegroundWindow() -> *mut core::ffi::c_void;
        fn GetWindowThreadProcessId(hwnd: *mut core::ffi::c_void, pid: *mut u32) -> u32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
        fn LoadLibraryA(name: *const u8) -> *mut core::ffi::c_void;
        fn GetProcAddress(module: *mut core::ffi::c_void, proc: *const u8) -> *const core::ffi::c_void;
    }

    pub(super) fn key_down(vk: u8) -> bool {
        unsafe { (GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000) != 0 }
    }

    pub(super) fn window_focused() -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            pid == GetCurrentProcessId()
        }
    }

    #[repr(C)]
    #[derive(Default)]
    struct XInputState {
        packet_number: u32,
        gamepad: XPad,
    }

    type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

    fn xinput() -> Option<XInputGetStateFn> {
        static F: OnceLock<Option<XInputGetStateFn>> = OnceLock::new();
        *F.get_or_init(|| {
            for dll in [b"xinput1_4.dll\0".as_slice(), b"xinput1_3.dll\0", b"xinput9_1_0.dll\0"] {
                unsafe {
                    let h = LoadLibraryA(dll.as_ptr());
                    if !h.is_null() {
                        let p = GetProcAddress(h, b"XInputGetState\0".as_ptr());
                        if !p.is_null() {
                            return Some(std::mem::transmute::<*const core::ffi::c_void, XInputGetStateFn>(p));
                        }
                    }
                }
            }
            None
        })
    }

    pub(super) fn pad(slot: u32) -> Option<XPad> {
        let f = xinput()?;
        let mut st = XInputState::default();
        (unsafe { f(slot, &mut st) } == 0).then_some(st.gamepad)
    }
}

// ---------------------------------------------------------------------------------------------
// Linux (PengVIn)

#[cfg(not(windows))]
mod os {
    use super::{Access, INPUT, MOUSE_BUTTONS, MOUSE_VKS, XPad};
    use std::sync::atomic::Ordering;

    /// Parses `/proc/self/maps` and returns the access shared by every mapping covering
    /// `addr..end`, or `None` if any byte of it is unmapped.
    pub(super) fn query(addr: usize, end: usize) -> Option<Access> {
        let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
        let mut cursor = addr;
        let mut acc: Option<Access> = None;
        for line in maps.lines() {
            let mut it = line.split_ascii_whitespace();
            let (Some(range), Some(perms)) = (it.next(), it.next()) else { continue };
            let Some((lo, hi)) = range.split_once('-') else { continue };
            let (Ok(lo), Ok(hi)) = (usize::from_str_radix(lo, 16), usize::from_str_radix(hi, 16)) else {
                continue;
            };
            if hi <= cursor || lo > cursor {
                continue;
            }
            let p = perms.as_bytes();
            let here = Access {
                read: p.first() == Some(&b'r'),
                write: p.get(1) == Some(&b'w'),
                exec: p.get(2) == Some(&b'x'),
            };
            if !here.read && !here.write && !here.exec {
                return None;
            }
            acc = Some(match acc {
                None => here,
                Some(a) => Access { read: a.read && here.read, write: a.write && here.write, exec: a.exec && here.exec },
            });
            cursor = hi;
            if cursor >= end {
                return acc;
            }
        }
        None
    }

    pub(super) unsafe fn write_protected(addr: usize, data: &[u8]) -> Result<(), String> {
        let before = query(addr, addr + data.len());
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as usize;
        let page = if page == 0 { 0x1000 } else { page };
        let start = addr & !(page - 1);
        let end = (addr + data.len() + page - 1) & !(page - 1);
        let rwx = libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC;
        if unsafe { libc::mprotect(start as *mut libc::c_void, end - start, rwx) } != 0 {
            return Err(format!("mprotect(RWX) failed at {addr:#x}: {}", std::io::Error::last_os_error()));
        }
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), addr as *mut u8, data.len()) };
        if let Some(a) = before {
            let mut prot = 0;
            if a.read {
                prot |= libc::PROT_READ;
            }
            if a.write {
                prot |= libc::PROT_WRITE;
            }
            if a.exec {
                prot |= libc::PROT_EXEC;
            }
            unsafe { libc::mprotect(start as *mut libc::c_void, end - start, prot) };
        }
        Ok(())
    }

    pub(super) fn key_down(vk: u8) -> bool {
        if let Some(bit) = MOUSE_VKS.iter().position(|&m| m == vk)
            && MOUSE_BUTTONS.load(Ordering::Relaxed) & (1 << bit) != 0
        {
            return true;
        }
        INPUT.get().is_some_and(|b| (b.key_down)(vk))
    }

    pub(super) fn window_focused() -> bool {
        INPUT.get().is_none_or(|b| (b.window_focused)())
    }

    pub(super) fn pad(slot: u32) -> Option<XPad> {
        INPUT.get().and_then(|b| (b.pad)(slot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_and_trigger_conversion_clamp() {
        assert_eq!(axis_to_i16(1.0), 32767);
        assert_eq!(axis_to_i16(-1.0), -32767);
        assert_eq!(axis_to_i16(2.0), 32767);
        assert_eq!(axis_to_i16(f32::NAN), 0);
        assert_eq!(trigger_to_u8(0.5), 128);
        assert_eq!(trigger_to_u8(-1.0), 0);
    }

    #[test]
    fn query_sees_own_code_as_executable_and_stack_as_writable() {
        let code = query_sees_own_code_as_executable_and_stack_as_writable as *const () as usize;
        let a = query(code, 16).expect("own code is mapped");
        assert!(a.exec && a.read);
        let local = 0u64;
        let s = query(&local as *const u64 as usize, 8).expect("stack is mapped");
        assert!(s.read && s.write);
        assert!(query(0x10, 8).is_none());
    }

    #[test]
    fn write_protected_patches_read_only_data() {
        static RO: [u8; 4] = [1, 2, 3, 4];
        let addr = RO.as_ptr() as usize;
        unsafe { write_protected(addr, &[9, 9]) }.expect("patch");
        let got = unsafe { std::ptr::read_volatile(addr as *const [u8; 4]) };
        assert_eq!(got, [9, 9, 3, 4]);
    }

    #[test]
    fn xpad_layout_matches_xinput() {
        assert_eq!(std::mem::size_of::<XPad>(), 12);
    }
}
