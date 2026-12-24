//! Speech turn-taking: one-shot lines wait for a free mouth; barks keep a gap.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// A one-shot (finisher yell) waits at most this long for the scene voices to go quiet.
pub(super) const ONE_SHOT_MAX_WAIT_MS: u64 = 4_000;

/// `ped` is a scene actor whose mouth is on their partner this stage (see `mouth_busy`).
pub fn ped_mouth_busy(ped: usize) -> bool {
    let Ok(s) = STATE.lock() else { return false };
    if !s.active || ped == 0 {
        return false;
    }
    (ped == s.actor0 && s.mouth_busy(false)) || (ped == s.actor1 && s.mouth_busy(true))
}

/// One voice at a time: is a one-shot line still playing, or waiting its turn?
pub(super) fn one_shot_busy(b: usize) -> bool {
    let queued = ONE_SHOT_QUEUE.try_lock().map_or(true, |q| !q.is_empty());
    queued || ONE_SHOT_HANDLE.try_lock().map_or(true, |h| unsafe { resolve_live_speech(b, &h).is_some() })
}

/// Silence after one of the user's bark files before either actor speaks again.
pub(super) const BARK_GAP_MS: u64 = 250;

/// How often an actor waiting for the other to finish a line checks again.
pub(super) const TURN_POLL_MS: u64 = 200;
