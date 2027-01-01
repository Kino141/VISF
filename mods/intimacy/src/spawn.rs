//! KINOS: props made the way the title's own scripts make them (`visf_addon_object_spawn_v1`), for the add-ons.
//!
//! GTA VI has no CREATE_OBJECT. `VI_CREATE_OBJECT_ASYNC` returns a task, not an entity, and the entity lands in the task a
//! frame or two later. Worked out by ViceHook (`docs/SPAWNING.md`, MIT) on 1.0.2.1; this is the same recipe, spread over frames:
//!
//! 1. The task is built for the *calling* script program, and its last cell is that program's token for the create task type.
//!    The program: the game's TLS block (`gs:[0x58]` + `_tls_index` * 8) has the script context at `+0x1478`; its vtable's
//!    `fn[4]` returns the program. The token: the program's type ranges (24-byte entries at `+0x148`, count `+0x144`) point at
//!    136-byte type records; the one whose hash at `+0x10` is [`OBJECT_TASK`] gives it.
//! 2. The task is held only weakly: it is pinned at once with the engine's strong-handle helper ([`RVA_TASK_PIN`]).
//! 3. The GC moves it: its address now is in the strong slot, `[heap + 0x1610] + slot * [heap + 0x161C]` (heap = TLS block
//!    `+0x1470`), the value `object | 1 << 56`.
//! 4. Status byte `+0x12`: 3 running, 5 done, 6 cancelled (its script thread is gone), 7 turned down. `+0x20` non-zero is an
//!    error; `+0x28` is the 16-byte entity ref.
//! 5. Unpinned ([`RVA_TASK_UNPIN`]) only once it has ended, and only under the heap it was pinned in: an early release
//!    corrupted the heap in ViceHook's tests. A pin left over keeps a slot of the task pool, and the game stops itself at the
//!    next load of a save when one is in use; so a task nobody waits for any more is still followed until it ends, and its
//!    prop deleted.
//!
//! Nothing here waits: [`spawn_object`] starts, [`frame`] (the core's own frame subscriber) moves every task on, [`poll`] answers.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::math::Vec3;
use crate::rva::{base, is_committed_read, is_valid_ptr};

/// The create-object task type: the hash at `+0x10` of its type record, the same in every program.
pub const OBJECT_TASK: u64 = 0x5A67_CA80_1EB4_3EC7;
const N_CREATE_OBJECT: u64 = 0xB5D9_3148_0F97_5EE7;
const N_IS_MODEL_VALID: u64 = 0xF848_F103_C6D3_7271;
const N_SET_ENTITY_AS_MISSION_ENTITY: u64 = 0xF7D1_A791_23E6_3D77;
const N_DELETE_ENTITY: u64 = 0x42E6_5B68_B32C_7387;

/// `void(holder[4], object)`: a strong handle to a script object (1.0.2.1 `0x14381A110`).
pub const RVA_TASK_PIN: usize = 0x0381_A110;
/// `void(holder[4])`: lets it go (1.0.2.1 `0x14205D410`).
pub const RVA_TASK_UNPIN: usize = 0x0205_D410;
/// push r15/r14/r12/rsi/rdi/rbx; sub rsp, 0x38; mov rdi, rdx; mov eax, [rip+_tls_index]
const PIN_HEAD: [u8; 18] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38, 0x48, 0x89, 0xD7, 0x8B, 0x05];
/// pushes; sub rsp, 0x28; cmp dword [rcx], 0; mov rsi, rcx
const UNPIN_HEAD: [u8; 19] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x39, 0x00, 0x48, 0x89, 0xCE];

/// A task not done after this many frames is given up for its caller (and still followed until it ends).
const GIVE_UP_FRAMES: u32 = 300;
const TYPE_RECORD: usize = 136;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pending,
    Done([u64; 2]),
    Failed(&'static str),
}

struct Held {
    ticket: u32,
    holder: [u64; 4],
    /// The heap context it was pinned under (TLS block `+0x1470`).
    heap: usize,
    /// `[task + 0]` at the start: its type record. Another one there: the slot is somebody else's now (a save was loaded).
    record: u64,
    frames: u32,
    /// Its caller does not wait any more: the prop is deleted when it comes.
    dropped: bool,
}

#[derive(Default)]
struct Spawns {
    next: u32,
    held: Vec<Held>,
    answers: HashMap<u32, Outcome>,
    /// program -> its token for [`OBJECT_TASK`] (0: it has none).
    tokens: HashMap<usize, u32>,
}

static SPAWNS: Mutex<Option<Spawns>> = Mutex::new(None);
static SUBSCRIBED: AtomicBool = AtomicBool::new(false);

fn image() -> Option<(usize, usize)> {
    static SIZE: OnceLock<usize> = OnceLock::new();
    let b = base();
    if b == 0 {
        return None;
    }
    let size = *SIZE.get_or_init(|| {
        // SAFETY: the mapped headers of the title image.
        let pe = b + unsafe { (b as *const u8).add(0x3C).cast::<u32>().read_unaligned() } as usize;
        unsafe { ((pe + 24 + 56) as *const u32).read_unaligned() as usize }
    });
    Some((b, size))
}

fn in_image(p: usize) -> bool {
    image().is_some_and(|(b, n)| p >= b && p < b + n)
}

fn read<T: Copy>(p: usize) -> Option<T> {
    // SAFETY: committed and readable, checked first.
    (is_valid_ptr(p) && is_committed_read(p, size_of::<T>())).then(|| unsafe { (p as *const T).read_unaligned() })
}

/// The pin and unpin helpers are what they were on 1.0.2.1.
fn helpers_ok() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        let b = base();
        let ok = b != 0 && crate::rva::check_bytes(b + RVA_TASK_PIN, &PIN_HEAD) && crate::rva::check_bytes(b + RVA_TASK_UNPIN, &UNPIN_HEAD);
        if !ok {
            tracing::warn!("spawn: the task pin / unpin helpers are not at {RVA_TASK_PIN:#x} / {RVA_TASK_UNPIN:#x}: spawning is off");
        }
        ok
    })
}

/// The game's `_tls_index`: from its TLS directory, checked against the one the pin helper reads.
fn tls_index() -> Option<u32> {
    static IDX: OnceLock<Option<u32>> = OnceLock::new();
    *IDX.get_or_init(|| {
        let (b, _) = image()?;
        let pe = b + read::<u32>(b + 0x3C)? as usize;
        let dir = read::<u32>(pe + 24 + 112 + 9 * 8)? as usize;
        let from_dir = if dir != 0 { read::<u64>(b + dir + 0x10).and_then(|va| read::<u32>(va as usize)) } else { None };
        let from_pin = if helpers_ok() {
            let rip = b + RVA_TASK_PIN + 0x16;
            read::<i32>(b + RVA_TASK_PIN + 0x12).and_then(|d| read::<u32>((rip as isize + d as isize) as usize))
        } else {
            None
        };
        tracing::info!("spawn: the game's TLS index {from_dir:?} (directory), {from_pin:?} (pin helper)");
        from_pin.or(from_dir)
    })
}

#[cfg(windows)]
fn tls_list() -> usize {
    let v: usize;
    // SAFETY: reads this thread's TEB field ThreadLocalStoragePointer.
    unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) v, options(nostack, readonly, preserves_flags)) };
    v
}
#[cfg(not(windows))]
fn tls_list() -> usize {
    0
}

/// The game's TLS block of this thread, if it has the script context in it.
fn game_block() -> Option<usize> {
    let list = tls_list();
    let blk = read::<usize>(list + tls_index()? as usize * 8)?;
    let ctx = read::<usize>(blk + 0x1478)?;
    in_image(read::<usize>(ctx)?).then_some(blk)
}

/// The script program running now (the one the task builder will ask).
fn program(blk: usize) -> Option<usize> {
    let ctx = read::<usize>(blk + 0x1478)?;
    let f4 = read::<usize>(read::<usize>(ctx)? + 0x20)?;
    if !in_image(f4) {
        return None;
    }
    // SAFETY: the script context's own getter, in the image, on the script thread.
    let f: unsafe extern "win64" fn(usize) -> usize = unsafe { std::mem::transmute(f4) };
    let prog = unsafe { f(ctx) };
    (read::<u32>(prog + 0x144)? > 0 && read::<usize>(prog + 0x148).is_some_and(|t| is_committed_read(t, 24))).then_some(prog)
}

/// The program's token for a task type, by the hash of its type record.
fn token_for(prog: usize, hash: u64) -> u32 {
    let (Some(count), Some(tab)) = (read::<u32>(prog + 0x144), read::<usize>(prog + 0x148)) else { return 0 };
    for i in 0..count.min(256) as usize {
        let e = tab + i * 24;
        let (Some(module), Some(first), Some(end)) = (read::<usize>(e), read::<u32>(e + 16), read::<u32>(e + 20)) else { continue };
        let Some(recs) = read::<usize>(module + 0x30) else { continue };
        if end <= first || end - first > 200_000 || !is_valid_ptr(recs) {
            continue;
        }
        let mut k = 0usize;
        let n = (end - first) as usize;
        while k < n {
            let chunk = (n - k).min(4096);
            let at = recs + k * TYPE_RECORD;
            if !is_committed_read(at, chunk * TYPE_RECORD) {
                break;
            }
            // SAFETY: committed, checked just before.
            let bytes = unsafe { std::slice::from_raw_parts(at as *const u8, chunk * TYPE_RECORD) };
            if let Some(j) = bytes.chunks_exact(TYPE_RECORD).position(|r| u64::from_le_bytes(r[0x10..0x18].try_into().unwrap_or_default()) == hash) {
                return first + (k + j) as u32;
            }
            k += chunk;
        }
    }
    0
}

fn heap_of(blk: usize) -> Option<usize> {
    read::<usize>(blk + 0x1470).filter(|&h| is_valid_ptr(h))
}

/// Where the pinned object is now, and its first 64 bytes.
fn follow(h: &Held) -> Option<[u64; 8]> {
    let slots = read::<usize>(h.heap + 0x1610)?;
    let stride = read::<u32>(h.heap + 0x161C)? as usize;
    let slot = ((h.holder[0] as u32 >> 4) & 0xFF_FFFF) as usize;
    let at = (read::<u64>(slots + slot * stride)? & 0x00FF_FFFF_FFFF_FFFF) as usize;
    read::<[u64; 8]>(at)
}

fn unpin(h: &mut Held) {
    // SAFETY: the engine's own helper (bytes checked), the holder it filled, under the heap it was pinned in.
    let f: unsafe extern "win64" fn(*mut [u64; 4]) = unsafe { std::mem::transmute(base() + RVA_TASK_UNPIN) };
    unsafe { f(&mut h.holder) };
}

/// Lets go of an entity ref a spawn made: no longer the script's, and gone. Script frame.
pub unsafe fn delete(r: [u64; 2]) {
    if r == [0, 0] {
        return;
    }
    #[repr(C, align(16))]
    struct Ref([u64; 2]);
    let mut at = Ref(r);
    let mut ret = [0u64; crate::natives::RET_CELLS];
    unsafe {
        crate::natives::call(N_SET_ENTITY_AS_MISSION_ENTITY, &[r[0], r[1], 1, 1], &mut ret);
        crate::natives::call(N_DELETE_ENTITY, &[&raw mut at as u64], &mut ret);
    }
}

/// Starts making the prop `model_key` (the game's 64-bit key: MurmurHash3 of its lowercase name) at `pos`. A ticket for
/// [`poll`], or why not. Script frame only.
///
/// # Safety
/// Calls game code: the script frame, with the natives lock (the frame bus holds it).
pub unsafe fn spawn_object(model_key: u64, pos: Vec3) -> Result<u32, &'static str> {
    if !bbc_mods::frame::on_script_thread() {
        return Err("not on the script frame");
    }
    if !pos.x.is_finite() || !pos.y.is_finite() || !pos.z.is_finite() {
        return Err("a position that is not a number");
    }
    if !helpers_ok() {
        return Err("the task helpers of this build are unknown");
    }
    if crate::natives::count() == 0 {
        return Err("the natives are not read yet");
    }
    subscribe();
    let mut ret = [0u64; crate::natives::RET_CELLS];
    if !unsafe { crate::natives::call(N_IS_MODEL_VALID, &[model_key], &mut ret) } || ret[0] & 0xFF == 0 {
        return Err("the game has no such model");
    }
    let blk = game_block().ok_or("no script context in this thread's TLS block")?;
    let heap = heap_of(blk).ok_or("no script heap")?;
    let prog = program(blk).ok_or("no script program running")?;
    let mut g = SPAWNS.lock().unwrap_or_else(|e| e.into_inner());
    let s = g.get_or_insert_with(Spawns::default);
    let token = *s.tokens.entry(prog).or_insert_with(|| {
        let t = token_for(prog, OBJECT_TASK);
        tracing::info!("spawn: program {prog:#x}: object task token {t}");
        t
    });
    if token == 0 {
        return Err("this script program has no object task type");
    }
    // The game's own calls: model, position, false, true, (unread), false, false, 0, cancel token, type token.
    let xy = u64::from(pos.x.to_bits()) | (u64::from(pos.y.to_bits()) << 32);
    let cells = [model_key, xy, u64::from(pos.z.to_bits()), 0, 1, 0, 0, 0, 0, 0, u64::from(token)];
    if !unsafe { crate::natives::call(N_CREATE_OBJECT, &cells, &mut ret) } {
        return Err("VI_CREATE_OBJECT_ASYNC is not there");
    }
    let task = ret[0] as usize;
    let Some(record) = read::<u64>(task).filter(|_| is_committed_read(task, 0x40)) else { return Err("the create native gave no task") };
    let mut holder = [0u64; 4];
    // SAFETY: the engine's own helper (bytes checked), a fresh task of this frame.
    let pin: unsafe extern "win64" fn(*mut [u64; 4], usize) = unsafe { std::mem::transmute(base() + RVA_TASK_PIN) };
    unsafe { pin(&mut holder, task) };
    if holder[0] as u32 == 0 {
        return Err("the task could not be held");
    }
    s.next = s.next.wrapping_add(1).max(1);
    let ticket = s.next;
    s.held.push(Held { ticket, holder, heap, record, frames: 0, dropped: false });
    Ok(ticket)
}

/// What became of a ticket. A final answer is given once.
pub fn poll(ticket: u32) -> Outcome {
    let mut g = SPAWNS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut() else { return Outcome::Failed("no such ticket") };
    if let Some(o) = s.answers.remove(&ticket) {
        return o;
    }
    if s.held.iter().any(|h| h.ticket == ticket && !h.dropped) { Outcome::Pending } else { Outcome::Failed("no such ticket") }
}

/// The caller does not wait any more: a prop that still comes is deleted.
pub fn forget(ticket: u32) {
    let mut g = SPAWNS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut() else { return };
    if let Some(Outcome::Done(r)) = s.answers.remove(&ticket) {
        drop(g);
        if bbc_mods::frame::on_script_thread() {
            // SAFETY: script frame.
            unsafe { delete(r) };
        }
        return;
    }
    for h in s.held.iter_mut().filter(|h| h.ticket == ticket) {
        h.dropped = true;
    }
}

fn subscribe() {
    if !SUBSCRIBED.swap(true, Ordering::AcqRel) && !bbc_mods::frame::subscribe(frame) {
        tracing::warn!("spawn: no room on the frame bus");
    }
}

/// Every frame, on the script thread: moves each task on.
pub extern "C" fn frame() {
    let mut g = SPAWNS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut() else { return };
    if s.held.is_empty() {
        return;
    }
    let heap_now = game_block().and_then(heap_of);
    let mut to_delete = Vec::new();
    let mut i = 0;
    while i < s.held.len() {
        let h = &mut s.held[i];
        h.frames += 1;
        let q = follow(h);
        let Some(q) = q.filter(|q| q[0] == h.record) else {
            // Its slot is somebody else's now (a save was loaded): only forgotten.
            tracing::info!("spawn: ticket {} is gone from its slot (status unknown)", h.ticket);
            let (t, dropped) = (h.ticket, h.dropped);
            s.held.swap_remove(i);
            if !dropped {
                s.answers.insert(t, Outcome::Failed("the task was lost"));
            }
            continue;
        };
        let status = ((q[2] >> 16) & 0xFF) as u32;
        if (5..=7).contains(&status) {
            if heap_now != Some(h.heap) {
                i += 1;
                continue;
            }
            unpin(h);
            let out = match status {
                5 if q[4] != 0 => Outcome::Failed("the game refused it"),
                5 if q[5] == 0 && q[6] == 0 => Outcome::Failed("the task ended without an entity"),
                5 => Outcome::Done([q[5], q[6]]),
                6 => Outcome::Failed("the game cancelled it (its script ended)"),
                _ => Outcome::Failed("the game turned it down"),
            };
            let (t, dropped) = (h.ticket, h.dropped);
            s.held.swap_remove(i);
            match (dropped, out) {
                (true, Outcome::Done(r)) => to_delete.push(r),
                (true, _) => {}
                (false, o) => {
                    if let Outcome::Failed(why) = o {
                        tracing::info!("spawn: ticket {t}: {why} (status {status})");
                    }
                    s.answers.insert(t, o);
                }
            }
            continue;
        }
        if h.frames == GIVE_UP_FRAMES && !h.dropped {
            h.dropped = true;
            tracing::warn!("spawn: ticket {} not done after {GIVE_UP_FRAMES} frames (status {status}): given up, still held", h.ticket);
            let t = h.ticket;
            s.answers.insert(t, Outcome::Failed("not done in time"));
        }
        i += 1;
    }
    // Answers nobody asked for in a long while are not kept forever.
    if s.answers.len() > 256 {
        s.answers.clear();
    }
    drop(g);
    for r in to_delete {
        // SAFETY: script frame (the frame bus).
        unsafe { delete(r) };
    }
}

/// Tasks still held (for the log).
pub fn held() -> usize {
    SPAWNS.lock().map(|g| g.as_ref().map_or(0, |s| s.held.len())).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_token_of_a_task_type_in_a_program() {
        // Three type records of a module, tokens 100..103; the object task is the third.
        let mut recs = vec![0u8; 3 * TYPE_RECORD];
        recs[2 * TYPE_RECORD + 0x10..2 * TYPE_RECORD + 0x18].copy_from_slice(&OBJECT_TASK.to_le_bytes());
        let mut module = vec![0u8; 0x40];
        module[0x30..0x38].copy_from_slice(&(recs.as_ptr() as u64).to_le_bytes());
        let mut tab = vec![0u8; 24];
        tab[0..8].copy_from_slice(&(module.as_ptr() as u64).to_le_bytes());
        tab[16..20].copy_from_slice(&100u32.to_le_bytes());
        tab[20..24].copy_from_slice(&103u32.to_le_bytes());
        let mut prog = vec![0u8; 0x150];
        prog[0x144..0x148].copy_from_slice(&1u32.to_le_bytes());
        prog[0x148..0x150].copy_from_slice(&(tab.as_ptr() as u64).to_le_bytes());
        assert_eq!(token_for(prog.as_ptr() as usize, OBJECT_TASK), 102);
        assert_eq!(token_for(prog.as_ptr() as usize, 0x1234), 0);
    }
}
