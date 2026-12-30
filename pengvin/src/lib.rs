//! **VISF (VI Sex Framework — WIP)** as a native Linux mod for **PengVIn** (Native Mod ABI v1.4).
//!
//! PengVIn maps `game_scarlett_master.exe` 1.0.2.1 itself and runs its Win64 code natively (TEB
//! behind `gs`), so VISF's gameplay crates run unchanged: only the host glue differs from the
//! Windows `bbc_mods.dll` build.
//!
//! | Windows (`payload/` + `loader/`) | PengVIn (this crate) |
//! |---|---|
//! | `xinput1_4.dll` proxy arms an entry hook, then calls `bbc_mod_init(base, tls_index)` | PengVIn `dlopen`s `libvisf.so` and calls `pengvin_mod_entry` before the title starts |
//! | own 14-byte inline detours (`larp_loader::detour`) | `hooks.install_detour_into` (PengVIn relocates the prologue), chaining ahead of an existing `E9` / `FF 25` jump when the function is already hooked |
//! | `GetAsyncKeyState`, XInput, Raw Input | `input.is_key_down` (Win32 VKs), `input.pad_state`, `on_mouse` |
//! | `VirtualProtect` | `memory.write` (guarded), `mprotect` fallback |
//! | `<launcher root>\mods.ini`, `intimacy-keys.ini`, `mods\intimacy\packs\` | `<data_dir>/mods.ini`, `<data_dir>/intimacy-keys.ini`, `<mod_dir>/packs/` |
//! | `logs\visf.log` | `<title.mods>/.pengvin/logs/visf.log` (through `host.log`) |
//!
//! VISF's own Mod Settings tab (pause menu) is installed as on Windows; every on/off switch,
//! selector and number slider is also mirrored into **Settings → PengVIn → Mods** and kept in step both ways.
//!
//! **It is also the BBC Mods core:** it builds as `libbbc_mods.so` and is installed as
//! `<title.mods>/bbc-mods/`, the folder and library the separate BBC mods' PengVIn builds look
//! for (`requires = ["bbc-mods"]`, `GetModuleHandleA("bbc_mods.dll")` → `dlopen(.../bbc-mods/
//! libbbc_mods.so)`). It exports their `bbc_sdk_*` C SDK, so their switches land in the same
//! Mod Settings screen. Not provided: the core's own Undress Wardrobe / Classic Mode / First
//! Person, and the wardrobe exports (`bbc_wardrobe_*_v1`); mods that use those skip them.

#[cfg(target_os = "linux")]
mod glibc_compat;
// The rest of the Windows core's C SDK, for the separate mods' Linux builds.
mod sdk_more;

use std::ffi::{CStr, c_char};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use bbc_mods::platform::{self, InputBackend, XPad, xbtn};
use pengvin_mod::config::{Config, ConfigId};
use pengvin_mod::input::{
    PAD_A, PAD_B, PAD_DPAD_DOWN, PAD_DPAD_LEFT, PAD_DPAD_RIGHT, PAD_DPAD_UP, PAD_LEFT_SHOULDER, PAD_LEFT_THUMB,
    PAD_MENU, PAD_RIGHT_SHOULDER, PAD_RIGHT_THUMB, PAD_VIEW, PAD_X, PAD_Y, Pad,
};
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};

/// The host, for the platform callbacks (plain `fn` pointers, so they cannot capture it).
static HOST: OnceLock<Host> = OnceLock::new();

fn host() -> Option<Host> {
    HOST.get().copied()
}

// ---------------------------------------------------------------------------------------------
// Logging: `tracing` lines go to PengVIn's per-mod log.

struct HostLog {
    buf: Vec<u8>,
}

impl Write for HostLog {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for HostLog {
    fn drop(&mut self) {
        let text = String::from_utf8_lossy(&self.buf);
        let line = text.trim_end();
        if line.is_empty() {
            return;
        }
        if let Some(h) = host() {
            let level = if line.contains(" ERROR ") {
                LogLevel::Error
            } else if line.contains(" WARN ") {
                LogLevel::Warn
            } else if line.contains(" DEBUG ") || line.contains(" TRACE ") {
                LogLevel::Debug
            } else {
                LogLevel::Info
            };
            h.log(level, line);
        }
    }
}

fn init_logging() {
    let _ = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_target(false)
        .without_time()
        .with_writer(|| HostLog { buf: Vec::with_capacity(256) })
        .try_init();
}

// ---------------------------------------------------------------------------------------------
// Detours

/// `jmp [rip+0]` followed by the 64-bit target.
fn abs_jump(target: usize) -> [u8; 14] {
    let mut c = [0u8; 14];
    c[..6].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
    c[6..].copy_from_slice(&(target as u64).to_le_bytes());
    c
}

/// Where an existing jump at a function's entry leads (`E9 rel32` or `FF 25 00000000 <u64>`).
fn existing_jump(target: usize) -> Option<usize> {
    let h = host()?;
    let mut head = [0u8; 14];
    if !h.memory().read(target, &mut head) {
        return None;
    }
    match head {
        [0xE9, a, b, c, d, ..] => {
            let rel = i32::from_le_bytes([a, b, c, d]) as isize;
            Some((target + 5).wrapping_add_signed(rel))
        }
        [0xFF, 0x25, 0, 0, 0, 0, rest @ ..] => {
            let mut q = [0u8; 8];
            q.copy_from_slice(&rest);
            Some(u64::from_le_bytes(q) as usize)
        }
        _ => None,
    }
}

/// `bbc_mods::host::DetourFn` on PengVIn. `rip_rel` is not needed: PengVIn decodes and relocates
/// the displaced instructions itself, after checking they equal `entry`.
fn detour_bridge(
    target: usize,
    entry: &[u8],
    _rip_rel: &[usize],
    hook: usize,
    original: &AtomicUsize,
) -> Result<(), String> {
    let h = host().ok_or("PengVIn host not initialized")?;
    let hooks = h.hooks();
    // SAFETY: `target` is a title function whose entry bytes VISF verified (`entry`), and `hook`
    // is an `extern "win64"` function with the same signature.
    if unsafe { hooks.install_detour_into(target, Some(entry), hook, original) } {
        return Ok(());
    }
    // Already hooked (by PengVIn itself or another mod): chain ahead of that jump, as the Windows
    // loader does. Our hook runs first; its `original` is the previous hook, which still reaches
    // the real function through its own trampoline.
    let Some(prev) = existing_jump(target) else {
        return Err(format!("PengVIn refused the detour at {target:#x} (entry bytes differ)"));
    };
    // SAFETY: a 14-byte absolute jump to `hook`.
    let relay = unsafe { hooks.alloc_near_stub(&abs_jump(hook)) }
        .ok_or_else(|| format!("no near stub memory for a chained detour at {target:#x}"))?;
    let rel = i32::try_from(relay as i64 - (target as i64 + 5))
        .map_err(|_| format!("chained relay {relay:#x} out of rel32 reach of {target:#x}"))?;
    let mut jmp = [0u8; 5];
    jmp[0] = 0xE9;
    jmp[1..].copy_from_slice(&rel.to_le_bytes());
    original.store(prev, Ordering::SeqCst);
    // SAFETY: replaces the existing 5-byte jump at `target` with one to our relay, before the
    // title runs (`pengvin_mod_entry` is pre-boot).
    if let Err(e) = unsafe { platform::write_protected(target, &jmp) } {
        original.store(0, Ordering::SeqCst);
        return Err(format!("chained detour write at {target:#x} failed: {e}"));
    }
    tracing::info!("VISF: chained ahead of an existing hook at {target:#x} (previous {prev:#x})");
    Ok(())
}

/// `bbc_mods::host::CallSiteFn` on PengVIn: the `E8 rel32` at `target` (whose bytes must be
/// `old`) is pointed at a near relay `jmp [rip] -> hook`, as the Windows loader does.
fn call_site_bridge(target: usize, old: &[u8; 5], hook: usize) -> Result<(), String> {
    let h = host().ok_or("PengVIn host not initialized")?;
    if old[0] != 0xE8 {
        return Err(format!("call_site expected E8 opcode at {target:#x}"));
    }
    let mut cur = [0u8; 5];
    if !h.memory().read(target, &mut cur) || &cur != old {
        return Err(format!("call_site bytes differ at {target:#x}"));
    }
    // SAFETY: a 14-byte absolute jump to `hook`.
    let relay = unsafe { h.hooks().alloc_near_stub(&abs_jump(hook)) }
        .ok_or_else(|| format!("no near stub memory for the call site at {target:#x}"))?;
    let rel = i32::try_from(relay as i64 - (target as i64 + 5))
        .map_err(|_| format!("call_site relay {relay:#x} out of rel32 reach of {target:#x}"))?;
    let mut call = [0xE8, 0, 0, 0, 0];
    call[1..].copy_from_slice(&rel.to_le_bytes());
    // SAFETY: the verified call instruction, before the title runs.
    unsafe { platform::write_protected(target, &call) }
        .map_err(|e| format!("call_site write at {target:#x} failed: {e}"))
}

// ---------------------------------------------------------------------------------------------
// Platform callbacks

fn write_title(addr: usize, data: &[u8]) -> bool {
    // SAFETY: the callers patch title code/data slots they verified.
    host().is_some_and(|h| unsafe { h.memory().write(addr, data) })
}

fn key_down(vk: u8) -> bool {
    host().is_some_and(|h| h.input().is_key_down(vk))
}

fn window_focused() -> bool {
    host().is_none_or(|h| h.input().window_focused())
}

const PAD_MAP: [(u32, u16); 14] = [
    (PAD_DPAD_UP, xbtn::DPAD_UP),
    (PAD_DPAD_DOWN, xbtn::DPAD_DOWN),
    (PAD_DPAD_LEFT, xbtn::DPAD_LEFT),
    (PAD_DPAD_RIGHT, xbtn::DPAD_RIGHT),
    (PAD_MENU, xbtn::START),
    (PAD_VIEW, xbtn::BACK),
    (PAD_LEFT_THUMB, xbtn::LTHUMB),
    (PAD_RIGHT_THUMB, xbtn::RTHUMB),
    (PAD_LEFT_SHOULDER, xbtn::LB),
    (PAD_RIGHT_SHOULDER, xbtn::RB),
    (PAD_A, xbtn::A),
    (PAD_B, xbtn::B),
    (PAD_X, xbtn::X),
    (PAD_Y, xbtn::Y),
];

/// PengVIn pad → XInput layout (both use `+Y` = up).
pub fn to_xpad(p: &Pad) -> XPad {
    let buttons = PAD_MAP.iter().filter(|(pv, _)| p.buttons & pv != 0).fold(0u16, |m, (_, x)| m | x);
    XPad {
        buttons,
        left_trigger: platform::trigger_to_u8(p.left_trigger),
        right_trigger: platform::trigger_to_u8(p.right_trigger),
        thumb_lx: platform::axis_to_i16(p.left_x),
        thumb_ly: platform::axis_to_i16(p.left_y),
        thumb_rx: platform::axis_to_i16(p.right_x),
        thumb_ry: platform::axis_to_i16(p.right_y),
    }
}

fn pad(slot: u32) -> Option<XPad> {
    host()?.input().pad_state(slot).map(|p| to_xpad(&p))
}

/// The title's TLS slot index, read from its PE TLS directory (`AddressOfIndex`).
fn title_tls_index(h: &Host) -> Option<u32> {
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
        // Optional header (PE32+) data directory 9 = TLS.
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

// ---------------------------------------------------------------------------------------------
// Settings bridge: VISF switches/selectors <-> PengVIn typed config.

enum Bridged {
    Switch { key: &'static str, id: ConfigId },
    Choice { key: &'static str, id: ConfigId },
    Slider { key: &'static str, id: ConfigId },
}

impl Bridged {
    fn key(&self) -> &'static str {
        match *self {
            Self::Switch { key, .. } | Self::Choice { key, .. } | Self::Slider { key, .. } => key,
        }
    }
}

/// Every mirrored row, with the PengVIn config it lives in: the core's own, or (KINOS) a split-out
/// mod's (`visf_pengvin_bridge_v1`), so each mod's rows show under that mod in the launcher.
static BRIDGE: Mutex<Vec<(Config, Bridged)>> = Mutex::new(Vec::new());
static TICKS: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" fn on_bool(user: usize, _id: ConfigId, value: bool) {
    // SAFETY: `user` is a `&'static str` key leaked in `bridge_settings`.
    let key = unsafe { *(user as *const &'static str) };
    bbc_mods::switches::set(key, value);
}

unsafe extern "C" fn on_choice(user: usize, _id: ConfigId, index: u32) {
    // SAFETY: as in `on_bool`.
    let key = unsafe { *(user as *const &'static str) };
    bbc_mods::switches::set_choice(key, index as usize);
}

/// The registered slider row with this key.
fn slider(key: &str) -> Option<bbc_mods::switches::SliderEntry> {
    bbc_mods::switches::tabs().into_iter().flat_map(|t| t.3).find(|s| s.key == key)
}

unsafe extern "C" fn on_int(user: usize, _id: ConfigId, value: i64) {
    // SAFETY: as in `on_bool`.
    let key = unsafe { *(user as *const &'static str) };
    if let Some(s) = slider(key) {
        let v = value.clamp(i64::from(s.min), i64::from(s.max)) as i32;
        bbc_mods::switches::set_slider_index(key, s.index_of(v));
    }
}

fn leak_key(key: &'static str) -> usize {
    Box::leak(Box::new(key)) as *const &'static str as usize
}

/// Mirrors every row not mirrored yet into `cfg`; returns how many. Registration is only valid
/// inside the calling mod's `pengvin_mod_entry` (its `init` / `register`).
fn bridge_settings(cfg: Config) -> usize {
    let mut bridged = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    let before = bridged.len();
    let done: Vec<&'static str> = bridged.iter().map(|(_, b)| b.key()).collect();
    for (group, switches, choices, sliders) in bbc_mods::switches::tabs() {
        let switches: Vec<_> = switches.into_iter().filter(|s| !done.contains(&s.key)).collect();
        let choices: Vec<_> = choices.into_iter().filter(|c| !done.contains(&c.key)).collect();
        let sliders: Vec<_> = sliders.into_iter().filter(|s| !done.contains(&s.key)).collect();
        for s in switches {
            let label = format!("{group}: {}", s.label);
            let Some(id) = cfg.register_bool(s.key, &label, s.help, s.get(), Some(on_bool), leak_key(s.key)) else {
                continue;
            };
            // PengVIn keeps its own saved value: apply it if it differs from `mods.ini`.
            let saved = cfg.get_bool(id);
            if saved != s.get() {
                bbc_mods::switches::set(s.key, saved);
            }
            bridged.push((cfg, Bridged::Switch { key: s.key, id }));
        }
        // The Names rows are actions (pick "Rename on resume", then type), not saved values:
        // a saved index would re-arm a rename at every launch.
        for c in choices.into_iter().filter(|c| !c.key.starts_with("intimacy.name_")) {
            let values = c.values();
            if values.is_empty() {
                continue;
            }
            let opts: Vec<&str> = values.iter().map(String::as_str).collect();
            let label = format!("{group}: {}", c.label);
            let cur = c.get().min(values.len() - 1) as u32;
            let Some(id) = cfg.register_choice(c.key, &label, c.help, &opts, cur, Some(on_choice), leak_key(c.key))
            else {
                continue;
            };
            let saved = cfg.get_choice(id);
            if saved != cur {
                bbc_mods::switches::set_choice(c.key, saved as usize);
            }
            bridged.push((cfg, Bridged::Choice { key: c.key, id }));
        }
        // Number rows: PengVIn shows the same range and step (the suffix goes in the label).
        for s in sliders {
            let (min, max, step) = (i64::from(s.min), i64::from(s.max.max(s.min)), i64::from(s.step.max(1)));
            let label = if s.suffix.trim().is_empty() {
                format!("{group}: {}", s.label)
            } else {
                format!("{group}: {} ({})", s.label, s.suffix.trim())
            };
            let cur = i64::from(s.get());
            let Some(id) = cfg.register_int(s.key, &label, s.help, cur, min, max, step, Some(on_int), leak_key(s.key))
            else {
                continue;
            };
            let saved = cfg.get_int(id);
            if saved != cur {
                let v = saved.clamp(min, max) as i32;
                bbc_mods::switches::set_slider_index(s.key, s.index_of(v));
            }
            bridged.push((cfg, Bridged::Slider { key: s.key, id }));
        }
    }
    bridged.len() - before
}

/// KINOS: a split-out mod (`witness`, `ragdoll`, ...) calls this from its own PengVIn entry, after
/// registering its Mod Settings rows with the core, so those rows show (and save) under that mod
/// in Settings > PengVIn > Mods. Returns how many rows it mirrored.
///
/// # Safety
/// `api` is null or the calling mod's live `ConfigApi`, during its `pengvin_mod_entry`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_pengvin_bridge_v1(api: *const pengvin_mod::config::ConfigApi) -> u32 {
    if api.is_null() {
        return 0;
    }
    let n = bridge_settings(Config::new(unsafe { *api }));
    tracing::info!("VISF: mirrored {n} add-on setting(s) into its PengVIn mod section");
    n as u32
}

/// Pushes changes made in VISF's own pause-menu tab back into PengVIn's config.
fn sync_settings() {
    let Ok(bridged) = BRIDGE.try_lock() else { return };
    if bridged.is_empty() {
        return;
    }
    let tabs = bbc_mods::switches::tabs();
    for (cfg, b) in bridged.iter() {
        match *b {
            Bridged::Switch { key, id } => {
                if let Some(s) = tabs.iter().flat_map(|t| t.1.iter()).find(|s| s.key == key) {
                    let v = s.get();
                    if cfg.get_bool(id) != v {
                        cfg.set_bool(id, v);
                    }
                }
            }
            Bridged::Choice { key, id } => {
                if let Some(c) = tabs.iter().flat_map(|t| t.2.iter()).find(|c| c.key == key) {
                    let v = c.get() as u32;
                    if cfg.get_choice(id) != v {
                        cfg.set_choice(id, v);
                    }
                }
            }
            Bridged::Slider { key, id } => {
                if let Some(s) = tabs.iter().flat_map(|t| t.3.iter()).find(|s| s.key == key) {
                    let v = i64::from(s.get());
                    if cfg.get_int(id) != v {
                        cfg.set_int(id, v);
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The mod

struct Visf;

impl NativeMod for Visf {
    const HAS_MOUSE_LISTENER: bool = true;

    fn init(h: Host) -> Result<Self, String> {
        let _ = HOST.set(h);
        init_logging();
        let base = h.title_base();
        tracing::info!(
            "VISF (VI Sex Framework) v{} on PengVIn: title_base={base:#x}, image_size={:#x}, timestamp={:#010x}",
            env!("CARGO_PKG_VERSION"),
            h.title_image_size(),
            h.title_timestamp(),
        );
        if base == 0 {
            return Err("PengVIn gave no title image base".into());
        }

        let data_dir = PathBuf::from(h.data_dir());
        let mod_dir = PathBuf::from(h.mod_dir());
        let _ = std::fs::create_dir_all(&data_dir);
        adopt_old_settings(&data_dir);
        platform::set_config_root(data_dir.clone());
        platform::set_packs_dir(mod_dir.join("packs"));
        platform::set_writer(write_title);
        platform::set_input_backend(InputBackend { key_down, window_focused, pad });
        tracing::info!(
            "VISF: settings in {}, packs in {}",
            data_dir.display(),
            mod_dir.join("packs").display()
        );

        bbc_mods::host::set_detour(detour_bridge);
        bbc_mods::host::set_call_site(call_site_bridge);
        match title_tls_index(&h) {
            Some(i) => bbc_mods::host::set_title_tls_index(i),
            None => tracing::warn!("VISF: title TLS index not found in the PE TLS directory"),
        }
        undress_wardrobe::install(base); // as the Windows payload: before intimacy
        intimacy::install(base);
        bbc_mods::pause_entries::install(base);
        tracing::info!("VISF: initialized");
        Ok(Self)
    }

    fn register(&self, h: Host) -> Result<(), String> {
        let n = bridge_settings(h.config());
        tracing::info!("VISF: mirrored {n} settings into Settings > PengVIn > Mods");
        Ok(())
    }

    fn tick(&self, _frame: u32, _dt: f64, _player_ready: bool) {
        if TICKS.fetch_add(1, Ordering::Relaxed).is_multiple_of(30) {
            sync_settings();
        }
    }

    fn on_mouse(&self, buttons: u8, dx: i32, dy: i32, wheel: i32) -> bool {
        #[cfg(not(windows))]
        intimacy::feed_mouse(buttons, dx, dy, wheel);
        #[cfg(windows)]
        let _ = (buttons, dx, dy, wheel);
        false
    }
}

declare_mod!(Visf);

/// Before it became the `bbc-mods` core this mod was installed as `visf/`, so PengVIn kept its
/// settings in `.pengvin/data/visf/`. Copies any file from there that the new data folder lacks
/// (`mods.ini`, `intimacy-keys.ini`, `intimacy-tuning.ini`, ...). The old folder is left as is.
fn adopt_old_settings(data_dir: &Path) {
    let Some(old) = data_dir.parent().map(|p| p.join("visf")) else { return };
    let Ok(entries) = std::fs::read_dir(&old) else { return };
    let mut copied = Vec::new();
    for e in entries.flatten() {
        let from = e.path();
        let Some(name) = from.file_name() else { continue };
        let to = data_dir.join(name);
        if from.is_file() && !to.exists() && std::fs::copy(&from, &to).is_ok() {
            copied.push(name.to_string_lossy().into_owned());
        }
    }
    if !copied.is_empty() {
        tracing::info!("VISF: copied your settings from {} ({})", old.display(), copied.join(", "));
    }
}

// ---------------------------------------------------------------------------------------------
// BBC Mods C-ABI SDK (the `bbc_mods.dll` exports the separate BBC mods call), as in bbc-mods'
// PengVIn core.

/// Leaks a NUL-terminated UTF-8 string (registered names live for the whole session).
fn leak_cstr(p: *const c_char) -> Option<&'static str> {
    if p.is_null() {
        return None;
    }
    // SAFETY: the caller passes a NUL-terminated string.
    let s = unsafe { CStr::from_ptr(p) }.to_str().ok()?;
    Some(Box::leak(s.to_owned().into_boxed_str()))
}

/// The BBC Mods C-ABI SDK version (`1`).
#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_version() -> u32 {
    1
}

/// Places a detour through PengVIn's hooks. Returns `0` on success, non-zero on error.
///
/// # Safety
/// `entry_ptr` points at `entry_len` bytes, `rip_rel_ptr` is null or points at `rip_rel_len`
/// offsets, `original_out` is writable, and `hook` has the target's signature.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bbc_sdk_detour(
    target: usize,
    entry_ptr: *const u8,
    entry_len: usize,
    rip_rel_ptr: *const usize,
    rip_rel_len: usize,
    hook: usize,
    original_out: *mut usize,
) -> i32 {
    if target == 0 || entry_ptr.is_null() || entry_len < 5 || hook == 0 || original_out.is_null() {
        return -1;
    }
    let entry = unsafe { std::slice::from_raw_parts(entry_ptr, entry_len) };
    let rip_rel = if rip_rel_ptr.is_null() || rip_rel_len == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(rip_rel_ptr, rip_rel_len) }
    };
    let tmp = AtomicUsize::new(0);
    match detour_bridge(target, entry, rip_rel, hook, &tmp) {
        Ok(()) => {
            unsafe { original_out.write(tmp.load(Ordering::Acquire)) };
            0
        }
        Err(e) => {
            tracing::warn!("bbc_sdk_detour({target:#x}) failed: {e}");
            -2
        }
    }
}

/// Registers or updates a dynamic UTF-8 UI text label served by the game's text lookup hook.
///
/// # Safety
/// `utf8_ptr` is null or points at `utf8_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bbc_sdk_set_dynamic_label(hash: u32, utf8_ptr: *const u8, utf8_len: usize) {
    if utf8_ptr.is_null() {
        bbc_mods::pause_entries::set_dynamic_label(hash, None);
        return;
    }
    let bytes = unsafe { std::slice::from_raw_parts(utf8_ptr, utf8_len) };
    if let Ok(s) = std::str::from_utf8(bytes) {
        bbc_mods::pause_entries::set_dynamic_label(hash, Some(s));
    }
}

/// Registers an on/off switch in Pause Menu > Mod Settings (kept in `mods.ini`).
///
/// # Safety
/// Strings are NUL-terminated; the callbacks live as long as the process.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bbc_sdk_register_switch(
    group: *const c_char,
    key: *const c_char,
    label: *const c_char,
    help: *const c_char,
    get: extern "C" fn() -> bool,
    set: extern "C" fn(bool),
) {
    let (Some(group), Some(key), Some(label), Some(help)) =
        (leak_cstr(group), leak_cstr(key), leak_cstr(label), leak_cstr(help))
    else {
        return;
    };
    bbc_mods::switches::register_c_switch(group, key, label, help, get, set);
}

/// Registers a multi-value row in Pause Menu > Mod Settings.
///
/// # Safety
/// As for [`bbc_sdk_register_switch`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bbc_sdk_register_choice(
    group: *const c_char,
    key: *const c_char,
    label: *const c_char,
    help: *const c_char,
    values: bbc_mods::switches::CValuesFn,
    get: extern "C" fn() -> usize,
    set: extern "C" fn(usize),
) {
    let (Some(group), Some(key), Some(label), Some(help)) =
        (leak_cstr(group), leak_cstr(key), leak_cstr(label), leak_cstr(help))
    else {
        return;
    };
    bbc_mods::switches::register_c_choice(group, key, label, help, values, get, set);
}

/// Logs an info line from a separate mod into this mod's log.
///
/// # Safety
/// `utf8_ptr` points at `utf8_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bbc_sdk_log(utf8_ptr: *const u8, utf8_len: usize) {
    if utf8_ptr.is_null() || utf8_len == 0 {
        return;
    }
    let bytes = unsafe { std::slice::from_raw_parts(utf8_ptr, utf8_len) };
    if let Ok(s) = std::str::from_utf8(bytes) {
        tracing::info!("{s}");
    }
}

/// Linux SDK extra: the title's image base, for separate mods.
#[unsafe(no_mangle)]
pub extern "C" fn bbc_sdk_title_base() -> usize {
    host().map_or(0, |h| h.title_base())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_buttons_map_to_xinput_masks() {
        let p = Pad {
            buttons: PAD_A | PAD_Y | PAD_LEFT_SHOULDER | PAD_DPAD_DOWN | PAD_MENU,
            left_trigger: 1.0,
            right_trigger: 0.0,
            left_x: -1.0,
            left_y: 1.0,
            right_x: 0.0,
            right_y: -0.5,
        };
        let x = to_xpad(&p);
        assert_eq!(x.buttons, xbtn::A | xbtn::Y | xbtn::LB | xbtn::DPAD_DOWN | xbtn::START);
        assert_eq!(x.left_trigger, 255);
        assert_eq!(x.right_trigger, 0);
        assert_eq!(x.thumb_lx, -32767);
        assert_eq!(x.thumb_ly, 32767);
        assert_eq!(x.thumb_ry, -16384);
    }

    #[test]
    fn abs_jump_encodes_target() {
        let j = abs_jump(0x1122_3344_5566_7788);
        assert_eq!(&j[..6], &[0xFF, 0x25, 0, 0, 0, 0]);
        assert_eq!(u64::from_le_bytes(j[6..].try_into().unwrap()), 0x1122_3344_5566_7788);
    }
}
