//! Mod Settings rows for every VISF fork setting that is a number, an on/off or a pick, one tab
//! per area (Scene, Finisher, Rewards, ...). The bbc-mods way: each row is a `Switch` / `Slider` /
//! `Choice` with its own get / set, registered in `bbc_mods::switches`, saved in `mods.ini`.
//! Text settings (names, game animations, mess effects, sounds) are in `extra_ini.rs`.
//!
//! [`get`] returns them all as one [`Tuning`] (in game units: seconds, metres, speed factors),
//! clamped to safe ranges. Rows store display units (ms, %, m, cm, $), see each row.
//! Replaces the old `intimacy-tuning.ini` (`tuning.rs`) and its menu (`ini_menu.rs`).
//! (Kino141 fork addition.)

use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

use bbc_mods::switches::{Choice, Slider, Switch, register as register_switch, register_choice, register_slider};

pub use crate::extra_ini::{GameAnim, MESS_FX_DEFAULT, MESS_FX_MAX, Names, Protagonist, names};

/// Every VISF fork setting as one value. `Copy`, so callers take a snapshot with [`get`].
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
    /// Also knock down Lucia when a man approaches her (instead of only NPC women).
    pub npc_sex_knockdown_player: bool,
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
        npc_sex_knockdown_player: false,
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

// ---- Rows ---------------------------------------------------------------------------------

struct Row {
    /// Old `intimacy-tuning.ini` section and key (for the one-time migration).
    section: &'static str,
    ini_key: &'static str,
    /// `mods.ini` key.
    key: &'static str,
    label: &'static str,
    help: &'static str,
    kind: Kind,
}

enum Kind {
    Switch { get: fn() -> bool, set: fn(bool) },
    /// `scale`: old INI value x scale = row value.
    Slider { min: i32, max: i32, step: i32, suffix: &'static str, scale: f64, get: fn() -> i32, set: fn(i32) },
    Choice { words: &'static [&'static str], values: fn() -> Vec<String>, get: fn() -> usize, set: fn(usize) },
}

macro_rules! rows {
    ($($kind:ident $s:ident, $sec:literal, $key:literal, $label:literal, $help:literal, $($rest:expr),+ ;)*) => {
        $( rows!(@static $kind $s, $($rest),+); )*
        static ROWS: &[Row] = &[$( rows!(@row $kind $s, $sec, $key, $label, $help, $($rest),+) ),*];
    };
    (@static switch $s:ident, $def:expr) => { static $s: AtomicI32 = AtomicI32::new($def as i32); };
    (@static slider $s:ident, $min:expr, $max:expr, $step:expr, $suf:expr, $scale:expr, $def:expr) => {
        static $s: AtomicI32 = AtomicI32::new($def);
    };
    (@static choice $s:ident, $words:expr, $def:expr) => { static $s: AtomicI32 = AtomicI32::new($def); };
    (@row switch $s:ident, $sec:literal, $key:literal, $label:literal, $help:literal, $def:expr) => {
        Row { section: $sec, ini_key: $key, key: concat!("visf.", $sec, ".", $key), label: $label, help: $help,
            kind: Kind::Switch { get: || $s.load(Relaxed) != 0, set: |v| $s.store(i32::from(v), Relaxed) } }
    };
    (@row slider $s:ident, $sec:literal, $key:literal, $label:literal, $help:literal,
        $min:expr, $max:expr, $step:expr, $suf:expr, $scale:expr, $def:expr) => {
        Row { section: $sec, ini_key: $key, key: concat!("visf.", $sec, ".", $key), label: $label, help: $help,
            kind: Kind::Slider { min: $min, max: $max, step: $step, suffix: $suf, scale: $scale,
                get: || $s.load(Relaxed), set: |v| $s.store(v, Relaxed) } }
    };
    (@row choice $s:ident, $sec:literal, $key:literal, $label:literal, $help:literal, $words:expr, $def:expr) => {
        Row { section: $sec, ini_key: $key, key: concat!("visf.", $sec, ".", $key), label: $label, help: $help,
            kind: Kind::Choice { words: $words, values: || $words.iter().map(|w| (*w).to_owned()).collect(),
                get: || $s.load(Relaxed).max(0) as usize, set: |v| $s.store(v as i32, Relaxed) } }
    };
}

const D: Tuning = Tuning::DEFAULT;
/// A fraction as a whole percent (0.35 -> 35).
const fn pc(x: f32) -> i32 {
    (x * 100.0 + 0.5) as i32
}
/// A whole number of game units.
const fn n(x: u64) -> i32 {
    x as i32
}
/// Rounded to a whole unit (metres, degrees, seconds).
const fn r(x: f32) -> i32 {
    (x + 0.5) as i32
}

const WALK_JOG_SPRINT: &[&str] = &["Walk", "Jog", "Sprint"];
/// `[mess]` tint presets (`Mess Colour`), and what each tints with (`-1` = the effect's own).
const MESS_COLOURS: &[&str] = &["White", "Pearl", "Cream", "White (less blue)", "Effect's own"];
const MESS_RGB: [[f32; 3]; 5] = [[1.0, 1.0, 1.0], [1.0, 0.97, 0.9], [1.0, 0.92, 0.8], [1.0, 1.0, 0.85], [-1.0; 3]];

const S: &str = " s";
const MS: &str = " ms";
const M: &str = " m";
const P: &str = "%";
const USD: &str = " $";

rows! {
    slider SPEED_STEP, "scene", "speed_step", "Speed Step", "How much Speed Up / Speed Down changes the speed.", 5, 100, 5, P, 100.0, pc(D.speed_step);
    slider MIN_SPEED, "scene", "min_speed", "Lowest Speed", "Slowest a scene can go (100% = normal).", 10, 200, 5, P, 100.0, pc(D.min_speed);
    slider MAX_SPEED, "scene", "max_speed", "Highest Speed", "Fastest a scene can go (100% = normal).", 50, 400, 10, P, 100.0, pc(D.max_speed);

    slider BUILD_MS, "finisher", "build_ms", "Build-Up Length", "End Scene first builds up for this long.", 0, 20000, 250, MS, 1.0, n(D.build_ms);
    slider BUILD_EXTRA, "finisher", "build_extra_speed", "Build-Up Extra Speed", "How much faster than the current speed the build-up gets.", 0, 300, 10, P, 100.0, pc(D.build_extra_speed);
    slider SHAKE_COUNT, "finisher", "shake_count", "Shakes", "How many times he shakes before he finishes.", 0, 10, 1, "", 1.0, D.shake_count as i32;
    slider SHAKE_MS, "finisher", "shake_ms", "Shake Length", "How long each shake lasts.", 50, 3000, 50, MS, 1.0, n(D.shake_ms);
    slider SHAKE_PAUSE_MS, "finisher", "shake_pause_ms", "Pause Between Shakes", "Pause after each shake.", 0, 5000, 50, MS, 1.0, n(D.shake_pause_ms);
    slider SHAKE_DEG, "finisher", "shake_strength_degrees", "Shake Strength", "Peak angle of the shudder through his hips and back.", 0, 15, 1, " deg", 1.0, r(D.shake_strength_deg);
    slider SHAKE_HZ, "finisher", "shake_hz", "Shake Rate", "How fast he shudders.", 2, 30, 1, " Hz", 1.0, r(D.shake_hz);
    slider CLIMAX_SPEED, "finisher", "climax_speed", "Climax Speed", "Animation speed while he shakes and when he finishes.", 0, 400, 5, P, 100.0, pc(D.climax_speed);
    slider RECOVERY_MS, "finisher", "recovery_ms", "Recovery Length", "After he finishes it slows down to the crawl speed over this long.", 0, 60000, 100, MS, 1.0, n(D.recovery_ms);
    slider CRAWL_SPEED, "finisher", "crawl_speed", "Crawl Speed", "Speed at the end of the recovery.", 0, 200, 1, P, 100.0, pc(D.crawl_speed);
    slider RECOVERY_EASE, "finisher", "recovery_ease", "Recovery Ease", "Higher = slows sooner and lingers longer near the crawl.", 20, 800, 10, P, 100.0, pc(D.recovery_ease);
    slider YELL_DELAY, "finisher", "partner_yell_delay_ms", "Her Yell Delay", "Her yell follows his by this much.", 0, 5000, 50, MS, 1.0, n(D.partner_yell_delay_ms);
    slider MALE_BREATH, "finisher", "male_breath_ms", "His Breath", "His breathing sigh, this long after recovery starts.", 0, 60000, 100, MS, 1.0, n(D.male_breath_ms);
    slider FEMALE_BREATH, "finisher", "female_breath_ms", "Her Breath", "Her breathing sigh, this long after recovery starts.", 0, 60000, 100, MS, 1.0, n(D.female_breath_ms);
    slider DISGUSTED, "finisher", "female_disgusted_chance", "Disgusted Chance", "Chance her yell is disgusted instead of happy.", 0, 100, 5, P, 100.0, pc(D.female_disgusted_chance);

    switch GETUP, "getup", "enabled", "Get-Up After Finishing", "The pair get up before the scene ends (built-in mocap get-up; packs\\after-finisher\\getup.panim replaces it).", D.getup;
    slider GETUP_SPEED, "getup", "speed", "Get-Up Speed", "Playback speed of the get-up (100% = 7 seconds).", 25, 300, 5, P, 100.0, pc(D.getup_speed);
    slider HURT_DELAY, "hurt_anim", "delay_ms", "After-Scene Animation Delay", "Wait after the scene ends before the [hurt_anim] animations (intimacy-extras.ini) start.", 250, 20000, 50, MS, 1.0, n(D.hurt_delay_ms);

    slider MIN_SCENE, "rewards", "min_scene_seconds", "Shortest Paid Scene", "Scenes shorter than this earn nothing (no cash, Afterglow or relationship boost).", 0, 3600, 5, S, 1.0, n(D.min_scene_secs);
    slider FULL_PAY, "rewards", "full_pay_scene_seconds", "Full Pay Scene Length", "Payouts reach their maximum at this scene length.", 10, 7200, 10, S, 1.0, n(D.full_pay_scene_secs);
    slider PAY_SMALL_MIN, "rewards", "pay_small_min", "Jason's Cut: Small (min)", "Jason's Cut tiers (used when Jason Pays is off).", 0, 10000, 10, USD, 1.0, D.pay_small.0 as i32;
    slider PAY_SMALL_MAX, "rewards", "pay_small_max", "Jason's Cut: Small (max)", "", 0, 10000, 10, USD, 1.0, D.pay_small.1 as i32;
    slider PAY_NORMAL_MIN, "rewards", "pay_normal_min", "Jason's Cut: Normal (min)", "", 0, 10000, 10, USD, 1.0, D.pay_normal.0 as i32;
    slider PAY_NORMAL_MAX, "rewards", "pay_normal_max", "Jason's Cut: Normal (max)", "", 0, 10000, 10, USD, 1.0, D.pay_normal.1 as i32;
    slider PAY_GEN_MIN, "rewards", "pay_generous_min", "Jason's Cut: Generous (min)", "", 0, 10000, 10, USD, 1.0, D.pay_generous.0 as i32;
    slider PAY_GEN_MAX, "rewards", "pay_generous_max", "Jason's Cut: Generous (max)", "", 0, 10000, 10, USD, 1.0, D.pay_generous.1 as i32;
    slider GLOW_SHORT, "rewards", "afterglow_short_seconds", "Afterglow: Short", "Afterglow lengths (Mod Settings > Intimacy > Afterglow picks one).", 0, 3600, 5, S, 1.0, n(D.afterglow_short_secs);
    slider GLOW_MEDIUM, "rewards", "afterglow_medium_seconds", "Afterglow: Medium", "", 0, 3600, 5, S, 1.0, n(D.afterglow_medium_secs);
    slider GLOW_LONG, "rewards", "afterglow_long_seconds", "Afterglow: Long", "", 0, 3600, 5, S, 1.0, n(D.afterglow_long_secs);
    slider REL_BOOST, "rewards", "relationship_boost", "Relationship Boost", "Points Jason and Lucia gain per finished scene together (0 = off).", 0, 100, 1, "", 1.0, D.relationship_boost;

    switch JASON_PAYS, "jason_pays", "enabled", "Jason Pays", "Jason pays the women he sleeps with after a finished scene (off = Jason's Cut instead).", D.jason_pays;
    slider JASON_PAY_MIN, "jason_pays", "min", "Jason Pays (min)", "Grows with scene length from min to max.", 0, 10000, 10, USD, 1.0, D.jason_pay.0 as i32;
    slider JASON_PAY_MAX, "jason_pays", "max", "Jason Pays (max)", "", 0, 10000, 10, USD, 1.0, D.jason_pay.1 as i32;
    switch JASON_PAYS_MANDY, "jason_pays", "pay_mandy", "Jason Pays Mandy", "Mandy is paid too.", D.jason_pays_mandy;

    slider PESTER_MIN, "lucia_earns", "pester_min", "Lucia: Pester Date (min)", "Lucia is paid after a finished scene with a Pester date.", 0, 10000, 10, USD, 1.0, D.lucia_pester_pay.0 as i32;
    slider PESTER_MAX, "lucia_earns", "pester_max", "Lucia: Pester Date (max)", "", 0, 10000, 10, USD, 1.0, D.lucia_pester_pay.1 as i32;
    slider FAPPAGES_MIN, "lucia_earns", "fappages_min", "Lucia: Fappages Man (min)", "Lucia is paid after a finished scene with a Fappages man.", 0, 10000, 10, USD, 1.0, D.lucia_fappages_pay.0 as i32;
    slider FAPPAGES_MAX, "lucia_earns", "fappages_max", "Lucia: Fappages Man (max)", "", 0, 10000, 10, USD, 1.0, D.lucia_fappages_pay.1 as i32;

    slider ARRANGE_RADIUS, "arrange", "radius_meters", "Arrange Radius", "The other protagonist must be this close for the Arrange hotkey.", 3, 40, 1, M, 1.0, r(D.arrange_radius_m);
    slider ARR_LUCIA_MIN, "arrange", "jason_gives_lucia_min", "Jason Gives Lucia (min)", "What the player is paid after the arranged scene.", 0, 10000, 10, USD, 1.0, D.arrange_lucia_pay.0 as i32;
    slider ARR_LUCIA_MAX, "arrange", "jason_gives_lucia_max", "Jason Gives Lucia (max)", "", 0, 10000, 10, USD, 1.0, D.arrange_lucia_pay.1 as i32;
    slider ARR_GIRL_MIN, "arrange", "lucia_offers_girl_min", "Lucia Offers a Girl (min)", "", 0, 10000, 10, USD, 1.0, D.arrange_girl_pay.0 as i32;
    slider ARR_GIRL_MAX, "arrange", "lucia_offers_girl_max", "Lucia Offers a Girl (max)", "", 0, 10000, 10, USD, 1.0, D.arrange_girl_pay.1 as i32;

    switch CASH_MENU, "cash_menu", "enabled", "Relationship Cash Menu", "Jason and Lucia give each other cash (D-pad Right / Ctrl+F6 near each other).", D.cash_menu;
    slider CASH_STEP, "cash_menu", "step_usd", "Cash Step", "RT / PageUp gives this much, LT / PageDown takes it back.", 10, 10000, 10, USD, 1.0, D.cash_step_usd as i32;
    slider CASH_HOLD, "cash_menu", "hold_delay_ms", "Hold Before Repeat", "Hold RT / LT this long before it repeats.", 100, 3000, 50, MS, 1.0, n(D.cash_hold_delay_ms);
    slider CASH_REPEAT, "cash_menu", "repeat_ms", "Repeat Every", "One step this often while held.", 30, 2000, 10, MS, 1.0, n(D.cash_repeat_ms);
    slider CASH_RADIUS, "cash_menu", "radius_meters", "Cash Menu Radius", "The other protagonist must be this close.", 2, 25, 1, M, 1.0, r(D.cash_radius_m);
    slider CASH_CLOSE, "cash_menu", "close_seconds", "Close After", "The menu closes by itself after this long without input.", 3, 600, 1, S, 1.0, n(D.cash_close_secs);
    choice CASH_WALLET, "cash_menu", "partner_wallet", "Partner's Cash Goes To", "Auto = their game wallet when the game keeps one, else a VISF purse. Purse = always the purse.", &["Auto", "Purse"], if D.cash_partner_wallet_auto { 0 } else { 1 };

    slider QS_LUCIA_MIN, "quick_start", "lucia_min", "Quick Start: Lucia Earns (min)", "Quick Start scenes with someone who is not a date, contact, pickup or Mandy.", 0, 10000, 10, USD, 1.0, D.quick_lucia_pay.0 as i32;
    slider QS_LUCIA_MAX, "quick_start", "lucia_max", "Quick Start: Lucia Earns (max)", "", 0, 10000, 10, USD, 1.0, D.quick_lucia_pay.1 as i32;
    slider QS_JASON_MIN, "quick_start", "jason_min", "Quick Start: Jason Earns (min)", "", 0, 10000, 10, USD, 1.0, D.quick_jason_pay.0 as i32;
    slider QS_JASON_MAX, "quick_start", "jason_max", "Quick Start: Jason Earns (max)", "", 0, 10000, 10, USD, 1.0, D.quick_jason_pay.1 as i32;
    switch QS_NUDE, "quick_start", "female_stays_nude", "She Stays Nude", "After Jason finishes a Quick Start scene her clothes do not come back.", D.quick_female_stays_nude;

    switch KEEP_ACC, "strip", "keep_accessories", "Women Keep Accessories", "Stripped women keep jewellery, watch, glasses, hat, belt, gloves and scarf.", D.strip_keep_accessories;
    switch KEEP_SHOES, "strip", "keep_shoes", "Women Keep Shoes", "Stripped women keep shoes and socks.", D.strip_keep_shoes;

    slider MESS_SECS, "mess", "seconds", "Mess Stays For", "How long the mess stays on her (0 = no mess).", 0, 600, 5, S, 1.0, n(D.mess_seconds);
    choice MESS_STYLE, "mess", "style", "Mess Look", "Drip = a patch with drops that run down. Spray = a patch sprayed on again and again.", &["Drip", "Spray"], if D.mess_drip { 0 } else { 1 };
    choice MESS_COLOUR, "mess", "colour", "Mess Colour", "Tint of the mess.", MESS_COLOURS, 0;
    slider MESS_ALPHA, "mess", "alpha", "Mess Opacity", "100% = solid, easiest to see.", 0, 100, 5, P, 100.0, pc(D.mess_alpha);
    slider BURST_SCALE, "mess", "burst_scale", "Burst Size", "Size of the first burst.", 0, 300, 5, P, 100.0, pc(D.mess_burst_scale);
    slider DRIP_SCALE, "mess", "drip_scale", "Drip: Drop Size", "Drip look: size of each drop.", 2, 100, 1, P, 100.0, pc(D.drip_scale);
    slider DRIP_INTERVAL, "mess", "drip_interval_ms", "Drip: Time Between Drops", "Lower = more drops.", 200, 10000, 100, MS, 1.0, n(D.drip_interval_ms);
    slider DRIP_FALL, "mess", "drip_fall_meters", "Drip: Run Length", "How far a drop runs down before it falls off.", 5, 150, 5, " cm", 100.0, pc(D.drip_fall_m);
    slider DRIP_HANG, "mess", "drip_hang_ms", "Drip: Cling Time", "How long a drop clings before it runs.", 0, 3000, 50, MS, 1.0, n(D.drip_hang_ms);
    slider STICK_SCALE, "mess", "stick_scale", "Drip: Patch Size", "Size of the patch stuck on her.", 1, 100, 1, P, 100.0, pc(D.stick_scale);
    slider STICK_INTERVAL, "mess", "stick_interval_ms", "Drip: Patch Redraw", "How often the patch is redrawn (0 = no patch, only drops).", 0, 5000, 20, MS, 1.0, n(D.stick_interval_ms);
    slider RESIDUE_SCALE, "mess", "residue_scale", "Spray: Patch Size", "Spray look: size of the patch.", 2, 200, 1, P, 100.0, pc(D.mess_residue_scale);
    slider RESIDUE_INTERVAL, "mess", "residue_interval_ms", "Spray: Respray Every", "Lower = thicker, steadier.", 150, 5000, 50, MS, 1.0, n(D.mess_residue_interval_ms);

    slider SLAP_VOLUME, "sound", "slap_volume", "Slap Volume", "Skin slap on every thrust (0 = off, 100% = full, up to 400%).", 0, 400, 10, P, 100.0, pc(D.slap_volume);
    slider SLAP_GAP, "sound", "slap_min_gap_ms", "Slap Gap", "Shortest time between two slaps.", 60, 2000, 10, MS, 1.0, n(D.slap_min_gap_ms);

    slider PANIC_RADIUS, "aftermath", "panic_radius_meters", "Panic Radius", "After a Quick Start with a stranger, people this close panic and run (0 = off).", 0, 80, 1, M, 1.0, r(D.panic_radius_m);
    slider PANIC_FLEE, "aftermath", "panic_flee_meters", "Panic Flee Distance", "How far they run.", 10, 150, 5, M, 1.0, r(D.panic_flee_m);

    slider WIT_RADIUS, "witness", "radius_meters", "Bystander Radius", "People who see a nude person this close turn and stare.", 3, 60, 1, M, 1.0, r(D.witness_radius_m);
    slider WIT_LOOK, "witness", "look_ms", "Stare Length", "How long they stare.", 500, 30000, 250, MS, 1.0, n(D.witness_look_ms);
    slider WIT_WALK_CHANCE, "witness", "walk_away_chance", "Walk-Away Chance", "Chance they then walk away from a nude Jason or Lucia.", 0, 100, 5, P, 100.0, pc(D.witness_walk_away_chance);
    slider WIT_WALK_M, "witness", "walk_away_meters", "Walk-Away Distance", "", 5, 100, 5, M, 1.0, r(D.witness_walk_away_m);
    slider WIT_COOLDOWN, "witness", "cooldown_seconds", "Bystander Cooldown", "The same person does not react again for this long.", 10, 3600, 10, S, 1.0, n(D.witness_cooldown_secs);
    slider WIT_MAX, "witness", "max_at_once", "Most at Once", "Most people who start reacting in one second.", 1, 12, 1, "", 1.0, D.witness_max_at_once as i32;

    slider NS_RADIUS, "npc_sex", "radius_meters", "Nude Women Radius", "Nude women within this distance of you can be asked.", 5, 80, 1, M, 1.0, r(D.npc_sex_radius_m);
    slider NS_APPROACH_M, "npc_sex", "approach_meters", "Men Within", "A man this close to her may walk over.", 3, 40, 1, M, 1.0, r(D.npc_sex_approach_m);
    slider NS_CHECK, "npc_sex", "check_seconds", "Check Every", "How often a man may start walking over.", 1, 120, 1, S, 1.0, n(D.npc_sex_check_secs);
    slider NS_APPROACH_CHANCE, "npc_sex", "approach_chance", "Approach Chance", "Chance per check that a man starts walking over.", 0, 100, 5, P, 100.0, pc(D.npc_sex_approach_chance);
    slider NS_ACCEPT, "npc_sex", "accept_chance", "NPC Woman Says Yes", "Chance an NPC woman says yes.", 0, 100, 5, P, 100.0, pc(D.npc_sex_accept_chance);
    slider NS_MIN, "npc_sex", "min_seconds", "Shortest NPC Scene", "", 2, 120, 1, S, 1.0, n(D.npc_sex_min_secs);
    slider NS_MAX, "npc_sex", "max_seconds", "Longest NPC Scene", "", 2, 120, 1, S, 1.0, n(D.npc_sex_max_secs);
    slider NS_COOLDOWN, "npc_sex", "cooldown_seconds", "Man Asks Again After", "At least 2 minutes.", 120, 7200, 30, S, 1.0, n(D.npc_sex_cooldown_secs);
    slider NS_F_COOLDOWN, "npc_sex", "female_cooldown_seconds", "Woman Asked Again After", "", 10, 3600, 10, S, 1.0, n(D.npc_sex_female_cooldown_secs);
    slider NS_WALK_AWAY, "npc_sex", "walk_away_meters", "He Walks Away", "How far he walks away afterwards.", 5, 100, 5, M, 1.0, r(D.npc_sex_walk_away_m);
    slider NS_TIMEOUT, "npc_sex", "approach_timeout_seconds", "He Gives Up After", "He gives up walking over after this long.", 5, 120, 1, S, 1.0, n(D.npc_sex_approach_timeout_secs);
    slider NS_RUN_AWAY, "npc_sex", "run_away_meters", "She Runs Away", "After the scene she sprints this far from him (0 = she stays).", 0, 150, 5, M, 1.0, r(D.npc_sex_run_away_m);
    slider NS_START_SPEED, "npc_sex", "start_speed", "Start Speed", "Their pace at the start (within the Scene speed range).", 10, 400, 5, P, 100.0, pc(D.npc_sex_start_speed);
    slider NS_HIGH_SPEED, "npc_sex", "high_speed", "Top Speed", "The pace they build to.", 10, 400, 5, P, 100.0, pc(D.npc_sex_high_speed);
    slider NS_RAMP, "npc_sex", "ramp_seconds", "Build-Up Time", "Time from start speed to top speed.", 0, 30, 1, S, 1.0, r(D.npc_sex_ramp_secs);
    choice NS_APPROACH_SPEED, "npc_sex", "approach_speed", "He Comes Over By", "He drops whatever he was doing until he leaves again.", WALK_JOG_SPRINT, r(D.npc_sex_approach_speed) - 1;
    switch NS_POLICE, "npc_sex", "police_join", "Police Join In", "Police come over too, even mid-chase or mid-arrest.", D.npc_sex_police_join;
    switch NS_ASK_PLAYER, "npc_sex", "ask_player", "Men Ask You", "Men also ask you when you play a nude Lucia (Accept prompt Y / E).", D.npc_sex_ask_player;
    switch NS_KNOCKDOWN_PLAYER, "npc_sex", "knockdown_player", "Knock Down Lucia", "Also knock down Lucia when a man approaches her (instead of only NPC women).", D.npc_sex_knockdown_player;
    slider NS_PROMPT, "npc_sex", "prompt_seconds", "Accept Prompt Time", "", 3, 30, 1, S, 1.0, n(D.npc_sex_prompt_secs);
    slider NS_PAY_MIN, "npc_sex", "lucia_pay_min", "He Pays Lucia (min)", "What he pays Lucia when you accept.", 0, 10000, 10, USD, 1.0, D.npc_sex_lucia_pay.0 as i32;
    slider NS_PAY_MAX, "npc_sex", "lucia_pay_max", "He Pays Lucia (max)", "", 0, 10000, 10, USD, 1.0, D.npc_sex_lucia_pay.1 as i32;
    switch NS_DOGGY, "npc_sex", "doggy", "NPC Animation: Doggy", "Animations NPC pairs may use. All off = all on.", D.npc_sex_doggy;
    switch NS_MISSIONARY, "npc_sex", "missionary", "NPC Animation: Missionary", "", D.npc_sex_missionary;
    switch NS_BLOWJOB, "npc_sex", "blowjob", "NPC Animation: Blowjob", "", D.npc_sex_blowjob;
    switch NS_DEEPTHROAT, "npc_sex", "deepthroat", "NPC Animation: Deepthroat", "", D.npc_sex_deepthroat;
    switch NS_PRONE, "npc_sex", "prone_bone", "NPC Animation: Prone Bone", "", D.npc_sex_prone_bone;

    slider CROWD_RADIUS, "sex_crowd", "radius_meters", "Crowd Radius", "People this close who can see a scene come over and cheer.", 5, 60, 1, M, 1.0, r(D.crowd_radius_m);
    slider CROWD_WATCH, "sex_crowd", "watch_meters", "Crowd Stands At", "How far from the pair they stand.", 200, 1000, 50, " cm", 100.0, pc(D.crowd_watch_m);
    slider CROWD_MAX, "sex_crowd", "max_people", "Crowd Size", "Most people in the crowd (0 = off).", 0, 16, 1, "", 1.0, D.crowd_max as i32;
    slider CROWD_PER_SEC, "sex_crowd", "join_per_second", "Join Per Second", "Most who join in one second.", 1, 6, 1, "", 1.0, D.crowd_per_second as i32;
    choice CROWD_SPEED, "sex_crowd", "approach_speed", "They Come Over By", "", WALK_JOG_SPRINT, r(D.crowd_speed) - 1;
    switch CROWD_PLAYER, "sex_crowd", "player_scenes", "Crowd at Your Scenes", "", D.crowd_player_scenes;
    switch CROWD_NPC, "sex_crowd", "npc_scenes", "Crowd at NPC Scenes", "", D.crowd_npc_scenes;

    slider POV_LIMIT, "camera", "pov_look_limit_degrees", "POV Look Limit", "First-person free look limit, each way.", 5, 85, 1, " deg", 1.0, r(D.pov_look_limit_deg);
    slider POV_MOUSE, "camera", "pov_mouse_sensitivity", "POV Mouse Sensitivity", "", 5, 1000, 5, P, 100.0, pc(D.pov_mouse_sensitivity);
    slider POV_STICK, "camera", "pov_stick_sensitivity", "POV Stick Sensitivity", "", 5, 1000, 5, P, 100.0, pc(D.pov_stick_sensitivity);
}

/// The Mod Settings tab of an old INI section.
fn tab(section: &str) -> &'static str {
    match section {
        "scene" => "Scene",
        "finisher" => "Finisher",
        "getup" | "hurt_anim" => "Get-Up",
        "rewards" => "Rewards",
        "jason_pays" => "Jason Pays",
        "lucia_earns" => "Lucia Earns",
        "arrange" => "Arrange",
        "cash_menu" => "Cash Menu",
        "quick_start" => "Quick Start",
        "strip" => "Strip",
        "mess" => "Mess",
        "sound" => "Sound",
        "aftermath" => "Aftermath",
        "witness" => "Witness",
        "npc_sex" => "NPC Sex",
        "sex_crowd" => "Sex Crowd",
        _ => "Camera",
    }
}

/// Registers every row (applying its `mods.ini` value). Call once from `install`.
pub fn register() {
    for row in ROWS {
        let (group, key, label, help) = (tab(row.section), row.key, row.label, row.help);
        match row.kind {
            Kind::Switch { get, set } => register_switch(Switch { group, key, label, help, get, set }),
            Kind::Slider { min, max, step, suffix, get, set, .. } => {
                register_slider(Slider { group, key, label, help, min, max, step, suffix, legacy_on: None, get, set })
            }
            Kind::Choice { values, get, set, .. } => register_choice(Choice { group, key, label, help, values, get, set }),
        }
    }
    crate::extra_ini::create_if_missing();
}

/// Copies the values of an old `intimacy-tuning.ini` into the rows (through Mod Settings, so they
/// are saved in `mods.ini`). Called once, the first time `intimacy-extras.ini` is created.
/// Returns how many values it took.
pub fn migrate_from_tuning_ini(text: &str) -> usize {
    let mut section = String::new();
    let mut taken = 0;
    for raw in text.lines() {
        let line = raw.split([';', '#']).next().unwrap_or("").trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        let Some(row) = ROWS.iter().find(|r| r.section == section && r.ini_key == k) else { continue };
        if row_from_ini(row, v) {
            taken += 1;
        }
    }
    taken
}

fn row_from_ini(row: &Row, v: &str) -> bool {
    use bbc_mods::switches as sw;
    match row.kind {
        Kind::Switch { .. } => match v {
            "0" => sw::set(row.key, false),
            "1" => sw::set(row.key, true),
            _ => false,
        },
        Kind::Slider { min, max, step, scale, .. } => {
            let Ok(x) = v.parse::<f64>() else { return false };
            if !x.is_finite() {
                return false;
            }
            let value = ((x * scale).round() as i64).clamp(i64::from(min), i64::from(max));
            let index = ((value - i64::from(min)) as f64 / f64::from(step.max(1))).round() as usize;
            sw::set_slider_index(row.key, index)
        }
        Kind::Choice { words, .. } => {
            let w = v.to_ascii_lowercase();
            let index = words
                .iter()
                .position(|o| o.to_ascii_lowercase() == w)
                .or_else(|| w.parse::<f64>().ok().map(|n| (n.round() as i64 - 1).max(0) as usize));
            index.is_some_and(|i| sw::set_choice(row.key, i.min(words.len() - 1)))
        }
    }
}

// ---- The values ---------------------------------------------------------------------------

fn v(s: &AtomicI32) -> i32 {
    s.load(Relaxed)
}
fn f(s: &AtomicI32) -> f32 {
    v(s) as f32
}
/// A percent row as a fraction.
fn frac(s: &AtomicI32) -> f32 {
    f(s) / 100.0
}
fn ms(s: &AtomicI32) -> u64 {
    v(s).max(0) as u64
}
fn usd(lo: &AtomicI32, hi: &AtomicI32) -> (u32, u32) {
    (v(lo).max(0) as u32, v(hi).max(0) as u32)
}
fn on(s: &AtomicI32) -> bool {
    v(s) != 0
}

/// Every setting now, clamped to safe ranges.
pub fn get() -> Tuning {
    let x = crate::extra_ini::get();
    let colour = MESS_RGB[(v(&MESS_COLOUR).max(0) as usize).min(MESS_RGB.len() - 1)];
    Tuning {
        speed_step: frac(&SPEED_STEP),
        min_speed: frac(&MIN_SPEED),
        max_speed: frac(&MAX_SPEED),

        build_ms: ms(&BUILD_MS),
        build_extra_speed: frac(&BUILD_EXTRA),
        shake_count: v(&SHAKE_COUNT).max(0) as u32,
        shake_ms: ms(&SHAKE_MS),
        shake_pause_ms: ms(&SHAKE_PAUSE_MS),
        shake_strength_deg: f(&SHAKE_DEG),
        shake_hz: f(&SHAKE_HZ),
        climax_speed: frac(&CLIMAX_SPEED),
        recovery_ms: ms(&RECOVERY_MS),
        crawl_speed: frac(&CRAWL_SPEED),
        recovery_ease: frac(&RECOVERY_EASE),
        partner_yell_delay_ms: ms(&YELL_DELAY),
        male_breath_ms: ms(&MALE_BREATH),
        female_breath_ms: ms(&FEMALE_BREATH),
        female_disgusted_chance: frac(&DISGUSTED),

        getup: on(&GETUP),
        getup_speed: frac(&GETUP_SPEED),
        getup_female: x.getup_female,
        getup_male: x.getup_male,
        hurt_female: x.hurt_female,
        hurt_male: x.hurt_male,
        hurt_delay_ms: ms(&HURT_DELAY),

        min_scene_secs: ms(&MIN_SCENE),
        full_pay_scene_secs: ms(&FULL_PAY),
        pay_small: usd(&PAY_SMALL_MIN, &PAY_SMALL_MAX),
        pay_normal: usd(&PAY_NORMAL_MIN, &PAY_NORMAL_MAX),
        pay_generous: usd(&PAY_GEN_MIN, &PAY_GEN_MAX),
        afterglow_short_secs: ms(&GLOW_SHORT),
        afterglow_medium_secs: ms(&GLOW_MEDIUM),
        afterglow_long_secs: ms(&GLOW_LONG),
        relationship_boost: v(&REL_BOOST),

        jason_pays: on(&JASON_PAYS),
        jason_pay: usd(&JASON_PAY_MIN, &JASON_PAY_MAX),
        jason_pays_mandy: on(&JASON_PAYS_MANDY),

        lucia_pester_pay: usd(&PESTER_MIN, &PESTER_MAX),
        lucia_fappages_pay: usd(&FAPPAGES_MIN, &FAPPAGES_MAX),

        arrange_radius_m: f(&ARRANGE_RADIUS),
        arrange_lucia_pay: usd(&ARR_LUCIA_MIN, &ARR_LUCIA_MAX),
        arrange_girl_pay: usd(&ARR_GIRL_MIN, &ARR_GIRL_MAX),

        cash_menu: on(&CASH_MENU),
        cash_step_usd: v(&CASH_STEP).max(1) as u32,
        cash_hold_delay_ms: ms(&CASH_HOLD),
        cash_repeat_ms: ms(&CASH_REPEAT),
        cash_radius_m: f(&CASH_RADIUS),
        cash_close_secs: ms(&CASH_CLOSE),
        cash_partner_wallet_auto: v(&CASH_WALLET) == 0,

        quick_lucia_pay: usd(&QS_LUCIA_MIN, &QS_LUCIA_MAX),
        quick_jason_pay: usd(&QS_JASON_MIN, &QS_JASON_MAX),
        quick_female_stays_nude: on(&QS_NUDE),

        strip_keep_accessories: on(&KEEP_ACC),
        strip_keep_shoes: on(&KEEP_SHOES),

        mess_seconds: ms(&MESS_SECS),
        mess_burst_scale: frac(&BURST_SCALE),
        mess_residue_scale: frac(&RESIDUE_SCALE),
        mess_residue_interval_ms: ms(&RESIDUE_INTERVAL),
        mess_drip: v(&MESS_STYLE) == 0,
        drip_scale: frac(&DRIP_SCALE),
        drip_interval_ms: ms(&DRIP_INTERVAL),
        drip_fall_m: frac(&DRIP_FALL),
        drip_hang_ms: ms(&DRIP_HANG),
        stick_scale: frac(&STICK_SCALE),
        stick_interval_ms: ms(&STICK_INTERVAL),
        mess_fx_asset: x.mess_fx_asset,
        mess_fx: x.mess_fx,
        mess_fx_count: x.mess_fx_count,
        mess_color: colour,
        mess_alpha: frac(&MESS_ALPHA),

        slap_volume: frac(&SLAP_VOLUME),
        slap_min_gap_ms: ms(&SLAP_GAP),

        panic_radius_m: f(&PANIC_RADIUS),
        panic_flee_m: f(&PANIC_FLEE),

        witness_radius_m: f(&WIT_RADIUS),
        witness_look_ms: ms(&WIT_LOOK),
        witness_walk_away_chance: frac(&WIT_WALK_CHANCE),
        witness_walk_away_m: f(&WIT_WALK_M),
        witness_cooldown_secs: ms(&WIT_COOLDOWN),
        witness_max_at_once: v(&WIT_MAX).max(0) as u32,

        npc_sex_radius_m: f(&NS_RADIUS),
        npc_sex_approach_m: f(&NS_APPROACH_M),
        npc_sex_check_secs: ms(&NS_CHECK),
        npc_sex_approach_chance: frac(&NS_APPROACH_CHANCE),
        npc_sex_accept_chance: frac(&NS_ACCEPT),
        npc_sex_min_secs: ms(&NS_MIN),
        npc_sex_max_secs: ms(&NS_MAX),
        npc_sex_cooldown_secs: ms(&NS_COOLDOWN),
        npc_sex_female_cooldown_secs: ms(&NS_F_COOLDOWN),
        npc_sex_walk_away_m: f(&NS_WALK_AWAY),
        npc_sex_run_away_m: f(&NS_RUN_AWAY),
        npc_sex_start_speed: frac(&NS_START_SPEED),
        npc_sex_high_speed: frac(&NS_HIGH_SPEED),
        npc_sex_ramp_secs: f(&NS_RAMP),
        npc_sex_approach_timeout_secs: ms(&NS_TIMEOUT),
        npc_sex_approach_speed: (v(&NS_APPROACH_SPEED) + 1) as f32,
        npc_sex_police_join: on(&NS_POLICE),
        npc_sex_ask_player: on(&NS_ASK_PLAYER),
        npc_sex_knockdown_player: on(&NS_KNOCKDOWN_PLAYER),
        npc_sex_prompt_secs: ms(&NS_PROMPT),
        npc_sex_lucia_pay: usd(&NS_PAY_MIN, &NS_PAY_MAX),
        crowd_radius_m: f(&CROWD_RADIUS),
        crowd_watch_m: frac(&CROWD_WATCH),
        crowd_max: v(&CROWD_MAX).max(0) as u32,
        crowd_per_second: v(&CROWD_PER_SEC).max(0) as u32,
        crowd_speed: (v(&CROWD_SPEED) + 1) as f32,
        crowd_player_scenes: on(&CROWD_PLAYER),
        crowd_npc_scenes: on(&CROWD_NPC),
        npc_sex_doggy: on(&NS_DOGGY),
        npc_sex_missionary: on(&NS_MISSIONARY),
        npc_sex_blowjob: on(&NS_BLOWJOB),
        npc_sex_deepthroat: on(&NS_DEEPTHROAT),
        npc_sex_prone_bone: on(&NS_PRONE),

        pov_look_limit_deg: f(&POV_LIMIT),
        pov_mouse_sensitivity: frac(&POV_MOUSE),
        pov_stick_sensitivity: frac(&POV_STICK),
    }
    .clamped()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untouched_rows_give_the_defaults() {
        assert_eq!(get(), Tuning::DEFAULT);
        assert_eq!(Tuning::DEFAULT.clamped(), Tuning::DEFAULT);
    }

    #[test]
    fn every_default_is_on_its_row_and_step() {
        for row in ROWS {
            if let Kind::Slider { min, max, step, get, .. } = row.kind {
                let d = get();
                assert!((min..=max).contains(&d), "{} default {d} outside {min}..={max}", row.key);
                assert_eq!((d - min) % step, 0, "{} default {d} not on a step of {step}", row.key);
            }
        }
        let mut keys: Vec<_> = ROWS.iter().map(|r| r.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), ROWS.len(), "duplicate mods.ini key");
    }

    #[test]
    fn timeline_totals() {
        let d = Tuning::DEFAULT;
        assert_eq!(d.shakes_total_ms(), 3 * (450 + 400));
        assert_eq!(d.finisher_total_ms(), 2_500 + 2_550 + 5_800);
    }

    #[test]
    fn mess_effects_default() {
        let d = Tuning::DEFAULT;
        assert_eq!(d.mess_effects().len(), MESS_FX_DEFAULT.len());
        assert_eq!(d.mess_asset(), crate::math::joaat32("core"));
    }
}
