//! Linux (PengVIn): the Win32 items upstream files import from `windows_sys`, so those files build
//! unchanged apart from a `#[cfg]` pair on their `use` line. They are the shared look-alikes of
//! `pengvin/addon` (same names and types as `windows-sys`): `ReadProcessMemory` is one
//! `process_vm_readv` on this process, so a bad address fails instead of faulting.
//! Compiled only off Windows (`lib.rs`). (Kino141 fork addition.)

pub use pengvin_addon::win32::{
    GetCurrentProcess, ReadProcessMemory, VK_BACK, VK_DOWN, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_void;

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
