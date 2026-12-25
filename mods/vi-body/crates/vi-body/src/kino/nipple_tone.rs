//! Nipple colour, step 1 (test build, logging only): finds which Mode-5 skin overlay entry is the
//! areola. Mode 5 also packs freckles and blush, and nothing in the code says which entry is which.
//!
//! Chains `PackMode5Overlays` (`rva::RVA_PACK_MODE5_OVERLAYS`) after `body_details.rs`'s hook (it is
//! installed first, so this one runs outermost and sees the final values), and logs every enabled
//! builder layer (`builder + 0x7D0 + i * 0x80`) with the packed GPU record it produced
//! (`out_buf + offset_u16 + e * 0x5C`, colour delta at +0..+0xB). Each distinct set is logged once
//! per character (at most `MAX_LOGS`). Changes nothing on screen. Panic-guarded.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use body_core::CharacterSlot;

use super::guard::guard;
use crate::detour;
use crate::rva::{self, is_valid_ptr, rd};

/// (layer index, layer words, material words, packed record words).
type Dump = (usize, Vec<u32>, Vec<u32>, Vec<u32>);

static ORIG: AtomicUsize = AtomicUsize::new(0);
const MAX_LOGS: usize = 24;
static SEEN: Mutex<Vec<(CharacterSlot, u64)>> = Mutex::new(Vec::new());

unsafe extern "system" fn hook_pack_mode5(builder: usize, out_buf: *mut u8, offset_u16: u32, tex_table: usize) {
    let orig = ORIG.load(Ordering::Acquire);
    if orig != 0 {
        let f: unsafe extern "system" fn(usize, *mut u8, u32, usize) = unsafe { std::mem::transmute(orig) };
        unsafe { f(builder, out_buf, offset_u16, tex_table) };
    }
    guard("nipple log hook", (), || log_layers(builder, out_buf as usize, offset_u16));
}

/// FNV-1a over the words, to log each distinct layer set once.
fn fnv(words: &[u32]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for w in words {
        h = (h ^ u64::from(*w)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn words(addr: usize, n: usize) -> Vec<u32> {
    (0..n).map(|i| unsafe { rd::<u32>(addr + i * 4) }.unwrap_or(0xDEAD_BEEF)).collect()
}

fn log_layers(builder: usize, out_buf: usize, offset_u16: u32) {
    let Some(slot) = crate::body_details::kino_current_skinov_slot() else { return };
    if !is_valid_ptr(builder) || out_buf == 0 {
        return;
    }
    let count = unsafe { rd::<i32>(builder + 0x9D0) }.unwrap_or(0);
    if !(1..=16).contains(&count) {
        return;
    }
    // Same validity test as the game / body_details.rs: enabled, material and tile material set.
    let mut layers = Vec::new();
    for i in 0..count as usize {
        let layer = builder + 0x7D0 + i * 0x80;
        if unsafe { rd::<u8>(layer + 0x75) } != Some(1) {
            continue;
        }
        let Some(mat) = (unsafe { rd::<usize>(layer + 0x60) }).filter(|&p| is_valid_ptr(p)) else { continue };
        if !(unsafe { rd::<usize>(mat + 0x40) }).is_some_and(is_valid_ptr) {
            continue;
        }
        layers.push((i, layer, mat));
    }
    if layers.is_empty() {
        return;
    }
    let base = out_buf + (offset_u16 as u16) as usize;
    let mut sig: Vec<u32> = Vec::new();
    let dump: Vec<Dump> = layers
        .iter()
        .enumerate()
        .map(|(e, &(i, layer, mat))| {
            let lw = words(layer, 32);
            let mw = words(mat, 18); // the game reads mat+0x40, so 0x48 bytes are known to be there
            let rec = words(base + e * 0x5C, 23);
            sig.extend(&lw[..24]);
            sig.extend(&rec[..3]);
            (i, lw, mw, rec)
        })
        .collect();
    let h = fnv(&sig);
    {
        let Ok(mut seen) = SEEN.lock() else { return };
        if seen.iter().filter(|(s, _)| *s == slot).count() >= MAX_LOGS || seen.contains(&(slot, h)) {
            return;
        }
        seen.push((slot, h));
    }
    let hx = |w: &[u32]| w.iter().map(|v| format!("{v:08x}")).collect::<Vec<_>>().join(" ");
    let fl = |w: &[u32]| w.iter().map(|v| format!("{:.3}", f32::from_bits(*v))).collect::<Vec<_>>().join(" ");
    tracing::info!(
        "vi_body [kino nipple]: {} builder={builder:#x} layers={count} valid={} set={h:016x}",
        slot.display_name(),
        dump.len()
    );
    for (e, (i, lw, mw, rec)) in dump.iter().enumerate() {
        tracing::info!(
            "vi_body [kino nipple]:   entry {e} (layer {i}) delta=[{}] opacity={:.3}\n      layer: {}\n      mat:   {}\n      rec:   {}\n      recf:  {}",
            fl(&rec[..3]),
            f32::from_bits(lw[27]),
            hx(lw),
            hx(mw),
            hx(rec),
            fl(rec)
        );
    }
}

pub fn install(base: usize) {
    match unsafe {
        detour::detour_or_chain(base + rva::RVA_PACK_MODE5_OVERLAYS, rva::ENTRY_PACK_MODE5_OVERLAYS, &[], hook_pack_mode5 as *const () as usize, &ORIG)
    } {
        Ok(mode) => tracing::info!("vi_body [kino nipple]: PackMode5Overlays log hook placed ({mode})"),
        Err(e) => tracing::warn!("vi_body [kino nipple]: PackMode5Overlays log hook failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_differs_per_content() {
        assert_ne!(fnv(&[1, 2, 3]), fnv(&[1, 2, 4]));
        assert_eq!(fnv(&[7, 8]), fnv(&[7, 8]));
    }
}
