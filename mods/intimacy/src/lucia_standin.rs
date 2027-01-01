//! A stand-in Lucia for add-ons (`lucia_shift.dll`): when the game has no Lucia loaded (she is off
//! on her own while Jason plays), an add-on can have one spawned from her own model and default
//! look, the way the booty call spawns Mandy: model request ([`PinnedPedModelReq`]), look streamed
//! on the main-thread window ([`crate::undress::queue_guest_look`]), then
//! [`spawn_world_ped_stock_locked`]. One at a time; she is claimed for the add-on at once (so the
//! partner scan and other features leave her alone) and [`is_standin`] tells her apart from the
//! game's own Lucia. [`release_locked`] deletes her.
//! (Kino141 fork addition.)

use crate::math::Vec3;
use crate::rva::{
    self, LUCIA_MODEL_KEY, PinnedPedModelReq, clear_ped_tasks_primary_locked, default_model_look, has_look_loaded,
    queue_destroy_entity_locked, spawn_world_ped_stock_locked,
};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Model + look streaming gives up after this long (the add-on may ask again).
const STREAM_TIMEOUT_MS: u64 = 20_000;
/// The game's own Lucia this close to where the stand-in would be: no stand-in (use her).
pub(crate) const OWN_LUCIA_NEAR_M: f32 = 100.0;

/// [`request_locked`] results other than a ped.
pub mod status {
    /// Still loading her model or look: ask again next frame.
    pub const PENDING: i64 = 0;
    /// Could not load or spawn her (timed out, no look): ask again later.
    pub const FAILED: i64 = -1;
}

enum Phase {
    Idle,
    Streaming {
        req: Box<PinnedPedModelReq>,
        started_ms: u64,
        look: Option<[u8; 12]>,
        reply: Option<crate::undress::GuestLook>,
        /// The main-thread load of `look` has answered.
        look_answered: bool,
    },
    Spawned {
        /// Kept: pins her model while she exists.
        _req: Box<PinnedPedModelReq>,
        ped: usize,
        handle: u32,
    },
}

static STATE: Mutex<Phase> = Mutex::new(Phase::Idle);
/// The live stand-in, or 0 (read without the lock by [`is_standin`]).
static STANDIN: AtomicUsize = AtomicUsize::new(0);

/// `ped` is the stand-in Lucia (not the game's own).
pub fn is_standin(ped: usize) -> bool {
    ped != 0 && STANDIN.load(Ordering::Acquire) == ped
}

fn alive(ped: usize, handle: u32) -> bool {
    rva::is_ped_live(ped) && !rva::is_ped_dead_or_dying(ped) && rva::entity_handle(ped) == Some(handle)
}

/// Asks for the stand-in at `pos` facing `yaw`: her ped once she exists (and every call after,
/// wherever she is now), else [`status::PENDING`] / [`status::FAILED`]. Call each frame until
/// she is there.
///
/// # Safety
/// Script thread, with the natives lock held.
pub unsafe fn request_locked(pos: Vec3, yaw: f32, now: u64) -> i64 {
    let Ok(mut st) = STATE.lock() else { return status::PENDING };
    if let Phase::Spawned { ped, handle, .. } = *st {
        if alive(ped, handle) {
            return ped as i64;
        }
        tracing::info!("intimacy/lucia_standin: stand-in {ped:#x} is gone; a new one will be made");
        crate::addon_api::unclaim(ped);
        STANDIN.store(0, Ordering::Release);
        *st = Phase::Idle;
    }
    if matches!(*st, Phase::Idle) {
        tracing::info!(
            "intimacy/lucia_standin: loading Lucia's model for a stand-in at ({:.1},{:.1},{:.1})",
            pos.x,
            pos.y,
            pos.z
        );
        *st = Phase::Streaming { req: PinnedPedModelReq::new_boxed(), started_ms: now, look: None, reply: None, look_answered: false };
    }
    let Phase::Streaming { req, started_ms, look, reply, look_answered } = &mut *st else {
        return status::PENDING;
    };
    if now.saturating_sub(*started_ms) > STREAM_TIMEOUT_MS {
        tracing::warn!("intimacy/lucia_standin: Lucia's model/look did not load in {} s", STREAM_TIMEOUT_MS / 1000);
        *st = Phase::Idle;
        return status::FAILED;
    }
    let Some(model_idx) = (unsafe { req.poll_ready_locked(LUCIA_MODEL_KEY) }) else {
        return status::PENDING;
    };
    if look.is_none() {
        let Some(l) = default_model_look(model_idx, 0) else {
            tracing::warn!("intimacy/lucia_standin: no default look for Lucia's model ({model_idx})");
            *st = Phase::Idle;
            return status::FAILED;
        };
        *look = Some(l);
        if has_look_loaded(model_idx, &l) {
            *look_answered = true;
        } else {
            *reply = crate::undress::queue_guest_look(model_idx, l);
            return status::PENDING;
        }
    }
    if !*look_answered {
        let answer = reply.as_ref().and_then(|r| r.lock().ok()?.take());
        let Some((resolved, _)) = answer else { return status::PENDING };
        *reply = None;
        *look = Some(resolved);
        *look_answered = true;
    }
    let Some(l) = *look else { return status::PENDING };
    if !has_look_loaded(model_idx, &l) {
        return status::PENDING;
    }
    let Some(ped) = (unsafe { spawn_world_ped_stock_locked(model_idx, pos, yaw, Some(l)) }) else {
        tracing::warn!("intimacy/lucia_standin: spawning the stand-in failed (model {model_idx})");
        *st = Phase::Idle;
        return status::FAILED;
    };
    let Some(handle) = rva::entity_handle(ped) else {
        unsafe { queue_destroy_entity_locked(ped) };
        *st = Phase::Idle;
        return status::FAILED;
    };
    crate::addon_api::claim_standin(ped);
    STANDIN.store(ped, Ordering::Release);
    tracing::info!(
        "intimacy/lucia_standin: stand-in Lucia {ped:#x} at ({:.1},{:.1},{:.1}) (model {model_idx}, is_lucia={})",
        pos.x,
        pos.y,
        pos.z,
        rva::is_lucia_ped(ped)
    );
    let Phase::Streaming { req, .. } = std::mem::replace(&mut *st, Phase::Idle) else { unreachable!() };
    *st = Phase::Spawned { _req: req, ped, handle };
    ped as i64
}

/// Deletes the stand-in (and stops any loading). No-op when there is none.
///
/// # Safety
/// Script thread, with the natives lock held.
pub unsafe fn release_locked() {
    let Ok(mut st) = STATE.lock() else { return };
    match std::mem::replace(&mut *st, Phase::Idle) {
        Phase::Spawned { ped, handle, .. } => {
            STANDIN.store(0, Ordering::Release);
            crate::addon_api::unclaim(ped);
            if alive(ped, handle) {
                unsafe {
                    let _ = clear_ped_tasks_primary_locked(ped, true, true, true, true);
                    queue_destroy_entity_locked(ped);
                }
                tracing::info!("intimacy/lucia_standin: stand-in Lucia {ped:#x} deleted");
            }
        }
        Phase::Streaming { .. } => tracing::info!("intimacy/lucia_standin: stand-in loading cancelled"),
        Phase::Idle => {}
    }
}
