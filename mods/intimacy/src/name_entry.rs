//! Renaming Jason and Lucia in-game (Mod Settings > Names), so the Steam Deck needs no ini editing.
//!
//! The pause menu cannot hold a text box, so each Names row is a choice: the current name, or
//! *Rename on resume*. Picking the second arms the rename; when the pause menu closes, a typing box
//! opens at the bottom center (the cash menu's panel, `rva::set_native_objective_text`):
//! - Keyboard: letters, digits, space, `-`, `'`, `.`; Backspace deletes, Enter saves, Esc cancels.
//!   A letter at the start of a word is upper case (Shift: always).
//! - Controller (`intimacy-keys.ini` `pad_name_*`, vi-body's preset-name controls): D-pad Up / Down
//!   picks a letter, Right adds it, Left deletes, A saves (with the picked letter), B cancels.
//!
//! While it is open the game's controls are off (`mandy_sink::hook_control_update`) and the other
//! VISF hotkeys are skipped (`lib.rs`). The new names show on every VISF screen
//! (`bbc_mods::display_names`); this module's own texts name the story character as written.
//! Saving rewrites only that line under `[names]` in
//! `intimacy-extras.ini` (comments kept), which stays the one place names live.
//! (Kino141 fork addition.)

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

use bbc_mods::display_names::AS_WRITTEN;

use crate::gamepad::PadState;
use crate::keybinds::{Bindings, PadAction};

/// Whose name is being changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Jason,
    Lucia,
}

impl Who {
    fn id(self) -> u8 {
        match self {
            Self::Jason => 1,
            Self::Lucia => 2,
        }
    }
    fn from_id(id: u8) -> Option<Self> {
        match id {
            1 => Some(Self::Jason),
            2 => Some(Self::Lucia),
            _ => None,
        }
    }
    fn ini_key(self) -> &'static str {
        match self {
            Self::Jason => "jason",
            Self::Lucia => "lucia",
        }
    }
    fn current(self) -> String {
        let n = crate::extra_ini::names();
        match self {
            Self::Jason => n.jason,
            Self::Lucia => n.lucia,
        }
    }
    /// The panel's label: the story name, so it is clear which one is renamed.
    fn story_name(self) -> &'static str {
        match self {
            Self::Jason => "Jason",
            Self::Lucia => "Lucia",
        }
    }
}

/// Longest name (matches `extra_ini`'s check).
const MAX_CHARS: usize = 20;
/// The controller's letters, in order.
const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789 -'.";
/// Index of `a` in [`CHARSET`].
const LOWER_A: usize = 26;
/// Input is ignored this long after the box opens (the button that closed the pause menu).
const READY_MS: u64 = 300;
/// Holding Up / Down repeats after this long, then this often.
const REPEAT_DELAY_MS: u64 = 350;
const REPEAT_EVERY_MS: u64 = 110;
/// The panel is redrawn this often while open (the game hides objective text after its timer).
const DISPLAY_REFRESH_MS: u64 = 2_500;
const DISPLAY_SHOW_MS: u32 = 4_000;

const VK_BACK: i32 = 0x08;
const VK_RETURN: i32 = 0x0D;
const VK_SHIFT: i32 = 0x10;
const VK_ESCAPE: i32 = 0x1B;
const VK_SPACE: i32 = 0x20;
const VK_OEM_PERIOD: i32 = 0xBE;
const VK_OEM_MINUS: i32 = 0xBD;
const VK_OEM_7: i32 = 0xDE; // ' "

/// The open box.
#[derive(Clone, Debug)]
struct NameBox {
    who: Who,
    buf: String,
    /// The controller's letter picker is showing [`Self::idx`].
    picking: bool,
    idx: usize,
    opened_ms: u64,
    /// Up / Down hold: `(direction, next repeat ms)`.
    repeat: Option<(i8, u64)>,
}

impl NameBox {
    fn at_word_start(&self) -> bool {
        self.buf.is_empty() || self.buf.ends_with(' ')
    }
    fn start_idx(&self) -> usize {
        if self.at_word_start() { 0 } else { LOWER_A }
    }
    fn push(&mut self, c: char) {
        if self.buf.chars().count() < MAX_CHARS {
            self.buf.push(c);
        }
    }
    fn picked(&self) -> char {
        CHARSET[self.idx % CHARSET.len()] as char
    }
    /// What gets saved: the text, plus the picked letter if the picker is showing one.
    fn result(&self) -> String {
        let mut s = self.buf.clone();
        if self.picking && s.chars().count() < MAX_CHARS {
            s.push(self.picked());
        }
        s.trim().to_owned()
    }
    fn step_pick(&mut self, dir: i8) {
        if !self.picking {
            self.picking = true;
            self.idx = self.start_idx();
        } else if dir > 0 {
            self.idx = (self.idx + 1) % CHARSET.len();
        } else {
            self.idx = (self.idx + CHARSET.len() - 1) % CHARSET.len();
        }
    }
}

/// `0` = nothing armed, else the [`Who::id`] renamed when the pause menu closes.
static ARMED: AtomicU8 = AtomicU8::new(0);
static BOX: Mutex<Option<NameBox>> = Mutex::new(None);
static OPEN: AtomicBool = AtomicBool::new(false);
static DIRTY: AtomicBool = AtomicBool::new(false);
static SHOWN: AtomicBool = AtomicBool::new(false);
static LAST_DISPLAY_MS: AtomicU64 = AtomicU64::new(0);

/// The typing box is open (the game's controls are off).
pub(crate) fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

/// Script-thread work: drawing or clearing the panel.
pub(crate) fn has_script_work() -> bool {
    is_open() || SHOWN.load(Ordering::Acquire)
}

// ---------------------------------------------------------------------------------------------
// Mod Settings rows

fn row_values(who: Who) -> Vec<String> {
    // As written: a chosen name that is the other story name stays itself.
    vec![format!("{AS_WRITTEN}{}", who.current()), "Rename on resume".to_owned()]
}

fn row_get(who: Who) -> usize {
    usize::from(ARMED.load(Ordering::Acquire) == who.id())
}

fn row_set(who: Who, i: usize) {
    if i == 1 {
        ARMED.store(who.id(), Ordering::Release);
        tracing::info!("intimacy[names]: rename {} armed (opens when the pause menu closes)", who.story_name());
    } else {
        let _ = ARMED.compare_exchange(who.id(), 0, Ordering::AcqRel, Ordering::Acquire);
    }
}

const JASON_LABEL: &str = "Jason's Name";
const JASON_HELP: &str = "What Jason is called on every VISF screen. Pick Rename on resume, then close the pause menu to type a new name (controller: D-pad Up/Down letter, Right add, Left delete, A save, B cancel).";
const LUCIA_LABEL: &str = "Lucia's Name";
const LUCIA_HELP: &str = "What Lucia is called on every VISF screen. Pick Rename on resume, then close the pause menu to type a new name (controller: D-pad Up/Down letter, Right add, Left delete, A save, B cancel).";

/// Registers the Names tab. Call once from `install`.
pub(crate) fn register() {
    use bbc_mods::switches::{Choice, register_choice};
    // The rows name the story characters (every other text shows the chosen names).
    bbc_mods::display_names::keep(&[JASON_LABEL, JASON_HELP, LUCIA_LABEL, LUCIA_HELP]);
    register_choice(Choice {
        group: "Names",
        key: "intimacy.name_jason",
        label: JASON_LABEL,
        help: JASON_HELP,
        values: || row_values(Who::Jason),
        get: || row_get(Who::Jason),
        set: |i| row_set(Who::Jason, i),
    });
    register_choice(Choice {
        group: "Names",
        key: "intimacy.name_lucia",
        label: LUCIA_LABEL,
        help: LUCIA_HELP,
        values: || row_values(Who::Lucia),
        get: || row_get(Who::Lucia),
        set: |i| row_set(Who::Lucia, i),
    });
}

// ---------------------------------------------------------------------------------------------
// Input

/// The typed character for `vk`, if it is one the box takes.
fn typed_char(vk: i32, shift: bool, word_start: bool) -> Option<char> {
    match vk {
        0x41..=0x5A => {
            let c = vk as u8 as char;
            Some(if shift || word_start { c } else { c.to_ascii_lowercase() })
        }
        0x30..=0x39 => Some(vk as u8 as char),
        VK_SPACE => Some(' '),
        VK_OEM_MINUS => Some('-'),
        VK_OEM_7 => Some('\''),
        VK_OEM_PERIOD => Some('.'),
        _ => None,
    }
}

/// What one frame of input did.
enum Outcome {
    Keep,
    Save(Who, String),
    Cancel,
}

/// Runs the box for one input frame (before every other VISF hotkey). `scene` = a scene is
/// running. Returns `true` while the box owns the input.
pub(crate) fn frame(
    now: u64, binds: &Bindings, pad: &PadState, keys: &crate::KeyLatch, foreground: bool, game_paused: bool, scene: bool,
) -> bool {
    if !is_open() {
        let armed = ARMED.load(Ordering::Acquire);
        if armed == 0 || !foreground || game_paused || scene || crate::native_ui::is_modal_open() {
            return false;
        }
        let Some(who) = Who::from_id(armed) else { return false };
        ARMED.store(0, Ordering::Release);
        crate::cash_menu::close("name box");
        let b = NameBox { who, buf: who.current(), picking: false, idx: 0, opened_ms: now, repeat: None };
        if let Ok(mut g) = BOX.lock() {
            *g = Some(b);
        }
        OPEN.store(true, Ordering::Release);
        DIRTY.store(true, Ordering::Release);
        tracing::info!("intimacy[names]: typing box open for {}", who.story_name());
        return true;
    }
    if game_paused || !foreground {
        // The pause menu (or another window) has the input; the box waits.
        return false;
    }
    let outcome = {
        let Ok(mut g) = BOX.lock() else { return true };
        let Some(b) = g.as_mut() else {
            OPEN.store(false, Ordering::Release);
            return false;
        };
        if now.saturating_sub(b.opened_ms) < READY_MS {
            return true;
        }
        let before = (b.buf.clone(), b.picking, b.idx);
        let out = step(b, now, binds, pad, keys);
        if (b.buf.clone(), b.picking, b.idx) != before {
            DIRTY.store(true, Ordering::Release);
        }
        out
    };
    match outcome {
        Outcome::Keep => {}
        Outcome::Cancel => {
            tracing::info!("intimacy[names]: rename cancelled");
            close();
        }
        Outcome::Save(who, name) => match save(who, &name) {
            Ok(()) => {
                crate::undress::request_toast("NAMES", &format!("{AS_WRITTEN}{} is now called {name}.", who.story_name()), 3.0);
                close();
            }
            Err(e) => crate::undress::request_toast("NAMES", &e, 3.0),
        },
    }
    true
}

fn step(b: &mut NameBox, now: u64, binds: &Bindings, pad: &PadState, keys: &crate::KeyLatch) -> Outcome {
    let pressed = |a: PadAction| {
        let p = binds.get_pad(a);
        p.button != 0 && pad.bind_pressed_ex(p.modifier, p.button, 0)
    };
    let held = |a: PadAction| {
        let p = binds.get_pad(a);
        p.button != 0 && pad.held(p.modifier | p.button)
    };
    // Keyboard.
    if keys.pressed(VK_ESCAPE) {
        return Outcome::Cancel;
    }
    if keys.pressed(VK_RETURN) {
        return Outcome::Save(b.who, b.result());
    }
    if keys.pressed(VK_BACK) {
        if b.picking { b.picking = false } else { b.buf.pop(); }
    }
    let shift = keys.held(VK_SHIFT);
    for vk in (0x30..=0x5A).chain([VK_SPACE, VK_OEM_MINUS, VK_OEM_7, VK_OEM_PERIOD]) {
        if keys.pressed(vk)
            && let Some(c) = typed_char(vk, shift, b.at_word_start())
        {
            b.picking = false;
            b.push(c);
        }
    }
    // Controller.
    if pressed(PadAction::NameCancel) {
        return Outcome::Cancel;
    }
    if pressed(PadAction::NameSave) {
        return Outcome::Save(b.who, b.result());
    }
    if pressed(PadAction::NameDelete) {
        if b.picking { b.picking = false } else { b.buf.pop(); }
    }
    if pressed(PadAction::NameAdd) {
        if b.picking {
            let c = b.picked();
            b.push(c);
        }
        b.picking = true;
        b.idx = b.start_idx();
    }
    for (action, dir) in [(PadAction::NameNext, 1i8), (PadAction::NamePrev, -1i8)] {
        if pressed(action) {
            b.step_pick(dir);
            b.repeat = Some((dir, now + REPEAT_DELAY_MS));
        } else if held(action) {
            if let Some((d, at)) = b.repeat
                && d == dir
                && now >= at
            {
                b.step_pick(dir);
                b.repeat = Some((dir, now + REPEAT_EVERY_MS));
            }
        } else if b.repeat.is_some_and(|(d, _)| d == dir) {
            b.repeat = None;
        }
    }
    Outcome::Keep
}

fn close() {
    if let Ok(mut g) = BOX.lock() {
        *g = None;
    }
    OPEN.store(false, Ordering::Release);
}

// ---------------------------------------------------------------------------------------------
// Saving

/// Checks `name` like `extra_ini` does, then writes it into `intimacy-extras.ini` and reloads it.
fn save(who: Who, name: &str) -> Result<(), String> {
    let mut check = crate::extra_ini::Names::default();
    check.set(&format!("names.{}", who.ini_key()), name).map_err(|e| format!("Name not saved: {e}."))?;
    let path = crate::extra_ini::ini_path().ok_or("Name not saved: no ini folder.")?;
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let new = with_name(&old, who.ini_key(), name);
    std::fs::write(&path, new).map_err(|e| format!("Name not saved: {e}."))?;
    crate::extra_ini::reload_now();
    tracing::info!("intimacy[names]: {} = {name} written to {}", who.ini_key(), path.display());
    Ok(())
}

/// `text` with `key = name` under `[names]`: replaces the first `key =` line there (also a
/// commented-out `; key =` one), else adds it right after the header, else adds the section.
/// Line endings follow the file.
fn with_name(text: &str, key: &str, name: &str) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let line = format!("{key} = {name}");
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let header = lines.iter().position(|l| l.trim().eq_ignore_ascii_case("[names]"));
    match header {
        Some(h) => {
            let end = lines[h + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |i| h + 1 + i);
            let is_key = |l: &str| {
                let l = l.trim_start().trim_start_matches(';').trim_start();
                l.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
            };
            // An active line first; else the commented-out default.
            let active = (h + 1..end).find(|&i| !lines[i].trim_start().starts_with(';') && is_key(&lines[i]));
            match active.or_else(|| (h + 1..end).find(|&i| is_key(&lines[i]))) {
                Some(i) => lines[i] = line,
                None => lines.insert(h + 1, line),
            }
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[names]".to_owned());
            lines.push(line);
        }
    }
    let mut out = lines.join(nl);
    out.push_str(nl);
    out
}

// ---------------------------------------------------------------------------------------------
// Panel

fn panel_text(b: &NameBox, binds: &Bindings) -> String {
    let name = |a: PadAction| binds.get_pad(a).format_ini();
    let typed = if b.picking { format!("{}[{}]", b.buf, b.picked()) } else { format!("{}_", b.buf) };
    format!(
        "{AS_WRITTEN}{}'s name: {typed}   |   [{}/{}] Letter  [{}] Add  [{}] Delete  [{}] Save  [{}] Cancel   (keyboard: type, Enter, Esc)",
        b.who.story_name(),
        name(PadAction::NameNext),
        name(PadAction::NamePrev),
        name(PadAction::NameAdd),
        name(PadAction::NameDelete),
        name(PadAction::NameSave),
        name(PadAction::NameCancel),
    )
}

/// Draws or clears the panel.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK` (`undress::hook_unlock`).
pub(crate) unsafe fn pump_script_thread_locked(now_ms: u64) {
    if is_open() {
        let dirty = DIRTY.swap(false, Ordering::AcqRel);
        let stale = now_ms.saturating_sub(LAST_DISPLAY_MS.load(Ordering::Relaxed)) >= DISPLAY_REFRESH_MS;
        if dirty || stale {
            let text = BOX.lock().ok().and_then(|g| g.as_ref().map(|b| panel_text(b, &crate::keybinds::current())));
            if let Some(text) = text
                && crate::rva::set_native_objective_text(&text, DISPLAY_SHOW_MS)
            {
                SHOWN.store(true, Ordering::Release);
            }
            LAST_DISPLAY_MS.store(now_ms, Ordering::Relaxed);
        }
    } else if SHOWN.swap(false, Ordering::AcqRel) {
        crate::rva::clear_native_objective_text();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_replaces_only_that_name_line_and_keeps_comments() {
        let default = "; top\r\n[names]\r\n; What they are called.\r\n; jason = Jason\r\n; lucia = Lucia\r\n\r\n[hurt_anim]\r\n; lucia = x\r\n";
        let out = with_name(default, "lucia", "Lacy");
        assert_eq!(out, "; top\r\n[names]\r\n; What they are called.\r\n; jason = Jason\r\nlucia = Lacy\r\n\r\n[hurt_anim]\r\n; lucia = x\r\n");
        let again = with_name(&out, "lucia", "Rosa");
        assert!(again.contains("\r\nlucia = Rosa\r\n") && !again.contains("Lacy"), "{again}");
        let active = "[names]\njason = Jay\n; jason = Jason\n";
        assert_eq!(with_name(active, "jason", "Mike"), "[names]\njason = Mike\n; jason = Jason\n", "the active line wins");
        assert_eq!(with_name("[names]\n", "jason", "Mike"), "[names]\njason = Mike\n");
        assert_eq!(with_name("[sounds]\nx = 1\n", "jason", "Mike"), "[sounds]\nx = 1\n\n[names]\njason = Mike\n");
        assert_eq!(with_name("", "jason", "Mike"), "[names]\njason = Mike\n");
    }

    #[test]
    fn the_controller_picker_adds_letters_and_saves_the_picked_one() {
        let mut b = NameBox { who: Who::Lucia, buf: String::new(), picking: false, idx: 0, opened_ms: 0, repeat: None };
        b.step_pick(1); // shows 'A' at a word start
        assert_eq!(b.picked(), 'A');
        b.step_pick(-1); // wraps to '.'
        assert_eq!(b.picked(), '.');
        b.step_pick(1);
        b.step_pick(1); // 'B'
        assert_eq!(b.result(), "B", "Save takes the letter being shown");
        b.push(b.picked());
        b.idx = b.start_idx();
        assert_eq!(b.picked(), 'a', "inside a word the picker starts at lower case");
        for _ in 0..30 { b.push('x'); }
        assert_eq!(b.buf.chars().count(), MAX_CHARS);
    }

    #[test]
    fn typing_capitalises_word_starts() {
        assert_eq!(typed_char(0x4C, false, true), Some('L'));
        assert_eq!(typed_char(0x4C, false, false), Some('l'));
        assert_eq!(typed_char(0x4C, true, false), Some('L'));
        assert_eq!(typed_char(0x37, false, false), Some('7'));
        assert_eq!(typed_char(0x3A, false, false), None, "0x3A-0x40 are not keys");
    }
}
