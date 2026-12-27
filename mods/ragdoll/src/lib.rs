//! `ragdoll.dll` (Kino141 fork add-on, testing): hold LT, look at a person, press Y and they
//! ragdoll with the game's own `TASK_KNOCKED_OUT`. Off by default (Mod Settings > Ragdoll
//! (Testing)). Delete the DLL and nothing of it is left in VISF.
//!
//! It runs on `bbc_mods.dll`'s script frame (`bbc_sdk_script_frame_v1`) and asks VISF, through its
//! add-on API (`visf_addon_*_v1`, `mods/intimacy/src/addon_api.rs`), who LT is on and for the one
//! `[Y]` prompt, which gives way to every VISF feature. The natives are called directly: each
//! wrapper's address comes from BBCVIHook's `index.inc` for build 1.0.2.1, and the native's ID
//! embedded in the wrapper is checked first. Another game build = it stays off and logs why.

use std::ffi::{c_char, c_void};
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
#[cfg(not(windows))]
use pengvin_addon::win32::{GetModuleHandleA, GetProcAddress, GetTickCount64};
#[cfg(windows)]
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
#[cfg(windows)]
use windows_sys::Win32::System::SystemInformation::GetTickCount64;

// ---------------------------------------------------------------------------------------------
// Natives

/// `(wrapper RVA, offset of the embedded native ID, ID)` from BBCVIHook's `index.inc`.
type Native = (usize, usize, u64);
const TASK_KNOCKED_OUT: Native = (0x044C_7010, 81, 0xF5B6_A5D7_06FB_D80F); // (ped, int, bool)
const KNOCKED_OUT_SET_DURATION: Native = (0x044C_6FB0, 73, 0x1E90_8484_004A_DF5C); // (ped, int)
const WAS_PED_KNOCKED_OUT: Native = (0x04BD_CE60, 105, 0x1531_12DE_9E89_808C); // (ped) -> bool
const IS_PED_RAGDOLL: Native = (0x04BD_1410, 80, 0xA7E3_A4AA_B81B_1688); // (ped) -> bool
const IS_PED_FALLING_OVER: Native = (0x04BD_0480, 105, 0x7921_3F09_C1A6_D2FB); // (ped) -> bool
const SET_PED_CAN_RAGDOLL: Native = (0x04BD_83B0, 103, 0xA95A_B1D5_4ED7_C88F); // (ped, bool)
const ALL: [(&str, Native); 6] = [
    ("TASK_KNOCKED_OUT", TASK_KNOCKED_OUT),
    ("_TASK_KNOCKED_OUT_SET_DURATION", KNOCKED_OUT_SET_DURATION),
    ("WAS_PED_KNOCKED_OUT", WAS_PED_KNOCKED_OUT),
    ("IS_PED_RAGDOLL", IS_PED_RAGDOLL),
    ("IS_PED_FALLING_OVER", IS_PED_FALLING_OVER),
    ("SET_PED_CAN_RAGDOLL", SET_PED_CAN_RAGDOLL),
];

static BASE: AtomicUsize = AtomicUsize::new(0);

#[repr(C, align(32))]
struct Slots([u64; 64]);

/// BBCVIHook's native `Context` (as VISF's `ambient/guard.rs`).
#[repr(C, align(32))]
struct Context {
    args: *mut u64,
    result: *mut u64,
    count: i32,
    reserved: [u32; 59],
}

/// Calls `n`'s wrapper with `args` (64-bit slots); returns result word 0 (`u64::MAX` = unwritten).
///
/// # Safety
/// In a script-frame callback, with `n` checked by [`verify`].
unsafe fn call(n: Native, args: &[u64]) -> u64 {
    let mut a = Slots([0; 64]);
    a.0[..args.len()].copy_from_slice(args);
    let mut r = Slots([0; 64]);
    r.0[0] = u64::MAX;
    let mut ctx = Context { args: a.0.as_mut_ptr(), result: r.0.as_mut_ptr(), count: args.len() as i32, reserved: [0; 59] };
    // `win64`: the title's calling convention (the same as `system` on Windows x64; PengVIn on Linux).
    let f: unsafe extern "win64" fn(*mut Context) = unsafe { std::mem::transmute(BASE.load(Ordering::Acquire) + n.0) };
    unsafe { f(&mut ctx) };
    r.0[0]
}

unsafe fn query(n: Native, id: [u64; 2]) -> Option<bool> {
    let w = unsafe { call(n, &id) };
    (w != u64::MAX).then_some(w & 0xFF != 0)
}

/// Every wrapper holds its native's ID where `index.inc` says.
fn verify() -> bool {
    let b = BASE.load(Ordering::Acquire);
    b != 0
        && ALL.iter().all(|(name, (at, off, id))| {
            let got = unsafe { ((b + at + off) as *const u64).read_unaligned() };
            let ok = got == *id;
            if !ok {
                log(&format!("{name} not found at {at:#x}+{off} (read {got:#x}): another game build, LT+Y Knock Down stays off"));
            }
            ok
        })
}

// ---------------------------------------------------------------------------------------------
// bbc_mods.dll

type Push = extern "C" fn(*mut c_void, *const u8, usize);
type Values = extern "C" fn(*mut c_void, Push);

struct Host {
    log: unsafe extern "C" fn(*const u8, usize),
    register_switch: unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, *const c_char, extern "C" fn() -> bool, extern "C" fn(bool)),
    register_choice: unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, *const c_char, Values, extern "C" fn() -> usize, extern "C" fn(usize)),
    #[allow(clippy::type_complexity)]
    register_slider: unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, *const c_char, i32, i32, i32, *const c_char, bool, i32, extern "C" fn() -> i32, extern "C" fn(i32)),
    script_frame: unsafe extern "C" fn(Option<extern "C" fn()>) -> i32,
    lt_held: extern "C" fn() -> bool,
    lt_ped: extern "C" fn(f32) -> usize,
    y_prompt: extern "C" fn(*const u8, usize) -> bool,
    y_pressed: extern "C" fn() -> bool,
    why_not: unsafe extern "C" fn(*mut u8, usize) -> usize,
    ped_ref: unsafe extern "C" fn(usize, *mut [u64; 2]) -> bool,
    toast: extern "C" fn(*const u8, usize, *const u8, usize, f32),
}

static HOST: OnceLock<Option<Host>> = OnceLock::new();

// Each export's type is the field it fills.
#[allow(clippy::missing_transmute_annotations)]
fn host() -> Option<&'static Host> {
    HOST.get_or_init(|| unsafe {
        let h = GetModuleHandleA(c"bbc_mods.dll".as_ptr().cast());
        if h.is_null() {
            return None;
        }
        macro_rules! get {
            ($name:literal) => {
                std::mem::transmute(GetProcAddress(h, concat!($name, "\0").as_ptr())?)
            };
        }
        Some(Host {
            log: get!("bbc_sdk_log"),
            register_switch: get!("bbc_sdk_register_switch"),
            register_choice: get!("bbc_sdk_register_choice"),
            register_slider: get!("bbc_sdk_register_slider"),
            script_frame: get!("bbc_sdk_script_frame_v1"),
            lt_held: get!("visf_addon_lt_held_v1"),
            lt_ped: get!("visf_addon_lt_ped_v1"),
            y_prompt: get!("visf_addon_y_prompt_v1"),
            y_pressed: get!("visf_addon_y_pressed_v1"),
            why_not: get!("visf_addon_why_not_v1"),
            ped_ref: get!("visf_addon_ped_ref_v1"),
            toast: get!("visf_addon_toast_v1"),
        })
    })
    .as_ref()
}

fn log(msg: &str) {
    if let Some(h) = host() {
        let line = format!("ragdoll: {msg}");
        unsafe { (h.log)(line.as_ptr(), line.len()) };
    }
}

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

// ---------------------------------------------------------------------------------------------
// Settings (Mod Settings > Ragdoll (Testing); same `mods.ini` keys as when it lived in VISF)

static ENABLED: AtomicBool = AtomicBool::new(false);
static KIND: AtomicUsize = AtomicUsize::new(0);
static LENGTH_MS: AtomicI32 = AtomicI32::new(0);
const KINDS: [&str; 3] = ["Type 0", "Type 1", "Type 2"];

extern "C" fn get_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}
extern "C" fn set_enabled(v: bool) {
    ENABLED.store(v, Ordering::Relaxed);
}
extern "C" fn kind_values(ctx: *mut c_void, push: Push) {
    for k in KINDS {
        push(ctx, k.as_ptr(), k.len());
    }
}
extern "C" fn get_kind() -> usize {
    KIND.load(Ordering::Relaxed)
}
extern "C" fn set_kind(v: usize) {
    KIND.store(v.min(KINDS.len() - 1), Ordering::Relaxed);
}
extern "C" fn get_length() -> i32 {
    LENGTH_MS.load(Ordering::Relaxed)
}
extern "C" fn set_length(v: i32) {
    LENGTH_MS.store(v.clamp(0, 15_000), Ordering::Relaxed);
}

fn register(h: &Host) {
    let g = c"Ragdoll (Testing)".as_ptr();
    unsafe {
        (h.register_switch)(
            g,
            c"visf.ragdoll.enabled".as_ptr(),
            c"LT+Y Knock Down".as_ptr(),
            c"Testing. Hold LT, look at a person within 10 m, press Y: they ragdoll (the game's knock-out). Off: no prompt, no scan, no calls. Every VISF prompt comes first.".as_ptr(),
            get_enabled,
            set_enabled,
        );
        (h.register_choice)(
            g,
            c"visf.ragdoll.type".as_ptr(),
            c"Knock-Out Type".as_ptr(),
            c"The game's knock-out type argument; try each and see which falls best.".as_ptr(),
            kind_values,
            get_kind,
            set_kind,
        );
        (h.register_slider)(
            g,
            c"visf.ragdoll.length_ms".as_ptr(),
            c"Down For".as_ptr(),
            c"How long they stay down. 0 = the game's own length (about 4 s).".as_ptr(),
            0,
            15_000,
            500,
            c" ms".as_ptr(),
            false,
            0,
            get_length,
            set_length,
        );
    }
}

// ---------------------------------------------------------------------------------------------
// The frame

const REACH_M: f32 = 10.0;
const PICK_MS: u64 = 150;
const PRESS_GAP_MS: u64 = 1_000;
const WATCH_MS: u64 = 8_000;
const LABEL: &str = "Knock Down";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Checked {
    NotYet,
    Ok,
    Mismatch,
}

struct State {
    checked: Checked,
    owns: bool,
    target: usize,
    picked_ms: u64,
    next_press_ms: u64,
    watch: Option<(usize, u64)>,
    last: Option<(bool, bool, bool)>,
    why: String,
}

static STATE: Mutex<State> = Mutex::new(State {
    checked: Checked::NotYet,
    owns: false,
    target: 0,
    picked_ms: 0,
    next_press_ms: 0,
    watch: None,
    last: None,
    why: String::new(),
});

fn note(st: &mut State, why: &str) {
    if st.why != why {
        st.why = why.to_owned();
        if !why.is_empty() {
            log(&format!("holding LT: {why}"));
        }
    }
}

fn take_down(h: &Host, st: &mut State) {
    if st.owns {
        (h.y_prompt)(std::ptr::null(), 0);
        st.owns = false;
    }
    st.target = 0;
}

extern "C" fn frame() {
    let Some(h) = host() else { return };
    let Ok(mut st) = STATE.lock() else { return };
    let now = now_ms();
    unsafe { watch(h, &mut st, now) };
    if !ENABLED.load(Ordering::Relaxed) || !(h.lt_held)() {
        take_down(h, &mut st);
        note(&mut st, "");
        return;
    }
    if st.checked == Checked::NotYet {
        st.checked = if verify() { Checked::Ok } else { Checked::Mismatch };
        if st.checked == Checked::Ok {
            log("knock-out natives found");
        }
    }
    if st.checked != Checked::Ok {
        return;
    }
    if now.saturating_sub(st.picked_ms) >= PICK_MS || st.target == 0 {
        st.picked_ms = now;
        st.target = (h.lt_ped)(REACH_M);
    }
    if st.target == 0 {
        take_down(h, &mut st);
        note(&mut st, "not looking at a person within 10 m");
        return;
    }
    st.owns = (h.y_prompt)(LABEL.as_ptr(), LABEL.len());
    if !st.owns {
        let mut buf = [0u8; 96];
        let n = unsafe { (h.why_not)(buf.as_mut_ptr(), buf.len()) };
        let why = std::str::from_utf8(&buf[..n]).unwrap_or("?").to_owned();
        note(&mut st, &why);
        return;
    }
    note(&mut st, "prompt shown");
    if (h.y_pressed)() && now >= st.next_press_ms {
        st.next_press_ms = now + PRESS_GAP_MS;
        let ped = st.target;
        unsafe { knock_down(h, &mut st, ped, now) };
    }
}

unsafe fn knock_down(h: &Host, st: &mut State, ped: usize, now: u64) {
    let mut id = [0u64; 2];
    if !unsafe { (h.ped_ref)(ped, &mut id) } {
        log(&format!("no entity ref for {ped:#x}"));
        return;
    }
    if unsafe { query(WAS_PED_KNOCKED_OUT, id) } == Some(true) {
        log(&format!("{ped:#x} still on the game's knock-out cooldown"));
        let (t, b) = ("KNOCK DOWN", "Still recovering: try again in a minute");
        (h.toast)(t.as_ptr(), t.len(), b.as_ptr(), b.len(), 3.0);
        return;
    }
    let kind = KIND.load(Ordering::Relaxed) as u64;
    let length = LENGTH_MS.load(Ordering::Relaxed).max(0) as u64;
    unsafe {
        call(SET_PED_CAN_RAGDOLL, &[id[0], id[1], 1]);
        call(TASK_KNOCKED_OUT, &[id[0], id[1], kind, 0]);
        if length > 0 {
            call(KNOCKED_OUT_SET_DURATION, &[id[0], id[1], length]);
        }
    }
    log(&format!(
        "knock down {ped:#x} type {kind}, length {}",
        if length > 0 { format!("{length} ms") } else { "game default".to_owned() }
    ));
    st.watch = Some((ped, now + WATCH_MS));
    st.last = None;
}

/// Logs the knocked-down person's ragdoll state when it changes.
unsafe fn watch(h: &Host, st: &mut State, now: u64) {
    let Some((ped, until)) = st.watch else { return };
    let mut id = [0u64; 2];
    if now >= until || !unsafe { (h.ped_ref)(ped, &mut id) } {
        log(&format!("watch on {ped:#x} done"));
        st.watch = None;
        return;
    }
    let s = unsafe {
        (
            query(IS_PED_RAGDOLL, id).unwrap_or(false),
            query(IS_PED_FALLING_OVER, id).unwrap_or(false),
            query(WAS_PED_KNOCKED_OUT, id).unwrap_or(false),
        )
    };
    if st.last != Some(s) {
        st.last = Some(s);
        log(&format!("{ped:#x} ragdoll={} falling_over={} was_knocked_out={}", s.0, s.1, s.2));
    }
}

// ---------------------------------------------------------------------------------------------
// Entry

/// Called by the loader (`xinput1_4.dll`) after `bbc_mods.dll`'s own init, before the game starts.
#[unsafe(no_mangle)]
pub extern "C" fn bbc_mod_init(base: usize, _tls_index: u32) {
    BASE.store(base, Ordering::Release);
    let Some(h) = host() else { return };
    register(h);
    // The frame bus opens once VISF is up; until then subscribing answers -2.
    if unsafe { (h.script_frame)(Some(frame)) } != 0 {
        std::thread::spawn(|| {
            while let Some(h) = host() {
                std::thread::sleep(std::time::Duration::from_millis(250));
                match unsafe { (h.script_frame)(Some(frame)) } {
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
    log(&format!("loaded v{} (LT+Y Knock Down, testing)", env!("CARGO_PKG_VERSION")));
}

// Linux (PengVIn): `<title.mods>/ragdoll/libragdoll.so`, started after the core like on Windows.
#[cfg(not(windows))]
pengvin_addon::addon_mod!("ragdoll", bbc_mod_init);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_native_is_listed_once_with_its_index_offset() {
        let mut ids: Vec<u64> = ALL.iter().map(|(_, n)| n.2).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), ALL.len());
        assert!(ALL.iter().all(|(_, (at, off, _))| *at > 0x0100_0000 && *off < 128));
    }
}
