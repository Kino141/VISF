//! `intimacy-tuning.ini`: numbers you can change without rebuilding the DLL.
//!
//! Lives next to `intimacy-keys.ini` (`<launcher root>\intimacy-tuning.ini`, i.e. beside
//! `vodka.exe` or the parent of LARP's `bin\`; override with `BBC_INTIMACY_TUNING_INI`).
//! Created with the defaults and comments on first run, and re-read whenever it changes on disk
//! (checked every ~1.5 s), so edits apply in-game without a restart. Missing or invalid keys keep
//! their defaults; every value is clamped to a safe range.
//!
//! On/off switches and tier choices stay in Pause Menu > Mod Settings (`mods.ini`); this file
//! holds the numbers behind them, plus the `[names]` the protagonists go by in notifications.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Instant, SystemTime};

/// Every tunable value. `Copy`, so callers take a snapshot with [`get`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    // [scene]
    pub speed_step: f32,
    pub min_speed: f32,
    pub max_speed: f32,

    // [finisher]
    pub build_ms: u64,
    pub build_extra_speed: f32,
    pub shake_count: u32,
    pub shake_ms: u64,
    pub shake_pause_ms: u64,
    pub shake_strength_deg: f32,
    pub shake_hz: f32,
    pub climax_speed: f32,
    pub recovery_ms: u64,
    pub crawl_speed: f32,
    pub recovery_ease: f32,
    pub partner_yell_delay_ms: u64,
    pub male_breath_ms: u64,
    pub female_breath_ms: u64,
    pub female_disgusted_chance: f32,

    // [rewards]
    pub min_scene_secs: u64,
    pub full_pay_scene_secs: u64,
    pub pay_small: (u32, u32),
    pub pay_normal: (u32, u32),
    pub pay_generous: (u32, u32),
    pub afterglow_short_secs: u64,
    pub afterglow_medium_secs: u64,
    pub afterglow_long_secs: u64,
    pub relationship_boost: i32,

    // [jason_pays]
    /// Jason pays the women he sleeps with (replaces Jason's Cut when on).
    pub jason_pays: bool,
    pub jason_pay: (u32, u32),
    /// Mandy is paid too.
    pub jason_pays_mandy: bool,

    // [lucia_earns]
    pub lucia_pester_pay: (u32, u32),
    pub lucia_fappages_pay: (u32, u32),

    // [arrange]
    /// How close the other protagonist and the client must be.
    pub arrange_radius_m: f32,
    /// Jason's take when he gives Lucia to a client.
    pub arrange_lucia_pay: (u32, u32),
    /// Lucia's take when she offers a woman to Jason.
    pub arrange_girl_pay: (u32, u32),

    // [mess]
    /// How long the white residue stays on her after he finishes (0 = no mess at all).
    pub mess_seconds: u64,
    pub mess_burst_scale: f32,
    pub mess_residue_scale: f32,
    pub mess_residue_interval_ms: u64,
    /// PTFX asset hash (`0` = `core`).
    pub mess_fx_asset: u32,
    /// Effect hashes to try in order (`mess_fx_count == 0` = the built-in list, [`MESS_FX_DEFAULT`]).
    pub mess_fx: [u32; MESS_FX_MAX],
    pub mess_fx_count: u8,

    // [sound]
    /// Slap loudness (0 = off, 1 = full scale, above 1 = louder with soft clipping).
    pub slap_volume: f32,
    /// Shortest time between two slaps.
    pub slap_min_gap_ms: u64,

    // [aftermath]
    /// After a random Quick Start encounter as Jason, peds this close run (0 = off).
    pub panic_radius_m: f32,
    /// How far they run.
    pub panic_flee_m: f32,

    // [camera]
    pub pov_look_limit_deg: f32,
    pub pov_mouse_sensitivity: f32,
    pub pov_stick_sensitivity: f32,
}

impl Tuning {
    pub const DEFAULT: Self = Self {
        speed_step: 0.2,
        min_speed: 0.4,
        max_speed: 2.5,

        build_ms: 2_500,
        build_extra_speed: 0.6,
        shake_count: 3,
        shake_ms: 450,
        shake_pause_ms: 400,
        shake_strength_deg: 3.0,
        shake_hz: 13.0,
        climax_speed: 0.35,
        recovery_ms: 5_800,
        crawl_speed: 0.03,
        recovery_ease: 2.5,
        partner_yell_delay_ms: 350,
        male_breath_ms: 1_800,
        female_breath_ms: 3_600,
        female_disgusted_chance: 0.3,

        min_scene_secs: 10,
        full_pay_scene_secs: 300,
        pay_small: (20, 60),
        pay_normal: (50, 150),
        pay_generous: (120, 300),
        afterglow_short_secs: 30,
        afterglow_medium_secs: 60,
        afterglow_long_secs: 120,
        relationship_boost: 3,

        jason_pays: true,
        jason_pay: (60, 250),
        jason_pays_mandy: true,

        lucia_pester_pay: (150, 400),
        lucia_fappages_pay: (250, 700),

        arrange_radius_m: 12.0,
        arrange_lucia_pay: (300, 900),
        arrange_girl_pay: (200, 600),

        mess_seconds: 60,
        mess_burst_scale: 0.6,
        mess_residue_scale: 0.25,
        mess_residue_interval_ms: 600,
        mess_fx_asset: 0,
        mess_fx: [0; MESS_FX_MAX],
        mess_fx_count: 0,

        slap_volume: 1.6,
        slap_min_gap_ms: 150,

        panic_radius_m: 25.0,
        panic_flee_m: 45.0,

        pov_look_limit_deg: 70.0,
        pov_mouse_sensitivity: 1.0,
        pov_stick_sensitivity: 1.0,
    };

    /// Parses `text` over the defaults. Returns the values and the problems found (unknown keys,
    /// unparsable values), for the log.
    #[cfg(test)]
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let (t, _, problems) = parse_all(text);
        (t, problems)
    }

    fn parse_into(text: &str, names: &mut Names) -> (Self, Vec<String>) {
        let mut t = Self::DEFAULT;
        let mut problems = Vec::new();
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
            let Some((k, v)) = line.split_once('=') else {
                problems.push(format!("line {}: expected key = value", n + 1));
                continue;
            };
            let key = format!("{section}.{}", k.trim().to_ascii_lowercase());
            if section == "names" {
                if let Err(e) = names.set(&key, v.trim()) {
                    problems.push(format!("line {}: {key}: {e}", n + 1));
                }
                continue;
            }
            if let Err(e) = t.set(&key, v.trim()) {
                problems.push(format!("line {}: {key}: {e}", n + 1));
            }
        }
        (t.clamped(), problems)
    }

    fn set(&mut self, key: &str, v: &str) -> Result<(), String> {
        fn f(v: &str) -> Result<f32, String> {
            v.parse::<f32>().ok().filter(|x| x.is_finite()).ok_or_else(|| format!("'{v}' is not a number"))
        }
        fn u(v: &str) -> Result<u64, String> {
            v.parse::<f64>()
                .ok()
                .filter(|x| x.is_finite() && *x >= 0.0)
                .map(|x| x.round() as u64)
                .ok_or_else(|| format!("'{v}' is not a whole number >= 0"))
        }
        fn i(v: &str) -> Result<i32, String> {
            v.parse::<f64>().ok().filter(|x| x.is_finite()).map(|x| x.round() as i32).ok_or_else(|| format!("'{v}' is not a number"))
        }
        match key {
            "scene.speed_step" => self.speed_step = f(v)?,
            "scene.min_speed" => self.min_speed = f(v)?,
            "scene.max_speed" => self.max_speed = f(v)?,

            "finisher.build_ms" => self.build_ms = u(v)?,
            "finisher.build_extra_speed" => self.build_extra_speed = f(v)?,
            "finisher.shake_count" => self.shake_count = u(v)? as u32,
            "finisher.shake_ms" => self.shake_ms = u(v)?,
            "finisher.shake_pause_ms" => self.shake_pause_ms = u(v)?,
            "finisher.shake_strength_degrees" => self.shake_strength_deg = f(v)?,
            "finisher.shake_hz" => self.shake_hz = f(v)?,
            // Older files: shakes used to speed the whole animation up (both actors). Ignored now.
            "finisher.shake_speed" => {}
            "finisher.climax_speed" => self.climax_speed = f(v)?,
            "finisher.recovery_ms" => self.recovery_ms = u(v)?,
            "finisher.crawl_speed" => self.crawl_speed = f(v)?,
            "finisher.recovery_ease" => self.recovery_ease = f(v)?,
            "finisher.partner_yell_delay_ms" => self.partner_yell_delay_ms = u(v)?,
            "finisher.male_breath_ms" => self.male_breath_ms = u(v)?,
            "finisher.female_breath_ms" => self.female_breath_ms = u(v)?,
            "finisher.female_disgusted_chance" => self.female_disgusted_chance = f(v)?,

            "rewards.min_scene_seconds" => self.min_scene_secs = u(v)?,
            "rewards.full_pay_scene_seconds" => self.full_pay_scene_secs = u(v)?,
            "rewards.pay_small_min" => self.pay_small.0 = u(v)? as u32,
            "rewards.pay_small_max" => self.pay_small.1 = u(v)? as u32,
            "rewards.pay_normal_min" => self.pay_normal.0 = u(v)? as u32,
            "rewards.pay_normal_max" => self.pay_normal.1 = u(v)? as u32,
            "rewards.pay_generous_min" => self.pay_generous.0 = u(v)? as u32,
            "rewards.pay_generous_max" => self.pay_generous.1 = u(v)? as u32,
            "rewards.afterglow_short_seconds" => self.afterglow_short_secs = u(v)?,
            "rewards.afterglow_medium_seconds" => self.afterglow_medium_secs = u(v)?,
            "rewards.afterglow_long_seconds" => self.afterglow_long_secs = u(v)?,
            "rewards.relationship_boost" => self.relationship_boost = i(v)?,

            "jason_pays.enabled" => self.jason_pays = u(v)? != 0,
            "jason_pays.min" => self.jason_pay.0 = u(v)? as u32,
            "jason_pays.max" => self.jason_pay.1 = u(v)? as u32,
            "jason_pays.pay_mandy" => self.jason_pays_mandy = u(v)? != 0,

            "lucia_earns.pester_min" => self.lucia_pester_pay.0 = u(v)? as u32,
            "lucia_earns.pester_max" => self.lucia_pester_pay.1 = u(v)? as u32,
            "lucia_earns.fappages_min" => self.lucia_fappages_pay.0 = u(v)? as u32,
            "lucia_earns.fappages_max" => self.lucia_fappages_pay.1 = u(v)? as u32,

            "arrange.radius_meters" => self.arrange_radius_m = f(v)?,
            "arrange.jason_gives_lucia_min" => self.arrange_lucia_pay.0 = u(v)? as u32,
            "arrange.jason_gives_lucia_max" => self.arrange_lucia_pay.1 = u(v)? as u32,
            "arrange.lucia_offers_girl_min" => self.arrange_girl_pay.0 = u(v)? as u32,
            "arrange.lucia_offers_girl_max" => self.arrange_girl_pay.1 = u(v)? as u32,

            "mess.seconds" => self.mess_seconds = u(v)?,
            "mess.burst_scale" => self.mess_burst_scale = f(v)?,
            "mess.residue_scale" => self.mess_residue_scale = f(v)?,
            "mess.residue_interval_ms" => self.mess_residue_interval_ms = u(v)?,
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

            "sound.slap_volume" => self.slap_volume = f(v)?,
            "sound.slap_min_gap_ms" => self.slap_min_gap_ms = u(v)?,

            "aftermath.panic_radius_meters" => self.panic_radius_m = f(v)?,
            "aftermath.panic_flee_meters" => self.panic_flee_m = f(v)?,

            "camera.pov_look_limit_degrees" => self.pov_look_limit_deg = f(v)?,
            "camera.pov_mouse_sensitivity" => self.pov_mouse_sensitivity = f(v)?,
            "camera.pov_stick_sensitivity" => self.pov_stick_sensitivity = f(v)?,
            _ => return Err("unknown key".to_owned()),
        }
        Ok(())
    }

    /// Clamps every value to a range the engine and the finisher timeline handle safely.
    pub fn clamped(mut self) -> Self {
        let pay = |(lo, hi): (u32, u32)| {
            let lo = lo.min(1_000_000);
            (lo, hi.clamp(lo, 1_000_000))
        };
        self.speed_step = self.speed_step.clamp(0.05, 1.0);
        self.min_speed = self.min_speed.clamp(0.1, 2.0);
        self.max_speed = self.max_speed.clamp(self.min_speed, 4.0);

        self.build_ms = self.build_ms.min(20_000);
        self.build_extra_speed = self.build_extra_speed.clamp(0.0, 3.0);
        self.shake_count = self.shake_count.min(10);
        self.shake_ms = self.shake_ms.clamp(50, 3_000);
        self.shake_pause_ms = self.shake_pause_ms.min(5_000);
        self.shake_strength_deg = self.shake_strength_deg.clamp(0.0, 15.0);
        self.shake_hz = self.shake_hz.clamp(2.0, 30.0);
        self.climax_speed = self.climax_speed.clamp(0.0, 4.0);
        self.recovery_ms = self.recovery_ms.min(60_000);
        self.crawl_speed = self.crawl_speed.clamp(0.0, 2.0);
        self.recovery_ease = self.recovery_ease.clamp(0.2, 8.0);
        self.partner_yell_delay_ms = self.partner_yell_delay_ms.min(5_000);
        self.male_breath_ms = self.male_breath_ms.min(60_000);
        self.female_breath_ms = self.female_breath_ms.min(60_000);
        self.female_disgusted_chance = self.female_disgusted_chance.clamp(0.0, 1.0);

        self.min_scene_secs = self.min_scene_secs.min(3_600);
        self.full_pay_scene_secs = self.full_pay_scene_secs.clamp(self.min_scene_secs + 1, 7_200);
        self.pay_small = pay(self.pay_small);
        self.pay_normal = pay(self.pay_normal);
        self.pay_generous = pay(self.pay_generous);
        self.afterglow_short_secs = self.afterglow_short_secs.min(3_600);
        self.afterglow_medium_secs = self.afterglow_medium_secs.min(3_600);
        self.afterglow_long_secs = self.afterglow_long_secs.min(3_600);
        self.relationship_boost = self.relationship_boost.clamp(0, 100);

        self.jason_pay = pay(self.jason_pay);
        self.lucia_pester_pay = pay(self.lucia_pester_pay);
        self.lucia_fappages_pay = pay(self.lucia_fappages_pay);
        self.arrange_radius_m = self.arrange_radius_m.clamp(3.0, 40.0);
        self.arrange_lucia_pay = pay(self.arrange_lucia_pay);
        self.arrange_girl_pay = pay(self.arrange_girl_pay);

        self.mess_seconds = self.mess_seconds.min(600);
        self.mess_burst_scale = self.mess_burst_scale.clamp(0.05, 3.0);
        self.mess_residue_scale = self.mess_residue_scale.clamp(0.02, 2.0);
        self.mess_residue_interval_ms = self.mess_residue_interval_ms.clamp(150, 5_000);

        self.slap_volume = self.slap_volume.clamp(0.0, 4.0);
        self.slap_min_gap_ms = self.slap_min_gap_ms.clamp(60, 2_000);

        self.panic_radius_m = self.panic_radius_m.clamp(0.0, 80.0);
        self.panic_flee_m = self.panic_flee_m.clamp(10.0, 150.0);

        self.pov_look_limit_deg = self.pov_look_limit_deg.clamp(5.0, 85.0);
        self.pov_mouse_sensitivity = self.pov_mouse_sensitivity.clamp(0.05, 10.0);
        self.pov_stick_sensitivity = self.pov_stick_sensitivity.clamp(0.05, 10.0);
        self
    }

    /// PTFX asset for the mess (`core` unless set).
    pub fn mess_asset(&self) -> u32 {
        if self.mess_fx_asset != 0 { self.mess_fx_asset } else { crate::math::joaat32("core") }
    }

    /// Effects to try for the mess, in order.
    pub fn mess_effects(&self) -> Vec<u32> {
        if self.mess_fx_count == 0 {
            MESS_FX_DEFAULT.iter().map(|n| crate::math::joaat32(n)).collect()
        } else {
            self.mess_fx[..usize::from(self.mess_fx_count)].to_vec()
        }
    }

    /// Total finisher length: build-up, shakes, recovery.
    pub fn finisher_total_ms(&self) -> u64 {
        self.build_ms + self.shakes_total_ms() + self.recovery_ms
    }

    /// Length of the shake phase: `shake_count` bursts, each followed by a pause.
    pub fn shakes_total_ms(&self) -> u64 {
        u64::from(self.shake_count) * (self.shake_ms + self.shake_pause_ms)
    }
}

/// Most effect names `[mess] effects` takes.
pub const MESS_FX_MAX: usize = 6;
/// Built-in mess effects, tried in order until one spawns: pale foam / liquid / spray effects from
/// the `core` asset. Particle names can't be listed offline (hashed in the exe, archives
/// unreadable), so the log says which one worked; override with `[mess] effects`.
pub const MESS_FX_DEFAULT: [&str; 5] =
    ["ent_sht_extinguisher", "ent_sht_water", "water_splash_ped", "ent_sht_steam", "ent_amb_foam"];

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
    fn set(&mut self, key: &str, v: &str) -> Result<(), String> {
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

/// Parses everything: the numbers, the names, and the problems found.
pub fn parse_all(text: &str) -> (Tuning, Names, Vec<String>) {
    let mut names = Names::default();
    let (t, problems) = Tuning::parse_into(text, &mut names);
    (t, names, problems)
}

/// The file written on first run (the defaults, documented).
pub fn default_ini_text() -> String {
    let d = Tuning::DEFAULT;
    format!(
        "; VISF intimacy tuning. Edit and save: changes apply in-game within ~2 seconds, no rebuild.\n\
         ; Delete a line (or this file) to go back to its default. Values are clamped to safe ranges.\n\
         ; Speeds are animation speed multipliers (1.0 = normal).\n\
         \n\
         [names]\n\
         ; What the two protagonists are called in notifications (1-20 characters). Every mod\n\
         ; notification also shows the name of the character you are playing.\n\
         jason = Jason\n\
         lucia = Lucia\n\
         \n\
         [scene]\n\
         ; Speed Up / Speed Down step, and the allowed speed range.\n\
         speed_step = {}\n\
         min_speed = {}\n\
         max_speed = {}\n\
         \n\
         [finisher]\n\
         ; End Scene plays: build-up -> shakes -> his yell + her yell -> recovery crawl -> scene ends.\n\
         ; Build-up length, and how much faster than the current speed it gets.\n\
         build_ms = {}\n\
         build_extra_speed = {}\n\
         ; He (the male only) shakes this many times before finishing: a shudder through his hips and\n\
         ; back for shake_ms, then a short pause. Strength is the peak angle; hz how fast it shudders.\n\
         shake_count = {}\n\
         shake_ms = {}\n\
         shake_pause_ms = {}\n\
         shake_strength_degrees = {}\n\
         shake_hz = {}\n\
         ; Animation speed while he shakes and at the moment he finishes.\n\
         climax_speed = {}\n\
         ; Recovery after he finishes: slows from climax_speed down to crawl_speed over recovery_ms.\n\
         ; Higher recovery_ease = slows sooner and lingers longer near the crawl.\n\
         recovery_ms = {}\n\
         crawl_speed = {}\n\
         recovery_ease = {}\n\
         ; Her yell follows his by this much.\n\
         partner_yell_delay_ms = {}\n\
         ; Breathing sighs during recovery (ms after recovery starts).\n\
         male_breath_ms = {}\n\
         female_breath_ms = {}\n\
         ; Chance (0.0 - 1.0) her yell is disgusted instead of happy.\n\
         female_disgusted_chance = {}\n\
         \n\
         [rewards]\n\
         ; Scenes shorter than this earn nothing (no cash, Afterglow or relationship boost).\n\
         min_scene_seconds = {}\n\
         ; Jason's cut reaches the tier maximum at this scene length.\n\
         full_pay_scene_seconds = {}\n\
         ; Jason's Cut (cash for Jason after a free encounter) is only used when [jason_pays] is off.\n\
         ; Jason's Cut tiers, in dollars (Mod Settings > Intimacy > Jason's Cut picks the tier).\n\
         pay_small_min = {}\n\
         pay_small_max = {}\n\
         pay_normal_min = {}\n\
         pay_normal_max = {}\n\
         pay_generous_min = {}\n\
         pay_generous_max = {}\n\
         ; Afterglow lengths (Mod Settings > Intimacy > Afterglow picks one).\n\
         afterglow_short_seconds = {}\n\
         afterglow_medium_seconds = {}\n\
         afterglow_long_seconds = {}\n\
         ; Relationship points Jason and Lucia gain per finished scene together (0 = off; the game's\n\
         ; relationship score runs up to 100).\n\
         relationship_boost = {}\n\
         \n\
         ; ---- Money: every amount below is a dollar range (min - max). The amount grows with scene\n\
         ; length: the minimum at min_scene_seconds, the maximum at full_pay_scene_seconds.\n\
         \n\
         [jason_pays]\n\
         ; Jason pays the women he sleeps with after a finished scene: Pester dates, flirt pickups,\n\
         ; Quick Start strangers and (pay_mandy = 1) Mandy. Fappages escorts already charge their ad\n\
         ; rate, and scenes with Lucia are free. enabled = 0 brings back Jason's Cut instead.\n\
         enabled = {}\n\
         min = {}\n\
         max = {}\n\
         pay_mandy = {}\n\
         \n\
         [lucia_earns]\n\
         ; Lucia is paid after every finished scene with a Pester date or a Fappages man (she no\n\
         ; longer pays the Fappages ad rate).\n\
         pester_min = {}\n\
         pester_max = {}\n\
         fappages_min = {}\n\
         fappages_max = {}\n\
         \n\
         [arrange]\n\
         ; Arrange hotkey (Ctrl+F8 / LB+D-pad Right by default, see intimacy-keys.ini): with the other\n\
         ; protagonist within radius_meters, Jason gives Lucia to the nearest man, or Lucia offers the\n\
         ; nearest woman to Jason. You watch; the player is paid after the finished scene.\n\
         radius_meters = {}\n\
         jason_gives_lucia_min = {}\n\
         jason_gives_lucia_max = {}\n\
         lucia_offers_girl_min = {}\n\
         lucia_offers_girl_max = {}\n\
         \n\
         [mess]\n\
         ; When he finishes: a white burst from him, then white residue that stays on her (following\n\
         ; her, even after the scene) for this many seconds. 0 = off.\n\
         seconds = {}\n\
         burst_scale = {}\n\
         residue_scale = {}\n\
         ; How often the residue is refreshed (lower = denser, steadier).\n\
         residue_interval_ms = {}\n\
         ; Particle effects to try, in order, until one works (see visf.log: 'intimacy[mess]').\n\
         ; fx_asset = core\n\
         ; effects = {}\n\
         \n\
         [sound]\n\
         ; Skin slap on every thrust (vaginal / anal positions). 0 = off, 1.0 = full volume, higher =\n\
         ; louder still (soft-clipped, up to 4.0). Your own sounds: put slap*.wav files in\n\
         ; mods\\intimacy\\sounds\\ (picked at random; restart the game after adding them).\n\
         slap_volume = {}\n\
         ; Shortest time between two slaps (ms).\n\
         slap_min_gap_ms = {}\n\
         \n\
         [aftermath]\n\
         ; After Jason finishes a Quick Start scene with a random stranger, everyone within this many\n\
         ; meters panics and runs from him (0 = off), this far.\n\
         panic_radius_meters = {}\n\
         panic_flee_meters = {}\n\
         \n\
         [camera]\n\
         ; First-person (POV) free look limit, each way, in degrees (5 - 85).\n\
         pov_look_limit_degrees = {}\n\
         pov_mouse_sensitivity = {}\n\
         pov_stick_sensitivity = {}\n",
        d.speed_step,
        d.min_speed,
        d.max_speed,
        d.build_ms,
        d.build_extra_speed,
        d.shake_count,
        d.shake_ms,
        d.shake_pause_ms,
        d.shake_strength_deg,
        d.shake_hz,
        d.climax_speed,
        d.recovery_ms,
        d.crawl_speed,
        d.recovery_ease,
        d.partner_yell_delay_ms,
        d.male_breath_ms,
        d.female_breath_ms,
        d.female_disgusted_chance,
        d.min_scene_secs,
        d.full_pay_scene_secs,
        d.pay_small.0,
        d.pay_small.1,
        d.pay_normal.0,
        d.pay_normal.1,
        d.pay_generous.0,
        d.pay_generous.1,
        d.afterglow_short_secs,
        d.afterglow_medium_secs,
        d.afterglow_long_secs,
        d.relationship_boost,
        u8::from(d.jason_pays),
        d.jason_pay.0,
        d.jason_pay.1,
        u8::from(d.jason_pays_mandy),
        d.lucia_pester_pay.0,
        d.lucia_pester_pay.1,
        d.lucia_fappages_pay.0,
        d.lucia_fappages_pay.1,
        d.arrange_radius_m,
        d.arrange_lucia_pay.0,
        d.arrange_lucia_pay.1,
        d.arrange_girl_pay.0,
        d.arrange_girl_pay.1,
        d.mess_seconds,
        d.mess_burst_scale,
        d.mess_residue_scale,
        d.mess_residue_interval_ms,
        MESS_FX_DEFAULT.join(", "),
        d.slap_volume,
        d.slap_min_gap_ms,
        d.panic_radius_m,
        d.panic_flee_m,
        d.pov_look_limit_deg,
        d.pov_mouse_sensitivity,
        d.pov_stick_sensitivity,
    )
}

struct Store {
    current: Tuning,
    names: Option<Names>,
    last_check: Option<Instant>,
    last_mtime: Option<SystemTime>,
}

static STORE: Mutex<Store> = Mutex::new(Store { current: Tuning::DEFAULT, names: None, last_check: None, last_mtime: None });

const POLL_EVERY: std::time::Duration = std::time::Duration::from_millis(1_500);

pub fn ini_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("BBC_INTIMACY_TUNING_INI").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    Some(crate::keybinds::ini_path()?.with_file_name("intimacy-tuning.ini"))
}

/// The current values.
pub fn get() -> Tuning {
    STORE.lock().map_or(Tuning::DEFAULT, |s| s.current)
}

/// The current names.
pub fn names() -> Names {
    STORE.lock().ok().and_then(|s| s.names.clone()).unwrap_or_default()
}

/// Loads the file at startup, writing the documented defaults if it does not exist.
pub fn init() {
    let Some(path) = ini_path() else { return };
    if !path.exists() {
        match fs::write(&path, default_ini_text()) {
            Ok(()) => tracing::info!("intimacy[tuning]: wrote defaults to {}", path.display()),
            Err(e) => tracing::warn!("intimacy[tuning]: could not write {}: {e}", path.display()),
        }
    }
    reload(&path);
}

/// Re-reads the file if it changed (rate-limited); call once per frame.
pub fn poll() {
    let Some(path) = ini_path() else { return };
    {
        let Ok(mut s) = STORE.lock() else { return };
        if s.last_check.is_some_and(|t| t.elapsed() < POLL_EVERY) {
            return;
        }
        s.last_check = Some(Instant::now());
        let mtime = fs::metadata(&path).and_then(|m| m.modified()).ok();
        if mtime.is_none() || mtime == s.last_mtime {
            return;
        }
    }
    reload(&path);
}

fn reload(path: &std::path::Path) {
    let mtime = fs::metadata(path).and_then(|m| m.modified()).ok();
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!("intimacy[tuning]: could not read {}: {e}; using defaults", path.display());
            String::new()
        }
    };
    let (t, names, problems) = parse_all(&text);
    for p in &problems {
        tracing::warn!("intimacy[tuning]: {}: {p} (default kept)", path.display());
    }
    if let Ok(mut s) = STORE.lock() {
        let changed = s.current != t || s.names.as_ref() != Some(&names);
        s.current = t;
        s.names = Some(names);
        s.last_mtime = mtime;
        s.last_check = Some(Instant::now());
        if changed {
            tracing::info!("intimacy[tuning]: loaded {} ({} problem(s))", path.display(), problems.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_parses_back_to_the_defaults() {
        let (t, problems) = Tuning::parse(&default_ini_text());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(t, Tuning::DEFAULT);
        assert_eq!(Tuning::DEFAULT.clamped(), Tuning::DEFAULT);
    }

    #[test]
    fn values_override_clamp_and_report_problems() {
        let text = "[finisher]\nshake_count = 5 ; more shakes\nrecovery_ms=9000\ncrawl_speed = -3\nbogus = 1\n\
                    [Camera]\nPOV_LOOK_LIMIT_DEGREES = 120\n[rewards]\npay_normal_min = 200\npay_normal_max = 100\n\
                    relationship_boost = abc\n";
        let (t, problems) = Tuning::parse(text);
        assert_eq!(t.shake_count, 5);
        assert_eq!(t.recovery_ms, 9_000);
        assert_eq!(t.crawl_speed, 0.0);
        assert_eq!(t.pov_look_limit_deg, 85.0);
        assert_eq!(t.pay_normal, (200, 200), "max raised to min");
        assert_eq!(t.relationship_boost, Tuning::DEFAULT.relationship_boost);
        assert_eq!(problems.len(), 2, "{problems:?}");
    }

    #[test]
    fn names_parse_and_personalize_notifications() {
        let (_, n, problems) = parse_all("[names]\njason = Mike\nlucia = \"Rosa\"\nbogus = x\n[names]\njason =\n");
        assert_eq!((n.jason.as_str(), n.lucia.as_str()), ("Mike", "Rosa"));
        assert_eq!(problems.len(), 2, "{problems:?}");
        let (_, d, p) = parse_all(&default_ini_text());
        assert!(p.is_empty() && d == Names::default());

        let (t, b) = n.personalize(Some(Protagonist::Jason), "JASON'S CUT", "+$50");
        assert_eq!((t.as_str(), b.as_str()), ("MIKE'S CUT", "+$50"));
        let (t, b) = n.personalize(Some(Protagonist::Lucia), "RELATIONSHIP", "Jason & Lucia +3 (40)");
        assert_eq!((t.as_str(), b.as_str()), ("ROSA | RELATIONSHIP", "Mike & Rosa +3 (40)"));
        let (t, _) = n.personalize(None, "INTIMACY", "");
        assert_eq!(t, "INTIMACY");
        let (t, _) = Names::default().personalize(Some(Protagonist::Lucia), "STREET CLIENT", "x");
        assert_eq!(t, "LUCIA | STREET CLIENT");
        let mut long = Names::default();
        assert!(long.set("names.jason", "ABCDEFGHIJKLMNOPQRSTUVWXYZ").is_err());
        assert!(long.set("names.jason", "~r~Red").is_err());
    }

    #[test]
    fn mess_effects_default_and_override() {
        let d = Tuning::DEFAULT;
        assert_eq!(d.mess_effects().len(), MESS_FX_DEFAULT.len());
        assert_eq!(d.mess_asset(), crate::math::joaat32("core"));
        let (t, p) = Tuning::parse("[mess]\nseconds = 90\nfx_asset = scr_custom\neffects = A_One, b_two ,\n");
        assert!(p.is_empty(), "{p:?}");
        assert_eq!(t.mess_seconds, 90);
        assert_eq!(t.mess_effects(), vec![crate::math::joaat32("a_one"), crate::math::joaat32("b_two")]);
        assert_eq!(t.mess_asset(), crate::math::joaat32("scr_custom"));
        let (t, p) = Tuning::parse("[mess]\nseconds = 5000\neffects = ,\n");
        assert_eq!((t.mess_seconds, p.len()), (600, 1));
    }

    #[test]
    fn timeline_totals() {
        let d = Tuning::DEFAULT;
        assert_eq!(d.shakes_total_ms(), 3 * (450 + 400));
        assert_eq!(d.finisher_total_ms(), 2_500 + 2_550 + 5_800);
    }
}
