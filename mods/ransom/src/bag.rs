//! The ransom bag: a pile of the game's own pickups (marked bills or jewelry) at the drop spot, up to the ransom's sum.
//! The fence buys what the game lets it buy; the worths are what Home Invasions' loot counter showed (2026-12-26).
//!
//! Laid by ticket through the core (`world::spawn_object`) once the player is near, so it is not lost to streaming. A
//! piece that is gone was picked up. The bag counts as collected when every piece is gone, or when the player leaves
//! with some of it (the rest is cleared away).

use addon_sdk::world::{self, Spawn, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bills,
    Jewelry,
}

pub struct Item {
    pub model: &'static str,
    pub worth: u32,
}

const BILLS: &[Item] = &[
    Item { model: "prop_am_com_cash_clip_pocket_01b", worth: 196 },
    Item { model: "prop_am_com_cash_envelope_pocket_01b", worth: 185 },
    Item { model: "prop_am_com_cash_roll_pocket_01b", worth: 168 },
];
const JEWELRY: &[Item] = &[Item { model: "prop_am_com_gems_bagged_01a", worth: 300 }];

/// At most this many pieces in one bag.
pub const MAX_PIECES: usize = 40;
/// The bag is laid once the player is this close to the spot.
pub const LAY_M: f32 = 120.0;
/// Having picked some up, the player is done with the bag this far from it.
const LEFT_M: f32 = 60.0;
/// A piece laid this short while ago is not yet counted as picked up when gone.
const SETTLE_MS: u64 = 1_500;

pub fn items(kind: Kind) -> &'static [Item] {
    match kind {
        Kind::Bills => BILLS,
        Kind::Jewelry => JEWELRY,
    }
}

/// The pieces for `sum` dollars: each a random item of `kind`, while the next one still fits (at most [`MAX_PIECES`]).
pub fn fill(kind: Kind, sum: u32, mut roll: impl FnMut() -> u64) -> Vec<usize> {
    let list = items(kind);
    let (mut left, mut out) = (sum, Vec::new());
    while out.len() < MAX_PIECES {
        let i = (roll() % list.len() as u64) as usize;
        let Some(rest) = left.checked_sub(list[i].worth) else {
            // The rolled one does not fit: the cheapest might.
            match list.iter().enumerate().filter(|(_, it)| it.worth <= left).min_by_key(|(_, it)| it.worth) {
                Some((j, it)) => {
                    left -= it.worth;
                    out.push(j);
                    continue;
                }
                None => break,
            }
        };
        left = rest;
        out.push(i);
    }
    out
}

pub fn worth(kind: Kind, pieces: &[usize]) -> u32 {
    pieces.iter().map(|&i| items(kind)[i].worth).sum()
}

/// Where piece `i` of a pile goes around `center`: a tight sunflower spiral, 25 cm apart.
pub fn place(center: Vec3, i: usize) -> Vec3 {
    const GOLDEN: f32 = 2.399_963;
    let r = 0.25 * (i as f32).sqrt();
    let a = GOLDEN * i as f32;
    Vec3::new(center.x + r * a.cos(), center.y + r * a.sin(), center.z)
}

/// A laid piece: its entity and since when.
#[derive(Clone, Copy, Debug)]
struct Piece {
    item: usize,
    r: [u64; 2],
    laid_ms: u64,
    taken: bool,
}

pub struct Bag {
    pub kind: Kind,
    pub at: Vec3,
    pieces: Vec<usize>,
    coming: Vec<(u32, usize)>,
    laid: Vec<Piece>,
    laid_once: bool,
}

/// What became of the bag this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Waiting,
    Laid,
    /// Collected: the dollars picked up.
    Collected(u32),
}

impl Bag {
    pub fn new(kind: Kind, at: Vec3, pieces: Vec<usize>) -> Self {
        Self { kind, at, pieces, coming: Vec::new(), laid: Vec::new(), laid_once: false }
    }

    pub fn worth(&self) -> u32 {
        worth(self.kind, &self.pieces)
    }

    pub fn tick(&mut self, now: u64, player: Vec3) -> Tick {
        let dist = player.dist(self.at);
        if !self.laid_once {
            if dist <= LAY_M {
                self.lay();
            }
            return Tick::Waiting;
        }
        self.receive(now);
        if !self.coming.is_empty() {
            return Tick::Laid;
        }
        self.mark_taken(now);
        let taken = self.laid.iter().filter(|p| p.taken).count();
        if done(taken, self.laid.len(), dist) {
            let usd = self.laid.iter().filter(|p| p.taken).map(|p| items(self.kind)[p.item].worth).sum();
            self.clear();
            return Tick::Collected(usd);
        }
        Tick::Laid
    }

    /// Asks the core for every piece, on the ground under the spot.
    fn lay(&mut self) {
        self.laid_once = true;
        let ground = world::ground_below(self.at, 4.0).unwrap_or(Vec3::new(self.at.x, self.at.y, self.at.z - 0.95));
        let c = Vec3::new(ground.x, ground.y, ground.z + 0.05);
        for (i, &item) in self.pieces.iter().enumerate() {
            if let Some(t) = world::spawn_object(world::model_key(items(self.kind)[item].model), place(c, i)) {
                self.coming.push((t, item));
            }
        }
        addon_sdk::core::log(&format!("bag: laying {} pieces (${}) at {:?}", self.coming.len(), self.worth(), c));
    }

    fn receive(&mut self, now: u64) {
        let laid = &mut self.laid;
        self.coming.retain(|&(t, item)| match world::spawn_poll(t) {
            Spawn::Coming => true,
            Spawn::Here(r) => {
                laid.push(Piece { item, r, laid_ms: now, taken: false });
                false
            }
            Spawn::Failed => false,
        });
    }

    fn mark_taken(&mut self, now: u64) {
        for p in self.laid.iter_mut().filter(|p| !p.taken && now >= p.laid_ms + SETTLE_MS) {
            p.taken = !world::entity_exists(p.r);
        }
    }

    /// Takes away whatever is left of the bag (the ransom is off, or collected).
    pub fn clear(&mut self) {
        for &(t, _) in &self.coming {
            world::spawn_forget(t);
        }
        self.coming.clear();
        for p in self.laid.drain(..).filter(|p| !p.taken) {
            world::entity_delete(p.r);
        }
    }
}

/// The bag is collected: all of it taken, or some and the player walked off. (Nothing laid: never.)
pub fn done(taken: usize, laid: usize, dist_m: f32) -> bool {
    laid > 0 && (taken == laid || (taken > 0 && dist_m > LEFT_M))
}

/// A small xorshift die from `seed` (never 0).
pub fn dice(seed: u64) -> impl FnMut() -> u64 {
    let mut s = seed | 1;
    move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bag_holds_at_most_its_sum_and_nearly_all_of_it() {
        for kind in [Kind::Bills, Kind::Jewelry] {
            for sum in [500, 3_000, 7_777, 10_000] {
                let p = fill(kind, sum, dice(sum as u64 + 1));
                let w = worth(kind, &p);
                let cheapest = items(kind).iter().map(|i| i.worth).min().unwrap();
                assert!(w <= sum, "{kind:?} {sum}: {w}");
                assert!(p.len() == MAX_PIECES || sum - w < cheapest, "{kind:?} {sum}: {w} leaves room");
            }
        }
        assert!(fill(Kind::Jewelry, 299, dice(1)).is_empty());
    }

    #[test]
    fn the_pile_stays_tight() {
        let c = Vec3::new(10.0, 20.0, 5.0);
        assert_eq!(place(c, 0), c);
        for i in 0..MAX_PIECES {
            assert!(place(c, i).dist(c) <= 0.25 * (MAX_PIECES as f32).sqrt() + 1e-3);
        }
    }

    #[test]
    fn collected_when_all_taken_or_left_with_some() {
        assert!(!done(0, 0, 1000.0), "nothing laid");
        assert!(done(5, 5, 1.0));
        assert!(!done(2, 5, 10.0));
        assert!(done(2, 5, 100.0));
        assert!(!done(0, 5, 100.0), "walked past without taking any");
    }
}
