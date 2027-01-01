//! Step 2: the ransom itself. After the take the family's text comes (for now a text-style toast; a WhatUp! thread is
//! step 2c), a drop spot is chosen from `ransom-spots.ini`, a blip with the GPS route goes on it, and near it the bag is
//! laid. Picking it up pays the ransom; the hold goes on (step 3: the release).

use addon_sdk::core;
use addon_sdk::world::{self, Vec3};

use crate::bag::{self, Bag, Kind, Tick};
use crate::spots;

/// The family's text comes this long after the take.
const TEXT_AFTER_MS: u64 = 30_000;
/// A drop spot this far from the player, if there is one.
const SPOT_MIN_M: f32 = 400.0;
const SPOT_MAX_M: f32 = 2_500.0;
/// The least a bag holds, as a share of the most (the setting).
const MIN_SHARE: f64 = 0.4;

/// Something for the player to hear of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// The family's text: the bag is at the marked spot.
    Texted(Kind),
    /// No drop spots saved yet: no ransom can be asked.
    NoSpots,
    /// The bag was picked up: its dollars.
    Paid(u32, Kind),
}

enum Phase {
    Text { at_ms: u64 },
    Bag { bag: Bag, blip: Option<i32> },
    Paid,
    NoSpot,
}

pub struct Ransom {
    phase: Phase,
    seed: u64,
}

impl Ransom {
    pub fn new(now: u64) -> Self {
        Self { phase: Phase::Text { at_ms: now + TEXT_AFTER_MS }, seed: now }
    }

    /// What the player should do now (the hint line).
    pub fn goal(&self) -> &'static str {
        match self.phase {
            Phase::Text { .. } => "wait for the family's text",
            Phase::Bag { .. } => "pick up the ransom bag",
            Phase::Paid => "ransom paid",
            Phase::NoSpot => "no drop spot saved",
        }
    }

    pub fn tick(&mut self, now: u64, player: Vec3, max_usd: u32) -> Option<Note> {
        let got = match &mut self.phase {
            Phase::Text { at_ms } => return (now >= *at_ms).then(|| self.ask(player, max_usd)),
            Phase::Bag { bag, .. } => match bag.tick(now, player) {
                Tick::Collected(usd) => (usd, bag.kind),
                Tick::Waiting | Tick::Laid => return None,
            },
            Phase::Paid | Phase::NoSpot => return None,
        };
        self.end();
        self.phase = Phase::Paid;
        Some(Note::Paid(got.0, got.1))
    }

    /// The text: a spot, the bag's makeup, the blip.
    fn ask(&mut self, player: Vec3, max_usd: u32) -> Note {
        let mut roll = bag::dice(self.seed);
        let Some(at) = spots::pick(&spots::load(), player, SPOT_MIN_M, SPOT_MAX_M, roll()) else {
            self.phase = Phase::NoSpot;
            return Note::NoSpots;
        };
        let kind = if roll() % 2 == 0 { Kind::Bills } else { Kind::Jewelry };
        let sum = sum_for(max_usd, roll());
        let bag = Bag::new(kind, at, bag::fill(kind, sum, &mut roll));
        let blip = world::blip(at, "", "Ransom Drop", true);
        core::log(&format!("ransom asked: {kind:?} up to ${sum} (${} in the bag) at {at:?}, {:.0} m off; blip {blip:?}", bag.worth(), at.dist(player)));
        self.phase = Phase::Bag { bag, blip };
        Note::Texted(kind)
    }

    /// The ransom is over (paid, or the hold ended): the bag and the blip go.
    pub fn end(&mut self) {
        if let Phase::Bag { bag, blip } = &mut self.phase {
            bag.clear();
            if let Some(id) = blip.take() {
                world::blip_remove(id);
            }
        }
    }
}

/// The ransom's sum: between [`MIN_SHARE`] of `max_usd` and all of it, in $100s.
pub fn sum_for(max_usd: u32, roll: u64) -> u32 {
    let lo = (f64::from(max_usd) * MIN_SHARE) as u32 / 100;
    let hi = (max_usd / 100).max(lo);
    (lo + (roll % u64::from(hi - lo + 1)) as u32) * 100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sum_stays_in_its_band() {
        for r in 0..500u64 {
            let s = sum_for(10_000, r.wrapping_mul(2_654_435_761));
            assert!((4_000..=10_000).contains(&s) && s % 100 == 0, "{s}");
        }
        assert_eq!(sum_for(1_000, 0), 400);
    }
}
