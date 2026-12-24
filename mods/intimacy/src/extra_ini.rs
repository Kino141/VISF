//! `intimacy-extras.ini`: the VISF settings that are text, not numbers or on/off, so they cannot be
//! Mod Settings rows: the protagonists' `[names]`, the game animations for `[getup]` /
//! `[hurt_anim]`, the particle effects that draw the `[mess]`, and the `[sounds]` files.
//! Every other setting is a Mod Settings row (`extra_switches.rs`, saved in `mods.ini`).
//!
//! Lives next to `intimacy-keys.ini` (override with `BBC_INTIMACY_EXTRAS_INI`). Written on first
//! run with every entry commented out (= default), and re-read when it changes on disk (checked
//! every ~1.5 s), so edits apply in-game.
//!
//! Older builds kept all of this in `intimacy-tuning.ini`. That file is still read, first, so its
//! names, animations, effects and sounds keep working; this file wins where both set a key. Its
//! numbers are copied into Mod Settings once, the first time this file is created
//! (`extra_switches::migrate_from_tuning_ini`).
//! (Kino141 fork addition.)

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Instant, SystemTime};

/// A game animation from `intimacy-extras.ini`: dictionary + clip (joaat hashes), played once. Empty (or only
/// half filled in) = not used: that part plays as normal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameAnim {
    pub dict: u32,
    pub clip: u32,
    /// Play from the last frame back to the first.
    pub reverse: bool,
}

impl GameAnim {
    pub const NONE: Self = Self { dict: 0, clip: 0, reverse: false };

    /// Both the dictionary and the clip are filled in: the animation is used.
    pub fn is_complete(&self) -> bool {
        self.dict != 0 && self.clip != 0
    }

    /// Only one of them is filled in: not used, but worth a line in the log.
    pub fn is_partial(&self) -> bool {
        (self.dict != 0) != (self.clip != 0)
    }
}

/// An animation hash: `0x1234ABCD` (hex), a plain number, or a name (hashed with joaat; empty = none).
pub fn anim_hash(v: &str) -> Result<u32, String> {
    let v = v.trim().trim_matches('"').trim();
    if v.is_empty() {
        return Ok(0);
    }
    if let Some(hex) = v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16).map_err(|_| format!("'{v}' is not a 32-bit hex hash"));
    }
    if v.bytes().all(|b| b.is_ascii_digit()) {
        return v.parse::<u32>().map_err(|_| format!("'{v}' is not a 32-bit hash"));
    }
    Ok(crate::math::joaat32(v))
}

/// Most effect names `[mess] effects` takes.
pub const MESS_FX_MAX: usize = 6;
/// Built-in mess effects, tried in order until one spawns: pale foam / liquid / spray effects from
/// the `core` asset. Particle names can't be listed offline (hashed in the exe, archives
/// unreadable), so the log says which one worked; override with `[mess] effects`.
pub const MESS_FX_DEFAULT: [&str; 4] =
    [ "ent_sht_water", "water_splash_ped", "ent_sht_steam", "ent_amb_foam"];

/// What the protagonists are called in notifications (`[names]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Names {
    pub jason: String,
    pub lucia: String,
}

impl Default for Names {
    fn default() -> Self {
        Self { jason: "Jason".to_owned(), lucia: "Lucia".to_owned() }
    }
}

/// Longest name accepted (characters), so feed titles stay on one line.
const MAX_NAME_CHARS: usize = 20;

impl Names {
    pub(crate) fn set(&mut self, key: &str, v: &str) -> Result<(), String> {
        let v = v.trim().trim_matches('"').trim();
        if v.is_empty() {
            return Err("empty name (default kept)".to_owned());
        }
        if v.chars().count() > MAX_NAME_CHARS || v.chars().any(|c| c.is_control() || c == '~') {
            return Err(format!("names are 1-{MAX_NAME_CHARS} characters, no '~'"));
        }
        match key {
            "names.jason" => self.jason = v.to_owned(),
            "names.lucia" => self.lucia = v.to_owned(),
            _ => return Err("unknown key".to_owned()),
        }
        Ok(())
    }

    /// Rewrites one notification: every "Jason"/"Lucia" (and upper-case "JASON"/"LUCIA") becomes the
    /// chosen name, and the title gets the player character's name in front unless it already
    /// names them (e.g. "MIKE'S CUT").
    pub fn personalize(&self, player: Option<Protagonist>, title: &str, body: &str) -> (String, String) {
        let title = self.rename(title);
        let body = self.rename(body);
        let Some(p) = player else { return (title, body) };
        let who = match p {
            Protagonist::Jason => &self.jason,
            Protagonist::Lucia => &self.lucia,
        }
        .to_uppercase();
        if title.is_empty() {
            return (who, body);
        }
        if title.to_uppercase().contains(&who) {
            return (title, body);
        }
        (format!("{who} | {title}"), body)
    }

    fn rename(&self, text: &str) -> String {
        // Through placeholders, so a new name that contains the other default is not renamed twice.
        let pairs = [("Jason", &self.jason, '\u{1}', '\u{2}'), ("Lucia", &self.lucia, '\u{3}', '\u{4}')];
        let mut out = text.to_owned();
        for (from, to, up, mixed) in pairs {
            if to != from {
                out = out.replace(&from.to_uppercase(), &up.to_string()).replace(from, &mixed.to_string());
            }
        }
        for (_, to, up, mixed) in pairs {
            out = out.replace(up, &to.to_uppercase()).replace(mixed, to);
        }
        out
    }
}

/// The playable character, for [`Names::personalize`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protagonist {
    Jason,
    Lucia,
}


/// The text settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extras {
    pub names: Names,
    pub getup_female: GameAnim,
    pub getup_male: GameAnim,
    pub hurt_female: GameAnim,
    pub hurt_male: GameAnim,
    pub mess_fx_asset: u32,
    pub mess_fx: [u32; MESS_FX_MAX],
    pub mess_fx_count: u8,
}

impl Default for Extras {
    fn default() -> Self {
        let d = crate::extra_switches::Tuning::DEFAULT;
        Self {
            names: Names::default(),
            getup_female: d.getup_female,
            getup_male: d.getup_male,
            hurt_female: d.hurt_female,
            hurt_male: d.hurt_male,
            mess_fx_asset: d.mess_fx_asset,
            mess_fx: d.mess_fx,
            mess_fx_count: d.mess_fx_count,
        }
    }
}

impl Extras {
    /// Reads `text` over `self`. `strict`: report unknown keys (off for the old
    /// `intimacy-tuning.ini`, whose numbers now live in Mod Settings).
    fn apply(&mut self, text: &str, strict: bool, problems: &mut Vec<String>) {
        let mut section = String::new();
        for (n, raw) in text.lines().enumerate() {
            let line = raw.split([';', '#']).next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name.trim().to_ascii_lowercase();
                continue;
            }
            if section == "sounds" {
                // Read by `sounds::load_config`.
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                if strict {
                    problems.push(format!("line {}: expected key = value", n + 1));
                }
                continue;
            };
            let key = format!("{section}.{}", k.trim().to_ascii_lowercase());
            match self.set(&key, v.trim()) {
                Ok(true) => {}
                Ok(false) if !strict => {}
                Ok(false) => problems.push(format!("line {}: {key}: unknown key", n + 1)),
                Err(e) => problems.push(format!("line {}: {key}: {e}", n + 1)),
            }
        }
    }

    /// `Ok(false)` for a key this file does not hold.
    fn set(&mut self, key: &str, v: &str) -> Result<bool, String> {
        fn flag(v: &str) -> Result<bool, String> {
            match v.trim() {
                "0" => Ok(false),
                "1" => Ok(true),
                _ => Err(format!("'{v}' is not 0 or 1")),
            }
        }
        // `[after_anim]` was `[hurt_anim]`'s name in one earlier build.
        let key = key.replacen("after_anim.", "hurt_anim.", 1);
        match key.as_str() {
            "names.jason" | "names.lucia" => self.names.set(&key, v)?,
            "getup.female_dict" => self.getup_female.dict = anim_hash(v)?,
            "getup.female_clip" => self.getup_female.clip = anim_hash(v)?,
            "getup.female_reverse" => self.getup_female.reverse = flag(v)?,
            "getup.male_dict" => self.getup_male.dict = anim_hash(v)?,
            "getup.male_clip" => self.getup_male.clip = anim_hash(v)?,
            "getup.male_reverse" => self.getup_male.reverse = flag(v)?,
            "hurt_anim.female_dict" => self.hurt_female.dict = anim_hash(v)?,
            "hurt_anim.female_clip" => self.hurt_female.clip = anim_hash(v)?,
            "hurt_anim.female_reverse" => self.hurt_female.reverse = flag(v)?,
            "hurt_anim.male_dict" => self.hurt_male.dict = anim_hash(v)?,
            "hurt_anim.male_clip" => self.hurt_male.clip = anim_hash(v)?,
            "hurt_anim.male_reverse" => self.hurt_male.reverse = flag(v)?,
            "mess.fx_asset" => {
                let name = v.trim();
                if name.is_empty() {
                    return Err("empty asset name".to_owned());
                }
                self.mess_fx_asset = crate::math::joaat32(name);
            }
            "mess.effects" => {
                let names: Vec<&str> = v.split(',').map(str::trim).filter(|n| !n.is_empty()).collect();
                if names.is_empty() {
                    return Err("no effect names".to_owned());
                }
                self.mess_fx = [0; MESS_FX_MAX];
                for (i, n) in names.iter().take(MESS_FX_MAX).enumerate() {
                    self.mess_fx[i] = crate::math::joaat32(n);
                }
                self.mess_fx_count = names.len().min(MESS_FX_MAX) as u8;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// `(old intimacy-tuning.ini, intimacy-extras.ini)` parsed together: the second wins.
pub fn parse(old: &str, extras: &str) -> (Extras, Vec<String>) {
    let mut e = Extras::default();
    let mut problems = Vec::new();
    e.apply(old, false, &mut problems);
    e.apply(extras, true, &mut problems);
    (e, problems)
}

/// A hash as the INI writes it: `0x1234ABCD`, or nothing for none.
fn hash_text(h: u32) -> String {
    if h == 0 { String::new() } else { format!("{h:#010X}").replacen("0X", "0x", 1) }
}

/// The file written on first run: every entry commented out, at its default.
pub fn default_ini_text() -> String {
    let d = Extras::default();
    let anim = |side: &str, a: GameAnim| {
        format!(
            "; {side}_dict = {}\n; {side}_clip = {}\n; {side}_reverse = {}\n",
            hash_text(a.dict),
            hash_text(a.clip),
            u8::from(a.reverse)
        )
    };
    let mut s = String::from(
        "; VISF text settings. Every other VISF setting is in Pause Menu > Mod Settings.\n\
         ; Remove the ';' in front of a line to use it. Changes apply in-game within ~2 seconds.\n\
         ; Older intimacy-tuning.ini files are still read first; a line here wins over the same line there.\n\
         \n\
         [names]\n\
         ; What the two protagonists are called in notifications (1-20 characters).\n\
         ; jason = Jason\n\
         ; lucia = Lucia\n\
         \n\
         [getup]\n\
         ; The game's own get-up, played once the scene has ended. dict = the animation dictionary,\n\
         ; clip = the clip inside it, each a hash (0xCCB80502) or a name (get_up@standard). Used only\n\
         ; when BOTH are filled in. reverse = 1 plays it backwards. visf.log ('intimacy[anim]') says\n\
         ; whether each hash exists as a dictionary.\n",
    );
    s.push_str(&anim("female", d.getup_female));
    s.push_str(&anim("male", d.getup_male));
    s.push_str("\n[hurt_anim]\n; A game animation each one plays after getting up (same rules as [getup]).\n");
    s.push_str(&anim("female", d.hurt_female));
    s.push_str(&anim("male", d.hurt_male));
    s.push_str(&format!(
        "\n[mess]\n; Which particle effect draws the mess. Effects are tried in order until one works;\n\
         ; visf.log says which one did (search for 'intimacy[mess]').\n\
         ; fx_asset = core\n\
         ; effects = {}\n\n",
        MESS_FX_DEFAULT.join(", ")
    ));
    s.push_str(&crate::sounds::default_ini_section());
    s
}

struct Store {
    current: Option<Extras>,
    last_check: Option<Instant>,
    last_mtimes: (Option<SystemTime>, Option<SystemTime>),
}

static STORE: Mutex<Store> = Mutex::new(Store { current: None, last_check: None, last_mtimes: (None, None) });

const POLL_EVERY: std::time::Duration = std::time::Duration::from_millis(1_500);

pub fn ini_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("BBC_INTIMACY_EXTRAS_INI").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    Some(crate::keybinds::ini_path()?.with_file_name("intimacy-extras.ini"))
}

/// The older all-in-one file, read for its text settings (and migrated once).
pub fn old_tuning_ini_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("BBC_INTIMACY_TUNING_INI").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    Some(crate::keybinds::ini_path()?.with_file_name("intimacy-tuning.ini"))
}

/// The current text settings.
pub fn get() -> Extras {
    STORE.lock().ok().and_then(|s| s.current.clone()).unwrap_or_default()
}

/// The current names.
pub fn names() -> Names {
    get().names
}

/// Startup: loads both files.
pub fn init() {
    reload();
}

/// From `extra_switches::register`, once its rows exist: on first run copies the old
/// `intimacy-tuning.ini` numbers into Mod Settings, then writes this file.
pub fn create_if_missing() {
    let Some(path) = ini_path() else { return };
    if !path.exists() {
        if let Some(old) = old_tuning_ini_path().and_then(|p| fs::read_to_string(p).ok()) {
            let n = crate::extra_switches::migrate_from_tuning_ini(&old);
            tracing::info!("intimacy[extras]: copied {n} intimacy-tuning.ini value(s) into Mod Settings");
        }
        match fs::write(&path, default_ini_text()) {
            Ok(()) => tracing::info!("intimacy[extras]: wrote {}", path.display()),
            Err(e) => tracing::warn!("intimacy[extras]: could not write {}: {e}", path.display()),
        }
        reload();
    }
}

fn mtime(p: &Option<PathBuf>) -> Option<SystemTime> {
    p.as_ref().and_then(|p| fs::metadata(p).and_then(|m| m.modified()).ok())
}

/// Re-reads the files if either changed (rate-limited); call once per frame.
pub fn poll() {
    let Ok(mut s) = STORE.lock() else { return };
    if s.last_check.is_some_and(|t| t.elapsed() < POLL_EVERY) {
        return;
    }
    s.last_check = Some(Instant::now());
    let now = (mtime(&old_tuning_ini_path()), mtime(&ini_path()));
    if now == s.last_mtimes {
        return;
    }
    drop(s);
    reload();
}

fn reload() {
    let (old_p, new_p) = (old_tuning_ini_path(), ini_path());
    let read = |p: &Option<PathBuf>| p.as_ref().and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
    let (old, new) = (read(&old_p), read(&new_p));
    let (e, problems) = parse(&old, &new);
    for p in &problems {
        tracing::warn!("intimacy[extras]: {p} (default kept)");
    }
    crate::sounds::load_config(&format!("{old}\n{new}"));
    if let Ok(mut s) = STORE.lock() {
        if s.current.as_ref() != Some(&e) {
            tracing::info!("intimacy[extras]: loaded ({} problem(s))", problems.len());
        }
        s.current = Some(e);
        s.last_mtimes = (mtime(&old_p), mtime(&new_p));
        s.last_check = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_parses_back_to_the_defaults() {
        let (e, p) = parse("", &default_ini_text());
        assert!(p.is_empty(), "{p:?}");
        assert_eq!(e, Extras::default());
    }

    #[test]
    fn extras_win_over_the_old_file_and_old_numbers_are_ignored() {
        let old = "[names]\njason = Mike\nlucia = Ana\n[finisher]\nshake_count = 5\n";
        let (e, p) = parse(old, "[names]\nlucia = \"Rosa\"\nbogus = x\n");
        assert_eq!((e.names.jason.as_str(), e.names.lucia.as_str()), ("Mike", "Rosa"));
        assert_eq!(p.len(), 1, "only the extras file reports unknown keys: {p:?}");
    }

    #[test]
    fn names_personalize_notifications() {
        let n = Names { jason: "Mike".to_owned(), lucia: "Rosa".to_owned() };
        let (t, b) = n.personalize(Some(Protagonist::Jason), "JASON'S CUT", "+$50");
        assert_eq!((t.as_str(), b.as_str()), ("MIKE'S CUT", "+$50"));
        let (t, b) = n.personalize(Some(Protagonist::Lucia), "RELATIONSHIP", "Jason & Lucia +3 (40)");
        assert_eq!((t.as_str(), b.as_str()), ("ROSA | RELATIONSHIP", "Mike & Rosa +3 (40)"));
        let (t, _) = n.personalize(None, "INTIMACY", "");
        assert_eq!(t, "INTIMACY");
        let mut long = Names::default();
        assert!(long.set("names.jason", "ABCDEFGHIJKLMNOPQRSTUVWXYZ").is_err());
        assert!(long.set("names.jason", "~r~Red").is_err());
    }

    #[test]
    fn game_anims_take_hex_numbers_and_names_and_need_both_halves() {
        let (e, p) = parse(
            "",
            "[getup]\nfemale_dict = 0x0000ABCD\nfemale_clip = get_up@standard\nfemale_reverse = 0\nmale_dict =\nmale_clip =\n\
             [hurt_anim]\nfemale_clip = 0x173F7AA1\n[after_anim]\nmale_dict = hurt_dict\nmale_clip = hurt\n",
        );
        assert!(p.is_empty(), "{p:?}");
        assert_eq!(e.getup_female.dict, 0xABCD);
        assert_eq!(e.getup_female.clip, crate::math::joaat32("get_up@standard"));
        assert!(e.getup_female.is_complete() && !e.getup_female.reverse);
        assert!(!e.getup_male.is_complete() && !e.getup_male.is_partial(), "emptied = not used");
        assert!(e.hurt_female.is_partial(), "clip alone is not used");
        assert!(e.hurt_male.is_complete(), "old [after_anim] name still read");
        assert_eq!(hash_text(0xCCB8_0502), "0xCCB80502");
        assert!(anim_hash("0xZZ").is_err());
    }

    #[test]
    fn mess_effects_override() {
        let (e, p) = parse("", "[mess]\nfx_asset = scr_custom\neffects = A_One, b_two ,\n");
        assert!(p.is_empty(), "{p:?}");
        assert_eq!(e.mess_fx_count, 2);
        assert_eq!(e.mess_fx[1], crate::math::joaat32("b_two"));
        assert_eq!(parse("", "[mess]\neffects = ,\n").1.len(), 1);
    }
}
