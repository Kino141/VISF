//! VISF's world services (`visf_addon_*_v1`, `intimacy/src/addon_api.rs`). Call from a script
//! frame callback ([`crate::core::join_script_frame`]); off it every call answers "nothing".

use std::ffi::CStr;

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

    pub fn arr(self) -> [f32; 3] {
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
    /// The stand-in Lucia the core spawned for an add-on ([`super::standin_request`]).
    pub const STAND_IN: u32 = 1 << 12;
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

/// [`scene`] kinds.
pub mod scene_kind {
    pub const NONE: u32 = 0;
    pub const PLAYER: u32 = 1;
    pub const NPC: u32 = 2;
}

/// The scene services ([`scene`], [`claim`], [`hold`], [`task_go_to`], [`play_anim`]).
pub fn scene_available() -> bool {
    [
        c"visf_addon_scene_v1",
        c"visf_addon_claim_ped_v1",
        c"visf_addon_hold_ped_v1",
        c"visf_addon_task_go_to_v1",
        c"visf_addon_play_anim_v1",
        c"visf_addon_stop_anim_v1",
    ]
    .iter()
    .all(|n| crate::core::sym(n).is_some())
}

/// The scene playing now: kind ([`scene_kind`]), centre, its two actors. `None` = no scene, or VISF
/// is off, or a dance / lap dance / club shift has the crowd.
pub fn scene() -> Option<(u32, Vec3, [usize; 2])> {
    type F = unsafe extern "C" fn(*mut [f32; 3], *mut [usize; 2]) -> u32;
    let f = core_fn!("visf_addon_scene_v1", F)?;
    let (mut c, mut a) = ([0.0; 3], [0usize; 2]);
    let kind = unsafe { f(&mut c, &mut a) };
    (kind != scene_kind::NONE).then(|| (kind, Vec3::from_arr(c), a))
}

/// Takes a [`flag::FREE`] ped (`on`), or lets it go. VISF's own features leave a claimed ped alone.
pub fn claim(ped: usize, on: bool) -> bool {
    core_fn!("visf_addon_claim_ped_v1", extern "C" fn(usize, bool) -> bool).is_some_and(|f| f(ped, on))
}

/// A claimed ped stops and ignores the world (`on`), or gets its own life back.
pub fn hold(ped: usize, on: bool) -> bool {
    core_fn!("visf_addon_hold_ped_v1", extern "C" fn(usize, bool) -> bool).is_some_and(|f| f(ped, on))
}

/// A free or claimed ped walks (`speed` 1 walk, 2 jog, 3 sprint) to within `radius` of `to`.
pub fn task_go_to(ped: usize, to: Vec3, speed: f32, timeout_ms: i32, radius: f32) -> bool {
    type F = unsafe extern "C" fn(usize, *const [f32; 3], f32, i32, f32) -> bool;
    let Some(f) = core_fn!("visf_addon_task_go_to_v1", F) else { return false };
    let t = to.arr();
    unsafe { f(ped, &t, speed, timeout_ms, radius) }
}

/// [`play_anim`] result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anim {
    Playing,
    Loading,
    Failed,
}

/// Plays `dict`/`clip` on a free or claimed ped, loading the dictionary first.
pub fn play_anim(ped: usize, dict: &std::ffi::CStr, clip: &std::ffi::CStr, flags: u64, blend_in: f32, blend_out: f32) -> Anim {
    type F = unsafe extern "C" fn(usize, *const std::ffi::c_char, *const std::ffi::c_char, u64, f32, f32) -> i32;
    let Some(f) = core_fn!("visf_addon_play_anim_v1", F) else { return Anim::Failed };
    match unsafe { f(ped, dict.as_ptr(), clip.as_ptr(), flags, blend_in, blend_out) } {
        1 => Anim::Playing,
        0 => Anim::Loading,
        _ => Anim::Failed,
    }
}

pub fn stop_anim(ped: usize, dict: &std::ffi::CStr, clip: &std::ffi::CStr, blend_out: f32) -> bool {
    type F = unsafe extern "C" fn(usize, *const std::ffi::c_char, *const std::ffi::c_char, f32) -> bool;
    core_fn!("visf_addon_stop_anim_v1", F).is_some_and(|f| unsafe { f(ped, dict.as_ptr(), clip.as_ptr(), blend_out) })
}

// ---- Cash (`cash_menu.dll`) ------------------------------------------------------------------

/// The core has the cash and menu services (`visf_addon_player_cash_v1`, ...).
pub fn cash_available() -> bool {
    [
        c"visf_addon_player_cash_v1",
        c"visf_addon_player_cash_take_v1",
        c"visf_addon_player_cash_add_v1",
        c"visf_addon_ped_wallet_v1",
        c"visf_addon_wallet_cash_v1",
        c"visf_addon_wallet_change_v1",
        c"visf_addon_relationship_v1",
        c"visf_addon_partner_protag_v1",
        c"visf_addon_objective_text_v1",
        c"visf_addon_bind_label_v1",
        c"visf_addon_menu_input_v1",
        c"visf_addon_menu_free_v1",
        c"visf_addon_menu_capture_v1",
        c"visf_addon_keys_dir_v1",
        c"visf_addon_toast_v1",
    ]
    .iter()
    .all(|n| crate::core::sym(n).is_some())
}

/// The player's wallet in dollars.
pub fn player_cash() -> Option<i64> {
    let v = core_fn!("visf_addon_player_cash_v1", extern "C" fn() -> i64).map_or(-1, |f| f());
    (v >= 0).then_some(v)
}

/// Takes up to `usd` from the player's wallet: the dollars taken.
pub fn player_cash_take(usd: u32) -> Option<i64> {
    let v = core_fn!("visf_addon_player_cash_take_v1", extern "C" fn(u32) -> i64).map_or(-1, |f| f(usd));
    (v >= 0).then_some(v)
}

pub fn player_cash_add(usd: u32) -> bool {
    core_fn!("visf_addon_player_cash_add_v1", extern "C" fn(u32) -> bool).is_some_and(|f| f(usd))
}

/// `ped`'s own game cash inventory (`None` = the game keeps none for them).
pub fn ped_wallet(ped: usize) -> Option<usize> {
    let v = core_fn!("visf_addon_ped_wallet_v1", extern "C" fn(usize) -> usize).map_or(0, |f| f(ped));
    (v != 0).then_some(v)
}

/// The dollars in inventory `inv`.
pub fn wallet_cash(inv: usize) -> Option<i64> {
    let v = core_fn!("visf_addon_wallet_cash_v1", extern "C" fn(usize) -> i64).map_or(-1, |f| f(inv));
    (v >= 0).then_some(v)
}

/// Adds (`usd > 0`) or takes (`usd < 0`) cash in `inv`: `(before, after)` read back.
pub fn wallet_change(inv: usize, usd: i64) -> Option<(i64, i64)> {
    let f = core_fn!("visf_addon_wallet_change_v1", unsafe extern "C" fn(usize, i64, *mut [i64; 2]) -> bool)?;
    let mut out = [0i64; 2];
    unsafe { f(inv, usd, &mut out) }.then_some((out[0], out[1]))
}

/// Jason and Lucia's relationship score.
pub fn relationship() -> Option<i32> {
    let f = core_fn!("visf_addon_relationship_v1", unsafe extern "C" fn(*mut i32) -> bool)?;
    let mut r = 0;
    unsafe { f(&mut r) }.then_some(r)
}

/// The other protagonist as a live ped in the world, or 0.
pub fn partner_protag() -> usize {
    core_fn!("visf_addon_partner_protag_v1", extern "C" fn() -> usize).map_or(0, |f| f())
}

/// Shows `text` as the bottom-centre objective line for `ms` (`None` clears it).
pub fn objective_text(text: Option<&CStr>, ms: u32) -> bool {
    core_fn!("visf_addon_objective_text_v1", unsafe extern "C" fn(*const std::ffi::c_char, u32) -> bool)
        .is_some_and(|f| unsafe { f(text.map_or(std::ptr::null(), |t| t.as_ptr()), ms) })
}

/// The display label of a bind in `intimacy-keys.ini` (`pad_cash_give` -> `RT`).
pub fn bind_label(name: &CStr) -> Option<String> {
    let f = core_fn!("visf_addon_bind_label_v1", unsafe extern "C" fn(*const std::ffi::c_char, *mut u8, usize) -> usize)?;
    let mut buf = vec![0u8; 64];
    let n = unsafe { f(name.as_ptr(), buf.as_mut_ptr(), buf.len()) };
    if n == 0 {
        return None;
    }
    if n > buf.len() {
        buf.resize(n, 0);
        if unsafe { f(name.as_ptr(), buf.as_mut_ptr(), buf.len()) } != n {
            return None;
        }
    }
    buf.truncate(n);
    String::from_utf8(buf).ok()
}

/// [`menu_input`] bits (the same as `intimacy::addon_menu::bit`).
pub mod menu_bit {
    pub const OPEN_PAD: u32 = 1 << 0;
    pub const OPEN_KEY: u32 = 1 << 1;
    pub const GIVE: u32 = 1 << 2;
    pub const TAKE: u32 = 1 << 3;
    pub const GIVE_ALL: u32 = 1 << 4;
    pub const CLOSE: u32 = 1 << 5;
}

/// `(held, pressed since the last call)` of the menu binds ([`menu_bit`]).
pub fn menu_input() -> (u32, u32) {
    let Some(f) = core_fn!("visf_addon_menu_input_v1", unsafe extern "C" fn(*mut [u32; 2]) -> bool) else {
        return (0, 0);
    };
    let mut out = [0u32; 2];
    if unsafe { f(&mut out) } { (out[0], out[1]) } else { (0, 0) }
}

/// Nothing else owns the screen or the menu's buttons now.
pub fn menu_free() -> bool {
    core_fn!("visf_addon_menu_free_v1", extern "C" fn() -> bool).is_some_and(|f| f())
}

/// The menu is open (call every frame while it is) or closed.
pub fn menu_capture(on: bool) {
    if let Some(f) = core_fn!("visf_addon_menu_capture_v1", extern "C" fn(bool)) {
        f(on);
    }
}

/// The folder that holds `intimacy-keys.ini` (and `intimacy-purses.ini`).
pub fn keys_dir() -> Option<std::path::PathBuf> {
    let f = core_fn!("visf_addon_keys_dir_v1", unsafe extern "C" fn(*mut u8, usize) -> usize)?;
    let mut buf = vec![0u8; 260];
    let n = unsafe { f(buf.as_mut_ptr(), buf.len()) };
    if n == 0 {
        return None;
    }
    if n > buf.len() {
        buf.resize(n, 0);
        if unsafe { f(buf.as_mut_ptr(), buf.len()) } != n {
            return None;
        }
    }
    buf.truncate(n);
    String::from_utf8(buf).ok().map(std::path::PathBuf::from)
}

/// A VISF toast (`title`, `body`, on screen `secs`). Any thread.
pub fn toast(title: &str, body: &str, secs: f32) {
    if let Some(f) = core_fn!("visf_addon_toast_v1", extern "C" fn(*const u8, usize, *const u8, usize, f32)) {
        f(title.as_ptr(), title.len(), body.as_ptr(), body.len(), secs);
    }
}

// ---- A phone app (a home screen tile and the game's classifieds screens) ---------------------

/// The core can host an add-on phone app (`visf_addon_app_*_v1`).
pub fn app_available() -> bool {
    [
        c"visf_addon_app_define_v1",
        c"visf_addon_app_page_v1",
        c"visf_addon_app_row_v1",
        c"visf_addon_app_show_v1",
        c"visf_addon_app_poll_v1",
    ]
    .iter()
    .all(|n| crate::core::sym(n).is_some())
}

/// [`AppRow::target`]: the row opens its own article page (with its prompt).
pub const APP_DETAIL: u32 = u32::MAX;

/// [`app_poll`] event kinds.
pub mod app_event {
    /// A row was picked: `[PICKED, page, row]`.
    pub const PICKED: u32 = 1;
    /// An article page's prompt was accepted (the app has left): `[PROMPT, page, row]`.
    pub const PROMPT: u32 = 2;
}

/// One row of an app page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppRow {
    pub title: String,
    pub sub: String,
    /// Its article page's text (`~n~` = new line).
    pub body: String,
    /// Its article page's prompt (empty = none).
    pub prompt: String,
    /// A `ttdb_ui` tiled texture id.
    pub image: u64,
    /// The page it opens, or [`APP_DETAIL`].
    pub target: u32,
}

#[repr(C)]
struct RawAppRow {
    title: *const u8,
    title_len: usize,
    sub: *const u8,
    sub_len: usize,
    body: *const u8,
    body_len: usize,
    prompt: *const u8,
    prompt_len: usize,
    image: u64,
    target: u32,
}

/// Declares the app once, before the phone is first opened: its tile id (unique), tile icon,
/// name and the rows of each page (1..=4 pages, 40 rows in all). Row counts are fixed from then on.
pub fn app_define(app_id: u32, icon: u64, name: &str, rows_per_page: &[u8]) -> bool {
    core_fn!(
        "visf_addon_app_define_v1",
        unsafe extern "C" fn(u32, u64, *const u8, usize, *const u8, usize) -> bool
    )
    .is_some_and(|f| unsafe { f(app_id, icon, name.as_ptr(), name.len(), rows_per_page.as_ptr(), rows_per_page.len()) })
}

/// Page `page`'s heading (over its list) and back path text.
pub fn app_page(page: usize, heading: &str, crumb: &str) -> bool {
    core_fn!("visf_addon_app_page_v1", unsafe extern "C" fn(u32, *const u8, usize, *const u8, usize) -> bool)
        .is_some_and(|f| unsafe { f(page as u32, heading.as_ptr(), heading.len(), crumb.as_ptr(), crumb.len()) })
}

/// Sets row `row` of page `page`.
pub fn app_row(page: usize, row: usize, r: &AppRow) -> bool {
    let raw = RawAppRow {
        title: r.title.as_ptr(),
        title_len: r.title.len(),
        sub: r.sub.as_ptr(),
        sub_len: r.sub.len(),
        body: r.body.as_ptr(),
        body_len: r.body.len(),
        prompt: r.prompt.as_ptr(),
        prompt_len: r.prompt.len(),
        image: r.image,
        target: r.target,
    };
    core_fn!("visf_addon_app_row_v1", unsafe extern "C" fn(u32, u32, *const RawAppRow) -> bool)
        .is_some_and(|f| unsafe { f(page as u32, row as u32, &raw) })
}

/// Shows or hides the tile; `home` = the page the app opens on.
pub fn app_show(visible: bool, home: usize) {
    if let Some(f) = core_fn!("visf_addon_app_show_v1", extern "C" fn(bool, u32)) {
        f(visible, home as u32);
    }
}

/// The next app event `[kind, page, row]` ([`app_event`]).
pub fn app_poll() -> Option<[u32; 3]> {
    let f = core_fn!("visf_addon_app_poll_v1", unsafe extern "C" fn(*mut [u32; 3]) -> bool)?;
    let mut out = [0u32; 3];
    unsafe { f(&mut out) }.then_some(out)
}

// ---- Lucia Shift (`lucia_shift.dll`) ---------------------------------------------------------

/// The core has the Lucia Shift services (`visf_addon_stage_start_v1`, ...).
pub fn shift_available() -> bool {
    [
        c"visf_addon_game_ms_v1",
        c"visf_addon_club_at_v1",
        c"visf_addon_club_name_v1",
        c"visf_addon_hide_ped_v1",
        c"visf_addon_set_ped_pos_v1",
        c"visf_addon_in_player_group_v1",
        c"visf_addon_set_player_group_v1",
        c"visf_addon_restore_outfit_v1",
        c"visf_addon_stage_start_v1",
        c"visf_addon_stage_on_v1",
        c"visf_addon_stage_stop_v1",
        c"visf_addon_stage_tips_v1",
        c"visf_addon_stage_end_reason_v1",
    ]
    .iter()
    .all(|n| crate::core::sym(n).is_some())
}

/// The game clock in ms: stops while the game is paused, wraps at `u32::MAX`.
pub fn game_ms() -> Option<u32> {
    let f = core_fn!("visf_addon_game_ms_v1", unsafe extern "C" fn(*mut u32) -> bool)?;
    let mut ms = 0u32;
    unsafe { f(&mut ms) }.then_some(ms)
}

/// The supported strip club `pos` is inside (an index for [`club_name`]).
pub fn club_at(pos: Vec3) -> Option<usize> {
    let f = core_fn!("visf_addon_club_at_v1", unsafe extern "C" fn(*const [f32; 3]) -> i32)?;
    let p = pos.arr();
    let i = unsafe { f(&p) };
    (i >= 0).then_some(i as usize)
}

/// The name of club `idx`, `None` past the last one.
pub fn club_name(idx: usize) -> Option<String> {
    let f = core_fn!("visf_addon_club_name_v1", unsafe extern "C" fn(u32, *mut u8, usize) -> usize)?;
    let mut buf = vec![0u8; 64];
    let n = unsafe { f(idx as u32, buf.as_mut_ptr(), buf.len()) };
    if n == 0 {
        return None;
    }
    if n > buf.len() {
        buf.resize(n, 0);
        if unsafe { f(idx as u32, buf.as_mut_ptr(), buf.len()) } != n {
            return None;
        }
    }
    buf.truncate(n);
    String::from_utf8(buf).ok()
}

/// Hides a [`claim`]ed ped (invisible, frozen, no collision) or shows it again.
pub fn hide_ped(ped: usize, hide: bool) -> bool {
    core_fn!("visf_addon_hide_ped_v1", extern "C" fn(usize, bool) -> bool).is_some_and(|f| f(ped, hide))
}

/// Puts a [`claim`]ed ped at `pos` facing `yaw_rad`.
pub fn set_ped_pos(ped: usize, pos: Vec3, yaw_rad: f32) -> bool {
    type F = unsafe extern "C" fn(usize, *const [f32; 3], f32) -> bool;
    let Some(f) = core_fn!("visf_addon_set_ped_pos_v1", F) else { return false };
    let p = pos.arr();
    unsafe { f(ped, &p, yaw_rad) }
}

/// `ped` is in the player's group (`None` = unknown).
pub fn in_player_group(ped: usize) -> Option<bool> {
    let v = core_fn!("visf_addon_in_player_group_v1", extern "C" fn(usize) -> i32).map_or(-1, |f| f(ped));
    (v >= 0).then_some(v == 1)
}

/// A [`claim`]ed ped joins (`join`) or leaves the player's group.
pub fn set_player_group(ped: usize, join: bool) -> bool {
    core_fn!("visf_addon_set_player_group_v1", extern "C" fn(usize, bool) -> bool).is_some_and(|f| f(ped, join))
}

/// Puts a [`claim`]ed ped's own outfit back on.
pub fn restore_outfit(ped: usize) -> bool {
    core_fn!("visf_addon_restore_outfit_v1", extern "C" fn(usize) -> bool).is_some_and(|f| f(ped))
}

/// [`stage_start`] results.
pub mod stage_start_result {
    pub const STARTED: i32 = 1;
    pub const NOT_YET: i32 = 0;
    pub const REFUSED: i32 = -1;
}

/// [`stage_end_reason`] codes.
pub mod stage_end {
    pub const NONE: u32 = 0;
    pub const LEFT_CLUB: u32 = 1;
    pub const STOPPED: u32 = 2;
    pub const OTHER: u32 = 3;
}

/// Starts Lucia's stage show in shift mode (a [`claim`]ed, shown `lucia`; club `venue`; Jason in
/// it). [`stage_start_result`].
pub fn stage_start(lucia: usize, venue: usize) -> i32 {
    core_fn!("visf_addon_stage_start_v1", extern "C" fn(usize, u32) -> i32)
        .map_or(stage_start_result::REFUSED, |f| f(lucia, venue as u32))
}

/// What Lucia is busy with ([`lucia_busy`], [`shift_busy`]). Jason's stage show and a Lucia
/// Shift never run together.
pub mod busy {
    /// Unknown (a core without it).
    pub const UNKNOWN: i32 = -1;
    pub const FREE: i32 = 0;
    /// Jason's own stage show.
    pub const STAGE_SHOW: i32 = 1;
    /// A Lucia Shift.
    pub const SHIFT: i32 = 2;
}

/// What Lucia is busy with now ([`busy`]).
pub fn lucia_busy() -> i32 {
    core_fn!("visf_addon_lucia_busy_v1", extern "C" fn() -> i32).map_or(busy::UNKNOWN, |f| f())
}

/// Marks a Lucia Shift on (`on`) or over. The core does not mark it while Jason's stage show runs.
/// Returns what she was busy with before ([`busy`]).
pub fn shift_busy(on: bool) -> i32 {
    core_fn!("visf_addon_lucia_shift_busy_v1", extern "C" fn(bool) -> i32).map_or(busy::UNKNOWN, |f| f(on))
}

/// A shift stage show is on.
pub fn stage_on() -> bool {
    core_fn!("visf_addon_stage_on_v1", extern "C" fn() -> bool).is_some_and(|f| f())
}

/// The core can spawn a stand-in Lucia (`visf_addon_standin_request_v1`).
pub fn standin_available() -> bool {
    [c"visf_addon_standin_request_v1", c"visf_addon_standin_release_v1"].iter().all(|n| crate::core::sym(n).is_some())
}

/// [`standin_request`] while she is not there yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandIn {
    /// Her ped: claimed for this add-on, [`flag::STAND_IN`].
    Ready(usize),
    /// Her model or look is still loading: ask again next frame.
    Loading,
    /// Failed, or not allowed now (not Jason, the game's own Lucia is loaded): ask again later.
    Failed,
}

/// Asks the core for a stand-in Lucia at `pos` facing `yaw_rad`, when the game has none of its
/// own loaded. Call each frame until [`StandIn::Ready`]; after that it gives the same ped.
pub fn standin_request(pos: Vec3, yaw_rad: f32) -> StandIn {
    type F = unsafe extern "C" fn(*const [f32; 3], f32) -> i64;
    let Some(f) = core_fn!("visf_addon_standin_request_v1", F) else { return StandIn::Failed };
    let p = pos.arr();
    match unsafe { f(&p, yaw_rad) } {
        0 => StandIn::Loading,
        v if v > 0 => StandIn::Ready(v as usize),
        _ => StandIn::Failed,
    }
}

/// Deletes the stand-in Lucia (stops loading one).
pub fn standin_release() {
    if let Some(f) = core_fn!("visf_addon_standin_release_v1", extern "C" fn()) {
        f();
    }
}

/// Ends the shift stage show now (Lucia stays where she is).
pub fn stage_stop() {
    if let Some(f) = core_fn!("visf_addon_stage_stop_v1", extern "C" fn()) {
        f();
    }
}

/// Tip dollars from the shift show since the last call.
pub fn stage_tips() -> u32 {
    core_fn!("visf_addon_stage_tips_v1", extern "C" fn() -> u32).map_or(0, |f| f())
}

/// Why the last shift show ended ([`stage_end`]); reading clears it.
pub fn stage_end_reason() -> u32 {
    core_fn!("visf_addon_stage_end_reason_v1", extern "C" fn() -> u32).map_or(stage_end::NONE, |f| f())
}

// ---- Natives by hash (`visf_addon_native_v1`) -----------------------------------------------

/// The core can call natives by hash.
pub fn natives_available() -> bool {
    [c"visf_addon_native_v1", c"visf_addon_native_exists_v1", c"visf_addon_native_count_v1", c"visf_addon_entity_ref_v1"]
        .iter()
        .all(|n| crate::core::sym(n).is_some())
}

/// How many natives the core knows by hash (0 until it has read them, shortly after start).
pub fn native_count() -> u32 {
    core_fn!("visf_addon_native_count_v1", extern "C" fn() -> u32).map_or(0, |f| f())
}

pub fn native_exists(hash: u64) -> bool {
    core_fn!("visf_addon_native_exists_v1", extern "C" fn(u64) -> bool).is_some_and(|f| f(hash))
}

/// The 16-byte ref natives take for a live ped, vehicle or object (two cells).
pub fn entity_ref(ent: usize) -> Option<[u64; 2]> {
    type F = unsafe extern "C" fn(usize, *mut [u64; 2]) -> bool;
    let f = core_fn!("visf_addon_entity_ref_v1", F)?;
    let mut r = [0u64; 2];
    unsafe { f(ent, &mut r) }.then_some(r)
}

/// The argument cells of one native call.
#[derive(Clone, Debug, Default)]
pub struct Cells(pub Vec<u64>);

impl Cells {
    pub fn new() -> Self {
        Self(Vec::with_capacity(8))
    }
    pub fn int(mut self, v: i64) -> Self {
        self.0.push(v as u64);
        self
    }
    pub fn uint(mut self, v: u64) -> Self {
        self.0.push(v);
        self
    }
    pub fn bool(mut self, v: bool) -> Self {
        self.0.push(u64::from(v));
        self
    }
    pub fn float(mut self, v: f32) -> Self {
        self.0.push(u64::from(v.to_bits()));
        self
    }
    /// Two cells: x and y packed, then z.
    pub fn vec3(mut self, v: Vec3) -> Self {
        self.0.push(u64::from(v.x.to_bits()) | (u64::from(v.y.to_bits()) << 32));
        self.0.push(u64::from(v.z.to_bits()));
        self
    }
    /// Two cells: the ref of [`entity_ref`] (or an all-zero ref for "none").
    pub fn entity(mut self, r: [u64; 2]) -> Self {
        self.0.extend_from_slice(&r);
        self
    }
    /// A pointer cell (a NUL-terminated string must outlive the call).
    pub fn ptr<T>(mut self, p: *const T) -> Self {
        self.0.push(p as u64);
        self
    }
}

/// What a native returned: up to 8 cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ret(pub [u64; 8]);

impl Ret {
    pub fn int(&self) -> i32 {
        self.0[0] as u32 as i32
    }
    pub fn bool(&self) -> bool {
        self.0[0] & 0xFF != 0
    }
    pub fn float(&self) -> f32 {
        f32::from_bits(self.0[0] as u32)
    }
    pub fn vec3(&self) -> Vec3 {
        Vec3::new(f32::from_bits(self.0[0] as u32), f32::from_bits((self.0[0] >> 32) as u32), f32::from_bits(self.0[1] as u32))
    }
    pub fn entity(&self) -> [u64; 2] {
        [self.0[0], self.0[1]]
    }
}

/// Calls the native `hash`. `None`: an unknown hash, the core's table not read yet, or off the
/// script frame.
///
/// # Safety
/// The cells must be what that native takes: wrong ones can crash the game.
pub unsafe fn native(hash: u64, args: &Cells) -> Option<Ret> {
    type F = unsafe extern "C" fn(u64, *const u64, u32, *mut u64, u32) -> bool;
    let f = core_fn!("visf_addon_native_v1", F)?;
    let mut r = Ret::default();
    unsafe { f(hash, args.0.as_ptr(), args.0.len() as u32, r.0.as_mut_ptr(), r.0.len() as u32) }.then_some(r)
}

// ---- Props made by ticket (`visf_addon_object_spawn_v1`) ------------------------------------

/// The game's 64-bit key of a model: the low half of MurmurHash3 x64 128 (seed 0) of its lowercase name. `0x...` is taken as is.
pub fn model_key(name: &str) -> u64 {
    if let Some(hex) = name.strip_prefix("0x") {
        return u64::from_str_radix(hex, 16).unwrap_or(0);
    }
    const C1: u64 = 0x87c3_7b91_1142_53d5;
    const C2: u64 = 0x4cf5_ad43_2745_937f;
    fn mix(mut k: u64) -> u64 {
        k ^= k >> 33;
        k = k.wrapping_mul(0xff51_afd7_ed55_8ccd);
        k ^= k >> 33;
        k = k.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        k ^ (k >> 33)
    }
    let b = name.to_ascii_lowercase().into_bytes();
    let (mut h1, mut h2) = (0u64, 0u64);
    let (blocks, rest) = b.as_chunks::<16>();
    for c in blocks {
        let mut k1 = u64::from_le_bytes(c[0..8].try_into().unwrap_or_default());
        let mut k2 = u64::from_le_bytes(c[8..16].try_into().unwrap_or_default());
        k1 = k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        h1 ^= k1;
        h1 = h1.rotate_left(27).wrapping_add(h2).wrapping_mul(5).wrapping_add(0x52dc_e729);
        k2 = k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        h2 ^= k2;
        h2 = h2.rotate_left(31).wrapping_add(h1).wrapping_mul(5).wrapping_add(0x3849_5ab5);
    }
    let mut tail = [0u8; 16];
    tail[..rest.len()].copy_from_slice(rest);
    if rest.len() > 8 {
        let k2 = u64::from_le_bytes(tail[8..16].try_into().unwrap_or_default());
        h2 ^= k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
    }
    if !rest.is_empty() {
        let k1 = u64::from_le_bytes(tail[0..8].try_into().unwrap_or_default());
        h1 ^= k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
    }
    let n = b.len() as u64;
    h1 ^= n;
    h2 ^= n;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    mix(h1).wrapping_add(mix(h2))
}

/// The core can make props.
pub fn spawn_available() -> bool {
    [c"visf_addon_object_spawn_v1", c"visf_addon_spawn_poll_v1", c"visf_addon_spawn_forget_v1", c"visf_addon_entity_delete_v1"]
        .iter()
        .all(|n| crate::core::sym(n).is_some())
}

/// Starts making a prop at `pos`: a ticket for [`spawn_poll`]. `None`: refused (the core's log says why).
pub fn spawn_object(model_key: u64, pos: Vec3) -> Option<u32> {
    let f = core_fn!("visf_addon_object_spawn_v1", extern "C" fn(u64, f32, f32, f32) -> u32)?;
    let t = f(model_key, pos.x, pos.y, pos.z);
    (t != 0).then_some(t)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spawn {
    Coming,
    /// Its entity ref.
    Here([u64; 2]),
    Failed,
}

/// What became of a ticket; a final answer comes once.
pub fn spawn_poll(ticket: u32) -> Spawn {
    type F = unsafe extern "C" fn(u32, *mut [u64; 2]) -> i32;
    let Some(f) = core_fn!("visf_addon_spawn_poll_v1", F) else { return Spawn::Failed };
    let mut r = [0u64; 2];
    match unsafe { f(ticket, &mut r) } {
        0 => Spawn::Coming,
        1 => Spawn::Here(r),
        _ => Spawn::Failed,
    }
}

/// Not waited for any more: a prop that still comes is deleted.
pub fn spawn_forget(ticket: u32) {
    if let Some(f) = core_fn!("visf_addon_spawn_forget_v1", extern "C" fn(u32)) {
        f(ticket);
    }
}

/// Deletes an entity by its ref. Script frame.
pub fn entity_delete(r: [u64; 2]) -> bool {
    core_fn!("visf_addon_entity_delete_v1", extern "C" fn(u64, u64) -> bool).is_some_and(|f| f(r[0], r[1]))
}

#[cfg(test)]
mod native_tests {
    use super::*;

    #[test]
    fn cells_pack_as_the_title_reads_them() {
        let c = Cells::new().int(-1).bool(true).float(1.5).vec3(Vec3::new(1.0, 2.0, 3.0)).entity([7, 9]);
        assert_eq!(c.0[0], u64::MAX);
        assert_eq!(c.0[1], 1);
        assert_eq!(c.0[2], u64::from(1.5f32.to_bits()));
        assert_eq!(c.0[3], u64::from(1.0f32.to_bits()) | (u64::from(2.0f32.to_bits()) << 32));
        assert_eq!(c.0[4], u64::from(3.0f32.to_bits()));
        assert_eq!(&c.0[5..], &[7, 9]);
        let mut r = Ret::default();
        r.0[0] = c.0[3];
        r.0[1] = c.0[4];
        assert_eq!(r.vec3(), Vec3::new(1.0, 2.0, 3.0));
    }

    #[test]
    fn model_keys_are_the_games() {
        // From ViceHook's spawn list (docs/SPAWNING.md).
        assert_eq!(model_key("player_story000_00"), 0x6B13_B6B4_3F95_9856);
        assert_eq!(model_key("prop_am_gurney_01a"), 0x69A9_0EE1_8852_48A2);
        assert_eq!(model_key("PROP_AM_GURNEY_01A"), 0x69A9_0EE1_8852_48A2);
        assert_eq!(model_key("0x10"), 0x10);
    }
}

// ---- Hostages and companions (Ransom) ----------------------------------------------------------

/// The core has what Ransom uses (`visf_addon_companion_v1`, the LT / `[Y]` prompt, ...).
pub fn ransom_available() -> bool {
    [
        c"visf_addon_lt_ped_v1",
        c"visf_addon_x_prompt_v1",
        c"visf_addon_x_pressed_v1",
        c"visf_addon_claim_ped_v1",
        c"visf_addon_companion_v1",
        c"visf_addon_quiet_npc_scenes_v1",
        c"visf_addon_wanted_at_least_v1",
        c"visf_addon_ransom_bind_v1",
        c"visf_addon_native_v1",
    ]
    .iter()
    .all(|n| crate::core::sym(n).is_some())
}

/// The person LT (aim) is on within `reach_m`, or 0.
pub fn lt_ped(reach_m: f32) -> usize {
    core_fn!("visf_addon_lt_ped_v1", extern "C" fn(f32) -> usize).map_or(0, |f| f(reach_m))
}

/// Shows `label` on VISF's `[Y]` prompt row (`None` takes it down); it gives way to every VISF
/// feature. `true` = it is ours and up. Call every frame while it should show.
pub fn y_prompt(label: Option<&str>) -> bool {
    row_prompt(core_fn!("visf_addon_y_prompt_v1", RowPrompt), label)
}

/// Our `[Y]` prompt was pressed this frame.
pub fn y_pressed() -> bool {
    core_fn!("visf_addon_y_pressed_v1", extern "C" fn() -> bool).is_some_and(|f| f())
}

/// [`y_prompt`] on the row's `[X]`, beside another add-on's `[Y]` (Ragdoll's Knock Down).
pub fn x_prompt(label: Option<&str>) -> bool {
    row_prompt(core_fn!("visf_addon_x_prompt_v1", RowPrompt), label)
}

type RowPrompt = extern "C" fn(*const u8, usize) -> bool;

/// Calls a row prompt export with `label` (`None` = null: take it down).
fn row_prompt(f: Option<RowPrompt>, label: Option<&str>) -> bool {
    f.is_some_and(|f| label.map_or_else(|| f(std::ptr::null(), 0), |l| f(l.as_ptr(), l.len())))
}

/// Our `[X]` prompt was pressed this frame.
pub fn x_pressed() -> bool {
    core_fn!("visf_addon_x_pressed_v1", extern "C" fn() -> bool).is_some_and(|f| f())
}

/// A [`claim`]ed ped becomes the player's companion the way a flirt pickup does (`on`: they
/// follow the player and get into the car with them), or stops being one. `true` = in the group
/// now (on) / out of it (off).
pub fn companion(ped: usize, on: bool) -> bool {
    core_fn!("visf_addon_companion_v1", extern "C" fn(usize, bool) -> bool).is_some_and(|f| f(ped, on))
}

/// No NPC Sex and no Sex Crowd while this is refreshed with `on` (lapses 2 s after the last).
pub fn quiet_npc_scenes(on: bool) {
    if let Some(f) = core_fn!("visf_addon_quiet_npc_scenes_v1", extern "C" fn(bool)) {
        f(on);
    }
}

/// [`quiet_npc_scenes`] holds now (an older core: never).
pub fn npc_scenes_quiet() -> bool {
    core_fn!("visf_addon_npc_scenes_quiet_v1", extern "C" fn() -> bool).is_some_and(|f| f())
}

/// Raises the player's wanted level to at least `level`: the level now, or `None`.
pub fn wanted_at_least(level: u32) -> Option<u32> {
    let v = core_fn!("visf_addon_wanted_at_least_v1", extern "C" fn(u32) -> i32).map_or(-1, |f| f(level));
    u32::try_from(v).ok()
}

/// `ransom_release` / `pad_ransom_release` was pressed since the last call.
pub fn ransom_release_pressed() -> bool {
    ransom_bind(RansomBind::Release)
}

/// Ransom's binds in `intimacy-keys.ini`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RansomBind {
    /// `ransom_release` / `pad_ransom_release`.
    Release = 0,
    /// `ransom_mark_spot` / `pad_ransom_mark_spot`: save a drop spot.
    MarkSpot = 1,
}

/// `bind` was pressed since the last call (on foot or in a car).
pub fn ransom_bind(bind: RansomBind) -> bool {
    core_fn!("visf_addon_ransom_bind_v1", extern "C" fn(u32) -> bool).is_some_and(|f| f(bind as u32))
}

// ---- Blips, rays, entities -------------------------------------------------------------------

/// The core can make blips (`visf_addon_blip_v1`).
pub fn blip_available() -> bool {
    crate::core::sym(c"visf_addon_blip_v1").is_some() && crate::core::sym(c"visf_addon_blip_remove_v1").is_some()
}

/// An objective blip at `pos` named `label` (`sprite` "" = the default), with the GPS route on it
/// if `route`. Its id, or `None`.
pub fn blip(pos: Vec3, sprite: &str, label: &str, route: bool) -> Option<i32> {
    type F = unsafe extern "C" fn(*const [f32; 3], *const u8, usize, *const u8, usize, bool) -> i32;
    let f = core_fn!("visf_addon_blip_v1", F)?;
    let p = pos.arr();
    let id = unsafe { f(&p, sprite.as_ptr(), sprite.len(), label.as_ptr(), label.len(), route) };
    (id != 0).then_some(id)
}

/// Removes a [`blip`] (and its GPS route).
pub fn blip_remove(id: i32) -> bool {
    core_fn!("visf_addon_blip_remove_v1", extern "C" fn(i32) -> bool).is_some_and(|f| f(id))
}

const START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE: u64 = 0x5CE1_AA79_C886_F927;
const GET_SHAPE_TEST_RESULT: u64 = 0xAEF7_04E2_1217_5383;
const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;

/// A ray from `from` to `to` against the world, vehicles and objects, skipping `ignore` (an
/// entity ref, `[0, 0]` = none): where it struck and the surface normal there.
pub fn ray(from: Vec3, to: Vec3, ignore: [u64; 2]) -> Option<(Vec3, Vec3)> {
    #[repr(C, align(16))]
    #[derive(Default)]
    struct C16([u32; 4]);
    // SAFETY: NativeDB signatures (the probe: from, to, flags, ignore, options; the result: out pointers).
    let test = unsafe { native(START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE, &Cells::new().vec3(from).vec3(to).int(1 | 16 | 256).entity(ignore).int(7)) }?.int();
    let (mut hit, mut end, mut normal, mut ent) = (C16::default(), C16::default(), C16::default(), C16::default());
    unsafe {
        native(
            GET_SHAPE_TEST_RESULT,
            &Cells::new().int(i64::from(test)).ptr(&raw mut hit).ptr(&raw mut end).ptr(&raw mut normal).ptr(&raw mut ent).bool(false),
        )
    }?;
    let v = |c: &C16| Vec3::new(f32::from_bits(c.0[0]), f32::from_bits(c.0[1]), f32::from_bits(c.0[2]));
    (hit.0[0] != 0).then(|| (v(&end), v(&normal)))
}

/// The ground under `at` (a ray from 1 m above to `depth` m below), or `None`.
pub fn ground_below(at: Vec3, depth: f32) -> Option<Vec3> {
    ray(Vec3::new(at.x, at.y, at.z + 1.0), Vec3::new(at.x, at.y, at.z - depth), [0, 0]).map(|(p, _)| p)
}

/// The entity `r` still exists (a taken pickup does not). An older core: assumed yes.
pub fn entity_exists(r: [u64; 2]) -> bool {
    // SAFETY: DOES_ENTITY_EXIST takes one entity.
    unsafe { native(DOES_ENTITY_EXIST, &Cells::new().entity(r)) }.is_none_or(|x| x.bool())
}
