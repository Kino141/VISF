//! Services for the fork's add-on DLLs (`mods\ragdoll.dll`, later others), exported from
//! `bbc_mods.dll` as `visf_addon_*_v1` (`payload/src/lib.rs`): "which person is LT on", one `[Y]`
//! prompt on VISF's escort row that gives way to every VISF feature, its press, an entity ref and a
//! toast. Every call but [`lt_held`] / [`toast`] must come from a `bbc_sdk_script_frame_v1`
//! callback (script thread, natives lock held); off it they do nothing.
//! (Kino141 fork addition.)

use crate::math::Vec3;
use crate::rva::{self, EntityRef16};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// An add-on's prompt not refreshed for this long is taken down (the DLL stopped calling).
const STALE_MS: u64 = 500;

/// The add-on row (VISF's escort row, `[Y]` + `[X]`) was last written by us: while it is, no VISF
/// feature has it.
static OWNS: AtomicBool = AtomicBool::new(false);
/// What each add-on wants on the row: `[Y]` (Ragdoll's Knock Down) and `[X]` (Ransom's Take
/// Ransom), each with its last refresh.
static ROW: Mutex<AddonRow> = Mutex::new(AddonRow { want: [None, None], call_ms: [0, 0], shown: [None, None] });

struct AddonRow {
    want: [Option<String>; 2],
    call_ms: [u64; 2],
    /// What we last wrote (to see whether the row is still just ours).
    shown: [Option<String>; 2],
}

/// Why the add-on prompt is not shown ("" = shown or not asked).
static WHY: Mutex<&'static str> = Mutex::new("");

fn on_frame() -> bool {
    bbc_mods::frame::on_script_thread()
}

fn set_why(why: &'static str) {
    if let Ok(mut w) = WHY.lock() {
        *w = why;
    }
}

/// Copies the reason the prompt is down into `buf`; returns its length.
pub fn why_not(buf: &mut [u8]) -> usize {
    let why = WHY.lock().map(|w| *w).unwrap_or("");
    let n = why.len().min(buf.len());
    buf[..n].copy_from_slice(&why.as_bytes()[..n]);
    n
}

/// LT (or the PC aim key) is held. Any thread.
pub fn lt_held() -> bool {
    crate::look_target::held()
}

fn usable(ped: usize) -> bool {
    rva::is_ped_live(ped) && !rva::is_ped_dead_or_dying(ped) && rva::ped_current_vehicle(ped).is_none()
}

/// Why an add-on prompt may not show now ("" = it may): every VISF feature comes first.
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

fn player_pos() -> Option<(usize, Vec3)> {
    let p = rva::local_player_ped().filter(|&p| !rva::is_ped_dead_or_dying(p))?;
    Some((p, rva::entity_world_pos(p)?))
}

/// The person LT is on within `reach_m` (nearest of those the camera points at), or 0. The other
/// lead is skipped while *Jason & Lucia Prompts* is on (their `[Y]` prompts are his).
pub fn lt_ped(reach_m: f32) -> usize {
    if !on_frame() || !lt_held() {
        return 0;
    }
    let Some((player, ppos)) = player_pos() else { return 0 };
    let skip_lead = crate::bootycall::partner_prompts_enabled();
    let mut best: Option<(usize, f32)> = None;
    rva::for_each_live_ped(player, |ped, pos, _| {
        let d = pos.dist(ppos);
        if d <= reach_m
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

/// Shows `label` on the `[Y]` escort row (`None` takes it down). `true` = it is ours and up.
/// Gives way to every VISF feature. Shares the row with [`x_prompt`] (each add-on its own slot).
pub fn y_prompt(label: Option<&str>) -> bool {
    row_prompt(0, label)
}

/// Our `[Y]` prompt was pressed this frame.
pub fn y_pressed() -> bool {
    row_pressed(0)
}

/// The same on the row's `[X]` (Ransom's Take Ransom), beside an add-on's `[Y]`.
pub fn x_prompt(label: Option<&str>) -> bool {
    row_prompt(1, label)
}

/// Our `[X]` prompt was pressed this frame.
pub fn x_pressed() -> bool {
    row_pressed(1)
}

fn row_prompt(slot: usize, label: Option<&str>) -> bool {
    if !on_frame() {
        return false;
    }
    let Ok(mut row) = ROW.lock() else { return false };
    row.call_ms[slot] = crate::now_ms();
    let Some(label) = label else {
        row.want[slot] = None;
        set_why("");
        apply_row(&mut row);
        return false;
    };
    let why = match player_pos() {
        None => "no player",
        Some((player, ppos)) => gate(player, ppos),
    };
    if !why.is_empty() {
        // A VISF feature comes first: take the whole add-on row down (only if it still shows just
        // ours, so theirs is never wiped).
        row.want = [None, None];
        drop_row(&mut row);
        set_why(why);
        return false;
    }
    if !OWNS.load(Ordering::Acquire) && crate::prompt::has_escort_prompts() {
        row.want[slot] = None;
        set_why("another prompt has the Y row");
        return false;
    }
    row.want[slot] = Some(label.to_owned());
    set_why("");
    apply_row(&mut row)
}

fn row_pressed(slot: usize) -> bool {
    on_frame()
        && OWNS.load(Ordering::Acquire)
        && ROW.lock().is_ok_and(|r| r.shown[slot].is_some())
        && crate::prompt::poll_escort_slot(slot)
}

/// Writes what the add-ons want to the row (only when it changed). `true` = it is ours and up.
fn apply_row(row: &mut AddonRow) -> bool {
    if row.want.iter().all(Option::is_none) {
        drop_row(row);
        return false;
    }
    if OWNS.load(Ordering::Acquire) && row.shown == row.want {
        return true;
    }
    if !crate::prompt::set_escort_prompts(row.want[0].as_deref(), row.want[1].as_deref(), None) {
        return false;
    }
    for i in 0..2 {
        if row.want[i].is_some() && row.shown[i].is_none() {
            crate::prompt::reset_escort_latch(i);
        }
    }
    row.shown = row.want.clone();
    OWNS.store(true, Ordering::Release);
    true
}

/// Takes the add-on row down if it still shows just what we wrote.
fn drop_row(row: &mut AddonRow) {
    if OWNS.swap(false, Ordering::AcqRel)
        && crate::prompt::escort_row_shows(row.shown[0].as_deref(), row.shown[1].as_deref())
    {
        let _ = crate::prompt::set_escort_prompts(None, None, None);
    }
    row.shown = [None, None];
}

/// The 16-byte entity ref natives take (BBCVIHook's mode 0, as `ambient/guard.rs`), if `ped` is a
/// live ped.
pub fn ped_ref(ped: usize) -> Option<EntityRef16> {
    if !on_frame() || !rva::is_ped_live(ped) {
        return None;
    }
    let convert: unsafe extern "win64" fn(usize, *mut EntityRef16, u32) = unsafe { std::mem::transmute(rva::base() + rva::RVA_ENTITY_TO_REF16) };
    let mut id = EntityRef16::default();
    unsafe { convert(ped, &mut id, 0) };
    (id.0[0] != 0 || id.0[1] != 0).then_some(id)
}

/// The 16-byte entity ref natives take, of any live ped, vehicle or object (mode 0, as [`ped_ref`]).
pub fn entity_ref(ent: usize) -> Option<EntityRef16> {
    if !on_frame() || !(rva::is_ped_live(ent) || rva::is_vehicle_live(ent) || rva::is_object_live(ent)) {
        return None;
    }
    let convert: unsafe extern "win64" fn(usize, *mut EntityRef16, u32) = unsafe { std::mem::transmute(rva::base() + rva::RVA_ENTITY_TO_REF16) };
    let mut id = EntityRef16::default();
    unsafe { convert(ent, &mut id, 0) };
    (id.0[0] != 0 || id.0[1] != 0).then_some(id)
}

/// Calls the script native `hash` with `args` (8-byte cells); its return cells go to `ret`. False:
/// an unknown hash, too many args, or off the script frame. See `natives.rs` for the cells.
///
/// # Safety
/// The args must be what that native takes.
pub unsafe fn native(hash: u64, args: &[u64], ret: &mut [u64; crate::natives::RET_CELLS]) -> bool {
    on_frame() && unsafe { crate::natives::call(hash, args, ret) }
}

/// Starts making a prop (the game's 64-bit model key) at `pos`: a ticket for [`spawn_poll`], 0 if refused (the log says why).
pub fn object_spawn(model_key: u64, pos: Vec3) -> u32 {
    if !on_frame() {
        return 0;
    }
    // SAFETY: on the script frame, under the natives lock of the frame bus.
    match unsafe { crate::spawn::spawn_object(model_key, pos) } {
        Ok(t) => t,
        Err(why) => {
            tracing::info!("add-on spawn of {model_key:#018x} refused: {why}");
            0
        }
    }
}

/// 0 pending, 1 done (the entity ref in `out`), -1 failed or unknown.
pub fn spawn_poll(ticket: u32, out: &mut [u64; 2]) -> i32 {
    match crate::spawn::poll(ticket) {
        crate::spawn::Outcome::Pending => 0,
        crate::spawn::Outcome::Done(r) => {
            *out = r;
            1
        }
        crate::spawn::Outcome::Failed(_) => -1,
    }
}

pub fn spawn_forget(ticket: u32) {
    crate::spawn::forget(ticket);
}

/// Deletes an entity by its ref (made no longer the script's first). Script frame.
pub fn entity_delete(r: [u64; 2]) -> bool {
    if !on_frame() {
        return false;
    }
    // SAFETY: script frame.
    unsafe { crate::spawn::delete(r) };
    true
}

/// A VISF toast. Any thread.
pub fn toast(title: &str, body: &str, secs: f32) {
    crate::undress::request_toast(title, body, secs);
}

/// An add-on's prompt is up but its DLL stopped refreshing it.
pub(crate) fn has_script_work() -> bool {
    let now = crate::now_ms();
    OWNS.load(Ordering::Acquire)
        && ROW.try_lock().is_ok_and(|r| (0..2).any(|i| r.want[i].is_some() && now.saturating_sub(r.call_ms[i]) > STALE_MS))
}

/// Takes a stale add-on prompt down.
///
/// # Safety
/// Script thread, with the natives lock held (`undress::fork_pump`).
pub(crate) unsafe fn pump_script_thread_locked(now: u64) {
    if !has_script_work() {
        return;
    }
    let Ok(mut row) = ROW.lock() else { return };
    for i in 0..2 {
        if row.want[i].is_some() && now.saturating_sub(row.call_ms[i]) > STALE_MS {
            tracing::info!("intimacy[addon]: an add-on's prompt went stale; taken down");
            row.want[i] = None;
        }
    }
    apply_row(&mut row);
}

// ---------------------------------------------------------------------------------------------
// World services for the split-out mods (`witness.dll`, later others). Same rule as above: call
// from a `bbc_sdk_script_frame_v1` callback; off it each answers "nothing" (0 / false).

/// [`ped_flags`] bits.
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
    /// Nude by VISF's check (`undress::is_ped_nude`).
    pub const NUDE: u32 = 1 << 9;
    /// An ordinary NPC on foot that no VISF feature owns (`witness::can_be_tasked`).
    pub const FREE: u32 = 1 << 10;
    /// [`FREE`], but VISF may still hold her clothes (`witness::can_be_tasked_any_outfit`).
    pub const FREE_ANY_OUTFIT: u32 = 1 << 11;
    /// The stand-in Lucia an add-on had spawned ([`standin_request`]), not the game's own.
    pub const STAND_IN: u32 = 1 << 12;
}

/// The local player's ped, or 0.
pub fn player() -> usize {
    if !on_frame() {
        return 0;
    }
    rva::local_player_ped().unwrap_or(0)
}

/// What VISF knows about `ped` ([`flag`] bits; 0 = not a live ped).
pub fn ped_flags(ped: usize) -> u32 {
    if !on_frame() || ped == 0 || !rva::is_ped_live(ped) {
        return 0;
    }
    let mut f = flag::LIVE;
    let mut set = |on: bool, bit: u32| {
        if on {
            f |= bit;
        }
    };
    set(rva::is_ped_dead_or_dying(ped), flag::DEAD_OR_DYING);
    set(rva::ped_current_vehicle(ped).is_some(), flag::IN_VEHICLE);
    set(rva::local_player_ped() == Some(ped), flag::PLAYER);
    set(rva::is_jason_ped(ped), flag::JASON);
    set(rva::is_lucia_ped(ped), flag::LUCIA);
    set(rva::is_mandy_ped(ped), flag::MANDY);
    set(rva::is_ped_male_human(ped), flag::MALE);
    set(rva::is_ped_female_human(ped), flag::FEMALE);
    set(crate::undress::is_ped_nude(ped), flag::NUDE);
    set(crate::witness::can_be_tasked(ped), flag::FREE);
    set(crate::witness::can_be_tasked_any_outfit(ped), flag::FREE_ANY_OUTFIT);
    set(crate::lucia_standin::is_standin(ped), flag::STAND_IN);
    f
}

/// Live peds within `radius` of `center` (the player too), written to `out`; returns how many.
pub fn peds_near(center: Vec3, radius: f32, out: &mut [usize]) -> usize {
    if !on_frame() {
        return 0;
    }
    let mut n = 0;
    rva::for_each_live_ped(0, |ped, pos, _| {
        if n < out.len() && pos.dist(center) <= radius {
            out[n] = ped;
            n += 1;
        }
    });
    n
}

/// World position of an entity.
pub fn entity_pos(ent: usize) -> Option<Vec3> {
    if !on_frame() {
        return None;
    }
    rva::entity_world_pos(ent)
}

/// Forward vector of an entity.
pub fn entity_forward(ent: usize) -> Option<Vec3> {
    if !on_frame() {
        return None;
    }
    rva::entity_basis_and_pos(ent).map(|(_, f, _, _)| f)
}

/// The game's handle of an entity (0 = none); tells a reused ped slot from the old ped.
pub fn entity_handle(ent: usize) -> u32 {
    if !on_frame() {
        return 0;
    }
    rva::entity_handle(ent).unwrap_or(0)
}

/// Another VISF feature has the player or the crowd now: VISF is off, a scene, Lucia's dance or
/// escort loop, a lap dance or a club shift is running.
pub fn world_busy() -> bool {
    !crate::is_enabled()
        || crate::is_scene_active()
        || crate::escort::is_active_dance_or_solicit_fast()
        || crate::strip_club::is_lap_dancing_fast()
        || crate::strip_club::is_on_shift()
}

/// No map geometry between `a` and `b`.
pub fn line_clear(a: Vec3, b: Vec3) -> bool {
    on_frame() && rva::probe_world_ray(a, b, rva::WORLD_PROBE_FLAGS_MAP).is_none()
}

/// `ped` turns to face `target` for `ms`. Only for a [`flag::FREE`] or [`claim`]ed ped.
pub fn task_face(ped: usize, target: usize, ms: i32) -> bool {
    // SAFETY: on the script frame, which holds the natives lock.
    on_frame() && taskable(ped) && unsafe { rva::task_turn_ped_to_face_entity_locked(ped, target, ms) }
}

/// `ped` walks to `to`. Only for a [`flag::FREE`] or [`claim`]ed ped.
pub fn task_walk_to(ped: usize, to: Vec3, speed: f32, timeout_ms: i32) -> bool {
    on_frame()
        && taskable(ped)
        // SAFETY: on the script frame, which holds the natives lock.
        && unsafe {
            rva::task_follow_nav_mesh_to_coord_locked(ped, to, speed, timeout_ms, 2.0, rva::DEFAULT_NAVMESH_FINAL_HEADING)
        }
}

// ---------------------------------------------------------------------------------------------
// Scene, claimed peds and animations (Sex Crowd, `mods/sex-crowd`).

/// [`scene`] kinds.
pub mod scene_kind {
    pub const NONE: u32 = 0;
    /// The player's own scene.
    pub const PLAYER: u32 = 1;
    /// An NPC pair's scene (`npc_sex.rs` / ambient).
    pub const NPC: u32 = 2;
}

/// The scene playing now: its kind, its centre (between the two actors) and the two actors.
/// [`scene_kind::NONE`] when VISF is off, or a dance, lap dance or club shift has the crowd.
pub fn scene() -> (u32, Vec3, [usize; 2]) {
    let none = (scene_kind::NONE, Vec3::ZERO, [0; 2]);
    if !on_frame()
        || !crate::is_enabled()
        || crate::escort::is_active_dance_or_solicit_fast()
        || crate::strip_club::is_lap_dancing_fast()
        || crate::strip_club::is_on_shift()
    {
        return none;
    }
    let kind = if crate::ambient_scene::is_ambient_scene_active() {
        scene_kind::NPC
    } else if crate::is_scene_active() {
        scene_kind::PLAYER
    } else {
        return none;
    };
    let (Some((a0, p0, _)), Some((a1, p1, _))) =
        (crate::skeleton::actor_world_transform(0), crate::skeleton::actor_world_transform(1))
    else {
        return none;
    };
    let c = Vec3::new((p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5, (p0.z + p1.z) * 0.5);
    if !(c.x.is_finite() && c.y.is_finite() && c.z.is_finite()) {
        return none;
    }
    (kind, c, [a0, a1])
}

/// Peds an add-on has taken (Sex Crowd's watchers): no VISF feature (Witness, NPC Sex, the stage
/// show) tasks them until the add-on lets them go.
static CLAIMS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static ANY_CLAIM: AtomicBool = AtomicBool::new(false);

/// An add-on has `ped` ([`claim`]). Busy lock = yes, to be safe.
pub(crate) fn is_claimed(ped: usize) -> bool {
    ANY_CLAIM.load(Ordering::Acquire) && CLAIMS.try_lock().map(|c| c.contains(&ped)).unwrap_or(true)
}

/// Takes a [`flag::FREE`] ped (`on`) or lets one go. A claimed ped is no longer `FREE`, but the
/// task and anim services below still accept it.
pub fn claim(ped: usize, on: bool) -> bool {
    if !on_frame() || ped == 0 {
        return false;
    }
    let mut c = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
    c.retain(|&p| rva::is_ped_live(p));
    let ok = if on {
        if c.contains(&ped) {
            true
        } else if crate::witness::can_be_tasked(ped) || claimable_protag(ped) {
            c.push(ped);
            true
        } else {
            false
        }
    } else {
        c.retain(|&p| p != ped);
        true
    };
    ANY_CLAIM.store(!c.is_empty(), Ordering::Release);
    ok
}

/// Claims the stand-in Lucia the core just spawned for an add-on.
pub(crate) fn claim_standin(ped: usize) {
    let mut c = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
    if !c.contains(&ped) {
        c.push(ped);
    }
    ANY_CLAIM.store(true, Ordering::Release);
}

/// Lets a ped go (the stand-in, when it is deleted).
pub(crate) fn unclaim(ped: usize) {
    let mut c = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
    c.retain(|&p| p != ped && rva::is_ped_live(p));
    ANY_CLAIM.store(!c.is_empty(), Ordering::Release);
}

/// Asks for the stand-in Lucia at `pos` facing `yaw_rad` (call each frame until she is there):
/// her ped (claimed for the add-on, [`flag::STAND_IN`]), 0 = still loading, -1 = failed (ask
/// again later). Only while the player is Jason and the game has no Lucia of its own loaded.
pub fn standin_request(pos: Vec3, yaw_rad: f32) -> i64 {
    if !on_frame() {
        return 0;
    }
    let jason = rva::local_player_ped().is_some_and(rva::is_jason_ped);
    // The game's own Lucia near `pos` (she can be put on the pole herself). Farther away (driving
    // home, say, where an add-on cannot take her) the stand-in is allowed; the add-on hands over
    // to the real one once it can claim her.
    let own_lucia_near = {
        let mut found = false;
        rva::for_each_live_ped(0, |ped, lpos, _| {
            if !found
                && lpos.dist(pos) <= crate::lucia_standin::OWN_LUCIA_NEAR_M
                && rva::is_lucia_ped(ped)
                && !crate::lucia_standin::is_standin(ped)
                && !rva::is_ped_dead_or_dying(ped)
            {
                found = true;
            }
        });
        found
    };
    if !jason || own_lucia_near {
        return -1;
    }
    // SAFETY: on the script frame, which holds the natives lock.
    unsafe { crate::lucia_standin::request_locked(pos, yaw_rad, crate::now_ms()) }
}

/// Deletes the stand-in Lucia (stops loading one). No-op when there is none.
pub fn standin_release() {
    if on_frame() {
        // SAFETY: on the script frame, which holds the natives lock.
        unsafe { crate::lucia_standin::release_locked() };
    }
}

/// The other protagonist (not the player), live, on foot, with no VISF feature busy with her:
/// an add-on may take her too (`lucia_shift.dll` sends Lucia to work).
fn claimable_protag(ped: usize) -> bool {
    usable(ped)
        && rva::local_player_ped() != Some(ped)
        && (rva::is_lucia_ped(ped) || rva::is_jason_ped(ped))
        && !crate::is_scene_active()
        && !crate::lucia_stage::is_in_crowd(ped)
        && !crate::escort::is_active_dance_or_solicit_fast()
}

/// A ped the task services may move: free, or claimed by an add-on.
fn taskable(ped: usize) -> bool {
    crate::witness::can_be_tasked(ped) || is_claimed(ped)
}

/// A claimed ped stops what it was doing and ignores the world (`on`), or gets its own life back.
pub fn hold(ped: usize, on: bool) -> bool {
    if !on_frame() || !is_claimed(ped) || !rva::is_ped_live(ped) {
        return false;
    }
    // SAFETY: on the script frame, which holds the natives lock; live ped.
    unsafe {
        if on {
            rva::clear_ped_tasks_immediately_real_locked(ped, false);
            rva::set_ped_blocking_non_temp_events_locked(ped, true)
        } else {
            let _ = rva::set_ped_blocking_non_temp_events_locked(ped, false);
            rva::clear_ped_tasks_real_locked(ped)
        }
    }
}

/// `ped` walks (`speed` 1 walk, 2 jog, 3 sprint) to within `radius` of `to`.
pub fn task_go_to(ped: usize, to: Vec3, speed: f32, timeout_ms: i32, radius: f32) -> bool {
    on_frame()
        && taskable(ped)
        // SAFETY: on the script frame, which holds the natives lock.
        && unsafe {
            rva::task_follow_nav_mesh_to_coord_locked(ped, to, speed, timeout_ms, radius, rva::DEFAULT_NAVMESH_FINAL_HEADING)
        }
}

/// Plays `dict`/`clip` on `ped` (looping when `flags` says so), loading the dictionary first.
/// 1 = playing, 0 = still loading (call again next frame), -1 = no such clip or refused.
pub fn play_anim(ped: usize, dict: &str, clip: &str, flags: u64, blend_in: f32, blend_out: f32) -> i32 {
    if !on_frame() || !taskable(ped) {
        return -1;
    }
    let (dh, ch) = (crate::math::joaat32(dict), crate::math::joaat32(clip));
    // SAFETY: on the script frame, which holds the natives lock.
    unsafe {
        if !rva::has_current_script_handler_locked() {
            return 0;
        }
        if !rva::does_anim_dict_exist_locked(dh) {
            return -1;
        }
        if !rva::has_anim_dict_loaded_locked(dh) {
            rva::request_anim_dict_locked(dh);
            return 0;
        }
        if rva::get_anim_clip_locked(dh, ch) == 0 {
            return -1;
        }
        if rva::task_scripted_anim_locked(ped, dh, ch, -1, flags, 0, blend_in, blend_out).is_some() { 1 } else { -1 }
    }
}

/// Stops `dict`/`clip` on `ped`.
pub fn stop_anim(ped: usize, dict: &str, clip: &str, blend_out: f32) -> bool {
    if !on_frame() || !rva::is_ped_live(ped) {
        return false;
    }
    let (dh, ch) = (crate::math::joaat32(dict), crate::math::joaat32(clip));
    // SAFETY: on the script frame, which holds the natives lock; live ped.
    unsafe { rva::stop_anim_task_locked(ped, dh, ch, blend_out) }
}

// ---------------------------------------------------------------------------------------------
// Cash services (`cash_menu.dll`). Script frame only (natives lock held); off it they answer
// "nothing" (-1 / 0 / false / None).

/// The player's wallet in dollars, or -1.
pub fn player_cash() -> i64 {
    if !on_frame() {
        return -1;
    }
    unsafe { rva::snapshot_player_cash_locked() }.map_or(-1, |c| c.sp_96f2.max(0))
}

/// Takes up to `usd` from the player's wallet; the dollars actually taken, or -1.
pub fn player_cash_take(usd: u32) -> i64 {
    if !on_frame() {
        return -1;
    }
    unsafe { rva::remove_player_cash_locked(usd) }.map_or(-1, |r| r.deducted_usd.max(0))
}

/// Puts `usd` in the player's wallet.
pub fn player_cash_add(usd: u32) -> bool {
    on_frame() && unsafe { rva::add_player_cash_locked(usd) }.is_some()
}

/// `ped`'s own game cash inventory (0 = the game keeps none for them).
pub fn ped_wallet(ped: usize) -> usize {
    if !on_frame() || !rva::is_ped_live(ped) {
        return 0;
    }
    match unsafe { rva::own_cash_inventory_why_locked(ped) } {
        Ok(inv) => inv,
        Err(why) => {
            // Once per ped (add-ons ask every hour, Cash Menu every few seconds).
            if let Ok(mut seen) = WALLET_MISS_LOGGED.lock()
                && !seen.contains(&ped)
            {
                if seen.len() >= 32 {
                    seen.clear();
                }
                seen.push(ped);
                tracing::info!("intimacy/addon_api: no game wallet for ped {ped:#x}: {why}");
            }
            0
        }
    }
}

/// Peds whose missing wallet was already logged.
static WALLET_MISS_LOGGED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// The dollars in cash inventory `inv` (from [`ped_wallet`]), or -1.
pub fn wallet_cash(inv: usize) -> i64 {
    if !on_frame() || inv == 0 {
        return -1;
    }
    unsafe { rva::inventory_cash_locked(inv) }.max(0)
}

/// Adds (`usd > 0`) or takes (`usd < 0`) cash in inventory `inv`; `(before, after)` read back.
pub fn wallet_change(inv: usize, usd: i64) -> Option<(i64, i64)> {
    if !on_frame() || inv == 0 || usd == 0 {
        return None;
    }
    let n = usd.unsigned_abs().min(u64::from(u32::MAX)) as u32;
    if usd > 0 {
        unsafe { rva::inventory_add_cash_locked(inv, n) }
    } else {
        unsafe { rva::inventory_remove_cash_locked(inv, n) }
    }
}

/// Jason and Lucia's relationship score, if the game has one now.
pub fn relationship() -> Option<i32> {
    if !on_frame() {
        return None;
    }
    unsafe { rva::relationship_score_locked() }
}

/// The other protagonist as a live ped in the world, or 0.
pub fn partner_protag() -> usize {
    if !on_frame() {
        return 0;
    }
    crate::bootycall::live_partner_protag_ped().unwrap_or(0)
}

/// Shows `text` as the bottom-centre objective line for `ms` (`None` clears it).
pub fn objective_text(text: Option<&str>, ms: u32) -> bool {
    if !on_frame() {
        return false;
    }
    match text {
        Some(t) => rva::set_native_objective_text(t, ms),
        None => {
            rva::clear_native_objective_text();
            true
        }
    }
}

/// The display label of a bind in `intimacy-keys.ini` (`pad_cash_give` -> `RT`, `cash_give` ->
/// `PageUp`), or `None` for an unknown name. Any thread.
pub fn bind_label(name: &str) -> Option<String> {
    use crate::keybinds::{Action, PadAction};
    let b = crate::keybinds::current();
    if let Some(pa) = PadAction::from_ini_key(name) {
        return Some(b.get_pad(pa).format_display());
    }
    Action::from_ini_key(name).map(|a| b.get(a).format_ini())
}

// Add-on menu input (`addon_menu.rs`). Any thread.

/// `(held, pressed since the last call)` of the menu binds (`addon_menu::bit`).
pub fn menu_input() -> (u32, u32) {
    crate::addon_menu::take_input()
}

/// Nothing else owns the screen or the menu's buttons now.
pub fn menu_free() -> bool {
    crate::addon_menu::is_free()
}

/// The add-on's panel is open (refresh every frame) or closed.
pub fn menu_capture(on: bool) {
    crate::addon_menu::set_capture(on);
}

// ---------------------------------------------------------------------------------------------
// Lucia Shift (`lucia_shift.dll`). Script frame only (natives lock held).

/// The game clock in ms (stops while paused; wraps at `u32::MAX`), or `None`.
pub fn game_ms() -> Option<u32> {
    if !on_frame() {
        return None;
    }
    rva::game_clock_ms()
}

/// The supported strip club `pos` is inside (an index for [`club_name`]), or `None`.
pub fn club_at(pos: Vec3) -> Option<usize> {
    if !on_frame() {
        return None;
    }
    crate::strip_club::detect_current_club_venue(pos)
}

/// The name of club `idx` (`The Jack of Hearts`, ...), or `None` past the last. Any thread.
pub fn club_name(idx: usize) -> Option<&'static str> {
    crate::strip_club::CLUB_VENUES.get(idx).map(|v| v.name)
}

/// Hides a [`claim`]ed ped (`hide`: invisible, frozen, no collision, ignores the world) or shows
/// it again.
pub fn hide_ped(ped: usize, hide: bool) -> bool {
    if !on_frame() || !is_claimed(ped) || !rva::is_ped_live(ped) {
        return false;
    }
    // SAFETY: on the script frame, which holds the natives lock; live ped.
    unsafe {
        if hide {
            rva::clear_ped_tasks_immediately_real_locked(ped, false);
        }
        let (before, after, forced) = rva::set_ped_visible_locked(ped, !hide);
        tracing::info!(
            "intimacy/addon_api: {} ped {ped:#x}: IS_VISIBLE {before} -> {after}{}",
            if hide { "hide" } else { "show" },
            if forced { " (bit 15 was not enough: all modules set visible)" } else { "" }
        );
        rva::set_entity_collision_locked(ped, !hide);
        rva::freeze_entity_locked(ped, hide);
        let _ = rva::set_ped_blocking_non_temp_events_locked(ped, hide);
    }
    true
}

/// Puts a [`claim`]ed ped at `pos` facing `yaw_rad`.
pub fn set_ped_pos(ped: usize, pos: Vec3, yaw_rad: f32) -> bool {
    if !on_frame() || !is_claimed(ped) || !rva::is_ped_live(ped) {
        return false;
    }
    // SAFETY: on the script frame, which holds the natives lock.
    unsafe { rva::set_entity_coords_locked(ped, pos, yaw_rad) };
    true
}

/// 1 = `ped` is in the player's group, 0 = not, -1 = unknown.
pub fn in_player_group(ped: usize) -> i32 {
    if !on_frame() || !rva::is_ped_live(ped) {
        return -1;
    }
    if crate::lucia_stage::holds_out_of_group(ped) {
        return 1;
    }
    let Some(player) = rva::local_player_ped() else { return -1 };
    // SAFETY: on the script frame, which holds the natives lock.
    unsafe {
        match rva::get_ped_group_index_locked(player) {
            Some(g) => i32::from(rva::is_ped_in_group_of_locked(ped, &g, false)),
            None => -1,
        }
    }
}

/// A [`claim`]ed ped joins (`join`) or leaves the player's group.
pub fn set_player_group(ped: usize, join: bool) -> bool {
    if !on_frame() || !is_claimed(ped) || !rva::is_ped_live(ped) {
        return false;
    }
    // SAFETY: on the script frame, which holds the natives lock.
    unsafe {
        if join {
            match rva::local_player_ped().and_then(|p| rva::get_ped_group_index_locked(p)) {
                Some(g) => rva::set_ped_as_group_member_locked(ped, &g),
                None => false,
            }
        } else {
            rva::remove_ped_from_group_locked(ped)
        }
    }
}

/// Puts a [`claim`]ed ped's own outfit back on (VISF's undress restore).
pub fn restore_outfit(ped: usize) -> bool {
    if !on_frame() || !is_claimed(ped) || !rva::is_ped_live(ped) {
        return false;
    }
    crate::undress::request_restore_ped(ped);
    true
}

/// Starts Lucia's stage show in shift mode for a [`claim`]ed `lucia` in club `venue` while Jason
/// is in it: 1 started, 0 not yet (try later), -1 refused (`lucia_stage::shift_start`).
pub fn stage_start(lucia: usize, venue: usize) -> i32 {
    if !on_frame() || !is_claimed(lucia) || !rva::is_lucia_ped(lucia) {
        return -1;
    }
    // SAFETY: on the script frame, which holds the natives lock.
    unsafe { crate::lucia_stage::start_shift_locked(lucia, venue, crate::now_ms()) }
}

/// What Lucia is busy with (`lucia_stage::LuciaBusy`: 0 free, 1 Jason's stage show, 2 a shift).
pub fn lucia_busy() -> i32 {
    crate::lucia_stage::lucia_busy() as i32
}

/// Marks a Lucia Shift on (`on`) or over; not marked while Jason's stage show runs. Returns what
/// she was busy with before (as [`lucia_busy`]).
pub fn shift_busy(on: bool) -> i32 {
    crate::lucia_stage::set_shift_busy(on) as i32
}

/// A shift stage show is on.
pub fn stage_on() -> bool {
    crate::lucia_stage::shift_show_on()
}

/// Ends the shift stage show now (Lucia stays where she is).
pub fn stage_stop() {
    if on_frame() {
        // SAFETY: on the script frame, which holds the natives lock.
        unsafe { crate::lucia_stage::stop_shift_locked(crate::now_ms()) };
    }
}

/// Tip dollars from the shift show since the last call.
pub fn stage_tips() -> u32 {
    crate::lucia_stage::take_shift_tips()
}

/// Why the last shift show ended (`lucia_stage::shift_end`; 0 = it has not); reading clears it.
pub fn stage_end_reason() -> u32 {
    crate::lucia_stage::shift_end_reason()
}

// ---------------------------------------------------------------------------------------------
// An add-on's phone app (`fappages/addon_app.rs`). Any thread.

/// Declares the app: tile id, tile icon, name, rows per page (see `addon_app::define`).
pub fn app_define(app_id: u32, icon: u64, name: &str, counts: &[u8]) -> bool {
    crate::fappages::addon_app::define(app_id, icon, name, counts)
}

/// A page's heading and back path text.
pub fn app_page(page: usize, heading: &str, crumb: &str) -> bool {
    crate::fappages::addon_app::set_page(page, heading, crumb)
}

/// A row's texts, prompt, image and target (a page, or `u32::MAX` = its article page).
#[allow(clippy::too_many_arguments)]
pub fn app_row(page: usize, row: usize, title: &str, sub: &str, body: &str, prompt: &str, image: u64, target: u32) -> bool {
    crate::fappages::addon_app::set_row(page, row, title, sub, body, prompt, image, target)
}

/// Shows or hides the tile, and the page the app opens on.
pub fn app_show(visible: bool, home: usize) {
    crate::fappages::addon_app::show(visible, home);
}

/// The next app event `[kind, page, row]` (1 = row picked, 2 = prompt accepted).
pub fn app_poll() -> Option<[u32; 3]> {
    crate::fappages::addon_app::poll()
}

/// The folder that holds `intimacy-keys.ini` (and `intimacy-purses.ini`). Any thread.
pub fn keys_dir() -> Option<std::path::PathBuf> {
    crate::keybinds::ini_path().and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

// ---- Companions and hostages (Ransom, `ransom.dll`) ------------------------------------------

/// A claimed ped made the player's companion by [`companion`]: its group and the relationship
/// group it had before, put back by `companion(ped, false)`.
#[derive(Clone, Copy)]
struct Companion {
    ped: usize,
    handle: u32,
    group: Option<rva::GroupId16>,
    rel_before: u32,
}

static COMPANIONS: Mutex<Vec<Companion>> = Mutex::new(Vec::new());

/// A [`claim`]ed ped becomes the player's companion (`on`) the way a flirt pickup does
/// (`bootycall::join_player_group_locked`: player ally, no ambient reactions, the player's group,
/// never leaves it), so the game walks them after the player and into and out of the car. `off`
/// undoes all of it (`release_ped_from_player_group_locked`) and gives back their old relationship
/// group. `true` = in the group now (on) / out of it (off).
pub fn companion(ped: usize, on: bool) -> bool {
    if !on_frame() || !rva::is_ped_live(ped) {
        return false;
    }
    let Some(player) = rva::local_player_ped() else { return false };
    let handle = unsafe { rva::rd::<u32>(ped + rva::ENT_HANDLE_OFF) }.unwrap_or(0);
    let mut list = COMPANIONS.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|c| rva::is_ped_live(c.ped) && unsafe { rva::rd::<u32>(c.ped + rva::ENT_HANDLE_OFF) } == Some(c.handle));
    if on {
        if !is_claimed(ped) {
            return false;
        }
        // SAFETY: on the script frame, which holds the natives lock.
        let (group, rel) = unsafe { crate::bootycall::join_player_group_locked(player, ped, "addon_companion") };
        let in_group = group.is_some_and(|g| unsafe { rva::is_ped_in_group_of_locked(ped, &g, false) });
        match list.iter_mut().find(|c| c.ped == ped) {
            // A rejoin keeps the relationship group from the first join (now it is the ally one).
            Some(c) => c.group = group,
            None => list.push(Companion { ped, handle, group, rel_before: rel }),
        }
        in_group
    } else {
        let Some(i) = list.iter().position(|c| c.ped == ped) else { return true };
        let c = list.swap_remove(i);
        let orig = (c.rel_before != 0).then_some(c.rel_before);
        // SAFETY: on the script frame, which holds the natives lock.
        unsafe { crate::bootycall::release_ped_from_player_group_locked(ped, c.group, Some(orig), true, "addon_companion") }
    }
}

/// NPC Sex and Sex Crowd stay off until this time (refreshed by [`quiet_npc_scenes`]).
static NPC_SCENES_QUIET_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
/// A quiet request lapses after this long without a refresh (the add-on stopped calling).
const QUIET_STALE_MS: u64 = 2_000;

/// No NPC Sex scene starts and Sex Crowd gathers no one while `on` is refreshed (Ransom, while a
/// hostage is held). Any thread.
pub fn quiet_npc_scenes(on: bool) {
    let until = if on { crate::now_ms().saturating_add(QUIET_STALE_MS) } else { 0 };
    NPC_SCENES_QUIET_UNTIL_MS.store(until, Ordering::Release);
}

/// [`quiet_npc_scenes`] holds now.
pub fn npc_scenes_quiet() -> bool {
    crate::now_ms() < NPC_SCENES_QUIET_UNTIL_MS.load(Ordering::Acquire)
}

/// The wanted component of a ped: `(entity id) -> *component` (VIper's `WANTED_COMPONENT`).
const RVA_WANTED_COMPONENT: usize = 0x00D0_1E10;
const ENTRY_WANTED_COMPONENT: &[u8] = &[0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x06, 0x00];
/// Sets the wanted level: `(ped, level, 1, 1, 1)` (VIper's `WANTED_SET_LEVEL`).
const RVA_WANTED_SET_LEVEL: usize = 0x0236_7480;
const ENTRY_WANTED_SET_LEVEL: &[u8] = &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];
/// The current level (i32) in the wanted component.
const WANTED_CURRENT_LEVEL: usize = 0x5F2C;
const WANTED_MAX_LEVEL: u32 = 6;

fn entry_ok(rva_off: usize, entry: &[u8]) -> bool {
    let b = rva::base();
    b != 0 && entry.iter().enumerate().all(|(i, &e)| unsafe { rva::rd::<u8>(b + rva_off + i) } == Some(e))
}

/// Raises the player's wanted level to at least `level` (never lowers it). The level now, or -1
/// (off the script frame, or this game's functions are not the expected ones).
pub fn wanted_at_least(level: u32) -> i32 {
    if !on_frame() || !entry_ok(RVA_WANTED_COMPONENT, ENTRY_WANTED_COMPONENT) || !entry_ok(RVA_WANTED_SET_LEVEL, ENTRY_WANTED_SET_LEVEL) {
        return -1;
    }
    let Some(player) = rva::local_player_ped() else { return -1 };
    let Some(id) = (unsafe { rva::rd::<u32>(player + rva::ENT_HANDLE_OFF) }) else { return -1 };
    let b = rva::base();
    // SAFETY: checked entries, VIper's verified signatures; on the script frame.
    unsafe {
        let comp: unsafe extern "win64" fn(u32) -> usize = std::mem::transmute(b + RVA_WANTED_COMPONENT);
        let w = comp(id);
        if !rva::is_valid_ptr(w) {
            return -1;
        }
        let now = rva::rd::<i32>(w + WANTED_CURRENT_LEVEL).unwrap_or(0).max(0) as u32;
        let level = level.min(WANTED_MAX_LEVEL);
        if now < level {
            let set: unsafe extern "win64" fn(usize, i32, u8, u8, u8) = std::mem::transmute(b + RVA_WANTED_SET_LEVEL);
            set(player, level as i32, 1, 1, 1);
        }
        rva::rd::<i32>(w + WANTED_CURRENT_LEVEL).unwrap_or(-1)
    }
}

// ---- Blips (Ransom's drop point) -------------------------------------------------------------

const BLIP_STYLE_OBJECTIVE: u32 = 0x1857_A152;
const BLIP_MODIFIER_GPS_WAYPOINT: u32 = 0x17A6_64B2;
/// The one sprite seen to draw in VI so far.
const BLIP_SPRITE_DEFAULT: &str = "blip_ambient_partner";

/// Add-on blips (to remove only ours), and which one holds the GPS route.
static BLIPS: Mutex<(Vec<i32>, i32)> = Mutex::new((Vec::new(), 0));

/// An objective blip at `pos` named `label` (`sprite` "" = the default), with the GPS route on it
/// if `route`. The blip id, or 0.
pub fn blip(pos: Vec3, sprite: &str, label: &str, route: bool) -> i32 {
    if !on_frame() {
        return 0;
    }
    let sprite = if sprite.is_empty() { BLIP_SPRITE_DEFAULT } else { sprite };
    let sprite_hash = crate::math::joaat32(&sprite.to_ascii_lowercase());
    let id = unsafe { rva::create_native_blip_at_coords_locked(pos, BLIP_STYLE_OBJECTIVE, sprite_hash, label) };
    let Ok(mut b) = BLIPS.lock() else { return id };
    if id != 0 {
        b.0.push(id);
        if route {
            unsafe {
                rva::add_native_blip_modifier_locked(id, BLIP_MODIFIER_GPS_WAYPOINT);
                rva::set_native_gps_blip_locked(id);
                let _ = rva::set_native_blip_route_locked(id);
            }
            b.1 = id;
        }
    }
    id
}

/// Removes an add-on blip (its GPS route too). False: not one of ours.
pub fn blip_remove(id: i32) -> bool {
    if !on_frame() || id == 0 {
        return false;
    }
    let Ok(mut b) = BLIPS.lock() else { return false };
    let Some(i) = b.0.iter().position(|&x| x == id) else { return false };
    b.0.swap_remove(i);
    if b.1 == id {
        b.1 = 0;
        unsafe {
            rva::clear_native_blip_route_locked();
            rva::set_native_gps_blip_locked(0);
        }
    }
    unsafe { rva::remove_native_blip_locked(id) };
    true
}
