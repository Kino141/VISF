//! Linux (PengVIn): the Win32 calls this crate declares in its own `#[link(name = "kernel32")]`
//! blocks, with the same signatures (process handles as `isize`), on top of the shared
//! look-alikes in `pengvin/addon`: reads are `process_vm_readv` on this process, `VirtualQuery`
//! reads `/proc/self/maps`, `VirtualAlloc` at an address is `mmap(MAP_FIXED_NOREPLACE)`.
//! Compiled only off Windows (`lib.rs`). (Kino141 fork addition.)
#![allow(non_snake_case, clippy::missing_safety_doc)]

use pengvin_addon::win32 as w;
use std::ffi::c_void;

pub unsafe fn GetCurrentProcess() -> isize {
    -1
}

pub unsafe fn GetCurrentThreadId() -> u32 {
    unsafe { w::GetCurrentThreadId() }
}

pub unsafe fn ReadProcessMemory(_process: isize, address: *const u8, buffer: *mut u8, size: usize, read: *mut usize) -> i32 {
    unsafe { w::ReadProcessMemory(std::ptr::null_mut(), address.cast(), buffer.cast(), size, read) }
}

pub unsafe fn VirtualQuery<T>(address: *const c_void, info: *mut T, size: usize) -> usize {
    unsafe { w::VirtualQuery(address, info, size) }
}

pub unsafe fn VirtualAlloc(address: *const c_void, size: usize, kind: u32, protect: u32) -> *mut c_void {
    unsafe { w::VirtualAlloc(address, size, kind, protect) }
}

pub unsafe fn VirtualProtect(address: *const c_void, size: usize, protect: u32, old: *mut u32) -> i32 {
    unsafe { w::VirtualProtect(address, size, protect, old) }
}

pub unsafe fn FlushInstructionCache(_process: isize, _address: *const c_void, _size: usize) -> i32 {
    1
}
