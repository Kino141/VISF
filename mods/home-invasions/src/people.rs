//! Step 4: the people of a home. A port of `resident()` of the original and what it calls, without the phone (step 5).
//!
//! Each resident notices the burglar over time (`rules::notice`): seen in a cone before them with nothing between their heads,
//! heard from how fast the player moves and how close. At 1 they act, as what they are (`rules::person_of`): flee out over the
//! walk net (or hide if there is no way), hide in the far corner and cower, give up, bluster, or fight. Armed residents fight
//! with their fists for now: the original gave them a pistol through VISE, which VISF does not have.
//!
//! Costs: every resident is looked at each tick (100 ms) with plain queries; who sees whom is asked once per 250 ms per pair,
//! and at most one ray a tick backs up the game's own "blocked" (it says so from a metre away more often than not).

use crate::game::{self as g, Ref};
use crate::rules::{self, Character as C, Noise};
use crate::vi::Vi;
use crate::ways::{self, At, Net};

/// Their fist reaches this far.
const FIST: f32 = 1.75;
const BLOW_HURTS: i32 = 7;
const SEEN_FOR_MS: u64 = 250;

#[derive(Clone, Debug)]
pub struct Resident {
    pub ped: Ref,
    pub is: C,
    /// Would call the police (step 5).
    pub calls: bool,
    pub nerve: f32,
    pub knows: f32,
    pub acted: bool,
    uneasy: bool,
    dozes: bool,
    stirs: f32,
    pub out: bool,
    pub dead: bool,
    down_at: u64,
    settled: bool,
    seen: bool,
    shaken: bool,
    since: u64,
    patience: u64,
    shout_at: u64,
    held: f32,
    held_until: u64,
    gunpoint: f32,
    fights_from: u64,
    chase_at: u64,
    chasing: u64,
    nearer_at: u64,
    round_until: u64,
    nearest: f32,
    goal: At,
    way: Vec<At>,
    step: usize,
    leg_at: u64,
    closer_at: u64,
    closest: f32,
    leaving: bool,
    again: bool,
    health: i32,
    lands_at: u64,
    swing_at: u64,
    swing_till: u64,
    idle_from: u64,
    player_health: i32,
    logged: u64,
    finds_out: u64,
}

impl Resident {
    pub fn new(ped: Ref, who: rules::Person) -> Self {
        // No gun to give yet (the original's came from VISE): the armed fight bare-handed.
        let is = if who.is == C::Armed { C::Fights } else { who.is };
        Resident {
            ped,
            is,
            calls: who.calls && matches!(is, C::Flees | C::Hides),
            nerve: who.nerve,
            knows: 0.0,
            acted: false,
            uneasy: false,
            dozes: false,
            stirs: 0.0,
            out: false,
            dead: false,
            down_at: 0,
            settled: false,
            seen: false,
            shaken: false,
            since: 0,
            patience: 0,
            shout_at: 0,
            held: 0.0,
            held_until: 0,
            gunpoint: 0.0,
            fights_from: 0,
            chase_at: 0,
            chasing: 0,
            nearer_at: 0,
            round_until: 0,
            nearest: 0.0,
            goal: At::default(),
            way: Vec::new(),
            step: 0,
            leg_at: 0,
            closer_at: 0,
            closest: 0.0,
            leaving: false,
            again: false,
            health: 0,
            lands_at: 0,
            swing_at: 0,
            swing_till: 0,
            idle_from: 0,
            player_health: 0,
            logged: 0,
            finds_out: 0,
        }
    }
}

fn name(c: C) -> &'static str {
    match c {
        C::Flees => "flees",
        C::Hides => "hides",
        C::GivesUp => "gives up",
        C::Fights => "fights",
        C::Armed => "is armed",
        C::Blusters => "shouts",
    }
}

/// What holds for the whole home this tick.
pub struct Env<'a> {
    pub me: Ref,
    pub me_at: At,
    pub me_speed: f32,
    pub net: &'a Net,
    pub doors: Vec<At>,
    pub inside: bool,
    pub kind: crate::data::Kind,
    pub now: u64,
    pub secs: f32,
    pub debug: bool,
    pub vi: Vi,
    pub vi_index: i32,
}

/// Who sees whom, asked once per 250 ms per pair; a ray a tick backs up "blocked".
#[derive(Default)]
struct Eyes {
    seen: Vec<(Ref, Ref, u64, bool)>,
    rays: u32,
}

impl Eyes {
    fn clear_to(&mut self, a: Ref, b: Ref, a_at: At, b_at: At, now: u64) -> bool {
        if let Some(s) = self.seen.iter().find(|s| s.0 == a && s.1 == b)
            && now - s.2 < SEEN_FOR_MS
        {
            return s.3;
        }
        let mut clear = g::yes(g::HAS_ENTITY_CLEAR_LOS_TO_ENTITY, g::e(a).entity(b).bool(false).bool(false));
        if !clear && self.rays > 0 {
            self.rays -= 1;
            clear = g::ray(At::new(a_at.x, a_at.y, a_at.z + 0.6), At::new(b_at.x, b_at.y, b_at.z + 0.55), a).is_none();
        }
        if let Some(s) = self.seen.iter_mut().find(|s| s.0 == a && s.1 == b) {
            s.2 = now;
            s.3 = clear;
        } else {
            if self.seen.len() >= 32 {
                self.seen.clear();
            }
            self.seen.push((a, b, now, clear));
        }
        clear
    }
}

/// The people of the visited home, and what they know together.
#[derive(Default)]
pub struct Crowd {
    pub people: Vec<Resident>,
    eyes: Eyes,
    /// An open door by day: how long a stranger has been seen in the home.
    strange: f32,
    asked: bool,
    /// VI Interiors leaves them to this mod (given back when the visit ends).
    ours: bool,
    pub loud: bool,
    pub broke_at: u64,
}

fn log(s: &str) {
    addon_sdk::core::log(s);
}

impl Crowd {
    pub fn knows(&self, ped: Ref) -> bool {
        self.people.iter().any(|r| r.ped == ped)
    }

    /// Somebody new in the home: brought in now, they were there all along, and heard what happened.
    pub fn add(&mut self, r: Resident, env: &Env) {
        if env.debug {
            log(&format!("resident {}: {}{}, nerve {:.2}", self.people.len(), name(r.is), if r.calls { ", would call" } else { "" }, r.nerve));
        }
        self.people.push(r);
        let i = self.people.len() - 1;
        if self.loud {
            self.noise(env, Noise::AlarmLoud, Some(i));
        } else if self.broke_at != 0 && env.now - self.broke_at < 60_000 {
            self.noise(env, Noise::DoorBroken, Some(i));
        }
    }

    fn take(&mut self, env: &Env) {
        if !self.ours {
            self.ours = true;
            env.vi.set_yours(env.vi_index, true);
        }
    }

    /// The visit ends: VI Interiors has its people back.
    pub fn give_back(&mut self, vi: Vi, index: i32) {
        if self.ours {
            self.ours = false;
            vi.set_yours(index, false);
        }
    }

    /// A loud noise: who hears it takes notice, and finds the burglar out a while later.
    pub fn noise(&mut self, env: &Env, n: Noise, only: Option<usize>) {
        let mut d = rules::Dice(env.now);
        for (i, r) in self.people.iter_mut().enumerate() {
            if r.acted || only.is_some_and(|o| o != i) {
                continue;
            }
            let Some(at) = g::pos(r.ped) else { continue };
            let m = ways::apart(at, env.me_at);
            let asleep = asleep(r);
            let inn = rules::finds_out(n, m, asleep, d.roll());
            r.knows = r.knows.max(rules::wake(n, m).min(0.95));
            if inn <= 0.0 {
                continue;
            }
            let at = env.now + (inn * 1000.0) as u64;
            if r.finds_out == 0 || at < r.finds_out {
                r.finds_out = at;
            }
            log(&format!("resident at {m:.1} m heard it, and finds out in {inn:.1} s"));
        }
    }

    /// Every resident, once a tick.
    pub fn tick(&mut self, env: &Env, trespass: &mut bool) {
        self.eyes.rays = 1;
        let shot = g::shooting(env.me);
        let mut died = false;
        for r in &mut self.people {
            if !r.dead && g::dead(r.ped) {
                r.dead = true;
                died = true;
            }
        }
        if *trespass && (shot || died) {
            // Now it is serious: some lose their nerve, some cannot stay where they are.
            for r in self.people.iter_mut().filter(|r| r.acted && !r.dead && !r.out && !r.shaken) {
                r.shaken = true;
                if r.is == C::Blusters {
                    turn_to(r, if r.nerve < 0.75 { C::Flees } else { C::Fights }, "it is serious now", env.now);
                } else if (r.is == C::Fights && r.nerve < 0.4) || (r.is == C::Hides && !r.calls && r.nerve > 0.5) {
                    turn_to(r, C::Flees, "it is serious now", env.now);
                }
            }
        }
        for i in 0..self.people.len() {
            let mut r = std::mem::replace(&mut self.people[i], Resident::new([0, 0], rules::Person { is: C::Flees, calls: false, nerve: 0.0 }));
            self.resident(&mut r, env, trespass);
            self.people[i] = r;
        }
    }

    fn resident(&mut self, r: &mut Resident, env: &Env, trespass: &mut bool) {
        let now = env.now;
        if r.dead {
            return;
        }
        let Some(at) = g::pos(r.ped) else { return };
        // Knocked out is out, for the rest of the visit: any task given to them now would put them back on their feet.
        let falls = g::ragdoll(r.ped);
        let beaten = g::yes(g::WAS_PED_KNOCKED_OUT, g::e(r.ped));
        if !falls {
            r.down_at = 0;
        } else if r.down_at == 0 {
            r.down_at = now;
        }
        if !r.out && (beaten || (r.down_at != 0 && now - r.down_at > 3_500)) {
            r.out = true;
            log(&format!("resident is out cold (knocked out {beaten}, down for {:.1} s)", if r.down_at != 0 { (now - r.down_at) as f32 / 1000.0 } else { 0.0 }));
            r.calls = false;
            r.way.clear();
            r.finds_out = 0;
            if !r.acted {
                r.acted = true;
                self.take(env);
            }
        }
        if r.out || falls {
            return;
        }
        let me = env.me;
        let d = ways::apart(at, env.me_at);
        // Somebody asleep does not see a gun. The game would have them jump up at once: its events are kept from them,
        // until a gun close by has been on them for a moment.
        let dozes = !r.acted && asleep(r);
        if dozes != r.dozes {
            r.dozes = dozes;
            if !r.acted {
                g::blocking(r.ped, dozes);
            }
        }
        if dozes && *trespass {
            // VI Interiors puts whoever is aimed at beside the bed in one jump: from now on they are this mod's.
            self.take(env);
        }
        let aimed = g::aimed_at(r.ped);
        if dozes && *trespass && d < 3.0 && aimed && {
            r.stirs += env.secs;
            r.stirs > 2.5
        } {
            r.knows = rules::UNEASY;
            log("resident wakes with a gun on them");
            g::run(g::SET_PED_SHOULD_PLAY_NORMAL_SCENARIO_EXIT, g::e(r.ped));
            g::hands_up(r.ped, me);
            return;
        }
        if !dozes
            && *trespass
            && aimed
            && !g::yes(g::IS_PED_IN_COMBAT, g::e(r.ped).entity(me))
            && !(r.acted && r.is == C::Fights && r.nerve >= rules::BRAVE)
        {
            // At gunpoint the game takes over: hands up, and it offers to rob them. Hands off until the gun is away.
            if now > r.held_until {
                log("resident held up");
            }
            r.knows = 1.0;
            r.since = 0;
            stay(r);
            r.settled = true;
            if r.acted && matches!(r.is, C::Fights | C::Blusters) {
                let soft = r.nerve < 0.7;
                turn_to(r, if soft { C::GivesUp } else { C::Fights }, if soft { "at gunpoint" } else { "and the gun does not stop them" }, now);
            }
            r.held += env.secs;
            r.held_until = now + 2_500;
            return;
        }
        if now < r.held_until {
            return;
        }
        if !r.acted {
            self.notice(r, env, trespass, at, d);
            return;
        }
        self.behave(r, env, at, d);
    }

    fn notice(&mut self, r: &mut Resident, env: &Env, trespass: &mut bool, at: At, d: f32) {
        let now = env.now;
        if !*trespass && !env.inside {
            return;
        }
        let me = env.me;
        let clear = self.eyes.clear_to(r.ped, me, at, env.me_at, now);
        let facing = g::facing(at, g::heading(r.ped), env.me_at);
        let s = rules::Senses {
            asleep: asleep(r),
            close: d < 4.0,
            // A cone before them, wider close by; nothing between their heads.
            sees: clear && ((d < 15.0 && facing > 0.5) || (d < 6.0 && facing > 0.35)),
            // How the player moves: running carries through the home, walking only close by.
            hears: d < 2.0 || (env.me_speed > 2.5 && d < 12.0) || (env.me_speed > 0.3 && d < 4.0),
        };
        if !*trespass {
            // An open door by day: no burglar yet, but nobody lets a stranger walk about for long.
            if s.asleep || !s.sees || d > 10.0 {
                return;
            }
            self.strange += env.secs;
            if self.strange >= rules::ASKS && !self.asked {
                self.asked = true;
                log(&format!("resident sees a stranger at {d:.1} m"));
                g::face(r.ped, me, 4_000);
                g::say_one(r.ped, &g::FEAR, 2);
                crate::say("They don't know you, and want you out of their home.");
            }
            if self.strange >= rules::stranger_for(env.kind) || (g::armed(me) && g::aiming()) || g::shooting(me) {
                *trespass = true;
                r.knows = 1.0;
                log("trespassing: a stranger who stays");
            }
            return;
        }
        if g::shooting(me) {
            r.knows = r.knows.max(rules::wake(Noise::Shot, d));
        }
        r.knows = rules::notice(r.knows, &s, env.secs);
        if env.debug && now - r.logged > 1_500 {
            r.logged = now;
            log(&format!("  sense: {d:.1} m, clear {clear}, facing {facing:.2}, sees {}, hears {}, asleep {}, knows {:.2}", s.sees, s.hears, s.asleep, r.knows));
        }
        if r.knows >= rules::UNEASY && !r.uneasy {
            r.uneasy = true;
            log(&format!("resident uneasy at {d:.1} m (sees {} hears {} asleep {})", s.sees, s.hears, s.asleep));
        }
        if r.knows >= 1.0 || (r.finds_out != 0 && now >= r.finds_out) {
            self.act(r, env);
        }
    }

    /// They know: VI Interiors lets go of them, and they are what they are.
    fn act(&mut self, r: &mut Resident, env: &Env) {
        if r.dozes {
            r.dozes = false;
            g::blocking(r.ped, false);
        }
        r.acted = true;
        self.take(env);
        log(&format!("resident {}{}, nerve {:.2}", name(r.is), if r.calls { " and would call" } else { "" }, r.nerve));
        g::clear_at_once(r.ped);
        g::flee(r.ped, env.me);
        r.since = env.now;
        if matches!(r.is, C::Fights | C::Armed | C::Blusters) {
            g::say_one(r.ped, &g::ANGER, 0);
        } else if r.is != C::Hides {
            // Who hides keeps quiet.
            g::say_one(r.ped, &g::FEAR, (r.nerve * 4.0) as usize);
        }
    }

    fn behave(&mut self, r: &mut Resident, env: &Env, at: At, d: f32) {
        let now = env.now;
        let me = env.me;
        if r.since != 0 && now - r.since > 900 {
            // VI Interiors has let go: now what they are like.
            r.since = 0;
            if matches!(r.is, C::GivesUp | C::Fights | C::Armed | C::Blusters) {
                g::clear_at_once(r.ped);
            }
            if matches!(r.is, C::Flees | C::Hides) {
                get_away(r, env, at, r.is == C::Flees);
                if r.way.is_empty() {
                    // Nowhere to go.
                    g::cower(r.ped, me);
                    r.settled = true;
                }
            }
            if r.is == C::Blusters {
                r.patience = now + 6_000 + (r.nerve * 7_000.0) as u64;
                r.shout_at = 0;
            }
            if r.is == C::GivesUp {
                // Hands up does nothing in this game.
                g::cower(r.ped, me);
            }
            if matches!(r.is, C::Fights | C::Armed) {
                g::attack(r.ped, me, true);
                r.fights_from = now;
                r.chase_at = now + 2_500;
            }
        }
        let stopped = g::ragdoll(r.ped);
        if r.is == C::Blusters && r.patience != 0 && !stopped {
            // Up to a few steps away, and shouting; who stays gets what was promised.
            let clear = self.eyes.clear_to(r.ped, me, at, env.me_at, now);
            if clear && d < 9.0 && now >= r.shout_at {
                g::face(r.ped, me, 2_500);
                g::say_one(r.ped, &g::ANGER, 0);
                r.shout_at = now + 3_500;
            }
            if !r.way.is_empty() {
                if clear && d < 3.5 {
                    stay(r);
                    g::clear_tasks(r.ped);
                } else {
                    walks(r, env, at, 1.6);
                }
            } else if (!clear || d > 5.0) && d < 25.0 && env.inside && !env.net.is_empty() && now > r.chase_at {
                r.chase_at = now + 3_000;
                go(r, ways::to(env.net, at, env.me_at), at);
            }
            if env.inside && ((d < 1.9 && clear) || (now > r.patience && d < 9.0)) {
                turn_to(r, C::Fights, if d < 1.9 { "too close" } else { "out of patience" }, now);
            }
            return;
        }
        if r.is == C::Fights && r.nerve < rules::BRAVE && r.fights_from != 0 && g::aimed_at(r.ped) {
            // In the fight, and then a gun.
            r.gunpoint += env.secs;
            if r.gunpoint > 0.7 {
                g::say_one(r.ped, &g::FEAR, 0);
                stay(r);
                turn_to(r, C::GivesUp, "a gun in the fight", now);
                return;
            }
        }
        if r.is == C::Fights && r.fights_from != 0 && !stopped {
            g::bare_hands(r.ped);
            let busy = r.swing_till > 0;
            let clear = self.eyes.clear_to(r.ped, me, at, env.me_at, now);
            if env.inside && blows(r, env, at, d, clear) {
                r.way.clear();
                r.chasing = 0;
                return;
            }
            if busy {
                // The stance again until the next one.
                r.swing_till = 0;
                g::clear_at_once(r.ped);
                g::attack(r.ped, me, true);
                r.chase_at = now + 300;
            }
        }
        if r.is == C::Fights && r.fights_from != 0 && !stopped {
            // A fight needs time: only when nothing at all has come of it for a while, once more and without the game's own fear.
            let near = self.eyes.clear_to(r.ped, me, at, env.me_at, now) && d < 2.1;
            let health = g::health(me);
            if health < r.player_health || g::shooting(r.ped) || !near || r.idle_from == 0 || r.chasing != 0 {
                r.idle_from = now;
            }
            r.player_health = health;
            if now - r.idle_from > 6_000 {
                r.idle_from = now;
                log("resident does nothing: the fight again");
                g::clear_at_once(r.ped);
                g::attack(r.ped, me, true);
                r.chase_at = now + 6_000;
            }
        }
        if r.is == C::Fights && r.fights_from != 0 && !stopped && !g::armed(r.ped) {
            self.chase(r, env, at, d);
        }
        if matches!(r.is, C::Flees | C::Hides) {
            let had = !r.way.is_empty();
            if had && !stopped && !walks(r, env, at, 2.0) {
                // There, or stuck.
                if r.leaving && r.again {
                    get_away(r, env, at, false);
                } else if r.leaving {
                    // Outside the game has paths of its own.
                    g::flee(r.ped, me);
                } else {
                    g::cower(r.ped, me);
                    r.settled = true;
                }
            }
        }
        if r.settled && !r.seen && matches!(r.is, C::Hides | C::Flees) && d < 2.6 && self.eyes.clear_to(r.ped, me, at, env.me_at, now) {
            // Found, in their corner.
            r.seen = true;
            match rules::found(r.nerve) {
                rules::Found::Stays => {
                    g::say_one(r.ped, &g::FEAR, 1);
                }
                f => turn_to(r, if f == rules::Found::Bolts { C::Flees } else { C::Fights }, "found in hiding", now),
            }
        }
    }

    /// Left alone they take the stance two steps away and wait: up to the player, and then the game's own fight.
    fn chase(&mut self, r: &mut Resident, env: &Env, at: At, d: f32) {
        let now = env.now;
        let me = env.me;
        let to = env.me_at;
        let level = (to.z - at.z).abs() < 1.0;
        let clear = level && self.eyes.clear_to(r.ped, me, at, to, now);
        // Not through a wall.
        let close = (d < 1.25 && clear) || (d < 0.8 && level);
        let limit = if r.way.is_empty() { 9_000 } else { 25_000 };
        if r.chasing != 0 && (close || (!clear && r.way.is_empty()) || now - r.chasing > limit) {
            g::attack(r.ped, me, true);
            stay(r);
            r.chasing = 0;
            r.round_until = 0;
            r.chase_at = now + if close { 6_000 } else { 1_500 };
        } else if (d > (if r.chasing != 0 { 1.1 } else if env.inside { FIST } else { 2.6 }) || !clear) && d < 25.0 && now > r.chase_at {
            let started = r.chasing == 0;
            if clear && now >= r.round_until {
                // Straight at them, and again as they move.
                if started || !r.way.is_empty() || d < r.nearest - 0.25 {
                    r.nearest = d;
                    r.nearer_at = now;
                }
                if started || !r.way.is_empty() {
                    g::clear_tasks(r.ped);
                }
                stay(r);
                g::straight_to(r.ped, to, 2.0, 4_000);
                if started {
                    r.chasing = now;
                }
                r.chase_at = now + 500;
                if now - r.nearer_at > 1_500 && !env.net.is_empty() {
                    // They see the player, but something stands between: stairs, a table.
                    r.round_until = now + 12_000;
                    r.chase_at = now;
                    if env.debug {
                        log(&format!("  sense: something is in the way at {d:.1} m, goes round"));
                    }
                }
            } else if r.way.is_empty() && !env.net.is_empty() {
                // Through the home, over the net.
                r.goal = to;
                go(r, ways::to(env.net, at, r.goal), at);
                if !r.way.is_empty() {
                    r.chasing = now;
                } else {
                    r.chase_at = now + 3_000;
                    r.round_until = 0;
                }
            }
            if started && r.chasing != 0 && env.debug {
                log(&format!("  sense: comes after the player, {d:.1} m, {}", if clear { "sees them" } else { "through the home" }));
            }
        }
        if !r.way.is_empty() && ways::apart(r.goal, to) > 3.5 {
            // The player is somewhere else by now.
            stay(r);
            r.chase_at = now;
        } else if !r.way.is_empty() && !walks(r, env, at, 2.0) {
            r.chase_at = now + 300;
            r.round_until = 0;
        }
    }
}

fn asleep(r: &Resident) -> bool {
    r.knows < rules::UNEASY && g::in_scenario(r.ped, g::ASLEEP)
}

/// Somebody changes their mind: from here on they are like that.
fn turn_to(r: &mut Resident, c: C, why: &str, now: u64) {
    log(&format!("resident {}: {why}", name(c)));
    if !matches!(c, C::Flees | C::Hides) {
        r.calls = false;
    }
    r.is = c;
    r.since = now.saturating_sub(1_000).max(1);
    r.way.clear();
    r.settled = false;
    r.leaving = false;
    r.gunpoint = 0.0;
    r.chasing = 0;
    r.fights_from = 0;
    g::blocking(r.ped, false);
}

fn go(r: &mut Resident, way: Vec<At>, at: At) {
    r.way = way;
    r.step = 0;
    r.leg_at = 0;
    r.again = false;
    if !r.way.is_empty() {
        // Else the game stops them to be startled.
        g::blocking(r.ped, true);
        g::clear_tasks(r.ped);
    }
    if r.way.len() > 1 && ways::flat(r.way[0], at) < 0.8 {
        // The first place is where they are.
        r.step = 1;
    }
}

fn stay(r: &mut Resident) {
    if !r.way.is_empty() {
        r.way.clear();
        g::blocking(r.ped, false);
    }
}

/// The next bit of their way; false when there is none (any more).
fn walks(r: &mut Resident, env: &Env, at: At, speed: f32) -> bool {
    let now = env.now;
    if r.way.is_empty() {
        return false;
    }
    if ways::flat(at, r.way[r.step]) < 0.55 {
        r.step += 1;
        r.leg_at = 0;
    }
    if r.step >= r.way.len() {
        stay(r);
        return false;
    }
    let to = r.way[r.step];
    let d = ways::flat(at, to);
    if r.leg_at == 0 || d < r.closest - 0.25 {
        r.closest = d;
        r.closer_at = now;
    }
    if now - r.closer_at > 1_800 {
        if env.debug {
            log(&format!("  sense: stuck on the way, step {}, {d:.1} m to go", r.step));
        }
        if r.again {
            stay(r);
            return false;
        }
        r.again = true;
        r.leg_at = 0;
        r.closest = d;
        r.closer_at = now;
        g::clear_at_once(r.ped);
    }
    if r.leg_at == 0 || now - r.leg_at > 1_200 {
        r.leg_at = now;
        g::straight_to(r.ped, to, speed, 6_000);
    }
    true
}

/// Out of the home, or else as far away in it as possible.
fn get_away(r: &mut Resident, env: &Env, at: At, outside: bool) {
    let mut w = Vec::new();
    r.leaving = false;
    if outside && !env.net.is_empty() {
        w = ways::out(env.net, at, Some(env.me_at), &env.doors);
        r.leaving = !w.is_empty();
    }
    if w.is_empty() && !env.net.is_empty() {
        w = ways::hide(env.net, at, env.me_at);
    }
    if env.debug {
        log(&format!("  sense: {}, {} steps", if r.leaving { "runs out" } else if w.is_empty() { "has no way" } else { "runs to hide" }, w.len()));
    }
    if w.is_empty() {
        g::flee(r.ped, env.me);
    } else {
        go(r, w, at);
    }
}

/// A blow, inside a home: the game's own fights stop at the stance there. So the mod gives the blow, one of the game's own
/// punches, and it hurts when the fist gets there if the player still stands before it. True: they are busy with it.
fn blows(r: &mut Resident, env: &Env, at: At, d: f32, clear: bool) -> bool {
    let now = env.now;
    let me = env.me;
    let b = env.me_at;
    let mine = g::health(r.ped);
    if mine < r.health {
        // Hitting them first pays: their own blow is gone.
        r.lands_at = 0;
        r.swing_till = 0;
        r.swing_at = now + 1_300;
        if env.debug {
            log("  sense: hit, and off balance");
        }
    }
    r.health = mine;
    if r.lands_at != 0 && now >= r.lands_at {
        r.lands_at = 0;
        if d < FIST + 0.2 && (at.z - b.z).abs() < 0.9 && clear && !g::ragdoll(r.ped) {
            g::hurt(me, r.ped, BLOW_HURTS);
            log(&format!("a blow lands, health {}", g::health(me)));
        } else {
            log(&format!("a blow misses, {d:.1} m"));
        }
    }
    if now < r.swing_till {
        return true;
    }
    if d > FIST || !clear || (at.z - b.z).abs() > 0.9 || now < r.swing_at || !g::punches_loaded() {
        return false;
    }
    g::clear_at_once(r.ped);
    g::set_heading(r.ped, g::heading_to(at, b));
    g::swing(r.ped, g::PUNCH[(now / 7 % 4) as usize]);
    r.lands_at = now + 330;
    r.swing_till = now + 1_000;
    r.swing_at = now + 1_500 + now / 3 % 900;
    r.idle_from = now;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_armed_fight_bare_handed_and_only_who_runs_or_hides_calls() {
        let r = Resident::new([1, 2], rules::Person { is: C::Armed, calls: true, nerve: 0.5 });
        assert_eq!(r.is, C::Fights);
        assert!(!r.calls);
        let h = Resident::new([1, 2], rules::Person { is: C::Hides, calls: true, nerve: 0.5 });
        assert!(h.calls);
    }
}
