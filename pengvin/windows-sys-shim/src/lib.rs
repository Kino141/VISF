//! Linux (PengVIn) stand-in for `windows-sys` (Kino141 fork): the module paths the BBC mods use,
//! each re-exporting the look-alikes of `pengvin_addon::win32` (same names and types as
//! `windows-sys` 0.61). Only what the mods call is here; anything else fails to compile, so a new
//! Win32 call in a mod shows up at the Linux build.
#![allow(non_snake_case, non_camel_case_types)]

pub use pengvin_addon;

pub mod Win32 {
    pub mod Foundation {
        pub use pengvin_addon::win32::{BOOL, FALSE, FARPROC, HANDLE, HINSTANCE, HMODULE, HWND, TRUE};
    }

    pub mod System {
        pub mod Diagnostics {
            pub mod Debug {
                pub use pengvin_addon::win32::{FlushInstructionCache, ReadProcessMemory, WriteProcessMemory};
            }
        }

        pub mod LibraryLoader {
            pub use pengvin_addon::win32::{GetModuleHandleA, GetModuleHandleW, GetProcAddress};
        }

        pub mod Memory {
            pub use pengvin_addon::win32::{
                MEM_COMMIT, MEM_FREE, MEM_PRIVATE, MEM_RELEASE, MEM_RESERVE, MEMORY_BASIC_INFORMATION,
                PAGE_EXECUTE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_NOACCESS,
                PAGE_PROTECTION_FLAGS, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY, VIRTUAL_ALLOCATION_TYPE,
                VIRTUAL_FREE_TYPE, VirtualAlloc, VirtualFree, VirtualProtect, VirtualQuery,
            };
        }

        pub mod SystemInformation {
            pub use pengvin_addon::win32::{GetTickCount, GetTickCount64};
        }

        pub mod Threading {
            pub use pengvin_addon::win32::{GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId};
        }
    }

    pub mod UI {
        pub mod Input {
            pub mod KeyboardAndMouse {
                pub type VIRTUAL_KEY = u16;
                pub use pengvin_addon::win32::{
                    GetAsyncKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F2,
                    VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_F10, VK_F11, VK_F12, VK_HOME, VK_INSERT,
                    VK_LCONTROL, VK_LEFT, VK_LSHIFT, VK_MENU, VK_NEXT, VK_OEM_MINUS, VK_OEM_PLUS, VK_PRIOR,
                    VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RSHIFT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
                };
            }
        }

        pub mod WindowsAndMessaging {
            pub use pengvin_addon::win32::{GetForegroundWindow, GetWindowThreadProcessId};
        }
    }
}
