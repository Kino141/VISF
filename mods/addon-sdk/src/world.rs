//! VISF's world services (`visf_addon_*_v1`, `intimacy/src/addon_api.rs`). Call from a script
//! frame callback ([`crate::core::join_script_frame`]); off it every call answers "nothing".

use crate::core_fn;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn dist(self, o: Self) -> f32 {
        let (dx, dy, dz) = (self.x - o.x, self.y - o.y, self.z - o.z);
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    fn arr(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    fn from_arr(a: [f32; 3]) -> Self {
        Self::new(a[0], a[1], a[2])
    }
}

/// [`ped_flags`] bits (the same as `intimacy::addon_api::flag`).
pub mod flag {
    pub const LIVE: u32 = 1 << 0;
    pub const DEAD_OR_DYING: u32 = 1 << 1;
    pub const IN_VEHICLE: u32 = 1 << 2;
    pub const PLAYER: u32 = 1 << 3;
    pub const JASON: u32 = 1 << 4;
    pub const LUCIA: u32 = 1 << 5;
    pub const MANDY: u32 = 1 << 6;
    pub const MALE: u32 = 1 << 7;
    pub const FEMALE: u32 = 1 << 8;
    pub const NUDE: u32 = 1 << 9;
    /// An ordinary NPC on foot that no VISF feature owns.
    pub const FREE: u32 = 1 << 10;
    /// [`FREE`], but VISF may still hold her clothes.
    pub const FREE_ANY_OUTFIT: u32 = 1 << 11;
}

/// The core has every world service this SDK uses (an older `bbc_mods` lacks them).
pub fn available() -> bool {
    [
        c"visf_addon_player_v1",
        c"visf_addon_ped_flags_v1",
        c"visf_addon_peds_near_v1",
        c"visf_addon_entity_pos_v1",
        c"visf_addon_entity_forward_v1",
        c"visf_addon_entity_handle_v1",
        c"visf_addon_world_busy_v1",
        c"visf_addon_line_clear_v1",
        c"visf_addon_task_face_v1",
        c"visf_addon_task_walk_to_v1",
    ]
    .iter()
    .all(|n| crate::core::sym(n).is_some())
}

/// The local player's ped, or 0.
pub fn player() -> usize {
    core_fn!("visf_addon_player_v1", extern "C" fn() -> usize).map_or(0, |f| f())
}

/// [`flag`] bits of `ped`; 0 = not a live ped.
pub fn ped_flags(ped: usize) -> u32 {
    core_fn!("visf_addon_ped_flags_v1", extern "C" fn(usize) -> u32).map_or(0, |f| f(ped))
}

/// Live peds within `radius` of `center` (the player too).
pub fn peds_near(center: Vec3, radius: f32) -> Vec<usize> {
    type F = unsafe extern "C" fn(*const [f32; 3], f32, *mut usize, usize) -> usize;
    let Some(f) = core_fn!("visf_addon_peds_near_v1", F) else { return Vec::new() };
    let mut out = vec![0usize; 256];
    let c = center.arr();
    let n = unsafe { f(&c, radius, out.as_mut_ptr(), out.len()) };
    out.truncate(n.min(out.len()));
    out
}

pub fn entity_pos(ent: usize) -> Option<Vec3> {
    type F = unsafe extern "C" fn(usize, *mut [f32; 3]) -> bool;
    let f = core_fn!("visf_addon_entity_pos_v1", F)?;
    let mut v = [0.0; 3];
    unsafe { f(ent, &mut v) }.then(|| Vec3::from_arr(v))
}

pub fn entity_forward(ent: usize) -> Option<Vec3> {
    type F = unsafe extern "C" fn(usize, *mut [f32; 3]) -> bool;
    let f = core_fn!("visf_addon_entity_forward_v1", F)?;
    let mut v = [0.0; 3];
    unsafe { f(ent, &mut v) }.then(|| Vec3::from_arr(v))
}

/// The game's handle of an entity (0 = none).
pub fn entity_handle(ent: usize) -> u32 {
    core_fn!("visf_addon_entity_handle_v1", extern "C" fn(usize) -> u32).map_or(0, |f| f(ent))
}

/// Another VISF feature has the player or the crowd (VISF off, a scene, a dance, a club shift).
/// Unknown (old core) = busy.
pub fn world_busy() -> bool {
    core_fn!("visf_addon_world_busy_v1", extern "C" fn() -> bool).is_none_or(|f| f())
}

/// No map geometry between `a` and `b`.
pub fn line_clear(a: Vec3, b: Vec3) -> bool {
    type F = unsafe extern "C" fn(*const [f32; 3], *const [f32; 3]) -> bool;
    let Some(f) = core_fn!("visf_addon_line_clear_v1", F) else { return false };
    let (a, b) = (a.arr(), b.arr());
    unsafe { f(&a, &b) }
}

/// A [`flag::FREE`] ped turns to face `target` for `ms`.
pub fn task_face(ped: usize, target: usize, ms: i32) -> bool {
    core_fn!("visf_addon_task_face_v1", extern "C" fn(usize, usize, i32) -> bool).is_some_and(|f| f(ped, target, ms))
}

/// A [`flag::FREE`] ped walks to `to`.
pub fn task_walk_to(ped: usize, to: Vec3, speed: f32, timeout_ms: i32) -> bool {
    type F = unsafe extern "C" fn(usize, *const [f32; 3], f32, i32) -> bool;
    let Some(f) = core_fn!("visf_addon_task_walk_to_v1", F) else { return false };
    let t = to.arr();
    unsafe { f(ped, &t, speed, timeout_ms) }
}
