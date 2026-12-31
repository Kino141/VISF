//! Head / face bone discovery for the face sliders (nose, ears, brows, eyes, cheeks, chin).
//!
//! Logs, once per character skeleton, every bone of every skeleton part with its index, parent
//! and entity-space position, marking the ones under `SKEL_Head`. The layout reads are the same
//! ones VISF's `skeleton.rs` uses for the hero-head part (`crSkeletonData` parts at
//! `skel + 0x18`, bone records 0x50 apart with the name pointer at +0x30).

use std::sync::Mutex;

use body_core::CharacterSlot;

use crate::rva::{bone_index_from_tag, is_valid_ptr, rd};

use crate::bones::SKEL_HEAD_TAG; // joaat32("SKEL_Head")

static LOGGED: Mutex<Vec<(CharacterSlot, usize)>> = Mutex::new(Vec::new());

fn read_name(ptr: usize) -> Option<String> {
    if !is_valid_ptr(ptr) {
        return None;
    }
    let mut buf = Vec::with_capacity(32);
    for i in 0..96 {
        let ch = unsafe { rd::<u8>(ptr + i) }?;
        if ch == 0 {
            break;
        }
        buf.push(ch);
    }
    String::from_utf8(buf).ok()
}

/// Every bone of every part as (index, name, parent), in index order.
pub fn bone_table(skel: usize) -> Vec<(i32, String, i32)> {
    let num_parts = unsafe { rd::<i32>(skel + 0x14) }.unwrap_or(0).clamp(0, 16) as usize;
    let part0_count = unsafe { rd::<i32>(skel + 0x1D0) }.unwrap_or(0);
    let total = unsafe { rd::<i32>(skel + 0x1D4) }.unwrap_or(0);
    let mut out = Vec::new();
    let mut cum = 0i32;
    for p in 0..num_parts {
        let sd = unsafe { rd::<usize>(skel + 0x18 + p * 8) }.unwrap_or(0);
        if !is_valid_ptr(sd) {
            break;
        }
        let cnt = i32::from(unsafe { rd::<u16>(sd + 0x6C) }.unwrap_or(0));
        let bones_ptr = unsafe { rd::<usize>(sd + 0x28) }.unwrap_or(0);
        if is_valid_ptr(bones_ptr) {
            for k in 0..cnt {
                let idx = cum + k;
                if idx >= total {
                    break;
                }
                if let Some(name) = read_name(unsafe { rd::<usize>(bones_ptr + k as usize * 0x50 + 0x30) }.unwrap_or(0)) {
                    out.push((idx, name, parent_of(skel, idx, part0_count)));
                }
            }
        }
        cum += cnt;
    }
    out
}

/// Fingerprint of a skeleton's bone layout: part count, bone counts, the pose slot count and each
/// part's data pointer. Parts come and go with what the character wears (garment, bra, necklace,
/// face parts), and every bone after a changed part moves to a new index, so a bone table is only
/// good while this stays the same.
pub fn layout_sig(skel: usize) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    let mut mix = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    };
    let num_parts = unsafe { rd::<i32>(skel + 0x14) }.unwrap_or(0).clamp(0, 16);
    mix(num_parts as u64);
    for off in [0x1D0, 0x1D4, 0x1D8] {
        mix(unsafe { rd::<i32>(skel + off) }.unwrap_or(-1) as u32 as u64);
    }
    for p in 0..num_parts as usize {
        let sd = unsafe { rd::<usize>(skel + 0x18 + p * 8) }.unwrap_or(0);
        mix(sd as u64);
        if is_valid_ptr(sd) {
            mix(u64::from(unsafe { rd::<u16>(sd + 0x6C) }.unwrap_or(0)));
        }
    }
    h
}

pub fn parent_of(skel: usize, bone: i32, part0_count: i32) -> i32 {
    let sd0 = unsafe { rd::<usize>(skel + 0x18) }.unwrap_or(0);
    let part0_parents = if is_valid_ptr(sd0) { unsafe { rd::<usize>(sd0 + 0x40) }.unwrap_or(0) } else { 0 };
    let extra_parents = unsafe { rd::<usize>(skel + 0x198) }.unwrap_or(0);
    let (table, rel) = if bone < part0_count { (part0_parents, bone) } else { (extra_parents, bone - part0_count) };
    if !is_valid_ptr(table) || rel < 0 {
        return -1;
    }
    unsafe { rd::<i16>(table + rel as usize * 2) }.map_or(-1, i32::from)
}

/// Entity-space position of a bone's object transform, if it is in the pose buffer.
fn obj_pos(skel: usize, bone: i32) -> Option<[f32; 3]> {
    let pose_buf = unsafe { rd::<usize>(skel) }?;
    let active = unsafe { rd::<i32>(skel + 0x1D8) }?;
    if !is_valid_ptr(pose_buf) || active <= 0 {
        return None;
    }
    let n = active as usize;
    let remap_base = pose_buf + n * 0x60 + 0x30;
    let sl = unsafe { rd::<i16>(remap_base + bone as usize * 2) }?;
    if sl < 0 || i32::from(sl) >= active {
        return None;
    }
    let t = unsafe { rd::<[f32; 4]>(pose_buf + n * 0x30 + 0x30 + sl as usize * 0x30 + 0x10) }?;
    Some([t[0], t[1], t[2]])
}

/// Logs the skeleton's bones the first time this (character, skeleton) pair is seen.
pub fn log_once(slot: CharacterSlot, skel: usize) {
    {
        let Ok(mut seen) = LOGGED.lock() else { return };
        if seen.contains(&(slot, skel)) {
            return;
        }
        seen.push((slot, skel));
        if seen.len() > 64 {
            seen.remove(0);
        }
    }
    let num_parts = unsafe { rd::<i32>(skel + 0x14) }.unwrap_or(0).clamp(0, 16) as usize;
    let part0_count = unsafe { rd::<i32>(skel + 0x1D0) }.unwrap_or(0);
    let total = unsafe { rd::<i32>(skel + 0x1D4) }.unwrap_or(0);
    let head = bone_index_from_tag(skel, SKEL_HEAD_TAG).unwrap_or(-1);
    tracing::info!(
        "vi_body [kino head bones]: {} skel={skel:#x} parts={num_parts} part0={part0_count} total={total} SKEL_Head={head}",
        slot.display_name()
    );
    let under_head = |mut b: i32| {
        for _ in 0..32 {
            if b == head {
                return true;
            }
            b = parent_of(skel, b, part0_count);
            if b < 0 {
                return false;
            }
        }
        false
    };
    let mut cum = 0i32;
    for p in 0..num_parts {
        let sd = unsafe { rd::<usize>(skel + 0x18 + p * 8) }.unwrap_or(0);
        if !is_valid_ptr(sd) {
            break;
        }
        let cnt = i32::from(unsafe { rd::<u16>(sd + 0x6C) }.unwrap_or(0));
        let bones_ptr = unsafe { rd::<usize>(sd + 0x28) }.unwrap_or(0);
        tracing::info!("vi_body [kino head bones]:   part {p}: {cnt} bones from index {cum}");
        if is_valid_ptr(bones_ptr) {
            for k in 0..cnt {
                let idx = cum + k;
                if idx >= total {
                    break;
                }
                let name = read_name(unsafe { rd::<usize>(bones_ptr + k as usize * 0x50 + 0x30) }.unwrap_or(0))
                    .unwrap_or_else(|| "?".to_owned());
                let face = head >= 0 && idx != head && under_head(idx);
                let pos = obj_pos(skel, idx)
                    .map_or_else(|| "-".to_owned(), |t| format!("({:+.3}, {:+.3}, {:+.3})", t[0], t[1], t[2]));
                tracing::info!(
                    "vi_body [kino head bones]:     {}{idx:4} parent {:4}  {name:<36} {pos}",
                    if face { "FACE " } else { "     " },
                    parent_of(skel, idx, part0_count)
                );
            }
        }
        cum += cnt;
    }
}
