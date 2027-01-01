//! `ransom.dll` (Kino141 fork): Ransom. Take someone hostage at gunpoint and trade them for a bag of marked bills or jewelry.
//!
//! Step 1 (this version): the hostage.
//! * Aim (LT) a gun at someone close by: VISF's prompt row shows **[X] Take Ransom** (beside Flirt's / Ragdoll's `[Y]`).
//! * They become your companion the way a flirt pickup does (`visf_addon_companion_v1`, VISF's own `bootycall` group code):
//!   the game walks them after you, into your car and out again. They are claimed, so no VISF feature tasks them meanwhile
//!   (Witness, NPC Sex, Sex Crowd and the rest skip claimed peds), and NPC Sex and Sex Crowd stay off altogether while a
//!   hostage is held (`visf_addon_quiet_npc_scenes_v1`).
//! * **Release** (`ransom_release` / `pad_ransom_release` in `intimacy-keys.ini`, default 6 / D-pad Left) lets them go:
//!   out of the car if they are in one, then they run. The ransom is off.
//! * If the hostage dies the ransom is off and the police come (3 stars by default).
//! * Losing them (despawned, or left far behind) or dying yourself ends it too.
//!
//!
//! Step 2 (`drop.rs`, `bag.rs`, `spots.rs`): about 30 s after the take the family texts that the bag is left at a drop
//! spot: a blip with the GPS route. Near it the bag is laid, a pile of the game's own marked bills or jewelry pickups (up
//! to *Ransom Up To*, $10,000); picking it up pays the ransom. Drop spots are the player's own list: stand somewhere and
//! press `ransom_mark_spot` (default 8), saved to `ransom-spots.ini`.
//!
//! Coming next: the real WhatUp! text (step 2c), the release point with the family's security and the second bag
//! (step 3). Plan: `Docs/ransom.md`.
//!
//! Settings: Mod Settings > Ransom, `ransom.ini` beside `mods.ini`.

mod bag;
mod drop;
mod spots;

use std::ffi::CString;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use addon_sdk::settings::{self, Kind, Row, Table};
use addon_sdk::world::{self, Cells, RansomBind, flag};
use addon_sdk::core;

// ---- Settings --------------------------------------------------------------------------------

const ENABLED: usize = 0;
const REACH_M: usize = 1;
const LOST_M: usize = 2;
const DEATH_STARS: usize = 3;
const BAG_MAX: usize = 4;

static TABLE: Table = Table {
    tab: "Ransom",
    file: "ransom.ini",
    section: "ransom",
    title: "Ransom (ransom.dll): take someone hostage for ransom.",
    rows: &[
        Row {
            key: "enabled",
            mods_ini_key: "visf.ransom.enabled",
            label: "Ransom",
            help: "Aim a gun at someone close and take them hostage (the [X] prompt).",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "reach_meters",
            mods_ini_key: "visf.ransom.reach_meters",
            label: "Take Reach",
            help: "How close someone must be to be taken.",
            kind: Kind::Slider { min: 2, max: 25, step: 1, suffix: " m", default: 12 },
        },
        Row {
            key: "lost_meters",
            mods_ini_key: "visf.ransom.lost_meters",
            label: "Lost Distance",
            help: "A hostage left this far behind is lost, and the ransom is off.",
            kind: Kind::Slider { min: 50, max: 250, step: 10, suffix: " m", default: 150 },
        },
        Row {
            key: "death_stars",
            mods_ini_key: "visf.ransom.death_stars",
            label: "Stars If the Hostage Dies",
            help: "The wanted level you get at once when the hostage dies.",
            kind: Kind::Slider { min: 0, max: 5, step: 1, suffix: "", default: 3 },
        },
        Row {
            key: "ransom_up_to",
            mods_ini_key: "visf.ransom.ransom_up_to",
            label: "Ransom Up To",
            help: "The most a ransom bag holds, in marked bills or jewelry (at least 40% of this).",
            kind: Kind::Slider { min: 1_000, max: 10_000, step: 500, suffix: " $", default: 10_000 },
        },
    ],
};

// ---- The game --------------------------------------------------------------------------------

/// GTA VI 1.0.2.1 natives by hash (the core's `visf_addon_native_v1`), as Home Invasions and VIper call them.
const IS_PED_ARMED: u64 = 0xF5C1_568E_3496_F097;
const TASK_LEAVE_ANY_VEHICLE: u64 = 0xC090_DDB8_AFB2_AB20;
const TASK_FLEE_PED: u64 = 0x9202_8316_02BA_E8A5;
/// `IS_PED_ARMED` flags: guns.
const ARMED_GUNS: i64 = 4;

fn native(hash: u64, c: Cells) -> Option<world::Ret> {
    // SAFETY: each call below passes what its native takes (NativeDB signatures, as Home Invasions).
    unsafe { world::native(hash, &c) }
}

fn armed(ped: usize) -> bool {
    world::entity_ref(ped).is_some_and(|r| native(IS_PED_ARMED, Cells::new().entity(r).int(ARMED_GUNS)).is_some_and(|x| x.bool()))
}

fn leave_vehicle(ped: usize) {
    if let Some(r) = world::entity_ref(ped) {
        native(TASK_LEAVE_ANY_VEHICLE, Cells::new().entity(r).int(0).int(0));
    }
}

fn flee(ped: usize, from: usize) {
    if let (Some(r), Some(f)) = (world::entity_ref(ped), world::entity_ref(from)) {
        native(TASK_FLEE_PED, Cells::new().entity(r).entity(f).int(0).int(-1));
    }
}

// ---- Rules (pure) ----------------------------------------------------------------------------

/// How often a hostage who fell out of the player's group is taken back in.
const REJOIN_EVERY_MS: u64 = 2_000;
/// How long a released hostage may take to get out of the car before they run anyway.
const LEAVE_CAR_MS: u64 = 10_000;
/// The hint line is put up again this often (and lasts a little longer).
const HINT_EVERY_MS: u64 = 1_000;
const HINT_MS: u32 = 1_500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Released,
    Died,
    Lost,
    PlayerDown,
}

/// What ends a hold now, if anything. `ped_flags` 0 = the ped is gone; `dist` from the player.
fn ending(ped_flags: u32, same_handle: bool, player_flags: u32, dist: Option<f32>, lost_m: f32, release: bool) -> Option<End> {
    if ped_flags & flag::LIVE == 0 || !same_handle {
        Some(End::Lost)
    } else if ped_flags & flag::DEAD_OR_DYING != 0 {
        Some(End::Died)
    } else if player_flags & flag::DEAD_OR_DYING != 0 {
        Some(End::PlayerDown)
    } else if release {
        Some(End::Released)
    } else if dist.is_some_and(|d| d > lost_m) {
        Some(End::Lost)
    } else {
        None
    }
}

/// The hint line while a hostage is held: what to do, and the release bind.
fn hint(goal: &str, key: Option<&str>, pad: Option<&str>) -> String {
    match (pad, key) {
        (Some(p), Some(k)) => format!("Hostage: {goal}. [{p}] / [{k}] Release"),
        (Some(b), None) | (None, Some(b)) => format!("Hostage: {goal}. [{b}] Release"),
        (None, None) => format!("Hostage: {goal}"),
    }
}

// ---- The frame -------------------------------------------------------------------------------

struct Hostage {
    ped: usize,
    /// Guards against a reused ped slot.
    handle: u32,
    next_rejoin_ms: u64,
    next_hint_ms: u64,
    ransom: drop::Ransom,
}

/// A released hostage on the way out of the car, to be sent running once out.
#[derive(Clone, Copy, Debug)]
struct Leaving {
    ped: usize,
    handle: u32,
    until_ms: u64,
}

#[derive(Default)]
struct State {
    hostage: Option<Hostage>,
    leaving: Vec<Leaving>,
    /// Our `[X]` prompt is up.
    prompt_up: bool,
}

static STATE: Mutex<State> = Mutex::new(State { hostage: None, leaving: Vec::new(), prompt_up: false });
static WORLD_OK: AtomicBool = AtomicBool::new(false);

extern "C" fn frame() {
    if !WORLD_OK.load(Ordering::Relaxed) {
        return;
    }
    let now = addon_sdk::now_ms();
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let player = world::player();
    send_running(&mut st, now, player);
    if world::ransom_bind(RansomBind::MarkSpot) && settings::on(ENABLED) {
        mark_spot(player);
    }

    let Some(h) = st.hostage.as_mut() else {
        // Presses of the release bind while no one is held count for nothing.
        let _ = world::ransom_release_pressed();
        offer(&mut st, now, player);
        return;
    };
    world::quiet_npc_scenes(true);
    let release = world::ransom_release_pressed() || !settings::on(ENABLED);
    let pf = world::ped_flags(h.ped);
    let ppos = world::entity_pos(player);
    let dist = ppos.zip(world::entity_pos(h.ped)).map(|(a, b)| a.dist(b));
    let same = world::entity_handle(h.ped) == h.handle;
    if let Some(end) = ending(pf, same, world::ped_flags(player), dist, settings::get(LOST_M) as f32, release) {
        let here = pf & flag::LIVE != 0 && same;
        if let Some(h) = st.hostage.take() {
            finish(&mut st, now, player, h, end, here);
        }
        return;
    }
    keep_in_group(h, now);
    if let Some(note) = ppos.and_then(|p| h.ransom.tick(now, p, settings::get(BAG_MAX).max(0) as u32)) {
        tell(&note);
    }
    show_hint(h, now);
}

/// The group can drop a member (a cutscene, a long swim): take them back in.
fn keep_in_group(h: &mut Hostage, now: u64) {
    if now < h.next_rejoin_ms {
        return;
    }
    h.next_rejoin_ms = now + REJOIN_EVERY_MS;
    if world::in_player_group(h.ped) == Some(false) {
        let back = world::companion(h.ped, true);
        core::log(&format!("hostage fell out of the player's group; rejoin {}", if back { "ok" } else { "refused" }));
    }
}

fn show_hint(h: &mut Hostage, now: u64) {
    if now < h.next_hint_ms {
        return;
    }
    h.next_hint_ms = now + HINT_EVERY_MS;
    let text = hint(h.ransom.goal(), world::bind_label(c"ransom_release").as_deref(), world::bind_label(c"pad_ransom_release").as_deref());
    if let Ok(c) = CString::new(text) {
        world::objective_text(Some(&c), HINT_MS);
    }
}

/// Word of the ransom (the family's text is a toast until step 2c's WhatUp! thread).
fn tell(note: &drop::Note) {
    let (title, body) = match note {
        drop::Note::Texted(kind) => ("Text: The Family", format!("We'll pay. {} is in a bag at the marked spot. Please don't hurt them.", bag_words(*kind))),
        drop::Note::NoSpots => ("Ransom", format!("No drop spots saved yet: press {} where a bag could be left.", mark_key())),
        drop::Note::Paid(usd, kind) => ("Ransom", format!("You picked up the ransom: ${usd} in {}. Sell it to your fence.", bag_words(*kind).to_lowercase())),
    };
    world::toast(title, &body, 7.0);
}

fn bag_words(kind: bag::Kind) -> &'static str {
    match kind {
        bag::Kind::Bills => "Marked bills",
        bag::Kind::Jewelry => "Jewelry",
    }
}

/// The save-a-spot bind, as the player sees it.
fn mark_key() -> String {
    world::bind_label(c"ransom_mark_spot").map_or_else(|| "ransom_mark_spot (intimacy-keys.ini)".to_string(), |k| format!("[{k}]"))
}

/// Saves where the player stands as a drop spot.
fn mark_spot(player: usize) {
    let Some(at) = world::entity_pos(player) else { return };
    match spots::save(at) {
        Ok(n) => {
            core::log(&format!("drop spot {n} saved at {at:?}"));
            world::toast("Ransom", &format!("Drop spot {n} saved."), 3.0);
        }
        Err(e) => {
            core::log(&format!("drop spot not saved: {e}"));
            world::toast("Ransom", "The drop spot could not be saved (see visf.log).", 4.0);
        }
    }
}

/// No hostage: the `[X]` Take Ransom prompt while aiming a gun at someone close (the row's `[X]`,
/// so it sits beside Flirt's and Ragdoll's `[Y]`). Taken down every frame there is no target.
fn offer(st: &mut State, now: u64, player: usize) {
    let target = if settings::on(ENABLED) && armed(player) { world::lt_ped(settings::get(REACH_M) as f32) } else { 0 };
    if target == 0 {
        world::x_prompt(None);
        st.prompt_up = false;
        return;
    }
    st.prompt_up = world::x_prompt(Some("Take Ransom"));
    if st.prompt_up && world::x_pressed() {
        world::x_prompt(None);
        st.prompt_up = false;
        take(st, now, target);
    }
}

fn take(st: &mut State, now: u64, ped: usize) {
    if !world::claim(ped, true) {
        world::toast("Ransom", "They can't be taken right now.", 4.0);
        return;
    }
    let joined = world::companion(ped, true);
    st.hostage = Some(Hostage {
        ped,
        handle: world::entity_handle(ped),
        next_rejoin_ms: now + REJOIN_EVERY_MS,
        next_hint_ms: now,
        ransom: drop::Ransom::new(now),
    });
    world::quiet_npc_scenes(true);
    core::log(&format!("hostage taken (ped {ped:#x}, companion join {})", if joined { "ok" } else { "refused" }));
    world::toast("Ransom", "You've taken a hostage. They'll follow you to your car.", 5.0);
}

fn finish(st: &mut State, now: u64, player: usize, mut h: Hostage, end: End, ped_here: bool) {
    h.ransom.end();
    world::quiet_npc_scenes(false);
    world::objective_text(None, 0);
    core::log(&format!("hold ended: {end:?}"));
    if ped_here {
        world::companion(h.ped, false);
        world::claim(h.ped, false);
    }
    if end == End::Died {
        died();
        return;
    }
    if ped_here {
        let_go(st, now, player, &h);
    }
    if let Some(body) = end_text(end) {
        world::toast("Ransom", body, 5.0);
    }
}

/// The hostage died: the wanted level, and word of it.
fn died() {
    let stars = settings::get(DEATH_STARS).max(0) as u32;
    if stars > 0 {
        core::log(&format!("hostage died: wanted level now {:?}", world::wanted_at_least(stars)));
    }
    world::toast("Ransom", "The hostage is dead. The ransom is off, and the police are on their way.", 6.0);
}

/// What the player is told when a hold ends alive (`None`: nothing).
fn end_text(end: End) -> Option<&'static str> {
    match end {
        End::Released => Some("You let the hostage go. The ransom is off."),
        End::Lost => Some("You lost the hostage. The ransom is off."),
        End::Died | End::PlayerDown => None,
    }
}

/// Out of the car first if they are in one, then away from the player at a run.
fn let_go(st: &mut State, now: u64, player: usize, h: &Hostage) {
    if world::ped_flags(h.ped) & flag::IN_VEHICLE != 0 {
        leave_vehicle(h.ped);
        st.leaving.push(Leaving { ped: h.ped, handle: h.handle, until_ms: now + LEAVE_CAR_MS });
    } else {
        flee(h.ped, player);
    }
}

fn send_running(st: &mut State, now: u64, player: usize) {
    st.leaving.retain(|l| {
        let f = world::ped_flags(l.ped);
        if f & flag::LIVE == 0 || world::entity_handle(l.ped) != l.handle || f & flag::DEAD_OR_DYING != 0 {
            return false;
        }
        if f & flag::IN_VEHICLE != 0 && now < l.until_ms {
            return true;
        }
        flee(l.ped, player);
        false
    });
}

// ---- Entry -----------------------------------------------------------------------------------

fn init(_base: usize) {
    core::set_name("ransom");
    if !core::present() {
        return;
    }
    settings::install(&TABLE);
    if !world::available() || !world::ransom_available() {
        core::log("this BBC Mods core lacks the Ransom services (visf_addon_companion_v1, ...; update bbc_mods): Ransom stays off");
        return;
    }
    WORLD_OK.store(true, Ordering::Relaxed);
    core::join_script_frame(frame);
    core::log(&format!("loaded v{} (Ransom)", env!("CARGO_PKG_VERSION")));
}

addon_sdk::addon_entry!("ransom", init);

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: u32 = flag::LIVE;

    #[test]
    fn what_ends_a_hold_and_in_what_order() {
        assert_eq!(ending(HERE, true, HERE, Some(5.0), 150.0, false), None);
        assert_eq!(ending(0, true, HERE, None, 150.0, true), Some(End::Lost), "gone beats a release");
        assert_eq!(ending(HERE, false, HERE, Some(5.0), 150.0, false), Some(End::Lost), "slot reused");
        assert_eq!(ending(HERE | flag::DEAD_OR_DYING, true, HERE, Some(5.0), 150.0, true), Some(End::Died), "death beats a release");
        assert_eq!(ending(HERE, true, HERE | flag::DEAD_OR_DYING, Some(5.0), 150.0, true), Some(End::PlayerDown));
        assert_eq!(ending(HERE, true, HERE, Some(500.0), 150.0, true), Some(End::Released), "a release beats the distance");
        assert_eq!(ending(HERE, true, HERE, Some(151.0), 150.0, false), Some(End::Lost));
        assert_eq!(ending(HERE, true, HERE, None, 150.0, false), None, "no position: not lost");
    }

    #[test]
    fn hint_names_the_binds_there_are() {
        assert_eq!(hint("go", Some("6"), Some("DpadLeft")), "Hostage: go. [DpadLeft] / [6] Release");
        assert_eq!(hint("go", None, Some("DpadLeft")), "Hostage: go. [DpadLeft] Release");
        assert_eq!(hint("go", Some("6"), None), "Hostage: go. [6] Release");
        assert_eq!(hint("go", None, None), "Hostage: go");
    }

    #[test]
    fn every_default_is_valid_and_keys_are_unique() {
        let mut keys: Vec<&str> = TABLE.rows.iter().map(|r| r.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), TABLE.rows.len());
        assert!(TABLE.rows.len() <= settings::MAX_ROWS);
        for r in TABLE.rows {
            if let Kind::Slider { default, .. } = r.kind {
                assert_eq!(r.kind.normalize(default), default, "{}", r.key);
            }
        }
    }
}
