//! Intense cues and VOFX bank ranges per voice (voices follow the person, see voice.rs).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

#[inline]
pub(super) fn intense_cues(is_female: bool) -> &'static [IntenseCue] {
    if is_female { &FEMALE_INTENSE } else { &MALE_INTENSE }
}

#[inline]
pub(super) fn intense_cue(is_female: bool, cue: usize) -> IntenseCue {
    intense_cues(is_female)[cue]
}

/// First pinned bank of a voice's VOFX set (`[0..4]` Lucia, `[4..8]` Jason). Generic voices map
/// to their gender's set, though they speak in their own voice and never use it.
#[inline]
pub(super) const fn bank_base(v: Voice) -> usize {
    if v.is_female() { 0 } else { BANKS_PER_VOICE }
}
