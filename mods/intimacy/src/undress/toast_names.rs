//! Every notification carries the chosen character names and the player character's name
//! (`intimacy-extras.ini` [names]). Used by `undress::pump_one_locked` when it posts toasts.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use std::ffi::{CStr, CString};

use crate::extra_switches::{self, Names, Protagonist};

pub(super) struct Personalizer {
    names: Names,
    player: Option<Protagonist>,
}

impl Personalizer {
    /// Reads the names once per batch (`any`: there are toasts to post).
    pub(super) fn new(any: bool) -> Self {
        if !any {
            return Self { names: Names::default(), player: None };
        }
        let player = crate::rva::active_protagonist().map(|p| match p {
            crate::rva::ActiveProtagonist::Jason => Protagonist::Jason,
            crate::rva::ActiveProtagonist::Lucia => Protagonist::Lucia,
        });
        Self { names: extra_switches::names(), player }
    }

    /// The toast's title and body with the names put in; `None` if either has a NUL.
    pub(super) fn apply(&self, title: &CStr, body: &CStr) -> Option<(CString, CString)> {
        let (title, body) = self.names.personalize(self.player, &title.to_string_lossy(), &body.to_string_lossy());
        Some((CString::new(title).ok()?, CString::new(body).ok()?))
    }
}
