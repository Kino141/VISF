//! Test-button nudity (Kino141): LT+Y strips a woman fully, or dresses her again if the button
//! stripped her. Scene ends leave women on this list as they are. Hooked from `undress.rs`
//! (`mark_test_nude` / `is_test_nude` in the scene-end restore) and `lib.rs` (the button).

use std::sync::Mutex;

use super::*;

/// Women stripped with the test button (`lib.rs`, LT+Y): scene ends never dress them again; only
/// pressing the button on them again does.
static TEST_NUDE: Mutex<Vec<usize>> = Mutex::new(Vec::new());
const TEST_NUDE_MAX: usize = 8;

/// Test button: strips `ped` (a woman) fully, or dresses her again if the button stripped her.
/// Returns `true` when she is being stripped. Frame or script thread (only queues the change).
pub fn toggle_test_nude(ped: usize) -> bool {
    let was = {
        let mut list = TEST_NUDE.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|&p| is_ped_live(p));
        match list.iter().position(|&p| p == ped) {
            Some(i) => {
                list.remove(i);
                true
            }
            None => {
                if list.len() >= TEST_NUDE_MAX {
                    list.remove(0);
                }
                list.push(ped);
                false
            }
        }
    };
    if was {
        request_restore_ped(ped);
    } else {
        request_strip(ped, StripLevel::Full, true);
    }
    !was
}

/// Puts `ped` (already nude) on the test button's list, so the button dresses her again and scene
/// ends leave her as she is. Returns `false` when she already was on it.
pub(super) fn mark_test_nude(ped: usize) -> bool {
    let mut list = TEST_NUDE.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|&p| is_ped_live(p));
    if list.contains(&ped) {
        return false;
    }
    if list.len() >= TEST_NUDE_MAX {
        list.remove(0);
    }
    list.push(ped);
    true
}

fn is_test_nude(ped: usize) -> bool {
    TEST_NUDE.lock().is_ok_and(|l| l.contains(&ped))
}

/// The game is deleting `ped` (`forget_destroyed_ped`): drop it from the list.
pub(super) fn forget(ped: usize) {
    if let Ok(mut l) = TEST_NUDE.lock() {
        l.retain(|&p| p != ped);
    }
}

/// Scene-end restore (`request_restore_all`): takes the records to restore and leaves those of
/// test-button women in place, so the button can dress them later.
#[allow(clippy::type_complexity)]
pub(super) fn take_restorable(st: &mut DressState) -> (Vec<(usize, Vec<Piece>)>, Vec<(usize, Vec<Piece>)>) {
    let (keep_added, added): (Vec<_>, Vec<_>) = std::mem::take(&mut st.added_nude).into_iter().partition(|(p, _)| is_test_nude(*p));
    let (keep_saved, saved): (Vec<_>, Vec<_>) = std::mem::take(&mut st.saved).into_iter().partition(|(p, _)| is_test_nude(*p));
    st.added_nude = keep_added;
    st.saved = keep_saved;
    (added, saved)
}
