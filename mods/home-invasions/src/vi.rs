//! VI Interiors (`addon-packs.asi`): its C exports for other mods (`vi_interiors.h`, Api 3..5). Looked up when needed, not at
//! load: the order in which mods load is not certain. Any thread may call them.

use std::path::PathBuf;

/// The game's own 16-byte handle of a ped, as VI Interiors gives it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViPed {
    pub a: u64,
    pub b: u64,
}

type FnI = unsafe extern "system" fn() -> i32;
type FnName = unsafe extern "system" fn(i32, *mut u8, i32) -> i32;
type FnPlace = unsafe extern "system" fn(i32, *mut [f32; 3]) -> i32;
type FnPeople = unsafe extern "system" fn(i32, *mut ViPed, i32) -> i32;
type FnIdx = unsafe extern "system" fn(i32) -> i32;
type FnIdx2 = unsafe extern "system" fn(i32, i32) -> i32;

#[derive(Clone, Copy)]
pub struct Vi {
    api: FnI,
    count: FnI,
    name: FnName,
    place: FnPlace,
    player_interior: FnI,
    people: FnPeople,
    locked: Option<FnIdx>,
    lock_as: Option<FnIdx2>,
    /// Api 4: the people of a home are not brought in while 1.
    away: Option<FnIdx2>,
    /// Api 5: the people of a home are left to this mod while 1.
    yours: Option<FnIdx2>,
    markers: Option<FnIdx2>,
}

const MODULE: &str = "addon-packs.asi";

#[cfg(windows)]
mod sys {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW, GetProcAddress};

    pub fn module(name: &str) -> usize {
        let w: Vec<u16> = name.encode_utf16().chain([0]).collect();
        unsafe { GetModuleHandleW(w.as_ptr()) as usize }
    }
    pub fn proc(m: usize, name: &str) -> usize {
        let c: Vec<u8> = name.bytes().chain([0]).collect();
        unsafe { GetProcAddress(m as _, c.as_ptr()) }.map_or(0, |f| f as usize)
    }
    /// The full path of a loaded module (0 = the game's exe).
    pub fn file_of(m: usize) -> Option<std::path::PathBuf> {
        let mut buf = vec![0u16; 1024];
        let n = unsafe { GetModuleFileNameW(m as _, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        (n > 0).then(|| std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n])))
    }
}

#[cfg(not(windows))]
mod sys {
    pub fn module(_: &str) -> usize {
        0
    }
    pub fn proc(_: usize, _: &str) -> usize {
        0
    }
    pub fn file_of(_: usize) -> Option<std::path::PathBuf> {
        None
    }
}

impl Vi {
    /// `None`: no VI Interiors, or one before 0.7.1-win.9.
    pub fn find() -> Option<Self> {
        let m = sys::module(MODULE);
        if m == 0 {
            return None;
        }
        let p = |n: &str| sys::proc(m, n);
        // SAFETY: the signatures of `vi_interiors.h`; a missing export stays `None`.
        unsafe {
            let req = |n: &str| (p(n) != 0).then(|| p(n));
            Some(Self {
                api: std::mem::transmute::<usize, FnI>(req("ViInteriorsApi")?),
                count: std::mem::transmute::<usize, FnI>(req("ViInteriorCount")?),
                name: std::mem::transmute::<usize, FnName>(req("ViInteriorName")?),
                place: std::mem::transmute::<usize, FnPlace>(req("ViInteriorPlace")?),
                player_interior: std::mem::transmute::<usize, FnI>(req("ViPlayerInterior")?),
                people: std::mem::transmute::<usize, FnPeople>(req("ViInteriorPeople")?),
                locked: req("ViInteriorLocked").map(|f| std::mem::transmute::<usize, FnIdx>(f)),
                lock_as: req("ViInteriorLockAs").map(|f| std::mem::transmute::<usize, FnIdx2>(f)),
                away: req("ViInteriorPeopleAway").map(|f| std::mem::transmute::<usize, FnIdx2>(f)),
                yours: req("ViInteriorPeopleYours").map(|f| std::mem::transmute::<usize, FnIdx2>(f)),
                markers: req("ViInteriorMarkers").map(|f| std::mem::transmute::<usize, FnIdx2>(f)),
            })
        }
    }

    pub fn api(&self) -> i32 {
        unsafe { (self.api)() }
    }
    pub fn count(&self) -> i32 {
        unsafe { (self.count)() }
    }
    pub fn name(&self, i: i32) -> Option<String> {
        let mut buf = [0u8; 64];
        let n = unsafe { (self.name)(i, buf.as_mut_ptr(), buf.len() as i32) };
        (n >= 0).then(|| String::from_utf8_lossy(&buf[..(n as usize).min(63)]).trim_end_matches('\0').to_owned())
    }
    /// A place on its floor, a step inside.
    pub fn place(&self, i: i32) -> Option<[f32; 3]> {
        let mut v = [0.0; 3];
        (unsafe { (self.place)(i, &mut v) } != 0).then_some(v)
    }
    /// -1: outside, or in one of the game's own.
    pub fn player_interior(&self) -> i32 {
        unsafe { (self.player_interior)() }
    }
    /// Who is there now; only while the player is near.
    pub fn people(&self, i: i32) -> Vec<ViPed> {
        let mut out = [ViPed::default(); 16];
        let n = unsafe { (self.people)(i, out.as_mut_ptr(), out.len() as i32) }.clamp(0, 16) as usize;
        out[..n].to_vec()
    }
    /// `None`: this version cannot tell.
    pub fn locked(&self, i: i32) -> Option<bool> {
        self.locked.map(|f| unsafe { f(i) } == 1)
    }
    /// 2: cannot be broken open, takes a snap gun. Api 3.
    pub fn lock_as(&self, i: i32, kind: i32) -> bool {
        self.api() >= 3 && self.lock_as.is_some_and(|f| unsafe { f(i, kind) } != 0)
    }
    pub fn has_away(&self) -> bool {
        self.api() >= 4 && self.away.is_some()
    }
    pub fn set_away(&self, i: i32, away: bool) {
        if self.api() >= 4
            && let Some(f) = self.away
        {
            unsafe { f(i, i32::from(away)) };
        }
    }
    pub fn set_yours(&self, i: i32, yours: bool) {
        if self.api() >= 5
            && let Some(f) = self.yours
        {
            unsafe { f(i, i32::from(yours)) };
        }
    }
    /// The doors it puts on the map; `None`: this version cannot hide them.
    pub fn markers(&self, on: bool) -> Option<i32> {
        self.markers.map(|f| unsafe { f(i32::from(on), 0) })
    }
}

/// The folders where VI Interiors may keep its `addon-packs` data: beside `addon-packs.asi`, the game's `mods` and `plugins`.
pub fn data_roots() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let dll = sys::module(MODULE);
    if dll != 0
        && let Some(f) = sys::file_of(dll).and_then(|p| p.parent().map(PathBuf::from))
    {
        out.push(f);
    }
    if let Some(exe) = sys::file_of(0).and_then(|p| p.parent().map(PathBuf::from)) {
        out.push(exe.join("mods"));
        out.push(exe.join("plugins"));
    }
    out.dedup();
    out
}
