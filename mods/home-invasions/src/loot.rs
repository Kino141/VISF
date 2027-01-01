//! Step 3: the loot of a home, laid on its furniture and counted when it is taken.
//!
//! As the original: once the player is inside or the door is open, the things of this week (`rules::stock`, the dice seeded
//! by the player's seed, the week and the home) go on the home's baked places, each on a place of the kind it wants (a
//! table, drawers, a bed or sofa); a ray down says what height the furniture has there, or that nothing is there yet
//! (VI Interiors' furniture can come a moment after the door opens: up to 5 s are waited for it). A thing that is gone
//! later was taken: the game's own pickups go when picked up.
//!
//! Unlike the original nothing waits: one ray, one spawn or one answer a tick, the props made by ticket through the core
//! (`world::spawn_object`). The dice are rolled in the original's order, so a home holds what it held there.

use addon_sdk::world::{self, Cells, Spawn, Vec3};

use crate::data::{Kind, PLACES, Place};
use crate::rules::{self, Dice, ITEMS, JEWELS};
use crate::ways::At;

/// The furniture may come this long after the door opens.
pub const FURNITURE_WAIT_MS: u64 = 5_000;
/// A thing laid this short while ago is not yet counted when gone.
const SETTLE_MS: u64 = 1_500;

pub trait World {
    /// A ray from `from` to `to`: where it struck and the normal there.
    fn ray(&mut self, from: At, to: At) -> Option<(At, At)>;
    fn spawn(&mut self, item: usize, at: At) -> Option<u32>;
    fn poll(&mut self, ticket: u32) -> Spawn;
    fn face(&mut self, r: [u64; 2], heading: f32);
    fn exists(&mut self, r: [u64; 2]) -> bool;
    fn delete(&mut self, r: [u64; 2]);
    fn forget(&mut self, ticket: u32);
}

#[derive(Clone, Copy, Debug)]
pub struct Thing {
    pub item: usize,
    pub r: [u64; 2],
    pub at: At,
    pub laid: u64,
    pub taken: bool,
    pub gone: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Looking for the furniture, since then.
    Wait(u64),
    Lay,
    Done,
}

struct Coming {
    ticket: u32,
    item: usize,
    at: At,
    heading: f32,
}

pub struct Loot {
    pub stage: Stage,
    dice: Dice,
    items: Vec<usize>,
    next_item: usize,
    /// Indices into `PLACES` not used yet.
    free: Vec<usize>,
    all: Vec<usize>,
    /// The thing being placed, and the place it is to feel next.
    pick: Option<(usize, usize)>,
    coming: Option<Coming>,
    looked: usize,
    pub things: Vec<Thing>,
    pub taken: u32,
    pub worth: i32,
    pub log: Vec<String>,
}

/// The dice of a home this week: `(seed + week * 1000003) * golden ^ hash(name)`, as the original.
pub fn dice_of(seed: u64, week: u64, home: &str) -> Dice {
    Dice(seed.wrapping_add(week.wrapping_mul(1_000_003)).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ rules::hash_of(home))
}

/// How high the furniture is at `p`: many a thing is lower than its highest edge (bookshelves, washing machines), or open.
pub fn feel(w: &mut dyn World, p: &Place) -> Option<f32> {
    let soft = p.kind == 2;
    let (over, under) = if soft { (0.25, 0.3) } else { (0.12, 0.28) };
    let from = At::new(p.x, p.y, p.z + if soft { 0.7 } else { 0.3 });
    let to = At::new(p.x, p.y, p.z - 0.5);
    let (hit, up) = w.ray(from, to)?;
    (hit.z >= p.z - under && hit.z <= p.z + over && up.z >= 0.8).then_some(hit.z)
}

impl Loot {
    pub fn new(kind: Kind, first: u32, count: u32, mut dice: Dice, now: u64) -> Self {
        let items = rules::stock(kind, &mut dice);
        let all: Vec<usize> = (first as usize..(first + count) as usize).filter(|&i| i < PLACES.len()).collect();
        Loot {
            stage: Stage::Wait(now),
            dice,
            items,
            next_item: 0,
            free: all.clone(),
            all,
            pick: None,
            coming: None,
            looked: 0,
            things: Vec::new(),
            taken: 0,
            worth: 0,
            log: Vec::new(),
        }
    }

    /// Nothing to lay (the home was emptied before).
    pub fn empty(now: u64) -> Self {
        let mut l = Loot::new(Kind::Plain, 0, 0, Dice(0), now);
        l.items.clear();
        l.stage = Stage::Done;
        l
    }

    pub fn planned(&self) -> &[usize] {
        &self.items
    }

    /// One step a tick: a ray, a spawn or the answer to one.
    pub fn step(&mut self, w: &mut dyn World, now: u64) {
        match self.stage {
            Stage::Done => {}
            Stage::Wait(since) => {
                if self.all.is_empty() || now.saturating_sub(since) >= FURNITURE_WAIT_MS {
                    self.stage = Stage::Lay;
                    return;
                }
                let p = PLACES[self.all[self.looked % self.all.len()]];
                self.looked += 1;
                if feel(w, &p).is_some() {
                    self.stage = Stage::Lay;
                }
            }
            Stage::Lay => self.lay(w, now),
        }
    }

    fn lay(&mut self, w: &mut dyn World, now: u64) {
        if let Some(c) = &self.coming {
            match w.poll(c.ticket) {
                Spawn::Coming => return,
                Spawn::Here(r) => {
                    w.face(r, c.heading);
                    self.log.push(format!("  {} at {:.2} {:.2} {:.2}", ITEMS[c.item].name, c.at.x, c.at.y, c.at.z));
                    self.things.push(Thing { item: c.item, r, at: c.at, laid: now, taken: false, gone: false });
                }
                Spawn::Failed => self.log.push(format!("  {} was not made", ITEMS[c.item].name)),
            }
            self.coming = None;
            return;
        }
        let Some((item, place)) = self.pick else {
            // The next thing: tables, drawers, beds and sofas in turn; most homes have far more drawers than anything else.
            if self.next_item >= self.items.len() || self.free.is_empty() {
                self.stage = Stage::Done;
                return;
            }
            let item = self.items[self.next_item];
            self.next_item += 1;
            let want = if item == JEWELS && self.dice.chance(0.6) { 1 } else { self.dice.between(0, 2) } as u8;
            let mut pick = self.roll_free();
            for _ in 0..10 {
                if PLACES[self.free[pick]].kind == want {
                    break;
                }
                pick = self.roll_free();
            }
            let place = self.free.remove(pick);
            self.pick = Some((item, place));
            return;
        };
        let p = PLACES[place];
        match feel(w, &p) {
            Some(z) => {
                self.pick = None;
                let heading = self.dice.roll() * 360.0;
                let at = At::new(p.x, p.y, z + 0.05);
                match w.spawn(item, at) {
                    Some(ticket) => self.coming = Some(Coming { ticket, item, at, heading }),
                    None => self.log.push(format!("  {} was refused", ITEMS[item].name)),
                }
            }
            None if self.free.is_empty() => {
                // Nothing to lie on anywhere left: the rest stays out.
                self.pick = None;
                self.stage = Stage::Done;
            }
            None => {
                let pick = self.roll_free();
                self.pick = Some((item, self.free.remove(pick)));
            }
        }
    }

    fn roll_free(&mut self) -> usize {
        self.dice.between(0, self.free.len() as i32 - 1).clamp(0, self.free.len() as i32 - 1) as usize
    }

    /// The things gone since the last look: taken. All of several gone at once is the world taken back (a save loaded),
    /// not a theft.
    pub fn check(&mut self, w: &mut dyn World, now: u64) -> Vec<usize> {
        let there: Vec<usize> = (0..self.things.len()).filter(|&i| !self.things[i].gone && now.saturating_sub(self.things[i].laid) >= SETTLE_MS).collect();
        let vanished: Vec<usize> = there.iter().copied().filter(|&i| !w.exists(self.things[i].r)).collect();
        let left = self.things.iter().filter(|t| !t.gone).count();
        if vanished.len() >= 2 && vanished.len() == left {
            for i in vanished {
                self.things[i].gone = true;
            }
            self.log.push("  every thing left is gone at once: the world was taken back, nothing counted".into());
            return Vec::new();
        }
        let mut out = Vec::new();
        for i in vanished {
            let t = &mut self.things[i];
            t.gone = true;
            t.taken = true;
            self.taken += 1;
            self.worth += ITEMS[t.item].worth;
            self.log.push(format!("  taken: {} from {:.2} {:.2} {:.2}", ITEMS[t.item].name, t.at.x, t.at.y, t.at.z));
            out.push(t.item);
        }
        out
    }

    /// The things not taken go; a prop still coming is not waited for. How many were left.
    pub fn clear(&mut self, w: &mut dyn World) -> usize {
        if let Some(c) = self.coming.take() {
            w.forget(c.ticket);
        }
        let mut left = 0;
        for t in self.things.iter_mut().filter(|t| !t.gone) {
            t.gone = true;
            left += 1;
            w.delete(t.r);
        }
        self.stage = Stage::Done;
        left
    }
}

// ---- The game, through the core's natives ----------------------------------------------------

const N_START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE: u64 = 0x5CE1_AA79_C886_F927;
const N_GET_SHAPE_TEST_RESULT: u64 = 0xAEF7_04E2_1217_5383;
const N_DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const N_SET_ENTITY_HEADING: u64 = 0xBA3B_9AE4_30D4_63F9;

/// The game's world through VISF, with the player's ref (the rays ignore the player).
pub struct Game {
    pub me: [u64; 2],
}

#[repr(C, align(16))]
#[derive(Default)]
struct Cell16([u32; 4]);

fn v3(a: At) -> Vec3 {
    Vec3::new(a.x, a.y, a.z)
}

impl World for Game {
    fn ray(&mut self, from: At, to: At) -> Option<(At, At)> {
        // One synchronous ray: the original's looks, but one a tick at most.
        // SAFETY: (Vector3, Vector3, flags, entity, int), then (handle, four pointers to 16-byte cells, bool).
        let test = unsafe {
            world::native(
                N_START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE,
                &Cells::new().vec3(v3(from)).vec3(v3(to)).int(1 | 16 | 256).entity(self.me).int(7),
            )
        }?
        .int();
        let (mut hit, mut end, mut normal, mut ent) = (Cell16::default(), Cell16::default(), Cell16::default(), Cell16::default());
        unsafe {
            world::native(
                N_GET_SHAPE_TEST_RESULT,
                &Cells::new()
                    .int(i64::from(test))
                    .ptr(&raw mut hit)
                    .ptr(&raw mut end)
                    .ptr(&raw mut normal)
                    .ptr(&raw mut ent)
                    .bool(false),
            )
        }?;
        let f = |c: &Cell16, i: usize| f32::from_bits(c.0[i]);
        (hit.0[0] != 0).then(|| (At::new(f(&end, 0), f(&end, 1), f(&end, 2)), At::new(f(&normal, 0), f(&normal, 1), f(&normal, 2))))
    }

    fn spawn(&mut self, item: usize, at: At) -> Option<u32> {
        world::spawn_object(world::model_key(ITEMS[item].model), v3(at))
    }

    fn poll(&mut self, ticket: u32) -> Spawn {
        world::spawn_poll(ticket)
    }

    fn face(&mut self, r: [u64; 2], heading: f32) {
        // SAFETY: (entity, float).
        unsafe { world::native(N_SET_ENTITY_HEADING, &Cells::new().entity(r).float(heading)) };
    }

    fn exists(&mut self, r: [u64; 2]) -> bool {
        // SAFETY: (entity). Not answered (off the frame): taken as there.
        unsafe { world::native(N_DOES_ENTITY_EXIST, &Cells::new().entity(r)) }.is_none_or(|x| x.bool())
    }

    fn delete(&mut self, r: [u64; 2]) {
        world::entity_delete(r);
    }

    fn forget(&mut self, ticket: u32) {
        world::spawn_forget(ticket);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Furniture everywhere (at the place's own height), props that come at the next poll, and a hand that takes.
    #[derive(Default)]
    struct Fake {
        next: u32,
        gone: HashSet<u64>,
        deleted: Vec<[u64; 2]>,
        rays: u32,
        no_furniture: bool,
    }

    impl World for Fake {
        fn ray(&mut self, from: At, to: At) -> Option<(At, At)> {
            self.rays += 1;
            if self.no_furniture {
                return None;
            }
            // The place's own height: the top of the ray less its lift.
            let z = to.z + 0.5;
            let _ = from;
            Some((At::new(to.x, to.y, z), At::new(0.0, 0.0, 1.0)))
        }
        fn spawn(&mut self, _item: usize, _at: At) -> Option<u32> {
            self.next += 1;
            Some(self.next)
        }
        fn poll(&mut self, ticket: u32) -> Spawn {
            Spawn::Here([u64::from(ticket), 7])
        }
        fn face(&mut self, _r: [u64; 2], _heading: f32) {}
        fn exists(&mut self, r: [u64; 2]) -> bool {
            !self.gone.contains(&r[0])
        }
        fn delete(&mut self, r: [u64; 2]) {
            self.deleted.push(r);
        }
        fn forget(&mut self, _ticket: u32) {}
    }

    fn home() -> (Kind, u32, u32) {
        let s = &crate::data::PLACES_OF[4];
        let h = crate::data::HOMES.iter().find(|h| h.name == s.name).map_or(Kind::Plain, |h| h.kind);
        (h, s.first, s.count)
    }

    fn laid(w: &mut Fake, seed: u64) -> Loot {
        let (k, first, count) = home();
        let mut l = Loot::new(k, first, count, dice_of(seed, 0, "int_home_x"), 0);
        let mut t = 0;
        while l.stage != Stage::Done && t < 500 {
            l.step(w, t * 100);
            t += 1;
        }
        l
    }

    #[test]
    fn lays_every_planned_thing_one_step_at_a_time_and_the_same_each_time() {
        let mut w = Fake::default();
        let a = laid(&mut w, 42);
        assert_eq!(a.stage, Stage::Done);
        assert!(!a.planned().is_empty());
        assert_eq!(a.things.len(), a.planned().len());
        assert_eq!(a.things.iter().map(|t| t.item).collect::<Vec<_>>(), a.planned());
        let b = laid(&mut Fake::default(), 42);
        assert_eq!(a.things.iter().map(|t| (t.at.x, t.at.y)).collect::<Vec<_>>(), b.things.iter().map(|t| (t.at.x, t.at.y)).collect::<Vec<_>>());
        // No two on one place.
        let mut spots: Vec<_> = a.things.iter().map(|t| (t.at.x.to_bits(), t.at.y.to_bits())).collect();
        spots.sort_unstable();
        spots.dedup();
        assert_eq!(spots.len(), a.things.len());
    }

    #[test]
    fn without_furniture_it_waits_then_lays_nothing() {
        let mut w = Fake { no_furniture: true, ..Fake::default() };
        let l = laid(&mut w, 1);
        assert!(l.things.is_empty());
        assert_eq!(l.stage, Stage::Done);
    }

    #[test]
    fn counts_what_is_taken_but_not_a_world_taken_back() {
        let mut w = Fake::default();
        let mut l = laid(&mut w, 42);
        assert!(l.things.len() >= 2);
        let first = l.things[0];
        w.gone.insert(first.r[0]);
        // Too soon after it was laid: not yet.
        assert!(l.check(&mut w, first.laid + 100).is_empty());
        assert_eq!(l.check(&mut w, 100_000), vec![first.item]);
        assert_eq!(l.taken, 1);
        assert_eq!(l.worth, ITEMS[first.item].worth);
        // The rest all at once (if two or more are left): a save loaded.
        for t in &l.things {
            w.gone.insert(t.r[0]);
        }
        let left = l.things.iter().filter(|t| !t.gone).count();
        let got = l.check(&mut w, 100_100);
        if left >= 2 {
            assert!(got.is_empty());
            assert_eq!(l.taken, 1);
        }
        assert_eq!(l.clear(&mut w), 0);
    }

    #[test]
    fn what_is_left_goes_when_the_player_leaves() {
        let mut w = Fake::default();
        let mut l = laid(&mut w, 9);
        let n = l.things.len();
        assert_eq!(l.clear(&mut w), n);
        assert_eq!(w.deleted.len(), n);
    }
}
