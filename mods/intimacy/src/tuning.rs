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

    // [getup]
    /// After the finisher, he gets up from a kneel and she from lying on her back before the scene ends.
    pub getup: bool,
    /// Get-up playback speed (1.0 = the clip's 7.0 s).
    pub getup_speed: f32,

    /// Game get-up animations (`[getup] female_* / male_*`); a complete one replaces the built-in clip.
    pub getup_female: GameAnim,
    pub getup_male: GameAnim,

    // [hurt_anim]
    /// Game animation each actor plays after getting up (female = actor1, male = actor0).
    pub hurt_female: GameAnim,
    pub hurt_male: GameAnim,
    /// Wait after the scene ends before the hurt animations start.
    pub hurt_delay_ms: u64,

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

    // [cash_menu]
    /// Relationship menu (D-pad Right): Jason and Lucia give each other cash.
    pub cash_menu: bool,
    /// Dollars one RT / LT press moves.
    pub cash_step_usd: u32,
    /// Hold RT / LT this long before it repeats.
    pub cash_hold_delay_ms: u64,
    /// Then one step every this many ms.
    pub cash_repeat_ms: u64,
    /// How close the other protagonist must be.
    pub cash_radius_m: f32,
    /// The menu closes after this long without input.
    pub cash_close_secs: u64,
    /// `true` = the other protagonist's own game wallet when the game gives them one (else their
    /// VISF purse); `false` = always the purse.
    pub cash_partner_wallet_auto: bool,

    // [quick_start]
    /// Lucia's small take from a Quick Start (LB+D-pad Up / F8) encounter.
    pub quick_lucia_pay: (u32, u32),
    /// Jason's small take from a Quick Start encounter (instead of paying her).
    pub quick_jason_pay: (u32, u32),
    /// After Jason finishes a Quick Start scene, the woman keeps her clothes off.
    pub quick_female_stays_nude: bool,

    // [strip]
    /// Stripped women keep jewellery, watches, glasses, hats, belts, gloves, scarves.
    pub strip_keep_accessories: bool,
    /// Stripped women keep shoes / boots / socks.
    pub strip_keep_shoes: bool,

    // [mess]
    /// How long the white residue stays on her after he finishes (0 = no mess at all).
    pub mess_seconds: u64,
    /// No longer used (the spray burst was removed); still read so older INIs load cleanly.
    pub mess_burst_scale: f32,
    pub mess_residue_scale: f32,
    pub mess_residue_interval_ms: u64,
    /// `true` = slow drops that run down and fall off her (default); `false` = the old spray.
    pub mess_drip: bool,
    /// Size of one drop.
    pub drip_scale: f32,
    /// Average time between new drops.
    pub drip_interval_ms: u64,
    /// How far a drop falls before it is gone.
    pub drip_fall_m: f32,
    /// How long a drop clings before it falls.
    pub drip_hang_ms: u64,
    /// Size of the patch kept stuck on her where he finished (drip style).
    pub stick_scale: f32,
    /// How often that patch is redrawn (0 = no patch, drops only).
    pub stick_interval_ms: u64,
    /// PTFX asset hash (`0` = `core`).
    pub mess_fx_asset: u32,
    /// Effect hashes to try in order (`mess_fx_count == 0` = the built-in list, [`MESS_FX_DEFAULT`]).
    pub mess_fx: [u32; MESS_FX_MAX],
    pub mess_fx_count: u8,
    /// Tint for every mess particle, red / green / blue 0-1 (red below 0 = the effect's own colour),
    /// and its opacity 0-1 (below 0 = the effect's own).
    pub mess_color: [f32; 3],
    pub mess_alpha: f32,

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

    // [witness]
    /// How far away a bystander can notice a nude person.
    pub witness_radius_m: f32,
    /// How long they turn and stare.
    pub witness_look_ms: u64,
    /// Chance (0-1) that they then walk away from a nude protagonist, and how far.
    pub witness_walk_away_chance: f32,
    pub witness_walk_away_m: f32,
    /// The same bystander does not react again for this long.
    pub witness_cooldown_secs: u64,
    /// Most bystanders who start reacting in one second.
    pub witness_max_at_once: u32,

    // [npc_sex]
    /// Nude women within this many metres of the player can be approached.
    pub npc_sex_radius_m: f32,
    /// A man must be this close to her to walk over.
    pub npc_sex_approach_m: f32,
    /// Time between two looks for a pair, and the chance (0-1) that one starts.
    pub npc_sex_check_secs: u64,
    pub npc_sex_approach_chance: f32,
    /// Chance (0-1) that an NPC woman says yes.
    pub npc_sex_accept_chance: f32,
    /// How long the sex lasts, picked at random between these.
    pub npc_sex_min_secs: u64,
    pub npc_sex_max_secs: u64,
    /// The same man does not ask anyone again for this long; the same woman is not asked for this long.
    pub npc_sex_cooldown_secs: u64,
    pub npc_sex_female_cooldown_secs: u64,
    /// After a yes or a no he walks this far away.
    pub npc_sex_walk_away_m: f32,
    /// After a finished NPC scene she runs this far from him, as women run from Jason after a
    /// Quick Start (0 = she stays).
    pub npc_sex_run_away_m: f32,
    /// Pace of an NPC pair: starts at `start_speed`, builds to `high_speed` over `ramp_secs`.
    pub npc_sex_start_speed: f32,
    pub npc_sex_high_speed: f32,
    pub npc_sex_ramp_secs: f32,
    /// He gives up walking over after this long.
    pub npc_sex_approach_timeout_secs: u64,
    /// Move speed walking over (1 = walk, 2 = jog, 3 = sprint).
    pub npc_sex_approach_speed: f32,
    /// Police busy with a suspect (fighting or arresting, the player included) come over too.
    pub npc_sex_police_join: bool,
    /// Men also ask a nude Lucia when you play her, and how long the Accept prompt stays up.
    pub npc_sex_ask_player: bool,
    pub npc_sex_prompt_secs: u64,
    /// What he pays Lucia when she accepts (scaled by scene time like every other payout).
    pub npc_sex_lucia_pay: (u32, u32),
    // [sex_crowd]
    /// People within this many metres who can see a scene come over and cheer.
    pub crowd_radius_m: f32,
    /// They stand this far from the pair.
    pub crowd_watch_m: f32,
    /// Most people in the crowd (0 = off), and most who join in one second.
    pub crowd_max: u32,
    pub crowd_per_second: u32,
    /// Move speed coming over (1 = walk, 2 = jog, 3 = sprint).
    pub crowd_speed: f32,
    /// Which scenes draw a crowd: yours, NPC pairs'.
    pub crowd_player_scenes: bool,
    pub crowd_npc_scenes: bool,
    /// Which animations they use.
    pub npc_sex_doggy: bool,
    pub npc_sex_missionary: bool,
    pub npc_sex_blowjob: bool,
    pub npc_sex_deepthroat: bool,
    pub npc_sex_prone_bone: bool,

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

        getup: true,
        getup_speed: 1.0,

        // The game's own get-up clips (hashes from the user; kind unconfirmed, see visf.log).
        getup_female: GameAnim { dict: 0, clip: 0xCCB8_0502, reverse: true },
        getup_male: GameAnim { dict: 0, clip: 0x173F_7AA1, reverse: true },

        hurt_female: GameAnim::NONE,
        hurt_male: GameAnim::NONE,
        hurt_delay_ms: 600,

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

        cash_menu: true,
        cash_step_usd: 100,
        cash_hold_delay_ms: 400,
        cash_repeat_ms: 110,
        cash_radius_m: 6.0,
        cash_close_secs: 20,
        cash_partner_wallet_auto: true,

        quick_lucia_pay: (20, 80),
        quick_jason_pay: (10, 50),
        quick_female_stays_nude: true,

        strip_keep_accessories: true,
        strip_keep_shoes: true,

        mess_seconds: 60,
        mess_burst_scale: 0.6,
        mess_residue_scale: 0.25,
        mess_residue_interval_ms: 600,
        mess_drip: true,
        drip_scale: 0.12,
        drip_interval_ms: 1_100,
        drip_fall_m: 0.35,
        drip_hang_ms: 350,
        stick_scale: 0.06,
        stick_interval_ms: 200,
        mess_fx_asset: 0,
        mess_fx: [0; MESS_FX_MAX],
        mess_fx_count: 0,
        mess_color: [1.0, 1.0, 1.0],
        mess_alpha: 1.0,

        slap_volume: 1.6,
        slap_min_gap_ms: 150,

        panic_radius_m: 25.0,
        panic_flee_m: 45.0,

        witness_radius_m: 18.0,
        witness_look_ms: 4_000,
        witness_walk_away_chance: 0.4,
        witness_walk_away_m: 30.0,
        witness_cooldown_secs: 120,
        witness_max_at_once: 3,

        npc_sex_radius_m: 30.0,
        npc_sex_approach_m: 15.0,
        npc_sex_check_secs: 1,
        npc_sex_approach_chance: 1.0,
        npc_sex_accept_chance: 0.7,
        npc_sex_min_secs: 5,
        npc_sex_max_secs: 10,
        npc_sex_cooldown_secs: 300,
        npc_sex_female_cooldown_secs: 60,
        npc_sex_walk_away_m: 30.0,
        npc_sex_run_away_m: 45.0,
        npc_sex_start_speed: 0.6,
        npc_sex_high_speed: 1.8,
        npc_sex_ramp_secs: 3.0,
        npc_sex_approach_timeout_secs: 25,
        npc_sex_approach_speed: 2.0,
        npc_sex_police_join: true,
        npc_sex_ask_player: true,
        npc_sex_prompt_secs: 8,
        npc_sex_lucia_pay: (50, 150),
        crowd_radius_m: 25.0,
        crowd_watch_m: 3.5,
        crowd_max: 6,
        crowd_per_second: 2,
        crowd_speed: 2.0,
        crowd_player_scenes: true,
        crowd_npc_scenes: true,
        npc_sex_doggy: true,
        npc_sex_missionary: true,
        npc_sex_blowjob: true,
        npc_sex_deepthroat: true,
        npc_sex_prone_bone: true,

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
            if section == "sounds" {
                // Read by `sounds::load_config`.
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

            "getup.enabled" => self.getup = u(v)? != 0,
            "getup.speed" => self.getup_speed = f(v)?,

            "getup.female_dict" => self.getup_female.dict = anim_hash(v)?,
            "getup.female_clip" => self.getup_female.clip = anim_hash(v)?,
            "getup.female_reverse" => self.getup_female.reverse = u(v)? != 0,
            "getup.male_dict" => self.getup_male.dict = anim_hash(v)?,
            "getup.male_clip" => self.getup_male.clip = anim_hash(v)?,
            "getup.male_reverse" => self.getup_male.reverse = u(v)? != 0,

            // `[after_anim]` was this section's name in one earlier build.
            "hurt_anim.female_dict" | "after_anim.female_dict" => self.hurt_female.dict = anim_hash(v)?,
            "hurt_anim.female_clip" | "after_anim.female_clip" => self.hurt_female.clip = anim_hash(v)?,
            "hurt_anim.female_reverse" | "after_anim.female_reverse" => self.hurt_female.reverse = u(v)? != 0,
            "hurt_anim.male_dict" | "after_anim.male_dict" => self.hurt_male.dict = anim_hash(v)?,
            "hurt_anim.male_clip" | "after_anim.male_clip" => self.hurt_male.clip = anim_hash(v)?,
            "hurt_anim.male_reverse" | "after_anim.male_reverse" => self.hurt_male.reverse = u(v)? != 0,
            "hurt_anim.delay_ms" | "after_anim.delay_ms" => self.hurt_delay_ms = u(v)?,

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

            "cash_menu.enabled" => self.cash_menu = u(v)? != 0,
            "cash_menu.step_usd" => self.cash_step_usd = u(v)?.min(u64::from(u32::MAX)) as u32,
            "cash_menu.hold_delay_ms" => self.cash_hold_delay_ms = u(v)?,
            "cash_menu.repeat_ms" => self.cash_repeat_ms = u(v)?,
            "cash_menu.radius_meters" => self.cash_radius_m = f(v)?,
            "cash_menu.close_seconds" => self.cash_close_secs = u(v)?,
            "cash_menu.partner_wallet" => {
                self.cash_partner_wallet_auto = match v.trim().to_ascii_lowercase().as_str() {
                    "auto" => true,
                    "purse" => false,
                    _ => return Err(format!("'{v}' is not auto or purse")),
                }
            }

            "quick_start.lucia_min" => self.quick_lucia_pay.0 = u(v)? as u32,
            "quick_start.lucia_max" => self.quick_lucia_pay.1 = u(v)? as u32,
            "quick_start.jason_min" => self.quick_jason_pay.0 = u(v)? as u32,
            "quick_start.jason_max" => self.quick_jason_pay.1 = u(v)? as u32,
            "quick_start.female_stays_nude" => self.quick_female_stays_nude = u(v)? != 0,

            "strip.keep_accessories" => self.strip_keep_accessories = u(v)? != 0,
            "strip.keep_shoes" => self.strip_keep_shoes = u(v)? != 0,
            "mess.seconds" => self.mess_seconds = u(v)?,
            "mess.color_red" => self.mess_color[0] = f(v)?,
            "mess.color_green" => self.mess_color[1] = f(v)?,
            "mess.color_blue" => self.mess_color[2] = f(v)?,
            "mess.alpha" => self.mess_alpha = f(v)?,
            "mess.burst_scale" => self.mess_burst_scale = f(v)?,
            "mess.residue_scale" => self.mess_residue_scale = f(v)?,
            "mess.residue_interval_ms" => self.mess_residue_interval_ms = u(v)?,
            "mess.style" => {
                self.mess_drip = match v.trim().to_ascii_lowercase().as_str() {
                    "drip" => true,
                    "spray" => false,
                    _ => return Err(format!("'{v}' is not drip or spray")),
                }
            }
            "mess.drip_scale" => self.drip_scale = f(v)?,
            "mess.drip_interval_ms" => self.drip_interval_ms = u(v)?,
            "mess.drip_fall_meters" => self.drip_fall_m = f(v)?,
            "mess.drip_hang_ms" => self.drip_hang_ms = u(v)?,
            "mess.stick_scale" => self.stick_scale = f(v)?,
            "mess.stick_interval_ms" => self.stick_interval_ms = u(v)?,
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

            "witness.radius_meters" => self.witness_radius_m = f(v)?,
            "witness.look_ms" => self.witness_look_ms = u(v)?,
            "witness.walk_away_chance" => self.witness_walk_away_chance = f(v)?,
            "witness.walk_away_meters" => self.witness_walk_away_m = f(v)?,
            "witness.cooldown_seconds" => self.witness_cooldown_secs = u(v)?,
            "witness.max_at_once" => self.witness_max_at_once = u(v)? as u32,

            "npc_sex.radius_meters" => self.npc_sex_radius_m = f(v)?,
            "npc_sex.approach_meters" => self.npc_sex_approach_m = f(v)?,
            "npc_sex.check_seconds" => self.npc_sex_check_secs = u(v)?,
            "npc_sex.approach_chance" => self.npc_sex_approach_chance = f(v)?,
            "npc_sex.accept_chance" => self.npc_sex_accept_chance = f(v)?,
            "npc_sex.min_seconds" => self.npc_sex_min_secs = u(v)?,
            "npc_sex.max_seconds" => self.npc_sex_max_secs = u(v)?,
            "npc_sex.cooldown_seconds" => self.npc_sex_cooldown_secs = u(v)?,
            "npc_sex.female_cooldown_seconds" => self.npc_sex_female_cooldown_secs = u(v)?,
            "npc_sex.walk_away_meters" => self.npc_sex_walk_away_m = f(v)?,
            "npc_sex.run_away_meters" => self.npc_sex_run_away_m = f(v)?,
            "npc_sex.start_speed" => self.npc_sex_start_speed = f(v)?,
            "npc_sex.high_speed" => self.npc_sex_high_speed = f(v)?,
            "npc_sex.ramp_seconds" => self.npc_sex_ramp_secs = f(v)?,
            "npc_sex.approach_timeout_seconds" => self.npc_sex_approach_timeout_secs = u(v)?,
            "sex_crowd.radius_meters" => self.crowd_radius_m = f(v)?,
            "sex_crowd.watch_meters" => self.crowd_watch_m = f(v)?,
            "sex_crowd.max_people" => self.crowd_max = u(v)? as u32,
            "sex_crowd.join_per_second" => self.crowd_per_second = u(v)? as u32,
            "sex_crowd.approach_speed" => self.crowd_speed = f(v)?,
            "sex_crowd.player_scenes" => self.crowd_player_scenes = u(v)? != 0,
            "sex_crowd.npc_scenes" => self.crowd_npc_scenes = u(v)? != 0,
            "npc_sex.approach_speed" => self.npc_sex_approach_speed = f(v)?,
            "npc_sex.police_join" => self.npc_sex_police_join = u(v)? != 0,
            "npc_sex.ask_player" => self.npc_sex_ask_player = u(v)? != 0,
            "npc_sex.prompt_seconds" => self.npc_sex_prompt_secs = u(v)?,
            "npc_sex.lucia_pay_min" => self.npc_sex_lucia_pay.0 = u(v)? as u32,
            "npc_sex.lucia_pay_max" => self.npc_sex_lucia_pay.1 = u(v)? as u32,
            "npc_sex.doggy" => self.npc_sex_doggy = u(v)? != 0,
            "npc_sex.missionary" => self.npc_sex_missionary = u(v)? != 0,
            "npc_sex.blowjob" => self.npc_sex_blowjob = u(v)? != 0,
            "npc_sex.deepthroat" => self.npc_sex_deepthroat = u(v)? != 0,
            "npc_sex.prone_bone" => self.npc_sex_prone_bone = u(v)? != 0,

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
        self.getup_speed = self.getup_speed.clamp(0.25, 3.0);
        self.hurt_delay_ms = self.hurt_delay_ms.clamp(250, 20_000);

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
        self.cash_step_usd = self.cash_step_usd.clamp(1, 100_000);
        self.cash_hold_delay_ms = self.cash_hold_delay_ms.clamp(100, 3_000);
        self.cash_repeat_ms = self.cash_repeat_ms.clamp(30, 2_000);
        self.cash_radius_m = self.cash_radius_m.clamp(1.5, 25.0);
        self.cash_close_secs = self.cash_close_secs.clamp(3, 600);
        self.quick_lucia_pay = pay(self.quick_lucia_pay);
        self.quick_jason_pay = pay(self.quick_jason_pay);
        self.npc_sex_lucia_pay = pay(self.npc_sex_lucia_pay);

        self.mess_seconds = self.mess_seconds.min(600);
        // Below 0 = off (the game's own "not set" value is -1).
        let unit = |x: f32| if x < 0.0 { -1.0 } else { x.min(1.0) };
        self.mess_color = if self.mess_color[0] < 0.0 { [-1.0; 3] } else { self.mess_color.map(|c| c.clamp(0.0, 1.0)) };
        self.mess_alpha = unit(self.mess_alpha);
        self.mess_burst_scale = self.mess_burst_scale.clamp(0.0, 3.0);
        self.mess_residue_scale = self.mess_residue_scale.clamp(0.02, 2.0);
        self.mess_residue_interval_ms = self.mess_residue_interval_ms.clamp(150, 5_000);
        self.drip_scale = self.drip_scale.clamp(0.02, 1.0);
        self.drip_interval_ms = self.drip_interval_ms.clamp(200, 10_000);
        self.drip_fall_m = self.drip_fall_m.clamp(0.05, 1.5);
        self.drip_hang_ms = self.drip_hang_ms.min(3_000);
        self.stick_scale = self.stick_scale.clamp(0.01, 1.0);
        if self.stick_interval_ms != 0 {
            self.stick_interval_ms = self.stick_interval_ms.clamp(60, 5_000);
        }

        self.slap_volume = self.slap_volume.clamp(0.0, 4.0);
        self.slap_min_gap_ms = self.slap_min_gap_ms.clamp(60, 2_000);

        self.panic_radius_m = self.panic_radius_m.clamp(0.0, 80.0);
        self.panic_flee_m = self.panic_flee_m.clamp(10.0, 150.0);

        self.witness_radius_m = self.witness_radius_m.clamp(3.0, 60.0);
        self.witness_look_ms = self.witness_look_ms.clamp(500, 30_000);
        self.witness_walk_away_chance = self.witness_walk_away_chance.clamp(0.0, 1.0);
        self.witness_walk_away_m = self.witness_walk_away_m.clamp(5.0, 100.0);
        self.witness_cooldown_secs = self.witness_cooldown_secs.clamp(10, 3_600);
        self.witness_max_at_once = self.witness_max_at_once.clamp(1, 12);

        self.npc_sex_radius_m = self.npc_sex_radius_m.clamp(5.0, 80.0);
        self.npc_sex_approach_m = self.npc_sex_approach_m.clamp(3.0, 40.0);
        self.npc_sex_check_secs = self.npc_sex_check_secs.clamp(1, 120);
        self.npc_sex_approach_chance = self.npc_sex_approach_chance.clamp(0.0, 1.0);
        self.npc_sex_accept_chance = self.npc_sex_accept_chance.clamp(0.0, 1.0);
        self.npc_sex_min_secs = self.npc_sex_min_secs.clamp(2, 120);
        self.npc_sex_max_secs = self.npc_sex_max_secs.clamp(self.npc_sex_min_secs, 120);
        // A man never asks again in under 2 minutes.
        self.npc_sex_cooldown_secs = self.npc_sex_cooldown_secs.clamp(120, 7_200);
        self.npc_sex_female_cooldown_secs = self.npc_sex_female_cooldown_secs.clamp(10, 3_600);
        self.npc_sex_walk_away_m = self.npc_sex_walk_away_m.clamp(5.0, 100.0);
        self.npc_sex_run_away_m = self.npc_sex_run_away_m.clamp(0.0, 150.0);
        // Within the scene speed range; the pace never drops as it builds.
        self.npc_sex_start_speed = self.npc_sex_start_speed.clamp(self.min_speed, self.max_speed);
        self.npc_sex_high_speed = self.npc_sex_high_speed.clamp(self.npc_sex_start_speed, self.max_speed);
        self.npc_sex_ramp_secs = self.npc_sex_ramp_secs.clamp(0.0, 30.0);
        self.npc_sex_approach_timeout_secs = self.npc_sex_approach_timeout_secs.clamp(5, 120);
        self.crowd_radius_m = self.crowd_radius_m.clamp(5.0, 60.0);
        self.crowd_watch_m = self.crowd_watch_m.clamp(2.0, 10.0);
        self.crowd_max = self.crowd_max.clamp(0, 16);
        self.crowd_per_second = self.crowd_per_second.clamp(1, 6);
        self.crowd_speed = self.crowd_speed.clamp(1.0, 3.0);
        self.npc_sex_approach_speed = self.npc_sex_approach_speed.clamp(1.0, 3.0);
        self.npc_sex_prompt_secs = self.npc_sex_prompt_secs.clamp(3, 30);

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

/// A game animation from the INI: dictionary + clip (joaat hashes), played once. Empty (or only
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

/// A hash as the INI writes it: `0x1234ABCD`, or nothing for none.
fn hash_text(h: u32) -> String {
    if h == 0 { String::new() } else { format!("{h:#010X}").replacen("0X", "0x", 1) }
}

/// The file written on first run (the defaults, documented).
pub fn default_ini_text() -> String {
    let mut s = tuning_ini_text();
    s.push('\n');
    s.push_str(&crate::sounds::default_ini_section());
    s
}

fn tuning_ini_text() -> String {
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
         [getup]\n\
         ; After he finishes, the pair get up before the scene ends (mocap get-up clip): he rises\n\
         ; from a kneel, she gets up from lying on her back. packs\\after-finisher\\getup.panim\n\
         ; replaces the clip built into the DLL when present. Skipped in car seats and on the hood\n\
         ; or trunk. End Scene again skips it.\n\
         enabled = {}\n\
         ; Playback speed (1.0 = 7.0 seconds; 2.0 = twice as fast).\n\
         speed = {}\n\
         ; ---- Game animations. Every animation entry in this file works the same way:\n\
         ; dict = the animation dictionary, clip = the clip inside it, each a hash (0xCCB80502) or a\n\
         ; name (e.g. get_up@standard). An entry is used only when BOTH are filled in; empty or half\n\
         ; filled = not used, that part plays as normal. reverse = 1 plays the clip backwards.\n\
         ; visf.log ('intimacy[anim]') says whether each hash exists as a dictionary, so a hash of\n\
         ; unknown kind can be tried in either slot.\n\
         ; The game's own get-up, played once the scene has ended, for each one filled in. It\n\
         ; replaces the built-in get-up above only if its dictionary exists in the game (visf.log:\n\
         ; 'intimacy[getup]: ... dictionary ... found'); otherwise the built-in get-up plays.\n\
         female_dict = {}\n\
         female_clip = {}\n\
         female_reverse = {}\n\
         male_dict = {}\n\
         male_clip = {}\n\
         male_reverse = {}\n\
         \n\
         [hurt_anim]\n\
         ; A game animation each one plays after getting up (same rules as the [getup] entries:\n\
         ; empty = not used).\n\
         female_dict =\n\
         female_clip =\n\
         female_reverse = 0\n\
         male_dict =\n\
         male_clip =\n\
         male_reverse = 0\n\
         ; Wait after the scene ends before they start (raise it so a game get-up finishes first).\n\
         delay_ms = {}\n\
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
         ; Jason pays the women he sleeps with after a finished scene: Pester dates, flirt pickups\n\
         ; and (pay_mandy = 1) Mandy. Quick Start strangers pay him instead (see [quick_start]).\n\
         ; Fappages escorts already charge their ad rate, and scenes with Lucia are free.\n\
         ; enabled = 0 brings back Jason's Cut instead.\n\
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
         [cash_menu]\n\
         ; Relationship menu: Jason and Lucia give each other cash. With the other one within\n\
         ; radius_meters and you on foot, press D-pad Right with no other button held (KB: Ctrl+F6;\n\
         ; rebind pad_cash_menu / cash_menu in intimacy-keys.ini).\n\
         ; RT (KB PageUp) gives step_usd, LT (PageDown) takes step_usd back, A (Home) gives your whole\n\
         ; wallet, B (Backspace) or D-pad Right again closes. Hold RT / LT to keep going.\n\
         enabled = {}\n\
         step_usd = {}\n\
         ; Hold RT / LT this long (ms) before it repeats, then one step every repeat_ms.\n\
         hold_delay_ms = {}\n\
         repeat_ms = {}\n\
         radius_meters = {}\n\
         ; The menu closes by itself after this many seconds without input.\n\
         close_seconds = {}\n\
         ; Where the other protagonist's cash goes. auto = their own game wallet when the game keeps\n\
         ; one for them, otherwise a purse VISF keeps (intimacy-purses.ini, next to this file).\n\
         ; purse = always the purse. A purse is paid into that character's wallet the next time you\n\
         ; play as them.\n\
         partner_wallet = {}\n\
         \n\
         [quick_start]\n\
         ; Quick Start scenes (Controller LB+D-pad Up, KB F8; rebind in intimacy-keys.ini) with someone\n\
         ; who is not a Pester date, Fappages contact, flirt pickup or Mandy.\n\
         ; Lucia earns a small amount from every one.\n\
         lucia_min = {}\n\
         lucia_max = {}\n\
         ; Jason earns a small amount too (he no longer pays these women; [jason_pays] still covers\n\
         ; Pester dates, flirt pickups and Mandy).\n\
         jason_min = {}\n\
         jason_max = {}\n\
         ; 1 = after Jason finishes, she stays nude (her clothes do not come back; Lucia always gets\n\
         ; hers back). 0 = dress her again.\n\
         female_stays_nude = {}\n\
         \n\
         [strip]\n\
         ; When a woman is stripped only her tops, bottoms and underwear come off. 1 = she keeps\n\
         ; her jewellery, watch, glasses, hat, belt, gloves and scarf / her shoes and socks. 0 = off too.\n\
         keep_accessories = {}\n\
         keep_shoes = {}\n\
         \n\
         [mess]\n\
         ; ----------------------------------------------------------------------------\n\
         ; MESS: the white mess he leaves on her when he finishes.\n\
         ; Where: on her face on oral stages, her anus on anal stages, otherwise her\n\
         ; vagina. It is stuck to her body and moves with her, also after the scene.\n\
         ; ----------------------------------------------------------------------------\n\
         \n\
         ; How long it stays on her, in seconds (0 - 600; 0 = no mess at all).\n\
         seconds = {}\n\
         \n\
         ; The look. Pick one:\n\
         ;   drip  = a small patch stays on her, and drops form there, cling for a\n\
         ;           moment, then run down and fall off. Uses the DRIP keys below.\n\
         ;   spray = a patch is sprayed onto her again and again.\n\
         ;           Uses the SPRAY keys below.\n\
         style = {}\n\
         \n\
         ; --- DRIP (only used when style = drip) ---\n\
         ; Size of each drop (0.02 - 1; bigger = easier to see).\n\
         drip_scale = {}\n\
         ; Time between drops, in ms (200 - 10000; lower = more drops).\n\
         drip_interval_ms = {}\n\
         ; How far a drop runs down before it falls off, in meters (0.05 - 1.5).\n\
         drip_fall_meters = {}\n\
         ; How long a drop clings before it starts to run, in ms (0 - 3000).\n\
         drip_hang_ms = {}\n\
         ; Size of the patch stuck on her (0.01 - 1).\n\
         stick_scale = {}\n\
         ; How often the patch is redrawn, in ms (60 - 5000; lower = steadier).\n\
         ; 0 = no patch, only the drops.\n\
         stick_interval_ms = {}\n\
         \n\
         ; --- SPRAY (only used when style = spray) ---\n\
         ; Size of the patch (0.02 - 2).\n\
         residue_scale = {}\n\
         ; How often it is sprayed again, in ms (150 - 5000; lower = thicker, steadier).\n\
         residue_interval_ms = {}\n\
         \n\
         ; --- COLOUR (both styles) ---\n\
         ; Tint: red, green, blue, each 0 - 1. 1 / 1 / 1 = pure white.\n\
         ;   Looks blue?      Lower color_blue a little (try 0.85).\n\
         ;   Hard to see?     Set alpha = 1 and raise drip_scale or stick_scale.\n\
         ;   color_red = -1   No tint: the effect's own colour.\n\
         color_red = {}\n\
         color_green = {}\n\
         color_blue = {}\n\
         ; Opacity, 0 - 1 (1 = solid, easiest to see). -1 = the effect's own.\n\
         alpha = {}\n\
         \n\
         ; --- ADVANCED: which particle effect draws it ---\n\
         ; Leave these with the ';' in front to use the built-in list. To try your own,\n\
         ; remove the ';'. Effects are tried in order until one works; visf.log says\n\
         ; which one did (search for 'intimacy[mess]').\n\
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
         [witness]\n\
         ; People who can see a nude person (you, your partner or an NPC) within this many meters\n\
         ; turn and stare for look_ms. Switch: Mod Settings > Bystanders Notice Nudity.\n\
         radius_meters = {}\n\
         look_ms = {}\n\
         ; Chance (0 - 1) that they then walk away from a nude Jason or Lucia, and how far.\n\
         walk_away_chance = {}\n\
         walk_away_meters = {}\n\
         ; The same person does not react again for this long.\n\
         cooldown_seconds = {}\n\
         ; Most people who start reacting in one second.\n\
         max_at_once = {}\n\
         \n\
         [npc_sex]\n\
         ; Men walk up to a nude woman (not dead, on foot) and ask her for sex. If she says yes they\n\
         ; have sex where she stands, then he walks away. You can watch and move freely; nothing is\n\
         ; asked of you. Switch: Mod Settings > NPCs Ask Nude Women.\n\
         ; Nude women within radius_meters of you; a man within approach_meters of her walks over.\n\
         radius_meters = {}\n\
         approach_meters = {}\n\
         ; Every check_seconds, the chance (0 - 1) that a man starts walking over.\n\
         check_seconds = {}\n\
         approach_chance = {}\n\
         ; Chance (0 - 1) that an NPC woman says yes.\n\
         accept_chance = {}\n\
         ; How long the sex lasts, picked at random between these (seconds).\n\
         min_seconds = {}\n\
         max_seconds = {}\n\
         ; After asking (yes or no) the same man does not ask again for this long (at least 120),\n\
         ; and the same woman is not asked again for female_cooldown_seconds.\n\
         cooldown_seconds = {}\n\
         female_cooldown_seconds = {}\n\
         ; Afterwards he walks this far away. He gives up walking over after approach_timeout_seconds.\n\
         walk_away_meters = {}\n\
         approach_timeout_seconds = {}\n\
         ; After a finished scene she sprints this far away from him, like women run from Jason\n\
         ; after a Quick Start (0 = she stays).\n\
         run_away_meters = {}\n\
         ; Their pace: they start at start_speed and build to high_speed over ramp_seconds, then\n\
         ; keep it (1 = normal speed; within [scene] min_speed - max_speed, 0.4 - 2.5 by default).\n\
         start_speed = {}\n\
         high_speed = {}\n\
         ramp_seconds = {}\n\
         ; How he comes over: 1 = walk, 2 = jog, 3 = sprint. He drops whatever he was doing (even\n\
         ; fleeing or fighting) and ignores everything else until he leaves again.\n\
         approach_speed = {}\n\
         ; 1 = police come over too, even mid-chase or mid-arrest (yours included). 0 = police who\n\
         ; are fighting or arresting someone ignore her (idle police still come).\n\
         police_join = {}\n\
         ; 1 = men also ask you when you play a nude Lucia. An Accept prompt (Y / E) stays up for\n\
         ; prompt_seconds; let it run out or walk away to say no.\n\
         ask_player = {}\n\
         prompt_seconds = {}\n\
         ; What he pays Lucia when you accept, in dollars (0 - 0 = nothing). Like other payouts it\n\
         ; grows with scene time from min to max; scenes under [rewards] min_scene_seconds pay nothing.\n\
         lucia_pay_min = {}\n\
         lucia_pay_max = {}\n\
         ; Animations NPC pairs may use (1 = on). All off = all four.\n\
         doggy = {}\n\
         missionary = {}\n\
         blowjob = {}\n\
         deepthroat = {}\n\
         prone_bone = {}\n\
         \n\
         [sex_crowd]\n\
         ; People within radius_meters who can see a scene (yours or an NPC pair's) come over, stand\n\
         ; watch_meters from the pair and cheer until it ends. Switch: Mod Settings > Crowd Cheers at Sex.\n\
         radius_meters = {}\n\
         watch_meters = {}\n\
         ; Most people in the crowd (0 = off), and most who join in one second.\n\
         max_people = {}\n\
         join_per_second = {}\n\
         ; How they come over: 1 = walk, 2 = jog, 3 = sprint.\n\
         approach_speed = {}\n\
         ; Which scenes draw a crowd (1 = yes): yours, and NPC pairs'.\n\
         player_scenes = {}\n\
         npc_scenes = {}\n\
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
        u8::from(d.getup),
        d.getup_speed,
        hash_text(d.getup_female.dict),
        hash_text(d.getup_female.clip),
        u8::from(d.getup_female.reverse),
        hash_text(d.getup_male.dict),
        hash_text(d.getup_male.clip),
        u8::from(d.getup_male.reverse),
        d.hurt_delay_ms,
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
        u8::from(d.cash_menu),
        d.cash_step_usd,
        d.cash_hold_delay_ms,
        d.cash_repeat_ms,
        d.cash_radius_m,
        d.cash_close_secs,
        if d.cash_partner_wallet_auto { "auto" } else { "purse" },
        d.quick_lucia_pay.0,
        d.quick_lucia_pay.1,
        d.quick_jason_pay.0,
        d.quick_jason_pay.1,
        u8::from(d.quick_female_stays_nude),
        u8::from(d.strip_keep_accessories),
        u8::from(d.strip_keep_shoes),
        d.mess_seconds,
        if d.mess_drip { "drip" } else { "spray" },
        d.drip_scale,
        d.drip_interval_ms,
        d.drip_fall_m,
        d.drip_hang_ms,
        d.stick_scale,
        d.stick_interval_ms,
        d.mess_residue_scale,
        d.mess_residue_interval_ms,
        d.mess_color[0],
        d.mess_color[1],
        d.mess_color[2],
        d.mess_alpha,
        MESS_FX_DEFAULT.join(", "),
        d.slap_volume,
        d.slap_min_gap_ms,
        d.panic_radius_m,
        d.panic_flee_m,
        d.witness_radius_m,
        d.witness_look_ms,
        d.witness_walk_away_chance,
        d.witness_walk_away_m,
        d.witness_cooldown_secs,
        d.witness_max_at_once,
        d.npc_sex_radius_m,
        d.npc_sex_approach_m,
        d.npc_sex_check_secs,
        d.npc_sex_approach_chance,
        d.npc_sex_accept_chance,
        d.npc_sex_min_secs,
        d.npc_sex_max_secs,
        d.npc_sex_cooldown_secs,
        d.npc_sex_female_cooldown_secs,
        d.npc_sex_walk_away_m,
        d.npc_sex_approach_timeout_secs,
        d.npc_sex_run_away_m,
        d.npc_sex_start_speed,
        d.npc_sex_high_speed,
        d.npc_sex_ramp_secs,
        d.npc_sex_approach_speed,
        u8::from(d.npc_sex_police_join),
        u8::from(d.npc_sex_ask_player),
        d.npc_sex_prompt_secs,
        d.npc_sex_lucia_pay.0,
        d.npc_sex_lucia_pay.1,
        u8::from(d.npc_sex_doggy),
        u8::from(d.npc_sex_missionary),
        u8::from(d.npc_sex_blowjob),
        u8::from(d.npc_sex_deepthroat),
        u8::from(d.npc_sex_prone_bone),
        d.crowd_radius_m,
        d.crowd_watch_m,
        d.crowd_max,
        d.crowd_per_second,
        d.crowd_speed,
        u8::from(d.crowd_player_scenes),
        u8::from(d.crowd_npc_scenes),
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

/// Loads the file at startup, writing the documented defaults if it does not exist, and adding
/// any section or key a newer build introduced to an existing file (its values are left alone).
pub fn init() {
    let Some(path) = ini_path() else { return };
    if !path.exists() {
        match fs::write(&path, default_ini_text()) {
            Ok(()) => tracing::info!("intimacy[tuning]: wrote defaults to {}", path.display()),
            Err(e) => tracing::warn!("intimacy[tuning]: could not write {}: {e}", path.display()),
        }
    } else if let Ok(existing) = fs::read_to_string(&path) {
        if let Some((text, added)) = merge_defaults(&existing, &default_ini_text()) {
            // Keep the file's line endings.
            let text = if existing.contains("\r\n") { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text };
            match fs::write(&path, text) {
                Ok(()) => tracing::info!("intimacy[tuning]: added {} to {}", added.join(", "), path.display()),
                Err(e) => tracing::warn!("intimacy[tuning]: could not update {}: {e}", path.display()),
            }
        }
    }
    reload(&path);
}

/// `existing` with everything a newer build added to `defaults`: whole sections it lacks are
/// appended, and keys a section of it lacks are added at the end of that section (each with the
/// comment lines just above it). Existing lines are never changed. Returns the new text and what
/// was added (`None` when nothing is missing).
fn merge_defaults(existing: &str, defaults: &str) -> Option<(String, Vec<String>)> {
    fn header(line: &str) -> Option<String> {
        let l = line.trim();
        l.strip_prefix('[').and_then(|l| l.strip_suffix(']')).map(|n| n.trim().to_ascii_lowercase())
    }
    fn key(line: &str) -> Option<String> {
        let l = line.trim();
        if l.starts_with(';') || l.starts_with('#') {
            return None;
        }
        l.split_once('=').map(|(k, _)| k.trim().to_ascii_lowercase())
    }
    // Defaults: (section, lines) blocks; each line tagged with its key (comments = None).
    let mut blocks: Vec<(String, Vec<&str>)> = Vec::new();
    for line in defaults.lines() {
        if let Some(h) = header(line) {
            blocks.push((h, vec![line]));
        } else if let Some(b) = blocks.last_mut() {
            b.1.push(line);
        }
    }
    let mut lines: Vec<String> = existing.lines().map(str::to_owned).collect();
    let mut added = Vec::new();
    let mut appended = String::new();
    for (section, body) in &blocks {
        let Some(start) = lines.iter().position(|l| header(l).as_deref() == Some(section)) else {
            appended.push('\n');
            for l in body {
                appended.push_str(l);
                appended.push('\n');
            }
            added.push(format!("[{section}]"));
            continue;
        };
        let end = lines[start + 1..].iter().position(|l| header(l).is_some()).map_or(lines.len(), |i| start + 1 + i);
        let have: Vec<String> = lines[start + 1..end].iter().filter_map(|l| key(l)).collect();
        let mut insert: Vec<String> = Vec::new();
        let mut comments: Vec<&str> = Vec::new();
        for l in &body[1..] {
            match key(l) {
                Some(k) if !have.contains(&k) => {
                    insert.extend(comments.drain(..).map(str::to_owned));
                    insert.push((*l).to_owned());
                    added.push(format!("{section}.{k}"));
                }
                Some(_) => comments.clear(),
                None if l.trim().is_empty() => comments.clear(),
                None => comments.push(l),
            }
        }
        if !insert.is_empty() {
            // After the section's last non-blank line.
            let mut at = end;
            while at > start + 1 && lines[at - 1].trim().is_empty() {
                at -= 1;
            }
            lines.splice(at..at, insert);
        }
    }
    if added.is_empty() {
        return None;
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text.push_str(&appended);
    Some((text, added))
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

/// Reloads the file now (after Mod Settings wrote a value), instead of at the next poll.
pub fn reload_now() {
    if let Some(path) = ini_path() {
        reload(&path);
    }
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
    crate::sounds::load_config(&text);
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
        assert!(Tuning::DEFAULT.mess_drip, "drip by default");
        let (t, p) = Tuning::parse("[mess]\nstyle = Spray\nburst_scale = 0\ndrip_fall_meters = 9\n");
        assert!(p.is_empty(), "{p:?}");
        assert!(!t.mess_drip);
        assert_eq!((t.mess_burst_scale, t.drip_fall_m), (0.0, 1.5));
        assert_eq!(Tuning::parse("[mess]\nstyle = hose\n").1.len(), 1);
    }

    #[test]
    fn cash_menu_keys() {
        let (t, problems) = Tuning::parse(
            "[cash_menu]\nenabled = 0\nstep_usd = 250\nhold_delay_ms = 10\nrepeat_ms = 90\nradius_meters = 99\n\
             close_seconds = 30\npartner_wallet = purse\n",
        );
        assert!(problems.is_empty(), "{problems:?}");
        assert!(!t.cash_menu && !t.cash_partner_wallet_auto);
        assert_eq!((t.cash_step_usd, t.cash_repeat_ms, t.cash_close_secs), (250, 90, 30));
        assert_eq!(t.cash_hold_delay_ms, 100, "clamped");
        assert_eq!(t.cash_radius_m, 25.0, "clamped");
        let (_, problems) = Tuning::parse("[cash_menu]\npartner_wallet = bank\n");
        assert_eq!(problems.len(), 1);
        let d = Tuning::DEFAULT;
        assert!(d.cash_menu && d.cash_partner_wallet_auto && d.cash_step_usd == 100);
    }

    #[test]
    fn quick_start_and_getup_keys() {
        let (t, p) = Tuning::parse(
            "[quick_start]\nlucia_min = 30\nlucia_max = 90\njason_min = 0\njason_max = 0\nfemale_stays_nude = 0\n\
             [getup]\nenabled = 0\nspeed = 9\n",
        );
        assert!(p.is_empty(), "{p:?}");
        assert_eq!((t.quick_lucia_pay, t.quick_jason_pay), ((30, 90), (0, 0)));
        assert!(!t.quick_female_stays_nude && !t.getup);
        assert_eq!(t.getup_speed, 3.0, "clamped");
    }

    #[test]
    fn game_anims_take_hex_numbers_and_names_and_need_both_halves() {
        let (t, p) = Tuning::parse(
            "[getup]\nfemale_dict = 0x0000ABCD\nfemale_clip = get_up@standard\nfemale_reverse = 0\nmale_dict =\nmale_clip =\n\
             [hurt_anim]\nfemale_clip = 0x173F7AA1\ndelay_ms = 50\n[after_anim]\nmale_dict = hurt_dict\nmale_clip = hurt\n",
        );
        assert!(p.is_empty(), "{p:?}");
        assert_eq!(t.getup_female.dict, 0xABCD);
        assert_eq!(t.getup_female.clip, crate::math::joaat32("get_up@standard"));
        assert!(t.getup_female.is_complete() && !t.getup_female.reverse);
        assert!(!t.getup_male.is_complete() && !t.getup_male.is_partial(), "emptied = not used");
        assert!(t.hurt_female.is_partial() && !t.hurt_female.is_complete(), "clip alone is not used");
        assert!(t.hurt_male.is_complete(), "old [after_anim] name still read");
        assert_eq!(t.hurt_delay_ms, 250, "clamped");
        // Defaults: the user's get-up hashes in the clip slots (reverse), nothing for hurt.
        let d = Tuning::DEFAULT;
        assert_eq!((d.getup_female.clip, d.getup_male.clip), (0xCCB8_0502, 0x173F_7AA1));
        assert!(d.getup_female.reverse && d.getup_male.reverse);
        assert!(!d.getup_female.is_complete() && !d.hurt_female.is_complete());
        assert_eq!(hash_text(0xCCB8_0502), "0xCCB80502");
        assert!(anim_hash("0xZZ").is_err());
    }

    #[test]
    fn merge_adds_missing_sections_and_keys_without_touching_existing_ones() {
        let old = "[names]\njason = Mike\n\n[getup]\nenabled = 0\n\n[finisher]\nshake_count = 5\n";
        let (text, added) = merge_defaults(old, &default_ini_text()).expect("things to add");
        assert!(added.contains(&"[hurt_anim]".to_owned()) && added.contains(&"[quick_start]".to_owned()));
        assert!(added.contains(&"getup.female_clip".to_owned()) && added.contains(&"finisher.shake_ms".to_owned()));
        assert!(!added.iter().any(|a| a == "getup.enabled" || a == "[getup]" || a == "finisher.shake_count"));
        let (t, n, p) = parse_all(&text);
        assert!(p.is_empty(), "{p:?}");
        assert_eq!((t.shake_count, n.jason.as_str(), t.getup), (5, "Mike", false), "user values kept");
        assert_eq!(t.getup_female, Tuning::DEFAULT.getup_female);
        // New getup keys land inside [getup], before [finisher].
        let g = text.find("[getup]").unwrap();
        let f = text.find("[finisher]").unwrap();
        let k = text.find("female_clip = 0xCCB80502").unwrap();
        assert!(g < k && k < f, "{text}");
        assert!(merge_defaults(&default_ini_text(), &default_ini_text()).is_none());
        assert!(merge_defaults(&text, &default_ini_text()).is_none(), "idempotent");
    }

    #[test]
    fn mess_colour_keys_clamp_and_minus_one_turns_the_tint_off() {
        let (t, p) = Tuning::parse("[mess]\ncolor_red = 2\ncolor_green = 0.5\ncolor_blue = -3\nalpha = 7\n");
        assert!(p.is_empty(), "{p:?}");
        assert_eq!((t.mess_color, t.mess_alpha), ([1.0, 0.5, 0.0], 1.0));
        let (t, _) = Tuning::parse("[mess]\ncolor_red = -1\nalpha = -1\n");
        assert_eq!((t.mess_color, t.mess_alpha), ([-1.0; 3], -1.0));
    }

    #[test]
    fn npc_sex_keys_override_and_clamp() {
        let (t, p) = Tuning::parse(
            "[npc_sex]\nmin_seconds = 8\nmax_seconds = 3\ncooldown_seconds = 30\naccept_chance = 5\nask_player = 0\ndoggy = 0\n",
        );
        assert!(p.is_empty(), "{p:?}");
        assert_eq!((t.npc_sex_min_secs, t.npc_sex_max_secs), (8, 8), "max never below min");
        assert_eq!(t.npc_sex_cooldown_secs, 120, "never under 2 minutes");
        assert_eq!(t.npc_sex_accept_chance, 1.0);
        assert!(!t.npc_sex_ask_player && !t.npc_sex_doggy && t.npc_sex_missionary);
    }

    #[test]
    fn witness_keys_override_and_clamp() {
        let (t, p) = Tuning::parse("[witness]\nradius_meters = 500\nwalk_away_chance = 2\ncooldown_seconds = 1\nmax_at_once = 0\n");
        assert!(p.is_empty(), "{p:?}");
        assert_eq!((t.witness_radius_m, t.witness_walk_away_chance), (60.0, 1.0));
        assert_eq!((t.witness_cooldown_secs, t.witness_max_at_once), (10, 1));
    }

    #[test]
    fn timeline_totals() {
        let d = Tuning::DEFAULT;
        assert_eq!(d.shakes_total_ms(), 3 * (450 + 400));
        assert_eq!(d.finisher_total_ms(), 2_500 + 2_550 + 5_800);
    }
}
