//! After the finisher she goes limp, and he does too when his time is above 0 (Mod Settings >
//! After Finisher): the game's own `TASK_KNOCKED_OUT` for the set time. The game does not end a
//! scripted knock-out by itself, so when the time is up VISF removes the knocked-out state
//! (`_REMOVE_KNOCKED_OUT_STATE`) and the game stands them up; anyone still ragdolling
//! [`STAND_UP_MS`] later has their tasks reset. Replaces the old get-up clip.
//!
//! The natives are called directly, the way `ambient/guard.rs` calls its two (and `ragdoll.dll`
//! calls these): each wrapper's address comes from BBCVIHook's `index.inc` for build 1.0.2.1, and
//! the native's ID embedded in the wrapper is checked before any call. If one does not match
//! (another game build), nobody goes limp and the log says why.
//! (Kino141 fork addition.)

use crate::rva::{self, EntityRef16};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// `(wrapper RVA, offset of the embedded native ID, ID)` from BBCVIHook's `index.inc`.
type Native = (usize, usize, u64);
const TASK_KNOCKED_OUT: Native = (0x044C_7010, 81, 0xF5B6_A5D7_06FB_D80F); // (ped, int, bool)
const KNOCKED_OUT_SET_DURATION: Native = (0x044C_6FB0, 73, 0x1E90_8484_004A_DF5C); // (ped, int ms)
const SET_PED_CAN_RAGDOLL: Native = (0x04BD_83B0, 103, 0xA95A_B1D5_4ED7_C88F); // (ped, bool)
const REMOVE_KNOCKED_OUT_STATE: Native = (0x04BD_3F60, 70, 0x604D_19A4_CFF2_2B27); // (ped)
const IS_PED_RAGDOLL: Native = (0x04BD_1410, 80, 0xA7E3_A4AA_B81B_1688); // (ped) -> bool
const ALL: [(&str, Native); 5] = [
    ("TASK_KNOCKED_OUT", TASK_KNOCKED_OUT),
    ("_TASK_KNOCKED_OUT_SET_DURATION", KNOCKED_OUT_SET_DURATION),
    ("SET_PED_CAN_RAGDOLL", SET_PED_CAN_RAGDOLL),
    ("_REMOVE_KNOCKED_OUT_STATE", REMOVE_KNOCKED_OUT_STATE),
    ("IS_PED_RAGDOLL", IS_PED_RAGDOLL),
];

/// She (or he) goes limp this long after the scene ends: after the actors are unlocked (their
/// tasks are cleared ~220 ms after the clothing restore), so nothing cancels it.
pub(crate) const START_DELAY_MS: u64 = 450;
/// Time the game takes to stand someone up after a knock-out ends; still down after it, their
/// tasks are reset.
pub(crate) const STAND_UP_MS: u64 = 2_500;

/// Where a limp is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Goes limp at `at_ms`.
    Start,
    /// Limp; the knock-out is removed at `at_ms`.
    End,
    /// Getting up; reset at `at_ms` if still ragdolling.
    Check,
}

/// One queued limp.
#[derive(Clone, Copy, Debug)]
struct Req {
    ped: usize,
    /// For the log: "female" / "male".
    who: &'static str,
    length_ms: u64,
    at_ms: u64,
    step: Step,
}

static QUEUE: Mutex<Vec<Req>> = Mutex::new(Vec::new());
static PENDING: AtomicBool = AtomicBool::new(false);
/// 0 = natives not checked yet, 1 = found, 2 = another game build.
static CHECKED: AtomicU8 = AtomicU8::new(0);

/// How long the whole limp keeps `ped` busy from the scene's end (`0` = no limp): start delay,
/// the limp, and the game's stand-up.
pub(crate) fn busy_ms(length_ms: u64) -> u64 {
    if length_ms == 0 { 0 } else { START_DELAY_MS + length_ms + STAND_UP_MS }
}

/// Queues `ped` to go limp for `length_ms` (`0` = not at all), starting [`START_DELAY_MS`] from
/// `now_ms`. Replaces an older entry for the same ped.
pub(crate) fn queue(now_ms: u64, ped: usize, who: &'static str, length_ms: u64) {
    if ped == 0 || length_ms == 0 {
        return;
    }
    let Ok(mut q) = QUEUE.lock() else { return };
    q.retain(|r| r.ped != ped);
    q.push(Req { ped, who, length_ms, at_ms: now_ms + START_DELAY_MS, step: Step::Start });
    PENDING.store(true, Ordering::Release);
    tracing::info!("intimacy[limp]: {who} {ped:#x} goes limp for {length_ms} ms");
}

/// Script-thread work is pending.
pub(crate) fn has_script_work() -> bool {
    PENDING.load(Ordering::Acquire)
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

/// Calls the wrapper of `n` with `args` (64-bit slots); returns result word 0 (`u64::MAX` = unwritten).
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

/// `IS_PED_RAGDOLL` (`None` = no answer).
unsafe fn is_ragdoll(id: EntityRef16) -> Option<bool> {
    let w = unsafe { call(IS_PED_RAGDOLL, &[id.0[0], id.0[1]]) };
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
                tracing::warn!("intimacy[limp]: {name} not found at {at:#x}+{off} (read {got:?}): another game build, nobody goes limp");
            }
            ok
        })
}

/// The entity ref the natives take (BBCVIHook's mode 0, as `ambient/guard.rs`).
unsafe fn ref_of(ped: usize) -> Option<EntityRef16> {
    let convert: unsafe extern "system" fn(usize, *mut EntityRef16, u32) =
        unsafe { std::mem::transmute(rva::base() + rva::RVA_ENTITY_TO_REF16) };
    let mut id = EntityRef16::default();
    unsafe { convert(ped, &mut id, 0) };
    (id.0[0] != 0 || id.0[1] != 0).then_some(id)
}

/// Runs the queued limps whose time has come: knock out, end the knock-out, check they got up.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK` (`undress::hook_unlock`).
pub(crate) unsafe fn pump_locked(now_ms: u64) {
    if !PENDING.load(Ordering::Acquire) {
        return;
    }
    let Ok(mut q) = QUEUE.lock() else { return };
    if CHECKED.load(Ordering::Acquire) == 0 {
        CHECKED.store(if verify() { 1 } else { 2 }, Ordering::Release);
    }
    let ok = CHECKED.load(Ordering::Acquire) == 1;
    q.retain_mut(|r| {
        if !ok {
            return false;
        }
        if now_ms < r.at_ms {
            return true;
        }
        let ped = r.ped;
        if !rva::is_ped_live(ped) || rva::is_ped_dead_or_dying(ped)
            || (r.step == Step::Start && rva::ped_current_vehicle(ped).is_some())
        {
            tracing::info!("intimacy[limp]: {} {ped:#x} skipped (gone, dead or in a vehicle)", r.who);
            return false;
        }
        let Some(id) = (unsafe { ref_of(ped) }) else {
            tracing::warn!("intimacy[limp]: no entity ref for {} {ped:#x}", r.who);
            return false;
        };
        match r.step {
            Step::Start => {
                unsafe {
                    call(SET_PED_CAN_RAGDOLL, &[id.0[0], id.0[1], 1]);
                    call(TASK_KNOCKED_OUT, &[id.0[0], id.0[1], 0, 0]);
                    call(KNOCKED_OUT_SET_DURATION, &[id.0[0], id.0[1], r.length_ms]);
                }
                tracing::info!("intimacy[limp]: {} {ped:#x} limp ({} ms)", r.who, r.length_ms);
                r.step = Step::End;
                r.at_ms = now_ms + r.length_ms;
                true
            }
            Step::End => {
                unsafe { call(REMOVE_KNOCKED_OUT_STATE, &[id.0[0], id.0[1]]) };
                tracing::info!(
                    "intimacy[limp]: {} {ped:#x} knock-out removed (ragdoll={:?})",
                    r.who,
                    unsafe { is_ragdoll(id) }
                );
                r.step = Step::Check;
                r.at_ms = now_ms + STAND_UP_MS;
                true
            }
            Step::Check => {
                let down = unsafe { is_ragdoll(id) };
                if down == Some(true) {
                    let reset = unsafe { rva::clear_ped_tasks_immediately_real_locked(ped, true) };
                    tracing::info!("intimacy[limp]: {} {ped:#x} still down after {STAND_UP_MS} ms -> tasks reset ({reset})", r.who);
                } else {
                    tracing::info!("intimacy[limp]: {} {ped:#x} up (ragdoll={down:?})", r.who);
                }
                false
            }
        }
    });
    if q.is_empty() {
        PENDING.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_time_covers_delay_limp_and_stand_up() {
        assert_eq!(busy_ms(0), 0, "no limp, nothing to wait for");
        assert_eq!(busy_ms(3_000), START_DELAY_MS + 3_000 + STAND_UP_MS);
    }
}
