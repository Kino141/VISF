//! KINOS: every script native of the title, callable by its 64-bit hash (`visf_addon_native_v1`).
//!
//! The title's native wrappers describe themselves. Each one is `handler(ctx: *mut Ctx)` with
//! `ctx.args` at `+0x00` (8-byte cells), `ctx.ret` at `+0x08`, `ctx.argc` at `+0x10`, and begins
//! `cmp dword [rcx+0x10], 0; ...; js reg` — on a negative count it writes its own hash to
//! `args[0]` (`movabs rcx, <hash>; mov [rax], rcx`) and then runs as usual. So instead of calling
//! them to ask (which would run them), the image is read once: every function of `.pdata` whose
//! first bytes test `[rcx+0x10]` is a wrapper, and the first 64-bit immediate stored in its body
//! is its hash. On 1.0.2.1 that finds 6793 wrappers (the NativeDB of ScriptHook VI has 6829;
//! 6791 of them are found; every native Home Invasions uses is).
//!
//! Each wrapper takes the (recursive) natives lock itself. Calls are allowed only on the script
//! frame, like every other add-on world service. Cells: ints, bools, floats and pointers are one
//! cell; an entity is its 16-byte script ref (two cells, [`crate::rva::entity_ptr_to_ref16_locked`]);
//! a `Vector3` is two cells (x and y packed in the first, z in the second).

use std::collections::HashMap;
use std::sync::OnceLock;

/// Most argument cells of one call (the longest native in the NativeDB takes 16 two-cell args).
pub const MAX_ARGS: usize = 48;
/// Return cells a wrapper may write (a `Vector3` or an entity is two).
pub const RET_CELLS: usize = 8;

/// The title's `scrNativeCallContext` as its wrappers read it, with room to spare.
#[repr(C, align(16))]
struct Ctx {
    args: *mut u64,
    ret: *mut u64,
    argc: i32,
    _rest: [u8; 0xEC],
}

/// hash -> RVA of its wrapper.
static TABLE: OnceLock<HashMap<u64, u32>> = OnceLock::new();

/// Finds the wrappers in an image. `read(rva, len)` gives the bytes at an RVA (None = unreadable).
/// `text` and `pdata` are `(rva, size)` of the code and of the exception directory.
pub fn scan(read: &dyn Fn(u32, usize) -> Option<Vec<u8>>, text: (u32, u32), pdata: (u32, u32)) -> HashMap<u64, u32> {
    let mut out = HashMap::new();
    let Some(pd) = read(pdata.0, pdata.1 as usize) else { return out };
    let (t0, t1) = (text.0, text.0.saturating_add(text.1));
    for e in pd.chunks_exact(12) {
        let begin = u32::from_le_bytes([e[0], e[1], e[2], e[3]]);
        let end = u32::from_le_bytes([e[4], e[5], e[6], e[7]]);
        if begin < t0 || end > t1 || end <= begin || end - begin > 0x2000 {
            continue;
        }
        let Some(head) = read(begin, 24.min((end - begin) as usize)) else { continue };
        if !head.windows(4).any(|w| w == [0x83, 0x79, 0x10, 0x00]) {
            continue;
        }
        let Some(body) = read(begin, (end - begin) as usize) else { continue };
        if let Some(h) = first_stored_imm64(&body) {
            out.entry(h).or_insert(begin);
        }
    }
    out
}

/// The first `mov r64, imm64` (`48 B8+r imm64`) that is followed by a store (`48 89 ..`).
fn first_stored_imm64(body: &[u8]) -> Option<u64> {
    (0..body.len().saturating_sub(11)).find_map(|i| {
        let b = &body[i..i + 12];
        (b[0] == 0x48 && (0xB8..=0xBF).contains(&b[1]) && b[10] == 0x48 && b[11] == 0x89)
            .then(|| u64::from_le_bytes(b[2..10].try_into().unwrap_or_default()))
    })
}

fn rd_u32(p: usize) -> u32 {
    // SAFETY: only called on offsets inside the mapped headers of the title image.
    unsafe { (p as *const u32).read_unaligned() }
}

/// The wrappers of the running title, read once from its mapped image.
fn table() -> &'static HashMap<u64, u32> {
    TABLE.get_or_init(|| {
        let b = crate::rva::base();
        if b == 0 {
            return HashMap::new();
        }
        let t0 = std::time::Instant::now();
        let pe = b + rd_u32(b + 0x3C) as usize;
        if rd_u32(pe) != 0x4550 {
            return HashMap::new();
        }
        let nsec = (rd_u32(pe + 4) >> 16) as usize;
        let opt = (rd_u32(pe + 20) & 0xFFFF) as usize;
        let size_of_image = rd_u32(pe + 24 + 56);
        // Data directory 3: the exception table (.pdata).
        let pdata = (rd_u32(pe + 24 + 112 + 3 * 8), rd_u32(pe + 24 + 112 + 3 * 8 + 4));
        let mut text = (0u32, 0u32);
        for i in 0..nsec {
            let s = pe + 24 + opt + i * 40;
            // SAFETY: section headers are mapped with the image headers.
            let name = unsafe { std::slice::from_raw_parts(s as *const u8, 8) };
            if name.starts_with(b".text\0") {
                text = (rd_u32(s + 12), rd_u32(s + 8));
            }
        }
        let readable = |rva: u32, len: usize| -> Option<Vec<u8>> {
            let inside = |r: (u32, u32)| rva >= r.0 && (rva as u64 + len as u64) <= r.0 as u64 + r.1 as u64;
            (len > 0 && rva as u64 + len as u64 <= size_of_image as u64 && (inside(text) || inside(pdata)))
                // SAFETY: inside `.text` or `.pdata` of the mapped image, both readable.
                .then(|| unsafe { std::slice::from_raw_parts((b + rva as usize) as *const u8, len) }.to_vec())
        };
        let found = scan(&readable, text, pdata);
        tracing::info!(
            "natives: {} wrappers found by hash in {} ms (.text {:#x}+{:#x}, .pdata {:#x}+{:#x})",
            found.len(),
            t0.elapsed().as_millis(),
            text.0,
            text.1,
            pdata.0,
            pdata.1
        );
        found
    })
}

/// Reads the table on a thread of its own, so the first call on the script frame does not wait.
pub fn warm() {
    std::thread::spawn(|| {
        table();
    });
}

/// How many natives are known (0 = not read yet, or no title image).
pub fn count() -> usize {
    TABLE.get().map_or(0, HashMap::len)
}

pub fn exists(hash: u64) -> bool {
    table().contains_key(&hash)
}

/// Calls the native `hash` with `args`; its return cells go to `ret`. False: an unknown hash, too
/// many args, the table not read yet, or not on the script frame.
///
/// # Safety
/// The args must be what that native takes: wrong cells (a bad entity ref, a dangling pointer)
/// can crash the game. Script frame only.
pub unsafe fn call(hash: u64, args: &[u64], ret: &mut [u64; RET_CELLS]) -> bool {
    let b = crate::rva::base();
    if b == 0 || args.len() > MAX_ARGS || !bbc_mods::frame::on_script_thread() {
        return false;
    }
    // Not ready yet (still being read by `warm`): no waiting on the script frame.
    let Some(&rva) = TABLE.get().and_then(|t| t.get(&hash)) else { return false };
    let mut cells = [0u64; MAX_ARGS];
    cells[..args.len()].copy_from_slice(args);
    *ret = [0; RET_CELLS];
    let mut ctx = Ctx { args: cells.as_mut_ptr(), ret: ret.as_mut_ptr(), argc: args.len() as i32, _rest: [0; 0xEC] };
    // SAFETY: a wrapper found in the image (`scan`); the caller vouches for the args.
    let f: unsafe extern "win64" fn(*mut Ctx) = unsafe { std::mem::transmute(b + rva as usize) };
    unsafe { f(&mut ctx) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wrapper as the title has them: `GET_GAME_TIMER` at 1.0.2.1.
    const TIMER: [u8; 52] = [
        0x56, 0x48, 0x83, 0xEC, 0x20, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x14, 0xE8, 0xCD, 0xD6, 0x76, 0xFC, 0x48, 0x8B,
        0x4E, 0x08, 0x48, 0x98, 0x48, 0x89, 0x01, 0x48, 0x83, 0xC4, 0x20, 0x5E, 0xC3, 0x48, 0x8B, 0x06, 0x48, 0xB9, 0x13, 0x17, 0x98,
        0xB0, 0x98, 0x09, 0x2C, 0x58, 0x48, 0x89, 0x08, 0xEB, 0xDA,
    ];

    #[test]
    fn finds_the_hash_of_a_wrapper() {
        assert_eq!(first_stored_imm64(&TIMER), Some(0x582C_0998_B098_1713));
        // An image: one wrapper at 0x1000, one ordinary function at 0x1100, .pdata at 0x2000.
        let mut img = vec![0xCCu8; 0x3000];
        img[0x1000..0x1000 + TIMER.len()].copy_from_slice(&TIMER);
        img[0x1100..0x1104].copy_from_slice(&[0x48, 0x83, 0xEC, 0x28]);
        let mut pd = Vec::new();
        for (b, e) in [(0x1000u32, 0x1000 + TIMER.len() as u32), (0x1100, 0x1110)] {
            pd.extend_from_slice(&b.to_le_bytes());
            pd.extend_from_slice(&e.to_le_bytes());
            pd.extend_from_slice(&0u32.to_le_bytes());
        }
        img[0x2000..0x2000 + pd.len()].copy_from_slice(&pd);
        let read = |rva: u32, len: usize| img.get(rva as usize..rva as usize + len).map(<[u8]>::to_vec);
        let t = scan(&read, (0x1000, 0x1000), (0x2000, pd.len() as u32));
        assert_eq!(t.len(), 1);
        assert_eq!(t.get(&0x582C_0998_B098_1713), Some(&0x1000));
    }

    /// Against the real title, when it is installed: `cargo test --lib natives -- --ignored`.
    #[test]
    #[ignore]
    fn finds_the_natives_of_the_installed_title() {
        let Ok(local) = std::env::var("LOCALAPPDATA") else { return };
        let Ok(d) = std::fs::read(format!("{local}\\Suspect\\native\\native\\suspect-native.exe")) else { return };
        let u = |o: usize| u32::from_le_bytes(d[o..o + 4].try_into().unwrap());
        let pe = u(0x3C) as usize;
        let nsec = (u(pe + 4) >> 16) as usize;
        let opt = (u(pe + 20) & 0xFFFF) as usize;
        // Map the sections by RVA, as the loader does.
        let mut img = vec![0u8; u(pe + 24 + 56) as usize];
        let mut text = (0, 0);
        for i in 0..nsec {
            let s = pe + 24 + opt + i * 40;
            let (vs, va, rs, ro) = (u(s + 8) as usize, u(s + 12) as usize, u(s + 16) as usize, u(s + 20) as usize);
            let n = vs.min(rs);
            img[va..va + n].copy_from_slice(&d[ro..ro + n]);
            if &d[s..s + 6] == b".text\0" {
                text = (va as u32, vs as u32);
            }
        }
        let pdata = (u(pe + 24 + 112 + 24), u(pe + 24 + 112 + 28));
        let read = |rva: u32, len: usize| img.get(rva as usize..rva as usize + len).map(<[u8]>::to_vec);
        let t0 = std::time::Instant::now();
        let t = scan(&read, text, pdata);
        println!("{} natives in {:?}", t.len(), t0.elapsed());
        assert!(t.len() > 6700, "{}", t.len());
        assert_eq!(t.get(&0x582C_0998_B098_1713), Some(&0x03E8_5810), "GET_GAME_TIMER");
        assert_eq!(t.get(&0x6C66_0BB2_5792_A0F9), Some(&0x03C0_9D00), "GET_ENTITY_COORDS");
    }
}
