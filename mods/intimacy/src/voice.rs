//! **Whose voice is it?** One place every VISF feature asks which voice a ped speaks with, so
//! scenes, the finisher, flirting, escort clients, bootycalls, NPC pairs and the `[sounds]` files
//! all agree.
//!
//! A ped has one of four [`Voice`]s:
//! - [`Voice::Lucia`] / [`Voice::Jason`]: the protagonists, by model, whoever is playing them and
//!   whichever scene slot they are in. Their scene vocals are their own VOFX banks
//!   (`lucia_0x` / `jason_0x`) and their user files are `[sounds] barks_lucia` / `barks_jason`.
//! - [`Voice::Woman`] / [`Voice::Man`]: everybody else, by the game's own gender check
//!   (`rva::is_ped_female_human`). Their scene vocals are their own in-game voice and their user
//!   files are `[sounds] barks_woman` / `barks_man`.
//!
//! The scene slot says the **role** (actor0 leads, actor1 receives), never the gender: Lucia with
//! a woman puts the woman in actor0, Jason with a man puts the man in actor1. Code that voices an
//! actor asks [`voice_of`] (or the scene [`Cast`]) instead of guessing from the slot.
//!
//! Typical use from any module:
//! ```ignore
//! let v = crate::voice::voice_of(ped);         // Lucia / Jason / Woman / Man
//! crate::voice::say(ped, crate::voice::Line::FinishYell); // gender-right native line
//! crate::voice::play_climax_sound(ped);         // [sounds] climax_<voice>
//! ```

use std::sync::Mutex;

use crate::audio::{
    CTX_GENERIC_CURSE_HIGH, CTX_GENERIC_SHOCKED, CTX_GET_LOST, CTX_GREET_FRIENDLY, CTX_LAUGH_INTIMATE,
    CTX_MOAN_INTIMATE, CTX_PAIN_LOW, CTX_PAIN_MEDIUM, CTX_SCREAM_PANIC_SHORT, CTX_SIGH_HIGH, CTX_SIGH_LOW, CTX_WHIMPER,
};

/// The voice a ped speaks with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Voice {
    Lucia,
    Jason,
    /// Any other woman.
    Woman,
    /// Any other man.
    Man,
}

impl Voice {
    #[cfg(test)]
    pub const ALL: [Voice; 4] = [Voice::Lucia, Voice::Jason, Voice::Woman, Voice::Man];

    pub const fn is_female(self) -> bool {
        matches!(self, Self::Lucia | Self::Woman)
    }

    /// Lucia or Jason.
    pub const fn is_protagonist(self) -> bool {
        matches!(self, Self::Lucia | Self::Jason)
    }

    /// The generic voice of that gender.
    pub const fn npc(is_female: bool) -> Self {
        if is_female { Self::Woman } else { Self::Man }
    }

    /// Lowercase key used in INI names (`barks_<key>`, `climax_<key>`).
    pub const fn key(self) -> &'static str {
        match self {
            Self::Lucia => "lucia",
            Self::Jason => "jason",
            Self::Woman => "woman",
            Self::Man => "man",
        }
    }

    /// For logs and toasts.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lucia => "Lucia",
            Self::Jason => "Jason",
            Self::Woman => "a woman",
            Self::Man => "a man",
        }
    }

    /// `"he"` / `"she"`.
    pub const fn subject(self) -> &'static str {
        if self.is_female() { "she" } else { "he" }
    }

    /// `"He"` / `"She"`.
    pub const fn subject_cap(self) -> &'static str {
        if self.is_female() { "She" } else { "He" }
    }

    /// Pure rule behind [`Voice::of_ped`]: protagonist model first, then the game's gender
    /// (`None` = unreadable, e.g. a ped that just despawned), then `fallback_female`.
    pub const fn classify(is_lucia: bool, is_jason: bool, female: Option<bool>, fallback_female: bool) -> Self {
        if is_lucia {
            return Self::Lucia;
        }
        if is_jason {
            return Self::Jason;
        }
        match female {
            Some(f) => Self::npc(f),
            None => Self::npc(fallback_female),
        }
    }

    /// The voice of `ped` (a man when it cannot be read).
    pub fn of_ped(ped: usize) -> Self {
        Self::of_ped_or(ped, false)
    }

    /// The voice of `ped`; `fallback_female` when its gender cannot be read.
    pub fn of_ped_or(ped: usize, fallback_female: bool) -> Self {
        if ped == 0 {
            return Self::npc(fallback_female);
        }
        let female = if crate::rva::is_ped_female_human(ped) {
            Some(true)
        } else if crate::rva::is_ped_male_human(ped) {
            Some(false)
        } else {
            None
        };
        Self::classify(crate::rva::is_lucia_ped(ped), crate::rva::is_jason_ped(ped), female, fallback_female)
    }
}

// ---------------------------------------------------------------------------------------------
// Scene cast
// ---------------------------------------------------------------------------------------------

/// Who is in the running scene and with which voice. Slot 0 = actor0 (leads), 1 = actor1 (receives).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cast {
    pub peds: [usize; 2],
    pub voices: [Voice; 2],
    /// The slot the player is in, `None` for an NPC pair (`npc_sex.rs`).
    pub player_slot: Option<usize>,
}

impl Cast {
    /// Pure: builds the cast from known voices. Unreadable genders default by role (actor0 a man,
    /// actor1 a woman), which is what every scene did before voices were looked up.
    pub const fn new(peds: [usize; 2], voices: [Voice; 2], player_slot: Option<usize>) -> Self {
        Self { peds, voices, player_slot }
    }

    /// Reads both actors' voices from the game.
    pub fn resolve(actor0: usize, actor1: usize) -> Self {
        let player = crate::rva::local_player_ped().unwrap_or(0);
        let player_slot = if player == 0 {
            None
        } else if actor0 == player {
            Some(0)
        } else if actor1 == player {
            Some(1)
        } else {
            None
        };
        Self::new([actor0, actor1], [Voice::of_ped_or(actor0, false), Voice::of_ped_or(actor1, true)], player_slot)
    }

    /// The voice of `ped` if it is in this cast.
    pub fn voice_of(&self, ped: usize) -> Option<Voice> {
        if ped == 0 {
            return None;
        }
        self.peds.iter().position(|&p| p == ped).map(|i| self.voices[i])
    }

    /// The player is one of the two.
    pub const fn has_player(&self) -> bool {
        self.player_slot.is_some()
    }

    /// Both voices are the same gender (Lucia with a woman, Jason with a man, ...).
    pub const fn same_gender(&self) -> bool {
        self.voices[0].is_female() == self.voices[1].is_female()
    }

    /// `"Lucia + a woman"`, for logs.
    pub fn describe(&self) -> String {
        format!("{} + {}", self.voices[0].label(), self.voices[1].label())
    }
}

static CAST: Mutex<Option<Cast>> = Mutex::new(None);

/// A scene (the player's or an NPC pair's) starts with these two actors: reads and keeps their
/// voices until [`clear_scene_cast`]. Returns the cast.
pub fn set_scene_cast(actor0: usize, actor1: usize) -> Cast {
    let cast = Cast::resolve(actor0, actor1);
    if let Ok(mut g) = CAST.lock() {
        *g = Some(cast);
    }
    tracing::info!(
        "intimacy[voice]: scene cast {} (player slot {:?}{})",
        cast.describe(),
        cast.player_slot,
        if cast.same_gender() { ", same gender" } else { "" }
    );
    cast
}

/// The running scene's cast, if any.
pub fn scene_cast() -> Option<Cast> {
    CAST.lock().ok().and_then(|g| *g)
}

/// The scene ended.
pub fn clear_scene_cast() {
    if let Ok(mut g) = CAST.lock() {
        *g = None;
    }
}

/// The voice of `ped`: from the running scene's cast when it is in it (stable for the whole
/// scene), else read from the game.
pub fn voice_of(ped: usize) -> Voice {
    scene_cast().and_then(|c| c.voice_of(ped)).unwrap_or_else(|| Voice::of_ped(ped))
}

// ---------------------------------------------------------------------------------------------
// Native lines by voice
// ---------------------------------------------------------------------------------------------

/// A moment that needs a native (in-game) line. [`contexts`] gives the speech contexts that fit
/// the voice, tried in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// Friendly hello / yes.
    Greet,
    /// No thanks / get lost.
    Reject,
    /// A harsh no (curse first).
    Insult,
    /// The finisher's shudders, one per shake.
    ShakeGrunt,
    /// The one who finishes, at the climax.
    FinishYell,
    /// The partner's answer when it went well, then its follow-up.
    AnswerHappy,
    AnswerHappyFollow,
    /// The partner's answer when it did not, then its follow-up.
    AnswerDisgusted,
    AnswerDisgustedFollow,
    /// Breathing out afterwards.
    Breath,
}

/// The native speech contexts for `line` in `voice`, in the order to try them (at most 3).
pub const fn contexts(voice: Voice, line: Line) -> &'static [u32] {
    let f = voice.is_female();
    match line {
        Line::Greet => &[CTX_GREET_FRIENDLY],
        Line::Reject => &[CTX_GET_LOST, CTX_GENERIC_CURSE_HIGH, CTX_GENERIC_SHOCKED],
        Line::Insult => &[CTX_GENERIC_CURSE_HIGH, CTX_GET_LOST, CTX_GENERIC_SHOCKED],
        Line::ShakeGrunt => {
            if f {
                &[CTX_SIGH_HIGH, CTX_WHIMPER, CTX_PAIN_LOW]
            } else {
                &[CTX_PAIN_LOW, CTX_SIGH_HIGH]
            }
        }
        Line::FinishYell => {
            if f {
                &[CTX_SCREAM_PANIC_SHORT, CTX_PAIN_MEDIUM, CTX_MOAN_INTIMATE]
            } else {
                &[CTX_PAIN_MEDIUM, CTX_SCREAM_PANIC_SHORT, CTX_PAIN_LOW]
            }
        }
        Line::AnswerHappy => {
            if f {
                &[CTX_SCREAM_PANIC_SHORT, CTX_MOAN_INTIMATE, CTX_SIGH_HIGH]
            } else {
                &[CTX_PAIN_MEDIUM, CTX_MOAN_INTIMATE, CTX_SIGH_HIGH]
            }
        }
        Line::AnswerHappyFollow => {
            if f {
                &[CTX_LAUGH_INTIMATE, CTX_MOAN_INTIMATE, CTX_SIGH_HIGH]
            } else {
                &[CTX_LAUGH_INTIMATE, CTX_SIGH_LOW, CTX_MOAN_INTIMATE]
            }
        }
        Line::AnswerDisgusted => {
            if f {
                &[CTX_GENERIC_SHOCKED, CTX_SCREAM_PANIC_SHORT, CTX_WHIMPER]
            } else {
                &[CTX_GENERIC_SHOCKED, CTX_PAIN_LOW, CTX_SIGH_LOW]
            }
        }
        Line::AnswerDisgustedFollow => &[CTX_GENERIC_CURSE_HIGH, CTX_GET_LOST, CTX_SIGH_LOW],
        Line::Breath => {
            if f {
                &[CTX_SIGH_LOW, CTX_SIGH_HIGH]
            } else {
                &[CTX_SIGH_LOW]
            }
        }
    }
}

/// `ped` says `line` in its own in-game voice (queued, one line at a time).
pub fn say(ped: usize, line: Line) {
    crate::audio::request_ambient_speech(ped, contexts(voice_of(ped), line));
}

// ---------------------------------------------------------------------------------------------
// The user's own files by voice (`[sounds]`)
// ---------------------------------------------------------------------------------------------

/// `[sounds] climax_<voice>` for `ped` (one-shot).
pub fn play_climax_sound(ped: usize) {
    crate::sounds::fire(crate::sounds::Event::climax(voice_of(ped)));
}

/// A scene voice beat for `voice`: maybe one of its `[sounds] barks_<voice>` files instead of the
/// game's line. See [`crate::sounds::try_bark`].
pub fn try_bark(voice: Voice, now_ms: u64) -> Option<u64> {
    crate::sounds::try_bark(voice, now_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protagonists_win_over_gender_and_npcs_follow_the_game() {
        assert_eq!(Voice::classify(true, false, Some(false), false), Voice::Lucia);
        assert_eq!(Voice::classify(false, true, Some(true), true), Voice::Jason);
        assert_eq!(Voice::classify(false, false, Some(true), false), Voice::Woman);
        assert_eq!(Voice::classify(false, false, Some(false), true), Voice::Man);
        assert_eq!(Voice::classify(false, false, None, true), Voice::Woman);
        assert_eq!(Voice::classify(false, false, None, false), Voice::Man);
    }

    #[test]
    fn gender_and_keys() {
        assert!(Voice::Lucia.is_female() && Voice::Woman.is_female());
        assert!(!Voice::Jason.is_female() && !Voice::Man.is_female());
        assert!(Voice::Lucia.is_protagonist() && !Voice::Woman.is_protagonist());
        let keys: Vec<_> = Voice::ALL.iter().map(|v| v.key()).collect();
        assert_eq!(keys, ["lucia", "jason", "woman", "man"]);
        assert_eq!(Voice::Woman.subject_cap(), "She");
    }

    #[test]
    fn cast_finds_voices_and_same_gender_pairs() {
        let lucia_and_woman = Cast::new([0x20, 0x10], [Voice::Woman, Voice::Lucia], Some(1));
        assert!(lucia_and_woman.same_gender());
        assert!(lucia_and_woman.has_player());
        assert_eq!(lucia_and_woman.voice_of(0x20), Some(Voice::Woman));
        assert_eq!(lucia_and_woman.voice_of(0x10), Some(Voice::Lucia));
        assert_eq!(lucia_and_woman.voice_of(0x30), None);
        assert_eq!(lucia_and_woman.voice_of(0), None);
        assert_eq!(lucia_and_woman.describe(), "a woman + Lucia");
        let jason_and_man = Cast::new([0x10, 0x20], [Voice::Jason, Voice::Man], Some(0));
        assert!(jason_and_man.same_gender());
        let npc_pair = Cast::new([1, 2], [Voice::Man, Voice::Woman], None);
        assert!(!npc_pair.same_gender() && !npc_pair.has_player());
    }

    #[test]
    fn every_line_has_one_to_three_contexts_for_every_voice() {
        let lines = [
            Line::Greet,
            Line::Reject,
            Line::Insult,
            Line::ShakeGrunt,
            Line::FinishYell,
            Line::AnswerHappy,
            Line::AnswerHappyFollow,
            Line::AnswerDisgusted,
            Line::AnswerDisgustedFollow,
            Line::Breath,
        ];
        for v in Voice::ALL {
            for l in lines {
                let c = contexts(v, l);
                assert!((1..=3).contains(&c.len()), "{v:?} {l:?}");
            }
        }
        // A man's answer has no panic scream (that bank is the female set).
        assert!(!contexts(Voice::Man, Line::AnswerHappy).contains(&CTX_SCREAM_PANIC_SHORT));
        assert_eq!(contexts(Voice::Lucia, Line::AnswerHappy)[0], CTX_SCREAM_PANIC_SHORT);
    }
}
