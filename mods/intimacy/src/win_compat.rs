//! Linux (PengVIn): look-alikes for the few Win32 items upstream files import from `windows_sys`,
//! so those files build unchanged apart from a `#[cfg]` pair on their `use` line. Same names and
//! argument order as the Win32 originals; the reads go through `bbc_mods::platform` (readable
//! pages checked first, then a plain copy), as `dualsense.rs` does.
//! Compiled only off Windows (`lib.rs`). (Kino141 fork addition.)
#![allow(non_snake_case)]

use std::ffi::c_void;

/// Stand-in for a Win32 process handle (only ever "this process").
pub type HANDLE = *mut c_void;

/// "This process": the reads below always read our own memory.
pub fn GetCurrentProcess() -> HANDLE {
    std::ptr::null_mut()
}

/// Copies `len` bytes from `src` into `dst` if every page of `src..src+len` is readable, setting
/// `*read` to the bytes copied. Returns non-zero on success, like the Win32 call.
///
/// # Safety
/// `dst` must be valid for `len` bytes; `read` may be null.
pub unsafe fn ReadProcessMemory(_process: HANDLE, src: *const c_void, dst: *mut c_void, len: usize, read: *mut usize) -> i32 {
    let ok = len > 0
        && (src as usize) >= 0x10000
        && bbc_mods::platform::query(src as usize, len).is_some_and(|a| a.read);
    if ok {
        unsafe { std::ptr::copy_nonoverlapping(src.cast::<u8>(), dst.cast::<u8>(), len) };
    }
    if !read.is_null() {
        unsafe { *read = if ok { len } else { 0 } };
    }
    i32::from(ok)
}

// Win32 virtual-key codes (`VIRTUAL_KEY` is `u16` in `windows_sys`).
pub const VK_BACK: u16 = 0x08;
pub const VK_RETURN: u16 = 0x0D;
pub const VK_LEFT: u16 = 0x25;
pub const VK_UP: u16 = 0x26;
pub const VK_RIGHT: u16 = 0x27;
pub const VK_DOWN: u16 = 0x28;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_own_memory_and_refuses_bad_addresses() {
        let src = [1u8, 2, 3, 4];
        let mut dst = [0u8; 4];
        let mut n = 0;
        let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), src.as_ptr().cast(), dst.as_mut_ptr().cast(), 4, &mut n) };
        assert!(ok != 0 && n == 4 && dst == src);
        let bad = unsafe { ReadProcessMemory(GetCurrentProcess(), 0x10 as *const c_void, dst.as_mut_ptr().cast(), 4, &mut n) };
        assert!(bad == 0 && n == 0);
    }
}
