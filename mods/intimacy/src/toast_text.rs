//! Toast text from `intimacy-toasts.ini`, editable while the game runs.
//! (Kino141 fork addition, kept out of the upstream files so upstream merges stay clean.)
//!
//! Each line under `[toasts]` is `built-in English text = your text`. `{}` in the built-in text
//! stands for a part that changes (a name, an amount); your text may use the same `{}` in the same
//! order, or leave them out. An empty right side keeps the built-in text. `;` and `#` start a
//! comment line. Every toast title and body is looked up here first (`undress::request_toast`),
//! before the Chinese translation and the chosen protagonist names (`bbc_mods::lang::tr`), so the
//! file is matched against the English in the code. The file is read again when it changes,
//! checked at most once a second.
//!
//! File: `intimacy-toasts.ini` beside `intimacy-keys.ini`, or `BBC_INTIMACY_TOASTS_INI`.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Instant, SystemTime};

const CHECK_EVERY_MS: u128 = 1_000;
/// Caps the "not in the file" log lines (dynamic texts differ every time).
const MAX_UNLISTED_LOGGED: usize = 500;

/// A `{}` line, split at its `{}`s.
struct Template {
    from: Vec<String>,
    to: Vec<String>,
}

#[derive(Default)]
struct Table {
    exact: HashMap<String, String>,
    templates: Vec<Template>,
}

struct Store {
    table: Option<Table>,
    last_check: Option<Instant>,
    mtime: Option<SystemTime>,
    loaded_once: bool,
    /// Texts already logged as having no line.
    unlisted: BTreeSet<String>,
}

static STORE: Mutex<Store> = Mutex::new(Store { table: None, last_check: None, mtime: None, loaded_once: false, unlisted: BTreeSet::new() });

pub fn ini_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("BBC_INTIMACY_TOASTS_INI").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    Some(crate::keybinds::ini_path()?.with_file_name("intimacy-toasts.ini"))
}

/// Splits `line` into its built-in text and the replacement: at ` = ` if there is one (so a text
/// may hold `=`), else at the first `=`.
fn split_line(line: &str) -> Option<(&str, &str)> {
    let (k, v) = line.split_once(" = ").or_else(|| line.split_once('='))?;
    Some((k.trim(), v.trim()))
}

fn parse(text: &str) -> Table {
    let mut table = Table::default();
    let mut in_toasts = true;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_toasts = line.eq_ignore_ascii_case("[toasts]");
            continue;
        }
        if !in_toasts {
            continue;
        }
        let Some((from, to)) = split_line(line) else { continue };
        if from.is_empty() || to.is_empty() {
            continue;
        }
        if from.contains("{}") {
            let from: Vec<String> = from.split("{}").map(str::to_owned).collect();
            let to: Vec<String> = to.split("{}").map(str::to_owned).collect();
            table.templates.push(Template { from, to });
        } else {
            table.exact.insert(from.to_owned(), to.to_owned());
        }
    }
    // Longest literal text first: the most specific line wins.
    table.templates.sort_by_key(|t| std::cmp::Reverse(t.from.iter().map(String::len).sum::<usize>()));
    table
}

/// `input` matched against a template: the parts its `{}`s stand for, or `None`.
fn captures<'a>(from: &[String], input: &'a str) -> Option<Vec<&'a str>> {
    let (first, last) = (from.first()?, from.last()?);
    if from.len() < 2 || !input.starts_with(first.as_str()) || input.len() < first.len() + last.len() || !input.ends_with(last.as_str()) {
        return None;
    }
    let mut rest = &input[first.len()..input.len() - last.len()];
    let mut caps = Vec::with_capacity(from.len() - 1);
    for part in &from[1..from.len() - 1] {
        if part.is_empty() {
            return None; // `{}{}`: where one ends is unknowable
        }
        let pos = rest.find(part.as_str())?;
        caps.push(&rest[..pos]);
        rest = &rest[pos + part.len()..];
    }
    caps.push(rest);
    Some(caps)
}

fn fill(to: &[String], caps: &[&str]) -> String {
    let mut out = String::new();
    for (i, part) in to.iter().enumerate() {
        out.push_str(part);
        if i + 1 < to.len() {
            out.push_str(caps.get(i).copied().unwrap_or(""));
        }
    }
    out
}

impl Table {
    fn apply(&self, s: &str) -> Option<String> {
        if let Some(v) = self.exact.get(s) {
            return Some(v.clone());
        }
        self.templates.iter().find_map(|t| captures(&t.from, s).map(|c| fill(&t.to, &c)))
    }
}

fn refresh(st: &mut Store) {
    let now = Instant::now();
    if st.last_check.is_some_and(|t| now.duration_since(t).as_millis() < CHECK_EVERY_MS) {
        return;
    }
    st.last_check = Some(now);
    let Some(path) = ini_path() else { return };
    let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    if st.loaded_once && mtime == st.mtime {
        return;
    }
    st.loaded_once = true;
    st.mtime = mtime;
    let table = match std::fs::read_to_string(&path) {
        Ok(text) => parse(&text),
        Err(_) => Table::default(),
    };
    tracing::info!("intimacy[toasts]: {} read ({} exact, {} with {{}})", path.display(), table.exact.len(), table.templates.len());
    st.table = Some(table);
}

/// `s` as `intimacy-toasts.ini` says, else unchanged.
pub fn apply(s: &str) -> Cow<'_, str> {
    if s.is_empty() {
        return Cow::Borrowed(s);
    }
    let Ok(mut st) = STORE.lock() else { return Cow::Borrowed(s) };
    refresh(&mut st);
    match st.table.as_ref().and_then(|t| t.apply(s)) {
        Some(v) => Cow::Owned(v),
        None => {
            // Once per text, so a toast built in a way the starter file missed can be added.
            if st.unlisted.len() < MAX_UNLISTED_LOGGED && !st.unlisted.contains(s) {
                st.unlisted.insert(s.to_owned());
                tracing::info!("intimacy[toasts]: not in intimacy-toasts.ini: {s:?}");
            }
            Cow::Borrowed(s)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_lines_templates_and_blanks() {
        let t = parse(
            "; comment\n[toasts]\nLucia is busy - watch and get paid = Enjoy the show\n\
             {} must be within {} m = Get closer to {} ({} m)\n\
             Paid ${} = \n\
             [other]\nIgnored = nope\n",
        );
        assert_eq!(t.apply("Lucia is busy - watch and get paid").as_deref(), Some("Enjoy the show"));
        assert_eq!(t.apply("Lucia must be within 15 m").as_deref(), Some("Get closer to Lucia (15 m)"));
        assert_eq!(t.apply("Paid $40"), None, "an empty right side keeps the built-in text");
        assert_eq!(t.apply("Ignored"), None, "only [toasts] counts");
        assert_eq!(t.apply("Something else"), None);
    }

    #[test]
    fn placeholders_can_be_dropped_or_text_can_hold_equals() {
        let t = parse("[toasts]\nNo {} near {} = Nobody around\nA = B = C\n");
        assert_eq!(t.apply("No man near Lucia").as_deref(), Some("Nobody around"));
        assert_eq!(t.apply("A").as_deref(), Some("B = C"));
    }

    #[test]
    fn chosen_names_show_in_custom_text_and_in_what_fills_it() {
        // What `undress::request_toast` does: this file first, then `lang::tr` (names).
        let t = parse("[toasts]\nLucia is busy - watch and get paid = Lucia is earning, Jason\n{} must be within {} m = Find {}\n");
        bbc_mods::display_names::set("Jay", "Lu");
        let shown = |s: &str| bbc_mods::lang::tr(&t.apply(s).unwrap_or_else(|| s.to_owned())).into_owned();
        assert_eq!(shown("Lucia is busy - watch and get paid"), "Lu is earning, Jay");
        assert_eq!(shown("Lucia must be within 15 m"), "Find Lu");
        assert_eq!(shown("Not listed, Lucia"), "Not listed, Lu");
        bbc_mods::display_names::set("Jason", "Lucia");
    }

    #[test]
    fn the_most_specific_template_wins() {
        let t = parse("[toasts]\n{} paid = short\n{} paid you ${} = long\n");
        assert_eq!(t.apply("He paid you $50").as_deref(), Some("long"));
        assert_eq!(t.apply("He paid").as_deref(), Some("short"));
    }
}
