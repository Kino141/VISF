//! The homes of VI Interiors that this mod knows: matched by name, with their furniture places, doors, facts and walk net.
//! Built once, off the script frame: every file read happens here.

use std::path::PathBuf;
use std::sync::Arc;

use crate::data::{DOORS, Door, HOMES, Home, PLACES_OF, RECIPES_15, SQUATS, Span};
use crate::rules::{self, Facts};
use crate::vi::{self, Vi};
use crate::ways::{self, At, Net};

pub struct Known {
    /// VI Interiors' index.
    pub vi: i32,
    pub home: &'static Home,
    pub places: &'static Span,
    /// A place on its floor, a step inside.
    pub at: At,
    pub facts: Facts,
    pub doors: Vec<&'static Door>,
    pub net: Arc<Net>,
}

impl Known {
    /// Metres to the nearest of its doors (at chest height).
    pub fn to_door(&self, p: At) -> f32 {
        self.doors.iter().map(|o| ways::apart(p, At::new(o.x, o.y, o.z + 1.0))).fold(999.0, f32::min)
    }

    pub fn door_points(&self) -> Vec<At> {
        self.doors.iter().map(|o| At::new(o.x, o.y, o.z + 1.0)).collect()
    }
}

fn hypot(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).sqrt()
}

/// Is it still furnished as in VI Interiors 0.7.1-win.15 and win.16? The size of its recipe file tells.
fn as15(roots: &[PathBuf], home: &str) -> bool {
    for r in roots {
        let f = r.join("addon-packs").join("recipes").join(format!("{home}.recipe"));
        if let Ok(m) = std::fs::metadata(&f) {
            return RECIPES_15.iter().any(|o| o.name == home && o.size == m.len());
        }
    }
    false
}

/// Who lives there and the net of places they walk over: the player's own copy.
fn people_file(roots: &[PathBuf], home: &str) -> Option<String> {
    for r in roots {
        let packs = r.join("addon-packs");
        for f in [packs.join("people").join(format!("{home}.json")), packs.join("recipes").join(format!("{home}.people.json"))] {
            if let Ok(text) = std::fs::read_to_string(&f)
                && !ways::read(&text).is_empty()
            {
                return Some(text);
            }
        }
    }
    None
}

fn span(name: &str) -> Option<&'static Span> {
    PLACES_OF.iter().find(|p| p.name == name)
}

fn doors_of(name: &str) -> Vec<&'static Door> {
    DOORS.iter().filter(|o| o.name == name).collect()
}

/// Which table entry a home of VI Interiors is, as the original decides it.
fn matched(roots: &[PathBuf], name: &str, at: At, people: Option<&str>) -> Option<(&'static Home, &'static Span, Vec<&'static Door>)> {
    let mut home = HOMES.iter().find(|h| h.name == name)?;
    let made = format!("{name}{}", if as15(roots, name) { "/15" } else { "/17" });
    // From win.15 on the people file has the ways out: then the newer layouts.
    if let Some(p) = span(&made).filter(|_| people.is_some_and(|t| t.contains("\"exits\""))) {
        if let Some(s) = SQUATS.iter().find(|s| s.name == name) {
            home = s;
        }
        return Some((home, p, doors_of(&made)));
    }
    // A home that VI Interiors turned round has two entries: the one whose door is nearest to its place inside.
    let mut places: Option<&'static Span> = None;
    let mut doors: Vec<&'static Door> = Vec::new();
    for as_ in [name.to_owned(), format!("{name}/2")] {
        let have = doors.iter().map(|o| hypot(o.x, o.y, at.x, at.y)).fold(999.0, f32::min);
        let d = DOORS.iter().filter(|o| o.name == as_).map(|o| hypot(o.x, o.y, at.x, at.y)).fold(999.0, f32::min);
        if places.is_some() && d >= have {
            continue;
        }
        places = span(&as_);
        doors = doors_of(&as_);
    }
    places.map(|p| (home, p, doors))
}

pub struct Found {
    pub homes: Vec<Known>,
    pub pick_only: usize,
    pub with_net: usize,
}

/// Every home of VI Interiors that the tables know. Reads files: not on the script frame.
pub fn find(v: &Vi) -> Found {
    let roots = vi::data_roots();
    let mut out = Found { homes: Vec::new(), pick_only: 0, with_net: 0 };
    for i in 0..v.count() {
        let Some(name) = v.name(i) else { continue };
        if !HOMES.iter().any(|h| h.name == name) {
            continue;
        }
        let Some(p) = v.place(i) else { continue };
        let at = At::new(p[0], p[1], p[2]);
        let text = people_file(&roots, &name);
        let Some((home, places, doors)) = matched(&roots, &name, at, text.as_deref()) else { continue };
        let net = text.map(|t| ways::read(&t)).unwrap_or_default();
        let facts = rules::facts(home);
        if facts.pick_only && v.lock_as(i, 2) {
            out.pick_only += 1;
        }
        out.with_net += usize::from(!net.is_empty());
        out.homes.push(Known { vi: i, home, places, at, facts, doors, net: Arc::new(net) });
    }
    out
}

/// The nearest known home within `within` metres of `p` (0 when the player is inside it).
pub fn nearest(homes: &[Known], p: At, inside: i32, within: f32) -> Option<&Known> {
    let mut best = None;
    let mut bd = within;
    for k in homes {
        let d = if inside == k.vi { 0.0 } else { ways::apart(p, k.at).min(k.to_door(p)) };
        if d < bd {
            bd = d;
            best = Some(k);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_home_in_the_tables_has_places_and_doors_somewhere() {
        for h in HOMES.iter() {
            let any = [h.name.to_owned(), format!("{}/15", h.name), format!("{}/17", h.name)]
                .iter()
                .any(|n| span(n).is_some() && !doors_of(n).is_empty());
            assert!(any, "{}", h.name);
        }
    }

    #[test]
    fn spans_stay_inside_the_places() {
        for s in &PLACES_OF {
            assert!((s.first + s.count) as usize <= crate::data::PLACES.len(), "{}", s.name);
        }
    }

    #[test]
    fn matches_the_newest_layout_when_the_people_file_has_exits() {
        let h = &HOMES[0];
        let at = DOORS.iter().find(|d| d.name == h.name).map(|d| At::new(d.x, d.y, d.z)).unwrap();
        let (_, p, _) = matched(&[], h.name, at, Some(r#"{"exits": []}"#)).unwrap();
        assert!(p.name.ends_with("/17") || p.name == h.name, "{}", p.name);
        let (_, p, doors) = matched(&[], h.name, at, None).unwrap();
        assert!(!p.name.contains("/1") && !doors.is_empty());
    }
}
