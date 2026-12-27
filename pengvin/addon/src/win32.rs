//! Look-alikes of the Win32 calls the separate BBC mods make, for their PengVIn builds. Same
//! names, argument types and return values as `windows-sys` 0.61, so a mod's code only swaps its
//! `use` line under `#[cfg(not(windows))]`.
//!
//! - Modules: `GetModuleHandleA/W(null)` is the title, `("bbc_mods.dll")` the BBC Mods core
//!   (`bbc-mods/libbbc_mods.so`); `GetProcAddress` looks symbols up in the core.
//! - Memory: `ReadProcessMemory` is `process_vm_readv` on this process; `VirtualQuery` reads
//!   `/proc/self/maps`; `VirtualProtect` is `mprotect`
//!   (the old protection read from `/proc/self/maps`); `VirtualAlloc` is `mmap`;
//!   `FlushInstructionCache` does nothing (x86-64 keeps code coherent).
//! - Input: `GetAsyncKeyState` is PengVIn's key state (Win32 virtual-key codes); the window is
//!   "foreground" while the game window has focus; `XInputGetState` (through
//!   `GetModuleHandleA("xinput1_4.dll")`) is PengVIn's pad state.
#![allow(non_snake_case, non_camel_case_types, clippy::missing_safety_doc)]

use std::ffi::c_void;

pub type BOOL = i32;
pub type HANDLE = *mut c_void;
pub type HMODULE = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HWND = *mut c_void;
pub type PCSTR = *const u8;
pub type PCWSTR = *const u16;
pub type FARPROC = Option<unsafe extern "system" fn() -> isize>;
pub type PAGE_PROTECTION_FLAGS = u32;
pub type VIRTUAL_ALLOCATION_TYPE = u32;
pub type VIRTUAL_FREE_TYPE = u32;

pub const TRUE: BOOL = 1;
pub const FALSE: BOOL = 0;

pub const PAGE_NOACCESS: PAGE_PROTECTION_FLAGS = 0x01;
pub const PAGE_READONLY: PAGE_PROTECTION_FLAGS = 0x02;
pub const PAGE_READWRITE: PAGE_PROTECTION_FLAGS = 0x04;
pub const PAGE_WRITECOPY: PAGE_PROTECTION_FLAGS = 0x08;
pub const PAGE_EXECUTE: PAGE_PROTECTION_FLAGS = 0x10;
pub const PAGE_EXECUTE_READ: PAGE_PROTECTION_FLAGS = 0x20;
pub const PAGE_EXECUTE_READWRITE: PAGE_PROTECTION_FLAGS = 0x40;
pub const PAGE_EXECUTE_WRITECOPY: PAGE_PROTECTION_FLAGS = 0x80;

pub const MEM_COMMIT: VIRTUAL_ALLOCATION_TYPE = 0x1000;
pub const MEM_RESERVE: VIRTUAL_ALLOCATION_TYPE = 0x2000;
pub const MEM_RELEASE: VIRTUAL_FREE_TYPE = 0x8000;

// Win32 virtual-key codes used by the mods (`VIRTUAL_KEY` is `u16` in `windows-sys`).
pub const VK_SHIFT: u16 = 0x10;
pub const VK_CONTROL: u16 = 0x11;
pub const VK_MENU: u16 = 0x12;
pub const VK_BACK: u16 = 0x08;
pub const VK_RETURN: u16 = 0x0D;
pub const VK_ESCAPE: u16 = 0x1B;
pub const VK_LEFT: u16 = 0x25;
pub const VK_UP: u16 = 0x26;
pub const VK_RIGHT: u16 = 0x27;
pub const VK_DOWN: u16 = 0x28;
pub const VK_TAB: u16 = 0x09;
pub const VK_SPACE: u16 = 0x20;
pub const VK_PRIOR: u16 = 0x21;
pub const VK_NEXT: u16 = 0x22;
pub const VK_END: u16 = 0x23;
pub const VK_HOME: u16 = 0x24;
pub const VK_INSERT: u16 = 0x2D;
pub const VK_DELETE: u16 = 0x2E;
pub const VK_LSHIFT: u16 = 0xA0;
pub const VK_RSHIFT: u16 = 0xA1;
pub const VK_LCONTROL: u16 = 0xA2;
pub const VK_RCONTROL: u16 = 0xA3;
pub const VK_OEM_PLUS: u16 = 0xBB;
pub const VK_OEM_MINUS: u16 = 0xBD;
pub const VK_F1: u16 = 0x70;
pub const VK_F2: u16 = 0x71;
pub const VK_F3: u16 = 0x72;
pub const VK_F4: u16 = 0x73;
pub const VK_F5: u16 = 0x74;
pub const VK_F6: u16 = 0x75;
pub const VK_F7: u16 = 0x76;
pub const VK_F8: u16 = 0x77;
pub const VK_F9: u16 = 0x78;
pub const VK_F10: u16 = 0x79;
pub const VK_F11: u16 = 0x7A;
pub const VK_F12: u16 = 0x7B;

// ---------------------------------------------------------------------------------------------
// Modules

fn is_core_name(name: &[u8]) -> bool {
    name.eq_ignore_ascii_case(b"bbc_mods.dll") || name.eq_ignore_ascii_case(b"bbc_mods")
}

unsafe fn c_bytes<'a>(p: PCSTR) -> &'a [u8] {
    unsafe { std::ffi::CStr::from_ptr(p.cast()) }.to_bytes()
}

fn module_for(name: &[u8]) -> HMODULE {
    if is_core_name(name) {
        crate::core_handle()
    } else if is_xinput_name(name) {
        XINPUT_MODULE as HMODULE
    } else {
        std::ptr::null_mut()
    }
}

pub unsafe fn GetModuleHandleA(name: PCSTR) -> HMODULE {
    if name.is_null() {
        return crate::title_base() as HMODULE;
    }
    module_for(unsafe { c_bytes(name) })
}

pub unsafe fn GetModuleHandleW(name: PCWSTR) -> HMODULE {
    if name.is_null() {
        return crate::title_base() as HMODULE;
    }
    let mut n = 0;
    while unsafe { *name.add(n) } != 0 && n < 260 {
        n += 1;
    }
    let wide = unsafe { std::slice::from_raw_parts(name, n) };
    let narrow: Vec<u8> = wide.iter().map(|&c| if c < 0x80 { c as u8 } else { b'?' }).collect();
    module_for(&narrow)
}

/// Symbols of the core (or another `dlopen` handle). The title's own exports are not served.
pub unsafe fn GetProcAddress(module: HMODULE, name: PCSTR) -> FARPROC {
    if module.is_null() || name.is_null() || module as usize == crate::title_base() {
        return None;
    }
    if module as usize == XINPUT_MODULE {
        let f: unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32 = XInputGetState;
        // SAFETY: the caller transmutes it back to `XInputGetState`'s type.
        return (unsafe { c_bytes(name) } == b"XInputGetState")
            .then(|| unsafe { std::mem::transmute::<_, unsafe extern "system" fn() -> isize>(f) });
    }
    let p = unsafe { libc::dlsym(module, name.cast()) };
    // SAFETY: a symbol address, used by the caller only after transmuting to its real type.
    (!p.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "system" fn() -> isize>(p) })
}

// ---------------------------------------------------------------------------------------------
// Process / time

pub unsafe fn GetCurrentProcess() -> HANDLE {
    usize::MAX as HANDLE // the Win32 pseudo-handle (-1); only ever "this process"
}

pub unsafe fn GetCurrentProcessId() -> u32 {
    std::process::id()
}

pub unsafe fn GetCurrentThreadId() -> u32 {
    // SAFETY: gettid has no preconditions.
    unsafe { libc::gettid() as u32 }
}

pub unsafe fn GetTickCount64() -> u64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `t` is a valid out-pointer.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as u64 * 1000 + t.tv_nsec as u64 / 1_000_000
}

pub unsafe fn GetTickCount() -> u32 {
    unsafe { GetTickCount64() as u32 }
}

// ---------------------------------------------------------------------------------------------
// Memory

/// Reads our own memory with `process_vm_readv` on this process: one syscall, and an unmapped
/// or unreadable address fails (`EFAULT`) instead of faulting, as the Win32 call does.
pub unsafe fn ReadProcessMemory(
    _process: HANDLE,
    src: *const c_void,
    dst: *mut c_void,
    len: usize,
    read: *mut usize,
) -> BOOL {
    let ok = len > 0 && (src as usize) >= 0x10000 && unsafe { read_own(src as usize, dst.cast(), len) };
    if !read.is_null() {
        unsafe { *read = if ok { len } else { 0 } };
    }
    ok as BOOL
}

/// `len` bytes at `src` into `dst`, all or nothing.
///
/// # Safety
/// `dst` is writable for `len` bytes.
pub unsafe fn read_own(src: usize, dst: *mut u8, len: usize) -> bool {
    let local = libc::iovec { iov_base: dst.cast(), iov_len: len };
    let remote = libc::iovec { iov_base: src as *mut c_void, iov_len: len };
    // SAFETY: our own process; the kernel checks `remote` and writes only `local`.
    let n = unsafe { libc::process_vm_readv(libc::getpid(), &local, 1, &remote, 1, 0) };
    n == len as isize
}

pub unsafe fn WriteProcessMemory(
    _process: HANDLE,
    dst: *const c_void,
    src: *const c_void,
    len: usize,
    written: *mut usize,
) -> BOOL {
    let data = unsafe { std::slice::from_raw_parts(src.cast::<u8>(), len) };
    let ok = len > 0 && crate::host().is_some_and(|h| unsafe { h.memory().write(dst as usize, data) });
    if !written.is_null() {
        unsafe { *written = if ok { len } else { 0 } };
    }
    ok as BOOL
}

pub unsafe fn FlushInstructionCache(_process: HANDLE, _base: *const c_void, _size: usize) -> BOOL {
    TRUE
}

const PAGE: usize = 4096;

/// `PROT_*` bits (`1` read, `2` write, `4` exec) of every page in `addr..addr+len`, `None` if a
/// page is not mapped. Several regions: the bits all of them have.
fn protection(addr: usize, len: usize) -> Option<i32> {
    let end = addr.checked_add(len.max(1))?;
    let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
    let mut at = addr;
    let mut bits = 7;
    for line in maps.lines() {
        let mut it = line.split_whitespace();
        let (Some(range), Some(perms)) = (it.next(), it.next()) else { continue };
        let Some((lo, hi)) = range.split_once('-') else { continue };
        let (Ok(lo), Ok(hi)) = (usize::from_str_radix(lo, 16), usize::from_str_radix(hi, 16)) else { continue };
        if hi <= at || lo > at {
            continue;
        }
        let p = perms.as_bytes();
        let b = (p.first() == Some(&b'r')) as i32 | ((p.get(1) == Some(&b'w')) as i32) << 1 | ((p.get(2) == Some(&b'x')) as i32) << 2;
        bits &= b;
        at = hi;
        if at >= end {
            return Some(bits);
        }
    }
    None
}

fn to_page_flags(prot: i32) -> PAGE_PROTECTION_FLAGS {
    match (prot & 1 != 0, prot & 2 != 0, prot & 4 != 0) {
        (_, true, true) => PAGE_EXECUTE_READWRITE,
        (_, false, true) => PAGE_EXECUTE_READ,
        (_, true, false) => PAGE_READWRITE,
        (true, false, false) => PAGE_READONLY,
        _ => PAGE_NOACCESS,
    }
}

fn to_prot(flags: PAGE_PROTECTION_FLAGS) -> i32 {
    match flags & 0xFF {
        PAGE_READONLY => libc::PROT_READ,
        PAGE_READWRITE | PAGE_WRITECOPY => libc::PROT_READ | libc::PROT_WRITE,
        PAGE_EXECUTE => libc::PROT_EXEC,
        PAGE_EXECUTE_READ => libc::PROT_READ | libc::PROT_EXEC,
        PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY => libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC,
        _ => libc::PROT_NONE,
    }
}

/// `MEMORY_BASIC_INFORMATION` (x64 layout).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MEMORY_BASIC_INFORMATION {
    pub BaseAddress: *mut c_void,
    pub AllocationBase: *mut c_void,
    pub AllocationProtect: u32,
    pub PartitionId: u16,
    pub RegionSize: usize,
    pub State: u32,
    pub Protect: u32,
    pub Type: u32,
}

pub const MEM_FREE: u32 = 0x1_0000;
pub const MEM_PRIVATE: u32 = 0x2_0000;

/// The region holding `addr`, from `/proc/self/maps`: a mapping (`MEM_COMMIT`, its protection) or
/// the gap between two (`MEM_FREE`). `info` may be the caller's own struct of the Win32 layout.
/// Returns the bytes written (0 = failed), as the Win32 call does.
pub unsafe fn VirtualQuery<T>(addr: *const c_void, info: *mut T, size: usize) -> usize {
    const MBI: usize = std::mem::size_of::<MEMORY_BASIC_INFORMATION>();
    if info.is_null() || size < MBI || std::mem::size_of::<T>() < MBI {
        return 0;
    }
    let a = addr as usize;
    let Ok(maps) = std::fs::read_to_string("/proc/self/maps") else { return 0 };
    let mut gap_lo = 0usize;
    let mut out = None;
    for line in maps.lines() {
        let mut it = line.split_whitespace();
        let (Some(range), Some(perms)) = (it.next(), it.next()) else { continue };
        let Some((lo, hi)) = range.split_once('-') else { continue };
        let (Ok(lo), Ok(hi)) = (usize::from_str_radix(lo, 16), usize::from_str_radix(hi, 16)) else { continue };
        if a < lo {
            out = Some((gap_lo, lo - gap_lo, MEM_FREE, PAGE_NOACCESS));
            break;
        }
        if a < hi {
            let p = perms.as_bytes();
            let bits = (p.first() == Some(&b'r')) as i32
                | ((p.get(1) == Some(&b'w')) as i32) << 1
                | ((p.get(2) == Some(&b'x')) as i32) << 2;
            out = Some((lo, hi - lo, MEM_COMMIT, to_page_flags(bits)));
            break;
        }
        gap_lo = hi;
    }
    // Past the last mapping: free up to the top of user space.
    let (base, len, state, protect) = out.unwrap_or((gap_lo, 0x7FFF_FFFF_F000usize.saturating_sub(gap_lo), MEM_FREE, PAGE_NOACCESS));
    let mbi = MEMORY_BASIC_INFORMATION {
        BaseAddress: base as *mut c_void,
        AllocationBase: if state == MEM_FREE { std::ptr::null_mut() } else { base as *mut c_void },
        AllocationProtect: protect,
        PartitionId: 0,
        RegionSize: len,
        State: state,
        Protect: protect,
        Type: if state == MEM_FREE { 0 } else { MEM_PRIVATE },
    };
    // SAFETY: `info` holds at least a `MEMORY_BASIC_INFORMATION` (checked above).
    unsafe { info.cast::<MEMORY_BASIC_INFORMATION>().write_unaligned(mbi) };
    MBI
}

/// `mprotect` on the pages of `addr..addr+size`; `*old` gets their previous protection.
pub unsafe fn VirtualProtect(
    addr: *const c_void,
    size: usize,
    new: PAGE_PROTECTION_FLAGS,
    old: *mut PAGE_PROTECTION_FLAGS,
) -> BOOL {
    let a = addr as usize;
    if a < 0x10000 || size == 0 {
        return FALSE;
    }
    let Some(prev) = protection(a, size) else { return FALSE };
    let start = a & !(PAGE - 1);
    let end = (a + size + PAGE - 1) & !(PAGE - 1);
    // SAFETY: page-aligned range of mapped pages (checked above).
    if unsafe { libc::mprotect(start as *mut c_void, end - start, to_prot(new)) } != 0 {
        return FALSE;
    }
    if !old.is_null() {
        unsafe { *old = to_page_flags(prev) };
    }
    TRUE
}

/// Anonymous `mmap`. A non-null `addr` is a hint (`MAP_FIXED_NOREPLACE`), as callers that want
/// memory near the title ask for: it fails rather than replace a mapping.
pub unsafe fn VirtualAlloc(
    addr: *const c_void,
    size: usize,
    _kind: VIRTUAL_ALLOCATION_TYPE,
    protect: PAGE_PROTECTION_FLAGS,
) -> *mut c_void {
    if size == 0 {
        return std::ptr::null_mut();
    }
    let len = (size + PAGE - 1) & !(PAGE - 1);
    let mut flags = libc::MAP_PRIVATE | libc::MAP_ANONYMOUS;
    if !addr.is_null() {
        flags |= libc::MAP_FIXED_NOREPLACE;
    }
    // SAFETY: a fresh anonymous mapping.
    let p = unsafe { libc::mmap(addr as *mut c_void, len, to_prot(protect), flags, -1, 0) };
    if p == libc::MAP_FAILED { std::ptr::null_mut() } else { p }
}

pub unsafe fn VirtualFree(addr: *mut c_void, size: usize, _kind: VIRTUAL_FREE_TYPE) -> BOOL {
    if addr.is_null() {
        return FALSE;
    }
    // Win32 MEM_RELEASE passes size 0: unmap the one page we know about at least.
    let len = if size == 0 { PAGE } else { (size + PAGE - 1) & !(PAGE - 1) };
    (unsafe { libc::munmap(addr, len) } == 0) as BOOL
}

// ---------------------------------------------------------------------------------------------
// Input / window

/// Bit 15 set while the key is down (PengVIn's key state, Win32 VK codes).
pub unsafe fn GetAsyncKeyState(vk: i32) -> i16 {
    let down = (0..=255).contains(&vk) && crate::host().is_some_and(|h| h.input().is_key_down(vk as u8));
    if down { i16::MIN } else { 0 }
}

/// A non-null stand-in while the game window has focus, null otherwise.
pub unsafe fn GetForegroundWindow() -> HWND {
    if crate::host().is_none_or(|h| h.input().window_focused()) { 1 as HWND } else { std::ptr::null_mut() }
}

/// The stand-in window belongs to this process.
pub unsafe fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32 {
    if hwnd.is_null() {
        return 0;
    }
    if !pid.is_null() {
        unsafe { *pid = std::process::id() };
    }
    unsafe { GetCurrentThreadId() }
}

// ---------------------------------------------------------------------------------------------
// XInput: `GetModuleHandleA("xinput1_4.dll")` + `GetProcAddress("XInputGetState")` give this
// stand-in, which reads PengVIn's pad state into the XInput layout.

const XINPUT_MODULE: usize = 0x5850_0000; // a stand-in handle, never dereferenced

fn is_xinput_name(name: &[u8]) -> bool {
    [&b"xinput1_4.dll"[..], b"xinput1_3.dll", b"xinput9_1_0.dll", b"xinput1_4", b"xinput1_3"]
        .iter()
        .any(|n| name.eq_ignore_ascii_case(n))
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XINPUT_GAMEPAD {
    pub wButtons: u16,
    pub bLeftTrigger: u8,
    pub bRightTrigger: u8,
    pub sThumbLX: i16,
    pub sThumbLY: i16,
    pub sThumbRX: i16,
    pub sThumbRY: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XINPUT_STATE {
    pub dwPacketNumber: u32,
    pub Gamepad: XINPUT_GAMEPAD,
}

pub const ERROR_SUCCESS: u32 = 0;
pub const ERROR_DEVICE_NOT_CONNECTED: u32 = 1167;

/// PengVIn pad bit -> XInput button mask.
const PAD_MAP: [(u32, u16); 14] = {
    use pengvin_mod::input::*;
    [
        (PAD_DPAD_UP, 0x0001),
        (PAD_DPAD_DOWN, 0x0002),
        (PAD_DPAD_LEFT, 0x0004),
        (PAD_DPAD_RIGHT, 0x0008),
        (PAD_MENU, 0x0010),
        (PAD_VIEW, 0x0020),
        (PAD_LEFT_THUMB, 0x0040),
        (PAD_RIGHT_THUMB, 0x0080),
        (PAD_LEFT_SHOULDER, 0x0100),
        (PAD_RIGHT_SHOULDER, 0x0200),
        (PAD_A, 0x1000),
        (PAD_B, 0x2000),
        (PAD_X, 0x4000),
        (PAD_Y, 0x8000),
    ]
};

fn axis(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

fn trigger(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The XInput layout of a PengVIn pad (both use `+Y` = up).
pub fn xinput_gamepad(p: &pengvin_mod::input::Pad) -> XINPUT_GAMEPAD {
    XINPUT_GAMEPAD {
        wButtons: PAD_MAP.iter().filter(|(pv, _)| p.buttons & pv != 0).fold(0, |m, (_, x)| m | x),
        bLeftTrigger: trigger(p.left_trigger),
        bRightTrigger: trigger(p.right_trigger),
        sThumbLX: axis(p.left_x),
        sThumbLY: axis(p.left_y),
        sThumbRX: axis(p.right_x),
        sThumbRY: axis(p.right_y),
    }
}

static PACKET: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub unsafe extern "system" fn XInputGetState(slot: u32, state: *mut XINPUT_STATE) -> u32 {
    let Some(pad) = crate::host().and_then(|h| h.input().pad_state(slot)) else {
        return ERROR_DEVICE_NOT_CONNECTED;
    };
    if !state.is_null() {
        let packet = PACKET.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        unsafe { state.write(XINPUT_STATE { dwPacketNumber: packet, Gamepad: xinput_gamepad(&pad) }) };
    }
    ERROR_SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protect_round_trips_and_reads_own_memory() {
        let p = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
        assert!(!p.is_null());
        let mut old = 0;
        assert_eq!(unsafe { VirtualProtect(p, 16, PAGE_READONLY, &mut old) }, TRUE);
        assert_eq!(old, PAGE_READWRITE);
        assert_eq!(unsafe { VirtualProtect(p, 16, old, &mut old) }, TRUE);
        assert_eq!(old, PAGE_READONLY);
        let src = [7u8; 8];
        let mut dst = [0u8; 8];
        let mut n = 0;
        let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), src.as_ptr().cast(), dst.as_mut_ptr().cast(), 8, &mut n) };
        assert!(ok == TRUE && n == 8 && dst == src);
        let mut mbi = std::mem::MaybeUninit::<MEMORY_BASIC_INFORMATION>::zeroed();
        assert!(unsafe { VirtualQuery(p, mbi.as_mut_ptr(), std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } > 0);
        let mbi = unsafe { mbi.assume_init() };
        assert_eq!(mbi.State, MEM_COMMIT);
        assert!(mbi.BaseAddress as usize <= p as usize && p as usize - (mbi.BaseAddress as usize) < mbi.RegionSize);
        assert_eq!(unsafe { VirtualFree(p, 0, MEM_RELEASE) }, TRUE);
        let mut low = std::mem::MaybeUninit::<MEMORY_BASIC_INFORMATION>::zeroed();
        assert!(unsafe { VirtualQuery(0x1000 as *const c_void, low.as_mut_ptr(), std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } > 0);
        assert_eq!(unsafe { low.assume_init() }.State, MEM_FREE);
    }

    #[test]
    fn modules_without_a_host() {
        assert!(unsafe { GetModuleHandleA(c"kernel32.dll".as_ptr().cast()) }.is_null());
        assert_eq!(unsafe { GetAsyncKeyState(0x41) }, 0);
        let x = unsafe { GetModuleHandleA(c"xinput1_4.dll".as_ptr().cast()) };
        assert!(!x.is_null());
        assert!(unsafe { GetProcAddress(x, c"XInputGetState".as_ptr().cast()) }.is_some());
        assert!(unsafe { GetProcAddress(x, c"XInputSetState".as_ptr().cast()) }.is_none());
        let mut st = XINPUT_STATE::default();
        assert_eq!(unsafe { XInputGetState(0, &mut st) }, ERROR_DEVICE_NOT_CONNECTED);
        assert!(unsafe { GetTickCount64() } > 0);
    }
}
