//! LT+Y Knock Down (testing): hold LT, look at a person, press Y and they ragdoll with the game's
//! own `TASK_KNOCKED_OUT`. Off by default (Mod Settings > Ragdoll (Testing)).
//!
//! The natives are called directly, the way `ambient/guard.rs` calls its two: each wrapper's
//! address comes from BBCVIHook's `index.inc` for build 1.0.2.1, and the native's ID embedded in
//! the wrapper is checked before any call. If one does not match (another game build), the
//! feature switches itself off and logs why. No BBCVIHook plugin is needed.
//!
//! It never takes a prompt from another feature: it shows only while the escort prompt row is
//! free, and stands down in clubs, scenes, missions, modals, on Lucia's dance / escort loops, while
//! the stage show or the Jason & Lucia prompts are up, and on the other lead while those prompts
//! are switched on. While the Flirt prompt is up it hides ours (the game's own rule for that row).
//! (Kino141 fork addition.)

use crate::extra_switches;
use crate::math::Vec3;
use crate::rva::{self, EntityRef16};
use crate::undress;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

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

/// How far the person may be.
const REACH_M: f32 = 10.0;
/// The look-at target is re-picked this often while LT is held.
const PICK_MS: u64 = 150;
/// After a knock-down, Y does nothing this long.
const PRESS_GAP_MS: u64 = 1_000;
/// Their ragdoll state is logged (on change) this long after a knock-down.
const WATCH_MS: u64 = 8_000;
const LABEL: &str = "Knock Down";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Checked {
    NotYet,
    Ok,
    /// Another game build: the feature stays off.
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
    reason: &'static str,
}

static STATE: Mutex<State> = Mutex::new(State {
    checked: Checked::NotYet,
    owns: false,
    target: 0,
    picked_ms: 0,
    next_press_ms: 0,
    watch: None,
    last: None,
    reason: "",
});
/// Our label is on the escort prompt row, or a knock-down is being watched.
static BUSY: AtomicBool = AtomicBool::new(false);

/// The pump has work this frame.
pub(crate) fn has_script_work() -> bool {
    crate::look_target::held() || BUSY.load(Ordering::Acquire)
}

#[repr(C, align(32))]
struct Slots([u64; 64]);

/// BBCVIHook's native `Context` (`ambient/guard.rs`).
#[repr(C, align(32))]
struct Context {
    args: *mut u64,
    result: *mut u64,
    count: i32,
    reserved: [u32; 59],
}

/// Calls the wrapper of `n` with `args` (64-bit slots); returns result word 0. An unwritten result
/// reads `u64::MAX`.
///
/// # Safety
/// Script thread, natives lock held, and `n` checked by [`verify`].
unsafe fn call(n: Native, args: &[u64]) -> u64 {
    let mut a = Slots([0; 64]);
    a.0[..args.len()].copy_from_slice(args);
    let mut r = Slots([0; 64]);
    r.0[0] = u64::MAX;
    let mut ctx = Context { args: a.0.as_mut_ptr(), result: r.0.as_mut_ptr(), count: args.len() as i32, reserved: [0; 59] };
    let f: unsafe extern "system" fn(*mut Context) = unsafe { std::mem::transmute(rva::base() + n.0) };
    unsafe { f(&mut ctx) };
    r.0[0]
}

/// A bool query: `None` if the native left the result unwritten.
unsafe fn query(n: Native, id: EntityRef16) -> Option<bool> {
    let w = unsafe { call(n, &id.0) };
    (w != u64::MAX).then_some(w & 0xFF != 0)
}

/// Every wrapper holds its native's ID where `index.inc` says.
fn verify() -> bool {
    let b = rva::base();
    b != 0
        && ALL.iter().all(|(name, (at, off, id))| {
            let got = unsafe { rva::rd::<u64>(b + at + off) };
            let ok = got == Some(*id);
            if !ok {
                tracing::warn!("intimacy[ragdoll]: {name} not found at {at:#x}+{off} (read {got:?}): another game build, LT+Y Knock Down stays off");
            }
            ok
        })
}

/// The entity ref the natives take (BBCVIHook's mode 0, as `ambient/guard.rs`).
unsafe fn ref_of(ped: usize) -> Option<EntityRef16> {
    let b = rva::base();
    let convert: unsafe extern "system" fn(usize, *mut EntityRef16, u32) = unsafe { std::mem::transmute(b + rva::RVA_ENTITY_TO_REF16) };
    let mut id = EntityRef16::default();
    unsafe { convert(ped, &mut id, 0) };
    (id.0[0] != 0 || id.0[1] != 0).then_some(id)
}

fn usable(ped: usize) -> bool {
    rva::is_ped_live(ped) && !rva::is_ped_dead_or_dying(ped) && rva::ped_current_vehicle(ped).is_none()
}

/// Why the prompt may not show now ("" = it may).
fn gate(player: usize, ppos: Vec3) -> &'static str {
    if rva::ped_current_vehicle(player).is_some() {
        "in a vehicle"
    } else if crate::is_scene_active() {
        "a scene is running"
    } else if rva::is_on_mission() {
        "on a mission"
    } else if crate::native_ui::is_modal_open() {
        "a modal is open"
    } else if crate::strip_club::detect_current_club_venue(ppos).is_some() || crate::strip_club::is_on_shift() {
        "in a strip club (its prompts come first)"
    } else if crate::escort::is_active_dance_or_solicit_fast() {
        "Lucia's dance / escort loop is running"
    } else if crate::lucia_stage::owns_prompts() {
        "the stage show's prompts are up"
    } else if crate::bootycall::crib_prompts_visible() || crate::bootycall::furniture_prompt_visible() {
        "the Jason & Lucia prompts are up"
    } else {
        ""
    }
}

/// The person nearest the camera's aim, within reach.
fn pick(player: usize, ppos: Vec3) -> usize {
    let skip_lead = crate::bootycall::partner_prompts_enabled();
    let mut best: Option<(usize, f32)> = None;
    rva::for_each_live_ped(player, |ped, pos, _| {
        let d = pos.dist(ppos);
        if d <= REACH_M
            && (rva::is_ped_male_human(ped) || rva::is_ped_female_human(ped))
            && !(skip_lead && (rva::is_lucia_ped(ped) || rva::is_jason_ped(ped)))
            && usable(ped)
            && crate::look_target::lt_on_ped(pos)
            && best.is_none_or(|b| d < b.1)
        {
            best = Some((ped, d));
        }
    });
    best.map_or(0, |b| b.0)
}

fn log_reason(st: &mut State, reason: &'static str) {
    if st.reason != reason {
        st.reason = reason;
        if !reason.is_empty() {
            tracing::info!("intimacy[ragdoll]: holding LT: {reason}");
        }
    }
}

/// Takes our label down. `clear` = false when another feature already wrote over the row.
fn release(st: &mut State, clear: bool) {
    if st.owns {
        if clear {
            let _ = crate::prompt::set_escort_prompts(None, None, None);
        }
        st.owns = false;
    }
    st.target = 0;
}

/// Runs LT+Y Knock Down for one frame.
///
/// # Safety
/// Script thread, with the natives lock held (`undress::fork_pump`).
pub(crate) unsafe fn pump_script_thread_locked(now: u64) {
    let Ok(mut st) = STATE.lock() else { return };
    unsafe { watch(&mut st, now) };
    let t = extra_switches::get();
    let held = crate::look_target::held();
    let player = rva::local_player_ped().filter(|&p| !rva::is_ped_dead_or_dying(p));
    let Some((player, ppos)) = player.and_then(|p| rva::entity_world_pos(p).map(|pos| (p, pos))).filter(|_| t.ragdoll_enabled && held) else {
        release(&mut st, true);
        log_reason(&mut st, "");
        BUSY.store(st.watch.is_some(), Ordering::Release);
        return;
    };
    if st.checked == Checked::NotYet {
        st.checked = if verify() { Checked::Ok } else { Checked::Mismatch };
        if st.checked == Checked::Ok {
            tracing::info!("intimacy[ragdoll]: knock-out natives found");
        }
    }
    if st.checked != Checked::Ok {
        return;
    }
    // Someone else's prompt: ours goes without clearing theirs.
    let reason = gate(player, ppos);
    if !reason.is_empty() {
        release(&mut st, false);
        log_reason(&mut st, reason);
        BUSY.store(st.watch.is_some(), Ordering::Release);
        return;
    }
    if !st.owns && crate::prompt::has_escort_prompts() {
        log_reason(&mut st, "another prompt has the Y row");
        return;
    }
    if now.saturating_sub(st.picked_ms) >= PICK_MS || (st.target != 0 && !usable(st.target)) {
        st.picked_ms = now;
        st.target = pick(player, ppos);
    }
    if st.target == 0 {
        release(&mut st, true);
        log_reason(&mut st, "not looking at a person within 10 m");
        BUSY.store(st.watch.is_some(), Ordering::Release);
        return;
    }
    log_reason(&mut st, "prompt shown");
    if !st.owns {
        if crate::prompt::set_escort_prompts(Some(LABEL), None, None) {
            crate::prompt::reset_escort_latches();
            st.owns = true;
        }
        BUSY.store(true, Ordering::Release);
        return;
    }
    BUSY.store(true, Ordering::Release);
    if crate::prompt::poll_escort_triggered().0 && now >= st.next_press_ms {
        st.next_press_ms = now + PRESS_GAP_MS;
        let ped = st.target;
        unsafe { knock_down(&mut st, ped, t.ragdoll_type, t.ragdoll_length_ms, now) };
    }
}

unsafe fn knock_down(st: &mut State, ped: usize, kind: u32, length_ms: u64, now: u64) {
    let Some(id) = (unsafe { ref_of(ped) }) else {
        tracing::warn!("intimacy[ragdoll]: no entity ref for {ped:#x}");
        return;
    };
    let lead = if rva::is_lucia_ped(ped) { " (Lucia)" } else if rva::is_jason_ped(ped) { " (Jason)" } else { "" };
    if unsafe { query(WAS_PED_KNOCKED_OUT, id) } == Some(true) {
        tracing::info!("intimacy[ragdoll]: {ped:#x}{lead} still on the game's knock-out cooldown");
        undress::request_toast("KNOCK DOWN", "Still recovering: try again in a minute", 3.0);
        return;
    }
    unsafe {
        call(SET_PED_CAN_RAGDOLL, &[id.0[0], id.0[1], 1]);
        call(TASK_KNOCKED_OUT, &[id.0[0], id.0[1], u64::from(kind), 0]);
        if length_ms > 0 {
            call(KNOCKED_OUT_SET_DURATION, &[id.0[0], id.0[1], length_ms]);
        }
    }
    tracing::info!(
        "intimacy[ragdoll]: knock down {ped:#x}{lead} type {kind}, length {}",
        if length_ms > 0 { format!("{length_ms} ms") } else { "game default".to_owned() }
    );
    st.watch = Some((ped, now + WATCH_MS));
    st.last = None;
}

/// Logs the knocked-down person's ragdoll state when it changes.
unsafe fn watch(st: &mut State, now: u64) {
    let Some((ped, until)) = st.watch else { return };
    if now >= until || !rva::is_ped_live(ped) {
        tracing::info!("intimacy[ragdoll]: watch on {ped:#x} done");
        st.watch = None;
        return;
    }
    let Some(id) = (unsafe { ref_of(ped) }) else { return };
    let s = unsafe {
        (
            query(IS_PED_RAGDOLL, id).unwrap_or(false),
            query(IS_PED_FALLING_OVER, id).unwrap_or(false),
            query(WAS_PED_KNOCKED_OUT, id).unwrap_or(false),
        )
    };
    if st.last != Some(s) {
        st.last = Some(s);
        tracing::info!("intimacy[ragdoll]: {ped:#x} ragdoll={} falling_over={} was_knocked_out={}", s.0, s.1, s.2);
    }
}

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
