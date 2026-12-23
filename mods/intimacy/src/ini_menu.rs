//! Mod Settings tabs for `intimacy-tuning.ini`: one horizontal tab per `[section]` (LB / RB), one
//! row per setting in it (Up / Down).
//!
//! The rows come from the documented defaults ([`crate::tuning::default_ini_text`]), so every
//! setting the INI knows is listed, including the ones that are commented out (at their default).
//! The value shown is the file's. A change rewrites that one line of the file (uncommenting it if
//! needed) and reloads it at once, so the file and the menu always agree and hand edits still work.
//!
//! - `true` / `false` settings are switches.
//! - Number settings step through a list around their default (a `min, max` pair is two rows).
//! - Text settings (names, animation hashes, `[sounds]` folders) are shown read-only: edit them in
//!   the file.

use std::fs;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Bool { on_word: &'static str, off_word: &'static str },
    /// One number of the value (`part` of `parts`, comma-separated).
    Num { part: usize, parts: usize, int: bool, decimals: usize, lo: f64, hi: f64, step: f64 },
    /// One of a fixed set of words (`style = drip | spray`).
    Pick { options: &'static [&'static str] },
    Text,
}

/// Word settings with a known set of values: `(section, key, values)`.
const PICKS: [(&str, &str, &[&str]); 2] =
    [("mess", "style", &["drip", "spray"]), ("cash_menu", "partner_wallet", &["auto", "purse"])];

#[derive(Clone, Debug)]
struct Item {
    section: String,
    key: String,
    default: String,
    kind: Kind,
}

/// A parsed `key = value` line (active or `; key = value`).
#[derive(Debug, PartialEq)]
struct KeyLine<'a> {
    key: &'a str,
    value: &'a str,
    commented: bool,
}

fn section_header(line: &str) -> Option<String> {
    let l = line.trim();
    l.strip_prefix('[').and_then(|l| l.strip_suffix(']')).map(|n| n.trim().to_ascii_lowercase())
}

/// `key = value` or `; key = value` (a single lowercase identifier before `=`); prose comments
/// return `None`. The value has any inline `; comment` removed.
fn key_line(line: &str) -> Option<KeyLine<'_>> {
    let mut l = line.trim();
    let commented = l.starts_with(';') || l.starts_with('#');
    if commented {
        l = l[1..].trim_start();
    }
    let (k, v) = l.split_once('=')?;
    let k = k.trim();
    let mut chars = k.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    let v = v.split(';').next().unwrap_or("").trim();
    // A commented line is a setting only if its value is one value or a comma list of them;
    // `; dict = the animation dictionary, ...` is prose.
    if commented && !is_value_like(v) {
        return None;
    }
    Some(KeyLine { key: k, value: v, commented })
}

fn is_value_like(v: &str) -> bool {
    v.split(',').all(|p| {
        let p = p.trim();
        !p.contains(char::is_whitespace) && !p.ends_with('.') && p.len() <= 40
    })
}

/// Name parts of settings that are fractional even when written as `1` (`speed = 1`).
const FLOAT_HINTS: [&str; 11] =
    ["speed", "scale", "volume", "sensitivity", "ease", "chance", "alpha", "color", "mix", "fall", "gain"];
/// Name parts of whole-number settings that are never on/off, even at `0` / `1`.
const COUNT_HINTS: [&str; 12] =
    ["count", "max", "min", "boost", "per", "people", "radius", "once", "step", "delay", "limit", "pay"];
const UNIT_SUFFIXES: [&str; 9] = ["ms", "secs", "seconds", "m", "meters", "metres", "deg", "degrees", "usd"];

fn has_hint(key: &str, hints: &[&str]) -> bool {
    key.split('_').any(|w| hints.iter().any(|h| w.starts_with(h)))
}

/// `0` / `1` settings that are switches (`getup_reverse = 1`, `police_join = 1`).
fn is_flag(key: &str, default: &str) -> bool {
    matches!(default.trim(), "0" | "1")
        && !has_hint(key, &FLOAT_HINTS)
        && !has_hint(key, &COUNT_HINTS)
        && !key.rsplit('_').next().is_some_and(|w| UNIT_SUFFIXES.contains(&w) || w == "hz")
}

fn bool_words(v: &str) -> Option<(&'static str, &'static str)> {
    match v.to_ascii_lowercase().as_str() {
        "true" | "false" => Some(("true", "false")),
        "on" | "off" => Some(("on", "off")),
        "yes" | "no" => Some(("yes", "no")),
        _ => None,
    }
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "true" | "on" | "yes" | "1" => Some(true),
        "false" | "off" | "no" | "0" => Some(false),
        _ => None,
    }
}

fn numbers(v: &str) -> Option<Vec<f64>> {
    if v.trim().is_empty() || v.trim_start().starts_with("0x") || v.trim_start().starts_with("0X") {
        return None;
    }
    v.split(',').map(|p| p.trim().parse::<f64>().ok().filter(|x| x.is_finite())).collect()
}

fn decimals_of(v: &str) -> usize {
    v.split(',').map(|p| p.trim().split_once('.').map_or(0, |(_, d)| d.len())).max().unwrap_or(0)
}

/// 1, 2 or 5 times a power of ten, at least `x`.
fn nice_step(x: f64) -> f64 {
    if x <= 0.0 {
        return 1.0;
    }
    let p = 10f64.powf(x.log10().floor());
    let m = x / p;
    let n = if m <= 1.0 {
        1.0
    } else if m <= 2.0 {
        2.0
    } else if m <= 5.0 {
        5.0
    } else {
        10.0
    };
    n * p
}

fn step_decimals(step: f64) -> usize {
    let mut d = 0;
    while d < 6 && ((step * 10f64.powi(d as i32)).round() - step * 10f64.powi(d as i32)).abs() > 1e-9 {
        d += 1;
    }
    d
}

/// The kind of a setting from its default value (and the file's, if the default is empty).
fn classify(key: &str, default: &str) -> Vec<Kind> {
    if let Some((on_word, off_word)) = bool_words(default) {
        return vec![Kind::Bool { on_word, off_word }];
    }
    if is_flag(key, default) {
        return vec![Kind::Bool { on_word: "1", off_word: "0" }];
    }
    let Some(nums) = numbers(default) else { return vec![Kind::Text] };
    let parts = nums.len();
    let int = decimals_of(default) == 0 && !has_hint(key, &FLOAT_HINTS);
    let unit = key.contains("chance") || key.contains("alpha") || key.contains("color") || key.contains("mix");
    nums.iter()
        .enumerate()
        .map(|(part, &d)| {
            let base = if d.abs() > 0.0 { d.abs() } else { 1.0 };
            let hi = if unit && d <= 1.0 { 1.0 } else { (base * 4.0).max(if int { 4.0 } else { 1.0 }) };
            let lo = if d < 0.0 { -hi } else { 0.0 };
            let mut step = nice_step((hi - lo) / 40.0);
            if int {
                step = step.max(1.0).round();
            }
            let decimals = if int { 0 } else { decimals_of(default).max(step_decimals(step)).max(1) };
            Kind::Num { part, parts, int, decimals, lo, hi, step }
        })
        .collect()
}

/// Every setting in the documented defaults, in file order.
fn schema(defaults: &str) -> Vec<Item> {
    let mut out = Vec::new();
    let mut section = String::new();
    for line in defaults.lines() {
        if let Some(s) = section_header(line) {
            section = s;
            continue;
        }
        if section.is_empty() {
            continue;
        }
        let Some(kl) = key_line(line) else { continue };
        if out.iter().any(|i: &Item| i.section == section && i.key == kl.key) {
            continue;
        }
        let kinds = match PICKS.iter().find(|(s, k, _)| *s == section && *k == kl.key) {
            Some((_, _, options)) => vec![Kind::Pick { options }],
            None => classify(kl.key, kl.value),
        };
        for kind in kinds {
            out.push(Item { section: section.clone(), key: kl.key.to_owned(), default: kl.value.to_owned(), kind });
        }
    }
    out
}

/// The prose comment lines above each key of the defaults: `(section, key) -> help`.
fn help_texts(defaults: &str) -> Vec<((String, String), String)> {
    let mut out = Vec::new();
    let mut section = String::new();
    let mut block: Vec<String> = Vec::new();
    let mut last_was_key = false;
    for line in defaults.lines() {
        if let Some(s) = section_header(line) {
            section = s;
            block.clear();
            continue;
        }
        let t = line.trim();
        if let Some(kl) = key_line(t) {
            out.push(((section.clone(), kl.key.to_owned()), block.join(" ")));
            last_was_key = true;
        } else if let Some(c) = t.strip_prefix(';') {
            if last_was_key {
                block.clear();
            }
            block.push(c.trim().to_owned());
            last_was_key = false;
        } else if t.is_empty() {
            block.clear();
            last_was_key = false;
        }
    }
    out
}

/// The tab title of a section: `npc_sex` -> `NPC Sex`.
fn tab_title(section: &str) -> String {
    section
        .split('_')
        .map(|w| match w {
            "npc" | "pov" | "fx" => w.to_ascii_uppercase(),
            "getup" => "Get-Up".to_owned(),
            _ => {
                let mut c = w.chars();
                c.next().map_or(String::new(), |f| f.to_ascii_uppercase().to_string() + c.as_str())
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A row label: `shake_strength_degrees` -> `Shake strength (deg)`.
fn row_label(key: &str, kind: &Kind) -> String {
    let mut words: Vec<&str> = key.split('_').collect();
    let unit = match words.last().copied() {
        Some("ms") => Some("ms"),
        Some("secs" | "seconds") => Some("s"),
        Some("m" | "meters" | "metres") => Some("m"),
        Some("deg" | "degrees") => Some("deg"),
        Some("usd") => Some("$"),
        Some("hz") => Some("Hz"),
        _ => None,
    };
    let unit = if words.len() > 1 { unit } else { None };
    if unit.is_some() {
        words.pop();
    }
    let words: Vec<String> = words
        .iter()
        .map(|w| match *w {
            "npc" | "pov" | "fx" | "usb" => w.to_ascii_uppercase(),
            _ => (*w).to_owned(),
        })
        .collect();
    let mut s = words.join(" ");
    if let Some(f) = s.get(..1) {
        s = f.to_ascii_uppercase() + &s[1..];
    }
    if let Kind::Num { part, parts, .. } = kind
        && *parts > 1
    {
        let tag = match (*parts, *part, key.contains("color")) {
            (2, 0, _) => "min".to_owned(),
            (2, 1, _) => "max".to_owned(),
            (3, p, true) => ["red", "green", "blue"][p].to_owned(),
            (_, p, _) => format!("{}", p + 1),
        };
        s = format!("{s} {tag}");
    }
    if let Some(u) = unit {
        s = format!("{s} ({u})");
    }
    s
}

fn format_num(v: f64, int: bool, decimals: usize) -> String {
    if int { format!("{}", v.round() as i64) } else { format!("{v:.decimals$}") }
}

/// The values a number row steps through, with the current and default values always included.
fn num_values(kind: &Kind, current: f64, default: f64) -> Vec<String> {
    let Kind::Num { int, decimals, lo, hi, step, .. } = *kind else { return Vec::new() };
    let mut vals: Vec<f64> = Vec::new();
    let mut i = 0u32;
    loop {
        let v = lo + step * f64::from(i);
        if v > hi + step * 1e-6 || i > 400 {
            break;
        }
        vals.push(v);
        i += 1;
    }
    for extra in [current, default] {
        if !vals.iter().any(|v| (v - extra).abs() < step * 1e-3) {
            vals.push(extra);
        }
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let mut out: Vec<String> = vals.into_iter().map(|v| format_num(v, int, decimals)).collect();
    out.dedup();
    out
}

// ---------------------------------------------------------------- live state

static ITEMS: OnceLock<Vec<Item>> = OnceLock::new();

struct FileCache {
    checked: Option<Instant>,
    mtime: Option<SystemTime>,
    /// Active `(section, key, value)` lines of the file.
    values: Vec<(String, String, String)>,
}

static CACHE: Mutex<FileCache> = Mutex::new(FileCache { checked: None, mtime: None, values: Vec::new() });

fn file_values(text: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut section = String::new();
    for line in text.lines() {
        if let Some(s) = section_header(line) {
            section = s;
        } else if let Some(kl) = key_line(line)
            && !kl.commented
        {
            out.push((section.clone(), kl.key.to_owned(), kl.value.to_owned()));
        }
    }
    out
}

fn refresh_cache(force: bool) {
    let Some(path) = crate::tuning::ini_path() else { return };
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if !force && c.checked.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
        return;
    }
    c.checked = Some(Instant::now());
    let mtime = fs::metadata(&path).and_then(|m| m.modified()).ok();
    if !force && mtime.is_some() && mtime == c.mtime {
        return;
    }
    c.mtime = mtime;
    c.values = fs::read_to_string(&path).map(|t| file_values(&t)).unwrap_or_default();
}

/// The setting's value now: the file's active line, else its default.
fn current_text(item: &Item) -> String {
    refresh_cache(false);
    let c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    c.values
        .iter()
        .rev()
        .find(|(s, k, _)| *s == item.section && *k == item.key)
        .map_or_else(|| item.default.clone(), |(_, _, v)| v.clone())
}

/// `text` with `[section] key = value` set: the active line is rewritten, else a commented
/// `; key = …` line of that section is uncommented, else the line is added at the end of the
/// section (or a new section at the end of the file). Line endings are kept.
fn set_in_text(text: &str, section: &str, key: &str, value: &str) -> String {
    let crlf = text.contains("\r\n");
    let mut lines: Vec<String> = text.replace("\r\n", "\n").split('\n').map(str::to_owned).collect();
    let mut cur = String::new();
    let (mut active, mut commented, mut sec_start, mut sec_last) = (None, None, None, None);
    for (i, line) in lines.iter().enumerate() {
        if let Some(s) = section_header(line) {
            cur = s;
            if cur == section && sec_start.is_none() {
                sec_start = Some(i);
                sec_last = Some(i);
            }
            continue;
        }
        if cur != section {
            continue;
        }
        if !line.trim().is_empty() {
            sec_last = Some(i);
        }
        if let Some(kl) = key_line(line)
            && kl.key == key
        {
            if kl.commented {
                commented.get_or_insert(i);
            } else {
                active = Some(i);
            }
        }
    }
    let new_line = format!("{key} = {value}");
    if let Some(i) = active {
        // Keep an inline comment after the value.
        let tail = lines[i].split_once(';').map(|(_, c)| format!(" ;{c}")).unwrap_or_default();
        lines[i] = format!("{new_line}{tail}");
    } else if let Some(i) = commented {
        lines[i] = new_line;
    } else if let Some(i) = sec_last {
        lines.insert(i + 1, new_line);
    } else {
        if lines.last().is_some_and(|l| !l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push(format!("[{section}]"));
        lines.push(new_line);
        lines.push(String::new());
    }
    let out = lines.join("\n");
    if crlf { out.replace('\n', "\r\n") } else { out }
}

fn write_value(item: &Item, value: &str) {
    let Some(path) = crate::tuning::ini_path() else { return };
    let text = fs::read_to_string(&path).unwrap_or_default();
    let new = set_in_text(&text, &item.section, &item.key, value);
    if let Err(e) = fs::write(&path, new) {
        tracing::warn!("intimacy[menu]: could not save {}: {e}", path.display());
        return;
    }
    tracing::info!("intimacy[menu]: [{}] {} = {value}", item.section, item.key);
    refresh_cache(true);
    crate::tuning::reload_now();
}

fn item(id: usize) -> Option<&'static Item> {
    ITEMS.get()?.get(id)
}

fn sw_get(id: usize) -> bool {
    item(id).and_then(|i| parse_bool(&current_text(i)).or_else(|| parse_bool(&i.default))).unwrap_or(false)
}

fn sw_set(id: usize, on: bool) {
    let Some(i) = item(id) else { return };
    let Kind::Bool { on_word, off_word } = i.kind else { return };
    write_value(i, if on { on_word } else { off_word });
}

/// The current number of a number row (its part of the value), else the default's.
fn num_now(i: &Item, part: usize) -> (f64, f64) {
    let pick = |v: &str| numbers(v).and_then(|n| n.get(part).copied());
    let d = pick(&i.default).unwrap_or(0.0);
    (pick(&current_text(i)).unwrap_or(d), d)
}

fn ch_values(id: usize) -> Vec<String> {
    let Some(i) = item(id) else { return Vec::new() };
    match i.kind {
        Kind::Pick { options } => options.iter().map(|o| (*o).to_owned()).collect(),
        Kind::Num { part, .. } => {
            let (c, d) = num_now(i, part);
            num_values(&i.kind, c, d)
        }
        _ => {
            let v = current_text(i);
            vec![if v.is_empty() { "(none)".to_owned() } else { v }]
        }
    }
}

fn ch_get(id: usize) -> usize {
    let Some(i) = item(id) else { return 0 };
    if let Kind::Pick { options } = i.kind {
        let now = current_text(i).to_ascii_lowercase();
        return options.iter().position(|o| *o == now).unwrap_or(0);
    }
    let Kind::Num { part, int, decimals, .. } = i.kind else { return 0 };
    let (c, _) = num_now(i, part);
    let now = format_num(c, int, decimals);
    ch_values(id).iter().position(|v| *v == now).unwrap_or(0)
}

fn ch_set(id: usize, idx: usize) {
    let Some(i) = item(id) else { return };
    if let Kind::Pick { options } = i.kind {
        if let Some(o) = options.get(idx) {
            write_value(i, o);
        }
        return;
    }
    let Kind::Num { part, parts, .. } = i.kind else { return };
    let Some(v) = ch_values(id).get(idx).cloned() else { return };
    let cur = current_text(i);
    let src = if numbers(&cur).is_some_and(|n| n.len() == parts) { cur } else { i.default.clone() };
    let mut pieces: Vec<String> = src.split(',').map(|p| p.trim().to_owned()).collect();
    if part < pieces.len() {
        pieces[part] = v;
    }
    write_value(i, &pieces.join(", "));
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// Registers one Mod Settings tab per `intimacy-tuning.ini` section (call once, after the main
/// Intimacy tab so that one stays first).
pub fn register() {
    let defaults = crate::tuning::default_ini_text();
    let items = schema(&defaults);
    let helps = help_texts(&defaults);
    let items = ITEMS.get_or_init(|| items);
    let mut tabs = 0;
    let mut last_section = "";
    for (id, it) in items.iter().enumerate() {
        if it.section != last_section {
            tabs += 1;
            last_section = &it.section;
        }
        let group = leak(tab_title(&it.section));
        let part = match it.kind {
            Kind::Num { part, parts, .. } if parts > 1 => format!(".{part}"),
            _ => String::new(),
        };
        let key = leak(format!("tuning.{}.{}{part}", it.section, it.key));
        let label = leak(row_label(&it.key, &it.kind));
        let mut help = helps
            .iter()
            .find(|((s, k), _)| *s == it.section && *k == it.key)
            .map(|(_, h)| h.clone())
            .unwrap_or_default();
        if it.kind == Kind::Text {
            help = format!("{help} Edit it in intimacy-tuning.ini.").trim().to_owned();
        }
        if help.len() > 240 {
            let cut = help.char_indices().nth(237).map_or(help.len(), |(i, _)| i);
            help = format!("{}...", &help[..cut]);
        }
        let help = leak(help);
        match it.kind {
            Kind::Bool { .. } => {
                bbc_mods::switches::register_indexed_switch(group, key, label, help, id, sw_get, sw_set);
            }
            _ => bbc_mods::switches::register_indexed_choice(group, key, label, help, id, ch_values, ch_get, ch_set),
        }
    }
    tracing::info!("intimacy[menu]: {} tuning setting row(s) in {tabs} tab(s)", items.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_setting_gets_a_row_and_sections_become_tabs() {
        let d = crate::tuning::default_ini_text();
        let items = schema(&d);
        assert!(items.len() > 100, "{}", items.len());
        let mut secs: Vec<&str> = items.iter().map(|i| i.section.as_str()).collect();
        secs.dedup();
        for s in ["finisher", "mess", "sounds", "npc_sex", "sex_crowd"] {
            assert!(secs.contains(&s), "{s} missing from {secs:?}");
        }
        // Each section is one contiguous run (one tab).
        let mut seen = secs.clone();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), secs.len());
    }

    #[test]
    fn key_lines_skip_prose() {
        assert_eq!(key_line("speed_step = 0.2 ; step"), Some(KeyLine { key: "speed_step", value: "0.2", commented: false }));
        assert_eq!(key_line("; pay_small_min = 20"), Some(KeyLine { key: "pay_small_min", value: "20", commented: true }));
        assert_eq!(key_line("; Speeds are animation speed multipliers (1.0 = normal)."), None);
        assert_eq!(key_line("; Chance (0.0 - 1.0) her yell is disgusted"), None);
    }

    #[test]
    fn kinds_labels_and_values() {
        assert_eq!(classify("getup", "true"), vec![Kind::Bool { on_word: "true", off_word: "false" }]);
        assert_eq!(classify("female_dict", ""), vec![Kind::Text]);
        assert_eq!(classify("getup_reverse", "1"), vec![Kind::Bool { on_word: "1", off_word: "0" }]);
        assert!(matches!(classify("check_secs", "1")[0], Kind::Num { .. }));
        assert!(matches!(classify("speed", "1")[0], Kind::Num { int: false, .. }));
        assert!(matches!(classify("max_people", "1")[0], Kind::Num { int: true, .. }));
        assert_eq!(key_line("; enabled = 0 brings back Jason's Cut instead."), None);
        assert_eq!(key_line("; color = -1   No tint: the effect's own colour."), None);
        assert_eq!(classify("clip", "0xCCB80502"), vec![Kind::Text]);
        let pair = classify("jason_pay", "60, 250");
        assert_eq!(pair.len(), 2);
        assert_eq!(row_label("jason_pay", &pair[1]), "Jason pay max");
        assert_eq!(row_label("shake_strength_degrees", &classify("x", "3")[0]), "Shake strength (deg)");
        assert_eq!(tab_title("npc_sex"), "NPC Sex");
        assert_eq!(tab_title("sex_crowd"), "Sex Crowd");

        let k = &classify("build_ms", "2500")[0];
        let v = num_values(k, 2500.0, 2500.0);
        assert!(v.contains(&"2500".to_owned()) && v.contains(&"0".to_owned()) && v.len() <= 60, "{v:?}");
        // An off-grid current value is still listed.
        assert!(num_values(k, 2537.0, 2500.0).contains(&"2537".to_owned()));
        let c = &classify("female_disgusted_chance", "0.3")[0];
        let v = num_values(c, 0.5, 0.3);
        assert_eq!(v.last().map(String::as_str), Some("1.00"), "{v:?}");
        assert!(v.contains(&"0.50".to_owned()));
    }

    #[test]
    fn set_in_text_rewrites_uncomments_or_adds() {
        let t = "[a]\r\nx = 1 ; note\r\n; y = 2\r\n\r\n[b]\r\nz = 3\r\n";
        let r = set_in_text(t, "a", "x", "5");
        assert!(r.contains("x = 5 ; note\r\n"), "{r:?}");
        let r = set_in_text(t, "a", "y", "7");
        assert!(r.contains("\r\ny = 7\r\n") && !r.contains("; y"), "{r:?}");
        let r = set_in_text(t, "b", "w", "9");
        assert!(r.contains("z = 3\r\nw = 9"), "{r:?}");
        let r = set_in_text(t, "c", "q", "1");
        assert!(r.contains("[c]\r\nq = 1"), "{r:?}");
        // Same key name in another section is left alone.
        let r = set_in_text("[a]\nk = 1\n[b]\nk = 2\n", "b", "k", "8");
        assert_eq!(r, "[a]\nk = 1\n[b]\nk = 8\n");
    }
}
