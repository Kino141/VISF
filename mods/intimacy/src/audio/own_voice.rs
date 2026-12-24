//! Own-voice fallback: NPC partners that reject the VOFX banks moan in their own in-game voice.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Where an actor's scene vocals come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VoiceSource {
    /// The protagonists' intimate VOFX banks (`lucia_0x` / `jason_0x`) forced onto the ped.
    Vofx,
    /// The ped's own in-game voice (`voice_hash = 0`). Generic NPC partners (dates, bootycall and
    /// pester matches, club girls, escort clients) reject the VOFX override with `rc=0xE`, so they
    /// switch here and moan/sigh/whimper in their own voice instead of staying silent.
    Own,
}

/// VOFX lines a ped must reject (with no success) before it switches to its own voice.
pub(super) const VOFX_REJECTS_BEFORE_OWN: u8 = 3;

/// Own-voice context failures before that context is skipped for the rest of the scene.
pub(super) const OWN_CTX_MAX_FAILS: u8 = 2;

pub(super) const OWN_VOICE_MAX: usize = 6;

pub(super) const OWN_VOICE_FEMALE: [u32; OWN_VOICE_MAX] =
    [CTX_MOAN_INTIMATE, CTX_SIGH_HIGH, CTX_WHIMPER, CTX_SIGH_LOW, CTX_PAIN_LOW, CTX_LAUGH_INTIMATE];

pub(super) const OWN_VOICE_MALE: [u32; OWN_VOICE_MAX] =
    [CTX_MOAN_INTIMATE, CTX_SIGH_LOW, CTX_PAIN_LOW, CTX_SIGH_HIGH, CTX_PAIN_MEDIUM, CTX_LAUGH_INTIMATE];

pub(super) const fn own_voice_contexts(is_female: bool) -> &'static [u32; OWN_VOICE_MAX] {
    if is_female { &OWN_VOICE_FEMALE } else { &OWN_VOICE_MALE }
}

/// Own-voice contexts to try this beat: `picked` first (when it is one of them and still live), then
/// the other live ones starting at `rot`. At most 3.
pub(super) fn own_voice_attempts(is_female: bool, picked: u32, fails: &[u8; OWN_VOICE_MAX], rot: usize) -> Vec<(usize, u32)> {
    let ctxs = own_voice_contexts(is_female);
    let live = |i: usize| fails[i] < OWN_CTX_MAX_FAILS;
    let mut out: Vec<(usize, u32)> = Vec::with_capacity(3);
    if let Some(i) = ctxs.iter().position(|&c| c == picked).filter(|&i| live(i)) {
        out.push((i, picked));
    }
    for k in 0..OWN_VOICE_MAX {
        let i = (rot + k) % OWN_VOICE_MAX;
        if out.len() >= 3 {
            break;
        }
        if live(i) && !out.iter().any(|&(j, _)| j == i) {
            out.push((i, ctxs[i]));
        }
    }
    out
}

/// One beat in the ped's own voice: tries up to three of its live contexts (the scheduler's pick
/// first) until one plays; contexts that keep failing are skipped for the rest of the scene.
pub(super) unsafe fn tick_actor_own_voice(b: usize, st: &mut AudioState, slot1: bool, ped: usize, picked: u32, delay: u64, now_ms: u64) {
    let slot = usize::from(slot1);
    let label = if slot1 { "actor1" } else { "actor0" };
    let rot = st.next_u32() as usize % OWN_VOICE_MAX;
    let attempts = own_voice_attempts(st.voice[slot].is_female(), picked, &st.own_fail[slot], rot);
    if attempts.is_empty() {
        if !st.own_silent_logged[slot] {
            st.own_silent_logged[slot] = true;
            tracing::warn!("intimacy[audio]: {label}'s own voice has none of the scene contexts; staying quiet");
        }
        set_next_beat(st, slot1, now_ms.saturating_add(10_000));
        return;
    }
    for (i, ctx) in attempts {
        let rc = unsafe { play_ped_vocalization(b, ped, ctx, 0, INVALID_SLOT_HANDLE, actor_handle(st, slot1)) };
        if is_play_speech_ok(rc) {
            st.own_fail[slot][i] = 0;
            st.verify[slot] = Some(PendingVerify { ctx, bank: None, intense: None, at_ms: now_ms });
            set_next_beat(st, slot1, now_ms.saturating_add(delay));
            return;
        }
        st.played_fail += 1;
        if rc == 0x1F {
            // Collision with another live line: retry shortly, nothing is wrong with the context.
            set_next_beat(st, slot1, now_ms.saturating_add(450));
            return;
        }
        st.own_fail[slot][i] = st.own_fail[slot][i].saturating_add(1);
        tracing::debug!("intimacy[audio]: {label} own voice '{}' rc={rc:#x}", context_name(ctx));
    }
    set_next_beat(st, slot1, now_ms.saturating_add(delay.max(600)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_voice_attempts_prefer_the_pick_and_skip_dead_contexts() {
        let mut fails = [0u8; OWN_VOICE_MAX];
        let a = own_voice_attempts(true, CTX_WHIMPER, &fails, 0);
        assert_eq!(a.len(), 3);
        assert_eq!(a[0], (2, CTX_WHIMPER));
        assert!(!a[1..].iter().any(|&(i, _)| i == 2), "no duplicates");
        // A pick outside the list (e.g. kiss) just uses the live list.
        let a = own_voice_attempts(true, CTX_KISS, &fails, 4);
        assert_eq!(a.iter().map(|&(i, _)| i).collect::<Vec<_>>(), vec![4, 5, 0]);
        fails[0] = OWN_CTX_MAX_FAILS;
        fails[2] = OWN_CTX_MAX_FAILS;
        let a = own_voice_attempts(true, CTX_MOAN_INTIMATE, &fails, 0);
        assert!(a.iter().all(|&(i, _)| i != 0 && i != 2));
        let dead = [OWN_CTX_MAX_FAILS; OWN_VOICE_MAX];
        assert!(own_voice_attempts(false, CTX_MOAN_INTIMATE, &dead, 0).is_empty());
    }
}
