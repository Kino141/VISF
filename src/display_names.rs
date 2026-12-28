//! The protagonists' chosen names on every VISF screen (Mod Settings > Names, `[names]` in
//! `intimacy-extras.ini`). (Kino141 fork addition.)
//!
//! Every displayed text already passes through `lang::tr` / `lang::static_label` (menus, prompts,
//! notifications, the objective panel, phone labels, dynamic game labels, and the add-on DLLs
//! through `bbc_sdk_translate_utf8`). Those two call [`apply`] / [`apply_static`] last, so
//! "Jason" / "JASON" becomes the chosen name, in the chosen case, after any translation.
//! Saved data, ini keys and logs never pass through here.
//!
//! The intimacy mod calls [`set`] whenever the names are read (startup, hot-reload, the Names box).
//! [`keep`] lists texts shown as written (the Names tab's own rows, which name the story character).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, RwLock};

const STORY: [&str; 2] = ["Jason", "Lucia"];
/// Placeholders, so a new name that contains the other story name is not renamed twice.
const MARKS: [(char, char); 2] = [('\u{1}', '\u{2}'), ('\u{3}', '\u{4}')];

/// Set once a name differs from the story's: until then every text passes untouched.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Bumped on every change of names, so the static-label cache knows an entry is old.
static GENERATION: AtomicU32 = AtomicU32::new(0);
static NAMES: RwLock<[String; 2]> = RwLock::new([String::new(), String::new()]);
static KEEP: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
/// Renamed static labels, keyed by the source text's address. Pointers handed to the game must stay
/// valid, so a renamed label is leaked: once per (label, set of names) actually shown.
static STATIC: Mutex<Option<HashMap<usize, (u32, &'static CStr)>>> = Mutex::new(None);

/// The names to show for Jason and Lucia. Empty keeps the story name.
pub fn set(jason: &str, lucia: &str) {
    let new = [jason, lucia].map(|n| n.trim().to_owned());
    let mut cur = NAMES.write().unwrap_or_else(|e| e.into_inner());
    if *cur == new {
        return;
    }
    let active = new.iter().zip(STORY).any(|(n, s)| !n.is_empty() && n != s);
    *cur = new;
    GENERATION.fetch_add(1, Ordering::AcqRel);
    ACTIVE.store(active, Ordering::Release);
    tracing::info!("display_names: Jason = {:?}, Lucia = {:?}", cur[0], cur[1]);
}

/// Changes whenever the names do: screens that keep texts they built (the phone) rebuild on a change.
pub fn generation() -> u32 {
    GENERATION.load(Ordering::Acquire)
}

/// Put first in a built text to show it as written (the marker is dropped). For texts that name the
/// story character next to the chosen name, like the Names typing box.
pub const AS_WRITTEN: char = '\u{1F}';

/// `lang::tr`: `s` translated by `translate`, then given the chosen names unless it starts with
/// [`AS_WRITTEN`] or is listed in [`keep`].
pub fn shown<'a>(s: &'a str, translate: impl FnOnce(&'a str) -> Cow<'a, str>) -> Cow<'a, str> {
    match s.strip_prefix(AS_WRITTEN) {
        Some(rest) => translate(rest),
        None => apply(s, translate(s)),
    }
}

/// Static texts shown exactly as written (compared before translation).
pub fn keep(texts: &[&'static str]) {
    let mut k = KEEP.lock().unwrap_or_else(|e| e.into_inner());
    k.get_or_insert_with(HashSet::new).extend(texts.iter().copied());
}

fn kept(source: &str) -> bool {
    KEEP.lock().ok().is_some_and(|k| k.as_ref().is_some_and(|k| k.contains(source)))
}

fn mentions(text: &str) -> bool {
    STORY.iter().any(|s| text.contains(s) || text.contains(&*s.to_uppercase()))
}

/// `text` with the chosen names. `source` is the text before translation (for [`keep`]).
pub fn apply<'a>(source: &str, text: Cow<'a, str>) -> Cow<'a, str> {
    if !ACTIVE.load(Ordering::Acquire) || !mentions(&text) || kept(source) {
        return text;
    }
    let names = NAMES.read().unwrap_or_else(|e| e.into_inner());
    Cow::Owned(rename_with(&text, &names[0], &names[1]))
}

/// [`apply`] for labels the game keeps a pointer to.
pub fn apply_static(source: &'static str, text: &'static CStr) -> &'static CStr {
    if !ACTIVE.load(Ordering::Acquire) {
        return text;
    }
    let Ok(s) = text.to_str() else { return text };
    if !mentions(s) || kept(source) {
        return text;
    }
    let generation = GENERATION.load(Ordering::Acquire);
    let key = text.as_ptr() as usize;
    let mut cache = STATIC.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(&(g, c)) = cache.get(&key)
        && g == generation
    {
        return c;
    }
    let renamed = apply(source, Cow::Borrowed(s));
    let Ok(c) = CString::new(renamed.as_bytes()) else { return text };
    let c: &'static CStr = Box::leak(c.into_boxed_c_str());
    cache.insert(key, (generation, c));
    c
}

/// Every "Jason" / "Lucia" (and "JASON" / "LUCIA") in `text` becomes `jason` / `lucia` (upper case
/// for the upper-case forms). An empty or story name leaves that one as it is.
pub fn rename_with(text: &str, jason: &str, lucia: &str) -> String {
    let to = [jason, lucia];
    let mut out = text.to_owned();
    for ((from, to), (up, mixed)) in STORY.iter().zip(to).zip(MARKS) {
        if !to.is_empty() && to != *from {
            out = out.replace(&from.to_uppercase(), &up.to_string()).replace(from, &mixed.to_string());
        }
    }
    for (to, (up, mixed)) in to.iter().zip(MARKS) {
        out = out.replace(up, &to.to_uppercase()).replace(mixed, to);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_both_cases_without_double_swaps() {
        assert_eq!(rename_with("JASON'S CUT: Jason & Lucia", "Mike", "Rosa"), "MIKE'S CUT: Mike & Rosa");
        // A new name holding the other story name is not renamed again.
        assert_eq!(rename_with("Jason, Lucia", "Lucia", "Jason"), "Lucia, Jason");
        assert_eq!(rename_with("Jason", "", "Rosa"), "Jason");
        assert_eq!(rename_with("no names", "Mike", "Rosa"), "no names");
    }

    #[test]
    fn apply_follows_set_and_keep() {
        set("Mike", "Rosa");
        keep(&["Jason's Name"]);
        assert_eq!(apply("x", Cow::Borrowed("Spend Time with Lucia")), "Spend Time with Rosa");
        assert_eq!(apply("Jason's Name", Cow::Borrowed("Jason's Name")), "Jason's Name");
        let marked = format!("{AS_WRITTEN}Jason is now called Mike.");
        assert_eq!(shown(&marked, Cow::Borrowed), "Jason is now called Mike.");
        assert_eq!(shown("Jason left", Cow::Borrowed), "Mike left");
        let s: &'static CStr = c"LUCIA | CASH";
        let a = apply_static("LUCIA | CASH", s);
        assert_eq!(a.to_str().unwrap(), "ROSA | CASH");
        assert!(std::ptr::eq(a, apply_static("LUCIA | CASH", s)), "cached until the names change");
        set("Mike", "Ana");
        assert_eq!(apply_static("LUCIA | CASH", s).to_str().unwrap(), "ANA | CASH");
        set("Jason", "Lucia");
        assert_eq!(apply("x", Cow::Borrowed("Lucia")), "Lucia");
    }
}
