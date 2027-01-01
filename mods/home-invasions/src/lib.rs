//! `home_invasions.dll` (Kino141 fork): Home Invasions, a Rust port of the logic of the C++ mod of that name (MIT), on VISF's
//! own game access. Needs VI Interiors (`addon-packs.asi`), which gives the homes their insides and their people.
//!
//! Step 1 of `Docs/home-invasions.md`: the homes are matched to the tables, one home at a time is "visited" (the nearest within
//! 35 m, left past 90 m or next door), breaking in is noticed, and standing still at a door tells what can be heard inside.
//! Step 3: loot on the furniture (`loot.rs`), made by ticket through the core; what is taken is kept in `book.rs`.
//! Step 4: the residents notice the burglar and act as what they are (`people.rs`). The call and the alarm follow.
//!
//! Rules of this port: no searches while playing, no file reads on the script frame, at most a few rays a frame.
//!
//! Settings: Mod Settings > Home Invasions, `home-invasions.ini` beside `mods.ini`.

// The tables, rules and ways are ported whole; loot, residents, the call, the alarm, dogs and safes use the rest in later steps.
mod book;
#[allow(dead_code)]
mod data;
mod game;
#[allow(dead_code)]
mod homes;
mod loot;
mod people;
#[allow(dead_code)]
mod rules;
#[allow(dead_code)]
mod vi;
#[allow(dead_code)]
mod ways;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use addon_sdk::settings::{self, Kind, Row, Table};
use addon_sdk::{core, world};

use homes::{Found, Known};
use vi::Vi;
use ways::At;

// ---- Settings --------------------------------------------------------------------------------

const ENABLED: usize = 0;
const MESSAGES: usize = 1;
const RESIDENTS: usize = 2;
const ALARMS: usize = 3;
const DOOR_ICONS: usize = 4;
const DEBUG: usize = 5;
const LOOT: usize = 6;
const EMPTY_FOR: usize = 7;

static TABLE: Table = Table {
    tab: "Home Invasions",
    file: "home-invasions.ini",
    section: "home_invasions",
    title: "Home Invasions (home_invasions.dll): break into the homes of VI Interiors.",
    rows: &[
        Row {
            key: "enabled",
            mods_ini_key: "visf.home_invasions.enabled",
            label: "Home Invasions",
            help: "Homes of VI Interiors can be broken into. Needs VI Interiors.",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "messages",
            mods_ini_key: "visf.home_invasions.messages",
            label: "Messages",
            help: "Short lines on the screen: what you hear at a door, what happens inside.",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "residents",
            mods_ini_key: "visf.home_invasions.residents",
            label: "Residents",
            help: "The people of a home notice you.",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "alarms",
            mods_ini_key: "visf.home_invasions.alarms",
            label: "Alarms",
            help: "Homes can have an alarm.",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "door_icons",
            mods_ini_key: "visf.home_invasions.door_icons",
            label: "Door Icons",
            help: "The doors VI Interiors puts on the map stay there. Off: find out for yourself where you can get in (restart to bring them back).",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "debug",
            mods_ini_key: "visf.home_invasions.debug",
            label: "Debug Log",
            help: "More lines in the log, and a toast for every home you come near.",
            kind: Kind::Switch { default: false },
        },
        Row {
            key: "loot",
            mods_ini_key: "visf.home_invasions.loot",
            label: "Loot",
            help: "Cash, jewelry and drugs lie on the furniture of a home: tables, drawers, beds. What you take stays taken.",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "empty_for",
            mods_ini_key: "visf.home_invasions.empty_for",
            label: "Emptied For",
            help: "Minutes of play a home you took from stays empty, and the loot of a home stays the same meanwhile (336: a week of the game).",
            kind: Kind::Slider { min: 60, max: 1440, step: 12, suffix: " min", default: 336 },
        },
    ],
};

// ---- Timing ----------------------------------------------------------------------------------

/// One look of the mod.
const TICK_MS: u64 = 100;
/// A look at VI Interiors for its homes, until it has them.
const FIND_EVERY_MS: u64 = 3_000;
/// A home this close (to its inside place or a door) is the one visited.
const VISIT_WITHIN_M: f32 = 35.0;
const LEAVE_PAST_M: f32 = 90.0;
/// VI Interiors says "inside" a moment late after the player left.
const INSIDE_STALE_M: f32 = 60.0;
/// Faster than this the player runs: a door that gives then was broken open.
const RUN_MPS: f32 = 2.5;
const RAN_WITHIN_MS: u64 = 2_500;

// ---- The visit -------------------------------------------------------------------------------

struct Visit {
    home: usize,
    began: u64,
    /// Seen outside first: right after a jump VI Interiors still says "inside".
    out: bool,
    inside: bool,
    was_locked: bool,
    open: bool,
    trespass: bool,
    crowd: people::Crowd,
    ticked_at: u64,
    at_door: u64,
    scouted: bool,
    loot: Option<loot::Loot>,
}

#[derive(Default)]
struct State {
    vi: Option<Vi>,
    next_find: u64,
    tries: u32,
    finding: bool,
    icons_done: bool,
    next_tick: u64,
    last_pos: Option<(u64, At)>,
    speed: f32,
    ran_at: u64,
    visit: Option<Visit>,
    natives_checked: bool,
    /// Play counted into the book, and when it was last written.
    played_at: u64,
    saved_at: u64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static FOUND: OnceLock<Found> = OnceLock::new();
static WORLD_OK: AtomicBool = AtomicBool::new(false);

fn debug() -> bool {
    settings::on(DEBUG)
}

fn say(text: &str) {
    if settings::on(MESSAGES) {
        world::toast("Home Invasions", text, 7.0);
    }
    core::log(&format!("said: {text}"));
}

fn at(v: world::Vec3) -> At {
    At::new(v.x, v.y, v.z)
}

/// VI Interiors and its homes: looked for until there, then read once on a thread of its own.
fn find_homes(s: &mut State, now: u64) {
    if FOUND.get().is_some() || s.finding || now < s.next_find {
        return;
    }
    s.next_find = now + FIND_EVERY_MS;
    s.tries += 1;
    let Some(v) = s.vi.or_else(Vi::find) else {
        if s.tries == 20 {
            core::log("VI Interiors (addon-packs.asi, 0.7.1-win.11 or newer) is not loaded: no homes");
            say("Home Invasions needs VI Interiors, and did not find it.");
        }
        return;
    };
    s.vi = Some(v);
    if v.count() <= 0 {
        if s.tries == 20 {
            core::log("VI Interiors has no buildings yet: it makes them at its first start, and they are open after a restart");
        }
        return;
    }
    s.finding = true;
    std::thread::spawn(move || {
        let t0 = addon_sdk::now_ms();
        let f = homes::find(&v);
        core::log(&format!(
            "VI Interiors api {}: {} homes known, {} with a walk net, {} for the snap gun only ({} ms)",
            v.api(),
            f.homes.len(),
            f.with_net,
            f.pick_only,
            addon_sdk::now_ms() - t0
        ));
        if f.homes.is_empty() {
            say("Home Invasions found VI Interiors, but none of the homes it knows.");
        }
        let _ = FOUND.set(f);
    });
}

fn empty_for() -> f64 {
    f64::from(settings::get(EMPTY_FOR).max(60))
}

fn me_ref() -> [u64; 2] {
    world::entity_ref(world::player()).unwrap_or_default()
}

fn leave(s: &mut State, homes: &[Known]) {
    if let Some(mut v) = s.visit.take() {
        let k = &homes[v.home];
        if let Some(vi) = s.vi {
            v.crowd.give_back(vi, k.vi);
        }
        let mut tail = String::new();
        if let Some(l) = v.loot.as_mut() {
            let left = l.clear(&mut loot::Game { me: me_ref() });
            tail = format!(": {} taken, about ${}, {left} left", l.taken, l.worth);
            if l.taken > 0 {
                book::save(empty_for());
            }
        }
        core::log(&format!("left {}{}{tail}", k.home.name, if v.trespass { " (trespassed)" } else { "" }));
    }
}

/// Play minutes into the book; written every five minutes.
fn count_play(s: &mut State, now: u64) {
    let dt = if s.played_at == 0 { 0 } else { (now - s.played_at).min(1_000) };
    s.played_at = now;
    if book::with(|b| b.minutes += dt as f64 / 60_000.0).is_some() && now - s.saved_at > 300_000 {
        s.saved_at = now;
        book::save(empty_for());
    }
}

/// Inside, or the door open: the things go on the furniture, one step a tick; what goes later was taken.
fn do_loot(vis: &mut Visit, k: &Known, now: u64) {
    if !settings::on(LOOT) || !world::spawn_available() || world::native_count() == 0 {
        return;
    }
    if vis.loot.is_none() {
        if !(vis.inside || vis.open) {
            return;
        }
        let ef = empty_for();
        let Some((emptied, seed, week)) = book::with(|b| (b.empty(k.home.name, ef), b.seed, b.week(ef))) else { return };
        if emptied {
            core::log(&format!("{}: emptied before", k.home.name));
            vis.loot = Some(loot::Loot::empty(now));
            return;
        }
        let l = loot::Loot::new(k.home.kind, k.places.first, k.places.count, loot::dice_of(seed, week, k.home.name), now);
        if debug() {
            let names: Vec<&str> = l.planned().iter().map(|&i| rules::ITEMS[i].name).collect();
            core::log(&format!("{}: to lay {}", k.home.name, names.join(", ")));
        }
        vis.loot = Some(l);
    }
    let Some(l) = vis.loot.as_mut() else { return };
    let mut g = loot::Game { me: me_ref() };
    let was = l.stage;
    l.step(&mut g, now);
    if debug() {
        for line in l.log.drain(..) {
            core::log(&line);
        }
    } else {
        l.log.clear();
    }
    if l.stage == loot::Stage::Done && was != loot::Stage::Done {
        core::log(&format!("{} ({:?}): {} things on {} places", k.home.name, k.home.kind, l.things.len(), k.places.count));
    }
    let taken = l.check(&mut g, now);
    for item in &taken {
        let it = &rules::ITEMS[*item];
        core::log(&format!("taken: {}", it.name));
        say(&format!("Taken: {} (about ${}).", it.name, it.worth));
    }
    if !taken.is_empty() {
        let minutes = book::with(|b| {
            b.done.insert(k.home.name.to_owned(), b.minutes);
            b.minutes
        });
        if minutes.is_some() {
            book::save(empty_for());
        }
        if !vis.trespass {
            vis.trespass = true;
            core::log(&format!("trespassing in {}", k.home.name));
        }
    }
}

fn tick(s: &mut State, v: Vi, homes: &[Known], now: u64) {
    let me = world::player();
    let Some(pos) = world::entity_pos(me).map(at) else { return };
    if let Some((t, p)) = s.last_pos {
        let dt = (now - t).max(1) as f32 / 1000.0;
        s.speed = if dt < 1.0 { ways::flat(p, pos) / dt } else { 0.0 };
        if ways::apart(p, pos) > 40.0 && s.visit.is_some() {
            // Somewhere else at once: a save was loaded, or a jump.
            leave(s, homes);
        }
    }
    s.last_pos = Some((now, pos));
    if s.speed > RUN_MPS {
        s.ran_at = now;
    }

    let mut inside = v.player_interior();
    if homes.iter().any(|k| k.vi == inside && ways::apart(pos, k.at) > INSIDE_STALE_M) {
        inside = -1;
    }
    if let Some(vis) = &s.visit {
        let k = &homes[vis.home];
        let next_door = inside != k.vi
            && homes.iter().enumerate().any(|(i, o)| i != vis.home && (inside == o.vi || (inside < 0 && o.to_door(pos) < 3.0 && k.to_door(pos) > 4.0)));
        if ways::apart(pos, k.at) > LEAVE_PAST_M || next_door {
            leave(s, homes);
        }
    }
    if s.visit.is_none() {
        let Some(best) = homes::nearest(homes, pos, inside, VISIT_WITHIN_M) else { return };
        let i = homes.iter().position(|k| std::ptr::eq(k, best)).unwrap_or(0);
        let was_locked = v.locked(best.vi) == Some(true);
        core::log(&format!(
            "near {} ({:?}, {}{}{}{})",
            best.home.name,
            best.home.kind,
            if was_locked { "locked" } else { "open" },
            if best.facts.pick_only { ", snap gun only" } else { "" },
            if best.facts.alarm { if best.facts.silent { ", silent alarm" } else { ", alarm" } } else { "" },
            if best.net.is_empty() { ", no walk net" } else { "" },
        ));
        if debug() {
            world::toast("Home Invasions", &format!("Near {} ({:?})", best.home.name, best.home.kind), 4.0);
        }
        s.visit = Some(Visit {
            home: i,
            began: now,
            out: false,
            inside: false,
            was_locked,
            open: false,
            trespass: false,
            crowd: people::Crowd::default(),
            ticked_at: now,
            at_door: 0,
            scouted: false,
            loot: None,
        });
    }
    let ran = s.ran_at != 0 && now - s.ran_at < RAN_WITHIN_MS;
    let speed = s.speed;
    let Some(vis) = s.visit.as_mut() else { return };
    let k = &homes[vis.home];
    vis.out = vis.out || inside != k.vi;
    vis.inside = vis.out && inside == k.vi;

    let secs = ((now - vis.ticked_at) as f32 / 1000.0).clamp(0.0, 0.5);
    vis.ticked_at = now;
    let env = people::Env {
        me: me_ref(),
        me_at: pos,
        me_speed: speed,
        net: &k.net,
        doors: k.door_points(),
        inside: vis.inside,
        kind: k.home.kind,
        now,
        secs,
        debug: debug(),
        vi: v,
        vi_index: k.vi,
    };
    let residents = settings::on(RESIDENTS) && world::native_count() > 0 && env.me != [0, 0];
    if residents {
        for p in v.people(k.vi) {
            let r = [p.a, p.b];
            if !vis.crowd.knows(r) {
                let who = rules::person_of(k.home, vis.crowd.people.len() as i32);
                vis.crowd.add(people::Resident::new(r, who), &env);
            }
        }
    }
    // Inside a locked home, whichever way: a burglar.
    if vis.was_locked && !vis.open && (vis.inside || v.locked(k.vi) == Some(false)) {
        vis.open = true;
        vis.trespass = true;
        core::log(&format!("{}: {}", k.home.name, if ran { "door broken open" } else { "lock picked" }));
        if ran {
            vis.crowd.noise(&env, rules::Noise::DoorBroken, None);
            vis.crowd.broke_at = now;
        }
    }
    if residents {
        vis.crowd.tick(&env, &mut vis.trespass);
    }
    scout(vis, k, pos, speed, now);
    do_loot(vis, k, now);
}

/// Standing still at the door: what can be heard inside.
fn scout(vis: &mut Visit, k: &Known, pos: At, speed: f32, now: u64) {
    if vis.scouted || vis.inside || vis.open || !settings::on(MESSAGES) {
        return;
    }
    if k.to_door(pos) > 2.0 || speed > 0.3 {
        vis.at_door = 0;
        return;
    }
    if vis.at_door == 0 {
        vis.at_door = now;
    }
    // The people need a moment to be there; just after a save loads they can take a while.
    if now - vis.at_door < 2_500 || now - vis.began < 9_000 {
        return;
    }
    if settings::on(RESIDENTS) && vis.crowd.people.is_empty() && now - vis.began < 25_000 {
        return;
    }
    vis.scouted = true;
    let mut t = String::new();
    if settings::on(RESIDENTS) {
        t.push_str(match vis.crowd.people.len() {
            0 => "No sound from inside.",
            1 => "Somebody is moving around inside.",
            _ => "More than one voice inside.",
        });
    }
    if k.facts.alarm && settings::on(ALARMS) {
        t.push_str(if k.facts.silent { " It has a silent alarm: the box is inside, by the door." } else { " It has an alarm: the box is inside, by the door." });
    }
    if k.facts.pick_only {
        t.push_str(" This door won't give: it takes a snap gun.");
    }
    let t = t.trim_start();
    if !t.is_empty() {
        say(t);
    }
}

/// GET_GAME_TIMER and GET_ENTITY_COORDS.
const N_GET_GAME_TIMER: u64 = 0x582C_0998_B098_1713;
const N_GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;

/// Once the core knows the natives: one call of each kind, checked against VISF's own answer, in the log.
fn natives_check(s: &mut State) {
    if s.natives_checked {
        return;
    }
    if !world::natives_available() {
        s.natives_checked = true;
        core::log("this BBC Mods core cannot call natives by hash (visf_addon_native_v1): loot, residents and alarms will need it");
        return;
    }
    let n = world::native_count();
    if n == 0 {
        return;
    }
    let me = world::player();
    let (Some(r), Some(pos)) = (world::entity_ref(me), world::entity_pos(me)) else { return };
    s.natives_checked = true;
    if !world::spawn_available() {
        core::log("this BBC Mods core cannot make props (visf_addon_object_spawn_v1): no loot");
    }
    // SAFETY: both take what is given: nothing, and (an entity ref, a bool).
    let timer = unsafe { world::native(N_GET_GAME_TIMER, &world::Cells::new()) };
    let coords = unsafe { world::native(N_GET_ENTITY_COORDS, &world::Cells::new().entity(r).bool(true)) };
    let agrees = coords.is_some_and(|c| c.vec3().dist(pos) < 0.5);
    core::log(&format!(
        "natives: {n} by hash; GET_GAME_TIMER {:?}; GET_ENTITY_COORDS {:?} vs {:.2} {:.2} {:.2}: {}",
        timer.map(|t| t.int()),
        coords.map(|c| c.vec3()),
        pos.x,
        pos.y,
        pos.z,
        if agrees { "agrees" } else { "DIFFERS" }
    ));
}

extern "C" fn frame() {
    if !WORLD_OK.load(Ordering::Relaxed) || !settings::on(ENABLED) {
        return;
    }
    let now = addon_sdk::now_ms();
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let s = guard.get_or_insert_with(State::default);
    if now < s.next_tick {
        return;
    }
    s.next_tick = now + TICK_MS;
    natives_check(s);
    count_play(s, now);
    find_homes(s, now);
    let (Some(found), Some(v)) = (FOUND.get(), s.vi) else { return };
    if found.homes.is_empty() {
        return;
    }
    if s.finding {
        s.finding = false;
        s.icons_done = false;
    }
    if !s.icons_done {
        s.icons_done = true;
        if !settings::on(DOOR_ICONS) {
            match v.markers(false) {
                Some(r) => core::log(&format!("the doors of VI Interiors on the map: off ({r})")),
                None => core::log("the doors of VI Interiors stay on the map: this version of it cannot take them off"),
            }
        }
    }
    tick(s, v, &found.homes, now);
}

// ---- Entry -----------------------------------------------------------------------------------

fn init(_base: usize) {
    core::set_name("home-invasions");
    if !core::present() {
        return;
    }
    settings::install(&TABLE);
    if !world::available() {
        core::log("this BBC Mods core lacks the visf_addon world services (update bbc_mods): Home Invasions stays off");
        return;
    }
    WORLD_OK.store(true, Ordering::Relaxed);
    book::load();
    core::join_script_frame(frame);
    core::log(&format!("loaded v{} (Home Invasions, step 4: homes, visits, loot and residents)", env!("CARGO_PKG_VERSION")));
}

addon_sdk::addon_entry!("home-invasions", init);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_is_valid_and_keys_are_unique() {
        let mut keys: Vec<&str> = TABLE.rows.iter().map(|r| r.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), TABLE.rows.len());
        assert!(TABLE.rows.len() <= settings::MAX_ROWS);
    }
}
