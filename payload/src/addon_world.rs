// KINOS: world services for the split-out mods (`witness.dll`, ...), see
// `intimacy/src/addon_api.rs`. Included by `payload/src/lib.rs` (Windows) and
// `pengvin/src/sdk_more.rs` (Linux), so both cores export the same table.
// Vectors are `[f32; 3]` (x, y, z). Every call must come from a `bbc_sdk_script_frame_v1`
// callback; off it each answers 0 / false. `bbc_sdk_config_dir_v1` works anywhere.

fn addon_vec(p: *const [f32; 3]) -> Option<intimacy::math::Vec3> {
    (!p.is_null()).then(|| {
        let v = unsafe { *p };
        intimacy::math::Vec3::new(v[0], v[1], v[2])
    })
}

unsafe fn addon_put(out: *mut [f32; 3], v: Option<intimacy::math::Vec3>) -> bool {
    match v {
        Some(v) if !out.is_null() => {
            unsafe { *out = [v.x, v.y, v.z] };
            true
        }
        _ => false,
    }
}

/// The folder that holds `mods.ini` (the mods' own `.ini` files go beside it), UTF-8, written to
/// `buf`. Returns its length; a result over `cap` is a size query (nothing written).
///
/// # Safety
/// `buf` is null or writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bbc_sdk_config_dir_v1(buf: *mut u8, cap: usize) -> usize {
    let Some(dir) = bbc_mods::switches::resolved_ini_path().and_then(|p| p.parent().map(|d| d.to_path_buf())) else {
        return 0;
    };
    let s = dir.to_string_lossy();
    if !buf.is_null() && s.len() <= cap {
        unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), buf, s.len()) };
    }
    s.len()
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_player_v1() -> usize {
    intimacy::addon_api::player()
}

/// `intimacy::addon_api::flag` bits; 0 = not a live ped.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_ped_flags_v1(ped: usize) -> u32 {
    intimacy::addon_api::ped_flags(ped)
}

/// # Safety
/// `center` readable; `out` null or writable for `cap` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_peds_near_v1(center: *const [f32; 3], radius: f32, out: *mut usize, cap: usize) -> usize {
    let Some(c) = addon_vec(center) else { return 0 };
    if out.is_null() {
        return 0;
    }
    intimacy::addon_api::peds_near(c, radius, unsafe { std::slice::from_raw_parts_mut(out, cap) })
}

/// # Safety
/// `out` null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_entity_pos_v1(ent: usize, out: *mut [f32; 3]) -> bool {
    unsafe { addon_put(out, intimacy::addon_api::entity_pos(ent)) }
}

/// # Safety
/// `out` null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_entity_forward_v1(ent: usize, out: *mut [f32; 3]) -> bool {
    unsafe { addon_put(out, intimacy::addon_api::entity_forward(ent)) }
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_entity_handle_v1(ent: usize) -> u32 {
    intimacy::addon_api::entity_handle(ent)
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_world_busy_v1() -> bool {
    intimacy::addon_api::world_busy()
}

/// # Safety
/// `a` and `b` readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_line_clear_v1(a: *const [f32; 3], b: *const [f32; 3]) -> bool {
    match (addon_vec(a), addon_vec(b)) {
        (Some(a), Some(b)) => intimacy::addon_api::line_clear(a, b),
        _ => false,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_task_face_v1(ped: usize, target: usize, ms: i32) -> bool {
    intimacy::addon_api::task_face(ped, target, ms)
}

/// # Safety
/// `to` readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_task_walk_to_v1(ped: usize, to: *const [f32; 3], speed: f32, timeout_ms: i32) -> bool {
    addon_vec(to).is_some_and(|t| intimacy::addon_api::task_walk_to(ped, t, speed, timeout_ms))
}

/// A NUL-terminated UTF-8 string from an add-on.
unsafe fn addon_cstr<'a>(p: *const std::ffi::c_char) -> Option<&'a str> {
    (!p.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(p) }.to_str().ok()).flatten()
}

/// The scene playing now (`intimacy::addon_api::scene_kind`; 0 = none): its centre to `center`,
/// its two actors to `actors`.
///
/// # Safety
/// `center` null or writable; `actors` null or writable for 2 entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_scene_v1(center: *mut [f32; 3], actors: *mut [usize; 2]) -> u32 {
    let (kind, c, a) = intimacy::addon_api::scene();
    if kind != 0 {
        unsafe { addon_put(center, Some(c)) };
        if !actors.is_null() {
            unsafe { *actors = a };
        }
    }
    kind
}

/// Takes a free ped for this add-on (`on`) or lets it go; VISF's own features then leave it alone.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_claim_ped_v1(ped: usize, on: bool) -> bool {
    intimacy::addon_api::claim(ped, on)
}

/// A claimed ped stops and ignores the world (`on`), or gets its own life back.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_hold_ped_v1(ped: usize, on: bool) -> bool {
    intimacy::addon_api::hold(ped, on)
}

/// # Safety
/// `to` readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_task_go_to_v1(ped: usize, to: *const [f32; 3], speed: f32, timeout_ms: i32, radius: f32) -> bool {
    addon_vec(to).is_some_and(|t| intimacy::addon_api::task_go_to(ped, t, speed, timeout_ms, radius))
}

/// 1 = playing, 0 = loading (call again), -1 = no such clip or refused.
///
/// # Safety
/// `dict` and `clip` NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_play_anim_v1(
    ped: usize,
    dict: *const std::ffi::c_char,
    clip: *const std::ffi::c_char,
    flags: u64,
    blend_in: f32,
    blend_out: f32,
) -> i32 {
    match unsafe { (addon_cstr(dict), addon_cstr(clip)) } {
        (Some(d), Some(c)) => intimacy::addon_api::play_anim(ped, d, c, flags, blend_in, blend_out),
        _ => -1,
    }
}

/// # Safety
/// `dict` and `clip` NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_stop_anim_v1(
    ped: usize,
    dict: *const std::ffi::c_char,
    clip: *const std::ffi::c_char,
    blend_out: f32,
) -> bool {
    match unsafe { (addon_cstr(dict), addon_cstr(clip)) } {
        (Some(d), Some(c)) => intimacy::addon_api::stop_anim(ped, d, c, blend_out),
        _ => false,
    }
}

// ---- Cash services (`cash_menu.dll`); script frame only. --------------------------------------

/// The player's wallet in dollars, or -1.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_player_cash_v1() -> i64 {
    intimacy::addon_api::player_cash()
}

/// Takes up to `usd` from the player's wallet: the dollars taken, or -1.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_player_cash_take_v1(usd: u32) -> i64 {
    intimacy::addon_api::player_cash_take(usd)
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_player_cash_add_v1(usd: u32) -> bool {
    intimacy::addon_api::player_cash_add(usd)
}

/// `ped`'s own game cash inventory, or 0 when the game keeps none for them.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_ped_wallet_v1(ped: usize) -> usize {
    intimacy::addon_api::ped_wallet(ped)
}

/// The dollars in inventory `inv`, or -1.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_wallet_cash_v1(inv: usize) -> i64 {
    intimacy::addon_api::wallet_cash(inv)
}

/// Adds (`usd > 0`) or takes (`usd < 0`) cash in `inv`; the balance before and after to `out`.
///
/// # Safety
/// `out` null or writable for 2 entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_wallet_change_v1(inv: usize, usd: i64, out: *mut [i64; 2]) -> bool {
    match intimacy::addon_api::wallet_change(inv, usd) {
        Some((before, after)) => {
            if !out.is_null() {
                unsafe { *out = [before, after] };
            }
            true
        }
        None => false,
    }
}

/// Jason and Lucia's relationship score to `out`, when the game has one.
///
/// # Safety
/// `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_relationship_v1(out: *mut i32) -> bool {
    match intimacy::addon_api::relationship() {
        Some(r) if !out.is_null() => {
            unsafe { *out = r };
            true
        }
        _ => false,
    }
}

/// The other protagonist as a live ped in the world, or 0.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_partner_protag_v1() -> usize {
    intimacy::addon_api::partner_protag()
}

/// Shows `text` (UTF-8, NUL-terminated) as the bottom-centre objective line for `ms`; null clears it.
///
/// # Safety
/// `text` null or NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_objective_text_v1(text: *const std::ffi::c_char, ms: u32) -> bool {
    if text.is_null() {
        return intimacy::addon_api::objective_text(None, ms);
    }
    match unsafe { addon_cstr(text) } {
        Some(t) => intimacy::addon_api::objective_text(Some(t), ms),
        None => false,
    }
}

/// The display label of bind `name` in `intimacy-keys.ini` (`pad_cash_give` -> `RT`), UTF-8, to
/// `buf`. Returns its length (over `cap` = size query, nothing written); 0 = unknown name. Any thread.
///
/// # Safety
/// `name` NUL-terminated; `buf` null or writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_bind_label_v1(name: *const std::ffi::c_char, buf: *mut u8, cap: usize) -> usize {
    let Some(label) = unsafe { addon_cstr(name) }.and_then(intimacy::addon_api::bind_label) else { return 0 };
    if !buf.is_null() && label.len() <= cap {
        unsafe { std::ptr::copy_nonoverlapping(label.as_ptr(), buf, label.len()) };
    }
    label.len()
}

// ---- Add-on menu input (`intimacy/src/addon_menu.rs`); any thread. -----------------------------

/// The menu binds held now and pressed since the last call (`addon_menu::bit`) to `out`.
///
/// # Safety
/// `out` writable for 2 entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_menu_input_v1(out: *mut [u32; 2]) -> bool {
    if out.is_null() {
        return false;
    }
    let (held, pressed) = intimacy::addon_api::menu_input();
    unsafe { *out = [held, pressed] };
    true
}

/// Nothing else owns the screen or the menu's buttons now.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_menu_free_v1() -> bool {
    intimacy::addon_api::menu_free()
}

/// The add-on's menu is open (call every frame while it is) or closed.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_menu_capture_v1(on: bool) {
    intimacy::addon_api::menu_capture(on);
}

// ---- Lucia Shift (`lucia_shift.dll`); script frame only. ---------------------------------------

/// The game clock in ms (stops while paused; wraps at `u32::MAX`) to `out`.
///
/// # Safety
/// `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_game_ms_v1(out: *mut u32) -> bool {
    match intimacy::addon_api::game_ms() {
        Some(ms) if !out.is_null() => {
            unsafe { *out = ms };
            true
        }
        _ => false,
    }
}

/// The strip club `pos` is inside (index for `visf_addon_club_name_v1`), or -1.
///
/// # Safety
/// `pos` readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_club_at_v1(pos: *const [f32; 3]) -> i32 {
    addon_vec(pos).and_then(intimacy::addon_api::club_at).map_or(-1, |i| i as i32)
}

/// The name of club `idx` (UTF-8) to `buf`; its length (over `cap` = size query), 0 = no such club.
/// Any thread.
///
/// # Safety
/// `buf` null or writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_club_name_v1(idx: u32, buf: *mut u8, cap: usize) -> usize {
    let Some(name) = intimacy::addon_api::club_name(idx as usize) else { return 0 };
    if !buf.is_null() && name.len() <= cap {
        unsafe { std::ptr::copy_nonoverlapping(name.as_ptr(), buf, name.len()) };
    }
    name.len()
}

/// Hides a claimed ped (invisible, frozen, no collision) or shows it again.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_hide_ped_v1(ped: usize, hide: bool) -> bool {
    intimacy::addon_api::hide_ped(ped, hide)
}

/// Puts a claimed ped at `pos` facing `yaw_rad`.
///
/// # Safety
/// `pos` readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_set_ped_pos_v1(ped: usize, pos: *const [f32; 3], yaw_rad: f32) -> bool {
    addon_vec(pos).is_some_and(|p| intimacy::addon_api::set_ped_pos(ped, p, yaw_rad))
}

/// 1 = `ped` is in the player's group, 0 = not, -1 = unknown.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_in_player_group_v1(ped: usize) -> i32 {
    intimacy::addon_api::in_player_group(ped)
}

/// A claimed ped joins (`join`) or leaves the player's group.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_set_player_group_v1(ped: usize, join: bool) -> bool {
    intimacy::addon_api::set_player_group(ped, join)
}

/// A claimed ped becomes the player's companion the way a flirt pickup does (`on`), or stops being
/// one. True = in the group now (on) / out of it (off). (Ransom, `ransom.dll`.)
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_companion_v1(ped: usize, on: bool) -> bool {
    intimacy::addon_api::companion(ped, on)
}

/// No NPC Sex and no Sex Crowd while this is refreshed with `on` (lapses after 2 s without).
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_quiet_npc_scenes_v1(on: bool) {
    intimacy::addon_api::quiet_npc_scenes(on);
}

/// [`visf_addon_quiet_npc_scenes_v1`] holds now.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_npc_scenes_quiet_v1() -> bool {
    intimacy::addon_api::npc_scenes_quiet()
}

/// Raises the player's wanted level to at least `level`: the level now, or -1.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_wanted_at_least_v1(level: u32) -> i32 {
    intimacy::addon_api::wanted_at_least(level)
}

/// The add-on row's `[X]` (beside an add-on's `[Y]`): `label` null = take it down. True = it is
/// ours and up. (Ransom's Take Ransom.)
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_x_prompt_v1(label: *const u8, len: usize) -> bool {
    intimacy::addon_api::x_prompt(addon_str(label, len))
}

/// Our `[X]` prompt was pressed this frame.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_x_pressed_v1() -> bool {
    intimacy::addon_api::x_pressed()
}

/// `ransom_release` / `pad_ransom_release` (intimacy-keys.ini) was pressed since the last call.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_ransom_release_v1() -> bool {
    intimacy::addon_menu::take_ransom_bind(0)
}

/// Ransom's bind `which` (0 = release, 1 = save a drop spot) was pressed since the last call.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_ransom_bind_v1(which: u32) -> bool {
    intimacy::addon_menu::take_ransom_bind(which as usize)
}

/// An objective blip at `pos` named `label` (`sprite` empty = the default), with the GPS route if
/// `route`: its id, or 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_blip_v1(pos: *const [f32; 3], sprite: *const u8, sprite_len: usize, label: *const u8, label_len: usize, route: bool) -> i32 {
    let Some(v) = addon_vec(pos) else { return 0 };
    intimacy::addon_api::blip(v, addon_str(sprite, sprite_len).unwrap_or(""), addon_str(label, label_len).unwrap_or(""), route)
}

/// Removes a blip [`visf_addon_blip_v1`] made (and its GPS route).
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_blip_remove_v1(id: i32) -> bool {
    intimacy::addon_api::blip_remove(id)
}

/// Puts a claimed ped's own outfit back on.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_restore_outfit_v1(ped: usize) -> bool {
    intimacy::addon_api::restore_outfit(ped)
}

/// Starts Lucia's stage show in shift mode (claimed `lucia`, club `venue`, Jason in it):
/// 1 started, 0 not yet, -1 refused.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_stage_start_v1(lucia: usize, venue: u32) -> i32 {
    intimacy::addon_api::stage_start(lucia, venue as usize)
}

/// What Lucia is busy with: 0 free, 1 Jason's stage show, 2 a Lucia Shift.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_lucia_busy_v1() -> i32 {
    intimacy::addon_api::lucia_busy()
}

/// Marks a Lucia Shift on (`on`) or over (not while Jason's stage show runs); returns what she
/// was busy with before.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_lucia_shift_busy_v1(on: bool) -> i32 {
    intimacy::addon_api::shift_busy(on)
}

/// A shift stage show is on.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_stage_on_v1() -> bool {
    intimacy::addon_api::stage_on()
}

/// Asks for the stand-in Lucia at `pos` facing `yaw_rad` (call each frame until she is there): her
/// ped, 0 = still loading, -1 = failed or not allowed now (ask again later).
///
/// # Safety
/// `pos` readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_standin_request_v1(pos: *const [f32; 3], yaw_rad: f32) -> i64 {
    addon_vec(pos).map_or(-1, |p| intimacy::addon_api::standin_request(p, yaw_rad))
}

/// Deletes the stand-in Lucia (stops loading one).
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_standin_release_v1() {
    intimacy::addon_api::standin_release();
}

/// Ends the shift stage show now.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_stage_stop_v1() {
    intimacy::addon_api::stage_stop();
}

/// Tip dollars from the shift show since the last call.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_stage_tips_v1() -> u32 {
    intimacy::addon_api::stage_tips()
}

/// Why the last shift show ended (0 none yet, 1 Jason left the club, 2 Jason stopped her,
/// 3 other); reading clears it.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_stage_end_reason_v1() -> u32 {
    intimacy::addon_api::stage_end_reason()
}

// ---- An add-on's phone app (a home screen tile and the classifieds screens); any thread. ------

/// One row for [`visf_addon_app_row_v1`]. Texts are UTF-8 (`ptr` null = empty).
#[repr(C)]
pub struct VisfAppRowV1 {
    pub title: *const u8,
    pub title_len: usize,
    pub sub: *const u8,
    pub sub_len: usize,
    /// The text of the row's article page.
    pub body: *const u8,
    pub body_len: usize,
    /// The article page's prompt (empty = none).
    pub prompt: *const u8,
    pub prompt_len: usize,
    /// A `ttdb_ui` tiled texture id.
    pub image: u64,
    /// The page the row opens, or `u32::MAX` = its own article page.
    pub target: u32,
}

/// Declares the app (once, before the phone is first opened): tile id, tile icon (a `ttdb_ui`
/// tiled texture id), name, and `pages` row counts at `counts` (1..=4 pages, 40 rows in all).
///
/// # Safety
/// `name` readable for `name_len` bytes, `counts` for `pages`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_app_define_v1(
    app_id: u32,
    icon: u64,
    name: *const u8,
    name_len: usize,
    counts: *const u8,
    pages: usize,
) -> bool {
    let Some(name) = addon_str(name, name_len) else { return false };
    if counts.is_null() || pages == 0 || pages > 16 {
        return false;
    }
    let counts = unsafe { std::slice::from_raw_parts(counts, pages) };
    intimacy::addon_api::app_define(app_id, icon, name, counts)
}

/// Page `page`'s heading and back path text.
///
/// # Safety
/// Each text readable for its length (or null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_app_page_v1(
    page: u32,
    heading: *const u8,
    heading_len: usize,
    crumb: *const u8,
    crumb_len: usize,
) -> bool {
    let h = addon_str(heading, heading_len).unwrap_or("");
    let c = addon_str(crumb, crumb_len).unwrap_or("");
    intimacy::addon_api::app_page(page as usize, h, c)
}

/// Row `row` of page `page`.
///
/// # Safety
/// `r` readable; each of its texts readable for its length (or null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_app_row_v1(page: u32, row: u32, r: *const VisfAppRowV1) -> bool {
    let Some(r) = (unsafe { r.as_ref() }) else { return false };
    let s = |p, n| addon_str(p, n).unwrap_or("");
    intimacy::addon_api::app_row(
        page as usize,
        row as usize,
        s(r.title, r.title_len),
        s(r.sub, r.sub_len),
        s(r.body, r.body_len),
        s(r.prompt, r.prompt_len),
        r.image,
        r.target,
    )
}

/// Shows (`visible`) or hides the tile; `home` = the page the app opens on.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_app_show_v1(visible: bool, home: u32) {
    intimacy::addon_api::app_show(visible, home as usize);
}

/// The next app event to `out`: `[kind, page, row]` (1 = row picked, 2 = prompt accepted, the
/// app has left). `false` = none.
///
/// # Safety
/// `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_app_poll_v1(out: *mut [u32; 3]) -> bool {
    match intimacy::addon_api::app_poll() {
        Some(e) if !out.is_null() => {
            unsafe { *out = e };
            true
        }
        _ => false,
    }
}

/// The folder that holds `intimacy-keys.ini` (and `intimacy-purses.ini`), UTF-8, to `buf`.
/// Returns its length (over `cap` = size query, nothing written). Any thread.
///
/// # Safety
/// `buf` null or writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_keys_dir_v1(buf: *mut u8, cap: usize) -> usize {
    let Some(dir) = intimacy::addon_api::keys_dir() else {
        return 0;
    };
    let s = dir.to_string_lossy();
    if !buf.is_null() && s.len() <= cap {
        unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), buf, s.len()) };
    }
    s.len()
}

// ---- Natives by hash (Home Invasions and later add-ons). Script frame only. -----------------

/// Calls the script native `hash` with `argc` 8-byte cells from `args`; up to `ret_cells` of its
/// return cells go to `ret`. False: an unknown hash, too many args (48), or off the script frame.
/// Cells: see `intimacy/src/natives.rs` (an entity is its two-cell ref from
/// `visf_addon_entity_ref_v1`, a Vector3 is x,y packed in one cell and z in the next).
///
/// # Safety
/// `args` readable for `argc` cells (or null with 0); `ret` null or writable for `ret_cells`. The
/// cells must be what that native takes: wrong ones can crash the game.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_native_v1(hash: u64, args: *const u64, argc: u32, ret: *mut u64, ret_cells: u32) -> bool {
    let args: &[u64] = if argc == 0 || args.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(args, argc as usize) } };
    let mut out = [0u64; intimacy::natives::RET_CELLS];
    if !unsafe { intimacy::addon_api::native(hash, args, &mut out) } {
        return false;
    }
    if !ret.is_null() {
        let n = (ret_cells as usize).min(out.len());
        unsafe { std::ptr::copy_nonoverlapping(out.as_ptr(), ret, n) };
    }
    true
}

/// The title has a native with this hash (reads the table if it was not yet). Any thread.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_native_exists_v1(hash: u64) -> bool {
    intimacy::natives::exists(hash)
}

/// How many natives are known by hash (0 until the table is read). Any thread.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_native_count_v1() -> u32 {
    intimacy::natives::count() as u32
}

/// Writes the 16-byte entity ref natives take of a live ped, vehicle or object to `out`.
///
/// # Safety
/// `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_entity_ref_v1(ent: usize, out: *mut [u64; 2]) -> bool {
    match intimacy::addon_api::entity_ref(ent) {
        Some(r) if !out.is_null() => {
            unsafe { *out = r.0 };
            true
        }
        _ => false,
    }
}

// ---- Props made by ticket (`intimacy/src/spawn.rs`). Script frame only. --------------------------

/// Starts making the prop `model_key` (the low 64 bits of MurmurHash3 x64 128 of its lowercase name) at x, y, z. A ticket
/// for `visf_addon_spawn_poll_v1`, 0 if refused (the log says why).
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_object_spawn_v1(model_key: u64, x: f32, y: f32, z: f32) -> u32 {
    intimacy::addon_api::object_spawn(model_key, intimacy::math::Vec3 { x, y, z })
}

/// 0 still coming, 1 there (its entity ref to `out`), -1 it failed or no such ticket. A final answer comes once.
///
/// # Safety
/// `out` null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_spawn_poll_v1(ticket: u32, out: *mut [u64; 2]) -> i32 {
    let mut r = [0u64; 2];
    let v = intimacy::addon_api::spawn_poll(ticket, &mut r);
    if v == 1 && !out.is_null() {
        unsafe { *out = r };
    }
    v
}

/// Not waited for any more: a prop that still comes is deleted.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_spawn_forget_v1(ticket: u32) {
    intimacy::addon_api::spawn_forget(ticket)
}

/// Deletes an entity by its 16-byte ref (made no longer a script's first).
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_entity_delete_v1(a: u64, b: u64) -> bool {
    intimacy::addon_api::entity_delete([a, b])
}
