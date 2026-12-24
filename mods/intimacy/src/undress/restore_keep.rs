//! Scene-end restore that leaves one woman nude (Quick Start, test strip).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// [`request_restore_all`] for everyone but `keep_nude`, who stays as the scene left her: her
/// injected nude pieces stay on and her outfit stays locked so the game does not dress her again.
/// She goes on the test button's list (LT+Y), which keeps the record of her clothes, so the button
/// dresses her again later. `0` = restore everyone.
pub fn request_restore_all_keep_nude(keep_nude: usize) {
    if keep_nude != 0 {
        if let Ok(mut st) = STATE.lock() {
            // Tops hidden for the first-person camera belong to her clothes record too.
            if st.pov_hidden_upper.as_ref().is_some_and(|(p, _)| *p == keep_nude) {
                if let Some((_, upper)) = st.pov_hidden_upper.take() {
                    match st.saved.iter_mut().find(|(p, _)| *p == keep_nude) {
                        Some((_, list)) => {
                            for u in upper {
                                if !list.contains(&u) {
                                    list.push(u);
                                }
                            }
                        }
                        None => st.saved.push((keep_nude, upper)),
                    }
                }
            }
        }
        mark_test_nude(keep_nude);
    }
    request_restore_all();
    if keep_nude != 0 {
        add_outfit_locked_ped(keep_nude);
        tracing::info!("intimacy: ped={keep_nude:#x} stays nude after the scene (LT+Y near her dresses her)");
    }
}

/// After an ambient NPC scene: like [`request_restore_all_keep_nude`] (`0` = keep nobody nude), but women the player left
/// nude earlier (outfit-locked, e.g. after a Quick Start) stay locked, so the game does not dress them.
pub fn request_restore_all_keeping_locks(keep_nude: usize) {
    let kept = [OUTFIT_LOCKED_PEDS[0].load(Ordering::Acquire), OUTFIT_LOCKED_PEDS[1].load(Ordering::Acquire)];
    request_restore_all_keep_nude(keep_nude);
    for ped in kept {
        if ped != 0 && ped != keep_nude && is_ped_live(ped) {
            add_outfit_locked_ped(ped);
        }
    }
}
