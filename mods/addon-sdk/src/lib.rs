//! Shared code for the mods split out of intimacy (Kino141 fork): `witness`, and the next ones.
//!
//! Each such mod is its own library. On Windows it is `mods\<mod>.dll`, which `bbc_mods.dll`
//! starts with `bbc_mod_init(base, tls_index)`. On Linux (PengVIn) it is
//! `<title.mods>/<mod>/lib<mod>.so`, whose `mod.toml` says `requires = ["bbc-mods"]`. In both cases
//! it reaches the core through its exports:
//! - [`core`]: `bbc_sdk_*` (log, Mod Settings rows, the script frame, the config folder);
//! - [`world`]: `visf_addon_*_v1` (peds, positions, tasks), from `intimacy/src/addon_api.rs`;
//! - [`settings`]: the mod's own `<mod>.ini` beside `mods.ini`, shown as its own Mod Settings tab
//!   (and, on PengVIn, its own section of Settings > PengVIn > Mods), reloaded when the file
//!   changes.
//!
//! Delete the mod's library and nothing of it is left in VISF.

pub mod core;
pub mod settings;
pub mod world;

#[cfg(not(windows))]
pub use pengvin_addon;

pub use world::Vec3;

/// Milliseconds since boot.
pub fn now_ms() -> u64 {
    #[cfg(windows)]
    {
        unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }
    }
    #[cfg(not(windows))]
    {
        unsafe { pengvin_addon::win32::GetTickCount64() }
    }
}

/// Declares the mod's entry for both systems: `bbc_mod_init` (Windows, called by the loader after
/// `bbc_mods.dll`) and, on Linux, PengVIn's `pengvin_mod_entry`, which calls the same init and then
/// mirrors the mod's rows into its own launcher section.
///
/// `addon_sdk::addon_entry!("witness", init);` where `fn init(base: usize)`.
#[macro_export]
macro_rules! addon_entry {
    ($name:literal, $init:path) => {
        /// Called by the loader after the core's own init, before the game starts.
        #[unsafe(no_mangle)]
        pub extern "C" fn bbc_mod_init(base: usize, _tls_index: u32) {
            $init(base);
        }

        #[cfg(not(windows))]
        $crate::pengvin_addon::addon_mod!($name, bbc_mod_init);
    };
}
