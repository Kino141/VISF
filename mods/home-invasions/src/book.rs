//! What the player took where: `home-invasions-book.ini` beside `home-invasions.ini`. Minutes of play, this player's seed
//! (what lies where, until the week is over), and each home emptied with the minute it was. Read and written on threads
//! of their own, never on the script frame.
//!
//! The same lines as `HomeInvasions.sav` of the original: `minutes 123.4`, `seed 42`, `int_home_x 100.0`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    pub minutes: f64,
    pub seed: u64,
    pub done: HashMap<String, f64>,
}

impl Book {
    pub fn parse(text: &str) -> Self {
        let mut b = Book::default();
        for line in text.lines() {
            let mut w = line.split_whitespace();
            let (Some(name), Some(v)) = (w.next(), w.next().and_then(|v| v.parse::<f64>().ok())) else { continue };
            match name {
                "minutes" => b.minutes = v,
                "seed" => b.seed = v as u64,
                _ => {
                    b.done.insert(name.to_owned(), v);
                }
            }
        }
        b
    }

    /// Only the homes still empty (`empty_for` minutes).
    pub fn text(&self, empty_for: f64) -> String {
        let mut names: Vec<_> = self.done.iter().filter(|(_, at)| self.minutes - **at < empty_for).collect();
        names.sort_by(|a, b| a.0.cmp(b.0));
        let mut s = format!("minutes {:.1}\nseed {}\n", self.minutes, self.seed);
        for (n, at) in names {
            s.push_str(&format!("{n} {at:.1}\n"));
        }
        s
    }

    pub fn empty(&self, home: &str, empty_for: f64) -> bool {
        self.done.get(home).is_some_and(|at| self.minutes - at < empty_for)
    }

    /// The same until the week (`empty_for` minutes, an hour at least) is over: walking away and back rolls nothing new.
    pub fn week(&self, empty_for: f64) -> u64 {
        (self.minutes / empty_for.max(60.0)) as u64
    }
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);
static FILE: OnceLock<Option<PathBuf>> = OnceLock::new();

fn file() -> Option<PathBuf> {
    FILE.get_or_init(|| addon_sdk::settings::path().map(|p| p.with_file_name("home-invasions-book.ini"))).clone()
}

/// Reads the book on a thread of its own; until it is read, [`with`] gives `None`.
pub fn load() {
    std::thread::spawn(|| {
        let mut b = file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| Book::parse(&t)).unwrap_or_default();
        if b.seed == 0 {
            b.seed = addon_sdk::now_ms() % 1_000_000_007 + 1;
        }
        *BOOK.lock().unwrap_or_else(|e| e.into_inner()) = Some(b);
    });
}

pub fn with<R>(f: impl FnOnce(&mut Book) -> R) -> Option<R> {
    BOOK.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(f)
}

/// Writes it, on a thread of its own.
pub fn save(empty_for: f64) {
    let Some(text) = with(|b| b.text(empty_for)) else { return };
    let Some(f) = file() else { return };
    std::thread::spawn(move || {
        let tmp = f.with_extension("ini.new");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &f);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_writes_and_forgets_old_homes() {
        let mut b = Book { minutes: 500.0, seed: 77, done: HashMap::new() };
        b.done.insert("int_home_a".into(), 400.0);
        b.done.insert("int_home_b".into(), 10.0);
        let t = b.text(336.0);
        let r = Book::parse(&t);
        assert_eq!(r.seed, 77);
        assert!((r.minutes - 500.0).abs() < 0.01);
        assert!(r.empty("int_home_a", 336.0));
        assert!(!r.done.contains_key("int_home_b"));
        assert_eq!(r.week(336.0), 1);
        assert_eq!(Book { minutes: 30.0, ..Book::default() }.week(10.0), 0);
    }
}
