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

static OWNS: AtomicBool = AtomicBool::new(false);
static LAST_CALL_MS: AtomicU64 = AtomicU64::new(0);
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
/// Gives way to every VISF feature: a gated call drops ours without clearing theirs.
pub fn y_prompt(label: Option<&str>) -> bool {
    if !on_frame() {
        return false;
    }
    LAST_CALL_MS.store(crate::now_ms(), Ordering::Release);
    let Some(label) = label else {
        release(true);
        set_why("");
        return false;
    };
    let Some((player, ppos)) = player_pos() else {
        release(true);
        set_why("no player");
        return false;
    };
    let why = gate(player, ppos);
    if !why.is_empty() {
        release(false);
        set_why(why);
        return false;
    }
    if OWNS.load(Ordering::Acquire) {
        set_why("");
        return true;
    }
    if crate::prompt::has_escort_prompts() {
        set_why("another prompt has the Y row");
        return false;
    }
    if crate::prompt::set_escort_prompts(Some(label), None, None) {
        crate::prompt::reset_escort_latches();
        OWNS.store(true, Ordering::Release);
        set_why("");
        return true;
    }
    false
}

/// Our `[Y]` prompt was pressed this frame.
pub fn y_pressed() -> bool {
    on_frame() && OWNS.load(Ordering::Acquire) && crate::prompt::poll_escort_triggered().0
}

fn release(clear: bool) {
    if OWNS.swap(false, Ordering::AcqRel) && clear {
        let _ = crate::prompt::set_escort_prompts(None, None, None);
    }
}

/// The 16-byte entity ref natives take (BBCVIHook's mode 0, as `ambient/guard.rs`), if `ped` is a
/// live ped.
pub fn ped_ref(ped: usize) -> Option<EntityRef16> {
    if !on_frame() || !rva::is_ped_live(ped) {
        return None;
    }
    let convert: unsafe extern "system" fn(usize, *mut EntityRef16, u32) = unsafe { std::mem::transmute(rva::base() + rva::RVA_ENTITY_TO_REF16) };
    let mut id = EntityRef16::default();
    unsafe { convert(ped, &mut id, 0) };
    (id.0[0] != 0 || id.0[1] != 0).then_some(id)
}

/// A VISF toast. Any thread.
pub fn toast(title: &str, body: &str, secs: f32) {
    crate::undress::request_toast(title, body, secs);
}

/// An add-on's prompt is up but its DLL stopped refreshing it.
pub(crate) fn has_script_work() -> bool {
    OWNS.load(Ordering::Acquire) && crate::now_ms().saturating_sub(LAST_CALL_MS.load(Ordering::Acquire)) > STALE_MS
}

/// Takes a stale add-on prompt down.
///
/// # Safety
/// Script thread, with the natives lock held (`undress::fork_pump`).
pub(crate) unsafe fn pump_script_thread_locked(_now: u64) {
    if has_script_work() {
        tracing::info!("intimacy[addon]: an add-on's prompt went stale; taken down");
        release(true);
    }
}
