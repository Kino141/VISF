//! The rules, without the game: what lies in a home, who lives there, what they notice, when the police come.
//! A port of Home Invasions' `rules.h` (MIT); the same seeds give the same homes.

use crate::data::{DOG_PLACES, DogPlace, HOMES, Home, Kind};

/// splitmix64: the same home always rolls the same.
#[derive(Clone, Copy, Debug)]
pub struct Dice(pub u64);

impl Dice {
    pub fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 32) as u32
    }
    /// 0 up to 1.
    pub fn roll(&mut self) -> f32 {
        self.next() as f32 / 4_294_967_296.0
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.roll() < p
    }
    pub fn between(&mut self, low: i32, high: i32) -> i32 {
        low + (self.roll() * (high - low + 1) as f32) as i32
    }
}

/// FNV-1a 64.
pub fn hash_of(name: &str) -> u64 {
    name.bytes().fold(1_469_598_103_934_665_603u64, |h, b| (h ^ u64::from(b)).wrapping_mul(1_099_511_628_211))
}

/// The game's one-at-a-time hash of a name.
pub const fn joaat(s: &str) -> u32 {
    let b = s.as_bytes();
    let mut h: u32 = 0;
    let mut i = 0;
    while i < b.len() {
        h = h.wrapping_add(b[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

// ---- Loot: the game's own pickups. worth: what the game's counter said on 2026-12-26.

pub struct Item {
    pub name: &'static str,
    pub model: &'static str,
    pub worth: i32,
}

pub const CASH_CLIP: usize = 0;
pub const CASH_ENVELOPE: usize = 1;
pub const CASH_ROLL: usize = 2;
pub const JEWELS: usize = 3;
pub const WEED: usize = 4;
pub const SHROOMS: usize = 5;
pub const PILLS: usize = 6;
pub const CRYSTAL: usize = 7;
pub const ECSTASY: usize = 8;
pub const COKE: usize = 9;
pub const LOOSE_CASH: usize = 10;
pub const BILLS: usize = 11;
pub const CASH_PILE: usize = 12;
pub const FAT_CLIP: usize = 13;
pub const FAT_ENVELOPE: usize = 14;
pub const FAT_ROLL: usize = 15;
pub const ACID: usize = 16;
pub const LEAN: usize = 17;
pub const STEROIDS: usize = 18;
pub const VAPE: usize = 19;

pub static ITEMS: [Item; 20] = [
    Item { name: "cash clip", model: "prop_am_com_cash_clip_pocket_01a", worth: 44 },
    Item { name: "cash envelope", model: "prop_am_com_cash_envelope_pocket_01a", worth: 71 },
    Item { name: "cash roll", model: "prop_am_com_cash_roll_pocket_01a", worth: 88 },
    Item { name: "jewelry", model: "prop_am_com_gems_bagged_01a", worth: 300 },
    Item { name: "weed", model: "prop_am_com_drugs_weed_bagged_01a", worth: 150 },
    Item { name: "shrooms", model: "prop_am_com_drugs_mushrooms_bagged_01a", worth: 150 },
    Item { name: "pills", model: "prop_am_com_drugs_pharma_bagged_01a", worth: 260 },
    Item { name: "crystal", model: "prop_am_com_drugs_meth_bagged_01a", worth: 280 },
    Item { name: "ecstasy", model: "prop_am_com_drugs_ecstacy_bagged_01a", worth: 330 },
    Item { name: "cocaine", model: "prop_am_com_drugs_coke_bagged_01a", worth: 400 },
    Item { name: "loose cash", model: "prop_am_com_cash_pile_pocket_01b", worth: 35 },
    Item { name: "bills", model: "prop_am_com_cash_pile_pocket_01d", worth: 101 },
    Item { name: "pile of cash", model: "prop_am_com_cash_pile_used_02a", worth: 135 },
    Item { name: "fat cash clip", model: "prop_am_com_cash_clip_pocket_01b", worth: 196 },
    Item { name: "fat envelope", model: "prop_am_com_cash_envelope_pocket_01b", worth: 185 },
    Item { name: "fat cash roll", model: "prop_am_com_cash_roll_pocket_01b", worth: 168 },
    Item { name: "acid", model: "prop_am_com_drugs_acid_bagged_01a", worth: 190 },
    Item { name: "lean", model: "prop_am_com_drugs_lean_bagged_01a", worth: 50 },
    Item { name: "steroids", model: "prop_am_com_drugs_steroids_bagged_01a", worth: 230 },
    Item { name: "vapes", model: "prop_am_com_drugs_vape_bagged_01a", worth: 80 },
];

pub struct KindRules {
    /// How many things lie in a home.
    pub low: i32,
    pub high: i32,
    /// What they are worth together at most.
    pub most: i32,
    pub alarm: f32,
    pub armed: f32,
    /// How often the door takes the snap gun only.
    pub pick_only: f32,
    pub odds: &'static [(usize, i32)],
}

static KINDS: [KindRules; 5] = [
    KindRules {
        low: 2, high: 4, most: 550, alarm: 0.14, armed: 0.06, pick_only: 0.0,
        odds: &[(LOOSE_CASH, 15), (CASH_CLIP, 17), (CASH_ENVELOPE, 15), (BILLS, 14), (CASH_ROLL, 10), (FAT_CLIP, 5), (FAT_ENVELOPE, 6), (JEWELS, 12), (VAPE, 2), (WEED, 2), (PILLS, 2)],
    },
    KindRules {
        low: 4, high: 7, most: 1700, alarm: 0.85, armed: 0.08, pick_only: 1.0,
        odds: &[(CASH_ENVELOPE, 8), (BILLS, 10), (FAT_CLIP, 11), (FAT_ENVELOPE, 14), (FAT_ROLL, 9), (JEWELS, 42), (COKE, 4), (PILLS, 2)],
    },
    KindRules {
        low: 3, high: 6, most: 1300, alarm: 0.45, armed: 0.20, pick_only: 0.35,
        odds: &[(CASH_CLIP, 8), (BILLS, 10), (CASH_ROLL, 10), (FAT_ROLL, 12), (CASH_PILE, 14), (PILLS, 8), (ECSTASY, 6), (COKE, 6), (WEED, 10), (ACID, 6), (LEAN, 6), (VAPE, 4)],
    },
    KindRules {
        low: 2, high: 4, most: 480, alarm: 0.05, armed: 0.28, pick_only: 0.0,
        odds: &[(LOOSE_CASH, 20), (CASH_CLIP, 18), (CASH_ENVELOPE, 12), (BILLS, 9), (WEED, 14), (SHROOMS, 8), (CRYSTAL, 5), (LEAN, 5), (STEROIDS, 4), (VAPE, 3), (JEWELS, 2)],
    },
    KindRules {
        low: 2, high: 4, most: 650, alarm: 0.0, armed: 0.15, pick_only: 0.0,
        odds: &[(CRYSTAL, 20), (WEED, 16), (PILLS, 14), (LEAN, 12), (ACID, 6), (LOOSE_CASH, 24), (CASH_CLIP, 8)],
    },
];

pub fn of(k: Kind) -> &'static KindRules {
    &KINDS[k as usize]
}

fn kind_at(i: i32) -> Kind {
    [Kind::Plain, Kind::Rich, Kind::Shady, Kind::Remote][i.clamp(0, 3) as usize]
}

/// Now and then something of another kind of home.
pub const MIXED: f32 = 0.05;

/// What lies in a home this time.
pub fn stock(k: Kind, d: &mut Dice) -> Vec<usize> {
    let home = of(k);
    let mut out = Vec::new();
    let mut worth = 0;
    let mut n = d.between(home.low, home.high);
    while n > 0 {
        let from = if d.chance(MIXED) && k != Kind::Squat { of(kind_at(d.between(0, 3))) } else { home };
        let all: i32 = from.odds.iter().map(|o| o.1).sum();
        let mut item = LOOSE_CASH;
        for _ in 0..3 {
            // Not twice the same, if it can be helped: jewels may.
            let mut at = d.between(1, all);
            for &(it, w) in from.odds {
                at -= w;
                if at <= 0 {
                    item = it;
                    break;
                }
            }
            if item == JEWELS || !out.contains(&item) {
                break;
            }
        }
        if worth + ITEMS[item].worth > home.most {
            item = LOOSE_CASH;
        }
        if worth + ITEMS[item].worth > home.most {
            break;
        }
        worth += ITEMS[item].worth;
        out.push(item);
        n -= 1;
    }
    out
}

// ---- What a home is, always the same.

#[derive(Clone, Copy, Debug, Default)]
pub struct Facts {
    pub alarm: bool,
    pub pick_only: bool,
    /// The alarm makes no noise and only warns the police.
    pub silent: bool,
}

pub fn facts(h: &Home) -> Facts {
    let mut d = Dice(hash_of(h.name));
    let r = of(h.kind);
    let alarm = d.chance(r.alarm);
    let pick_only = d.chance(r.pick_only);
    let p = match h.kind {
        Kind::Rich => 0.35,
        Kind::Shady => 0.15,
        _ => 0.10,
    };
    let silent = alarm && d.chance(p);
    Facts { alarm, pick_only, silent }
}

// ---- Safes and strongboxes.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chest {
    None,
    Box,
    Safe,
}

pub fn chest_of(h: &Home) -> Chest {
    const SAFE: [f32; 5] = [0.0, 0.45, 0.35, 0.0, 0.0];
    const BOX: [f32; 5] = [0.12, 0.2, 0.2, 0.15, 0.0];
    let r = Dice(hash_of(h.name) ^ 0xD1B5_4A32_D192_ED03).roll();
    let k = h.kind as usize;
    if r < SAFE[k] {
        Chest::Safe
    } else if r < SAFE[k] + BOX[k] {
        Chest::Box
    } else {
        Chest::None
    }
}

pub fn in_safe(k: Kind, d: &mut Dice) -> Vec<usize> {
    const SAFE: [usize; 6] = [FAT_CLIP, FAT_ROLL, FAT_ENVELOPE, CASH_PILE, JEWELS, JEWELS];
    (0..3).map(|_| if k == Kind::Shady && d.chance(0.25) { COKE } else { SAFE[d.between(0, 5) as usize] }).collect()
}

/// Seconds to open a safe: slow and loud without its key.
pub fn opens(key: bool) -> f32 {
    if key { 1.5 } else { 10.0 }
}

/// On a keypad: 1 2 3, 4 5 6, 7 8 9 and the 0 under the 8.
pub fn key_next(at: i32, right: i32, down: i32) -> i32 {
    if at == 0 {
        return if down < 0 { 8 } else { 0 };
    }
    let (x, y) = ((at - 1) % 3, (at - 1) / 3);
    let (x2, y2) = (x + right, y + down);
    if y2 == 3 {
        return 0;
    }
    if !(0..=2).contains(&x2) || y2 < 0 { at } else { y2 * 3 + x2 + 1 }
}

/// Held at gunpoint this long, a resident gives the key.
pub const GIVES_KEY: f32 = 2.5;

// ---- Dogs.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Temper {
    Guards,
    Barks,
    Shy,
    Kind,
}

pub struct Dog {
    pub model: &'static str,
    pub breed: &'static str,
    pub is: Temper,
}

pub static DOGS: [Dog; 14] = [
    Dog { model: "crm_dog_rottweiler_m_00", breed: "Rottweiler", is: Temper::Guards },
    Dog { model: "crm_dog_pinscherdoberman_m_00", breed: "Doberman", is: Temper::Guards },
    Dog { model: "crm_dog_shepherdgerman_m_00", breed: "Shepherd", is: Temper::Guards },
    Dog { model: "crm_dog_terrierbullpitamerican_m_00", breed: "pit bull", is: Temper::Guards },
    Dog { model: "crm_dog_chihuahua_m_00", breed: "Chihuahua", is: Temper::Barks },
    Dog { model: "crm_dog_terrieryorkshire_f_00", breed: "Yorkshire terrier", is: Temper::Barks },
    Dog { model: "crm_dog_dachshund_m_00", breed: "dachshund", is: Temper::Barks },
    Dog { model: "crm_dog_boxer_m_00", breed: "boxer", is: Temper::Barks },
    Dog { model: "crm_dog_foxhoundamerican_m_00", breed: "foxhound", is: Temper::Barks },
    Dog { model: "crm_dog_collieborder_f_00", breed: "collie", is: Temper::Shy },
    Dog { model: "crm_dog_maltese_f_00", breed: "Maltese", is: Temper::Shy },
    Dog { model: "crm_dog_retrieverlabrador_m_00", breed: "Labrador", is: Temper::Kind },
    Dog { model: "crm_dog_bulldogfrench_m_00", breed: "French bulldog", is: Temper::Kind },
    Dog { model: "crm_dog_poodlestandard_f_00", breed: "poodle", is: Temper::Kind },
];

pub fn dog_place(h: &Home) -> Option<&'static DogPlace> {
    DOG_PLACES.iter().find(|p| p.name == h.name)
}

/// `None`: no dog.
pub fn dog_of(h: &Home) -> Option<&'static Dog> {
    let mut d = Dice(hash_of(h.name) ^ 0x5851_F42D_4C95_7F2D);
    let p = match h.kind {
        Kind::Shady => 0.25,
        Kind::Rich => 0.20,
        Kind::Remote => 0.10,
        _ => 0.0,
    };
    let guarded = d.chance(p);
    if !guarded && dog_place(h).is_none() {
        return None;
    }
    let a = d.roll();
    let guards = if guarded {
        1.0
    } else {
        match h.kind {
            Kind::Shady => 0.60,
            Kind::Remote => 0.40,
            _ => 0.20,
        }
    };
    let rest = (1.0 - guards) / 3.0;
    let t = if a < guards {
        Temper::Guards
    } else if a < guards + rest * 1.4 {
        Temper::Barks
    } else if a < guards + rest * 2.1 {
        Temper::Shy
    } else {
        Temper::Kind
    };
    let n = DOGS.iter().filter(|g| g.is == t).count() as i32;
    let at = d.between(0, n - 1) as usize;
    DOGS.iter().filter(|g| g.is == t).nth(at)
}

// ---- When nobody is home: every home its own rhythm, the same for everybody.

#[derive(Clone, Copy, Debug, Default)]
pub struct Rhythm {
    pub work: bool,
    pub leaves: i32,
    pub back: i32,
    pub free_day: i32,
    pub out_on: i32,
    pub out_from: i32,
    pub out_to: i32,
    pub trip_every: i32,
    pub trip_at: i32,
    pub trip_days: i32,
}

pub fn rhythm_of(h: &Home) -> Rhythm {
    let mut d = Dice(hash_of(h.name) ^ 0xA24B_AED4_963E_E407);
    let mut r = Rhythm {
        work: d.chance(match h.kind {
            Kind::Plain => 0.55,
            Kind::Rich => 0.60,
            _ => 0.25,
        }),
        ..Rhythm::default()
    };
    r.leaves = d.between(7, 9);
    r.back = d.between(15, 18);
    r.free_day = d.between(0, 6);
    r.out_on = d.between(0, 6);
    r.out_from = d.between(18, 20);
    r.out_to = d.between(22, 23);
    r.trip_every = d.between(12, 24);
    r.trip_at = d.between(0, r.trip_every - 1);
    r.trip_days = if d.chance(if h.kind == Kind::Rich { 0.6 } else { 0.2 }) { d.between(2, 3) } else { 0 };
    if h.kind == Kind::Squat {
        r.work = false;
        r.out_on = -1;
        r.trip_days = 0;
    }
    r
}

pub fn nobody_in(r: &Rhythm, day: i32, hour: i32) -> bool {
    let week = day % 7;
    if (day + r.trip_at) % r.trip_every < r.trip_days {
        return true;
    }
    if r.work && week != r.free_day && week != (r.free_day + 1) % 7 && hour >= r.leaves && hour < r.back {
        return true;
    }
    week == r.out_on && hour >= r.out_from && hour < r.out_to
}

// ---- Residents.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Character {
    Flees,
    Hides,
    GivesUp,
    Fights,
    Armed,
    /// Shouts at the burglar first, then comes at them or backs down.
    Blusters,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Timid,
    Runners,
    Watchful,
    Defenders,
    Hotheads,
    Mixed,
}

#[derive(Clone, Copy, Debug)]
pub struct Person {
    pub is: Character,
    pub calls: bool,
    /// 0 to 1: how much it takes before they give in.
    pub nerve: f32,
}

pub fn mood_of(h: &Home) -> Mood {
    if h.kind == Kind::Squat {
        return Mood::Hotheads;
    }
    const OF: [[f32; 6]; 4] = [
        [22.0, 18.0, 22.0, 16.0, 8.0, 14.0],
        [20.0, 20.0, 28.0, 14.0, 4.0, 14.0],
        [8.0, 14.0, 3.0, 22.0, 38.0, 15.0],
        [12.0, 10.0, 12.0, 28.0, 24.0, 14.0],
    ];
    const MOODS: [Mood; 6] = [Mood::Timid, Mood::Runners, Mood::Watchful, Mood::Defenders, Mood::Hotheads, Mood::Mixed];
    // By the place in the list, which goes by area: steps of the golden ratio, so that neighbours differ.
    let index = HOMES.iter().position(|o| o.name == h.name).unwrap_or(0);
    let step = (index as f64 + 0.5) * 0.618_033_988_7;
    let mut at = (step - step.floor()) as f32 * 100.0;
    for (m, w) in OF[h.kind as usize].iter().enumerate() {
        at -= w;
        if at <= 0.0 {
            return MOODS[m];
        }
    }
    Mood::Mixed
}

pub fn person_of(h: &Home, person: i32) -> Person {
    use Character as C;
    let mood = mood_of(h);
    let alarm = facts(h).alarm;
    let mut home = Dice(hash_of(h.name) ^ 0x8CB9_2BA7_2F3D_8DD7);
    let mut d = Dice(hash_of(h.name) ^ (person as u64 + 1).wrapping_mul(0xD6E8_FEB8_6659_FD93));
    let first = home.between(0, 1);
    let caller = home.between(0, 1);
    let often = match mood {
        Mood::Watchful => 1.0,
        Mood::Defenders => 0.40,
        Mood::Mixed => 0.35,
        Mood::Runners => 0.25,
        _ => 0.0,
    };
    // The alarm does the calling: then they only want to get away.
    let someone = home.chance(often) && !alarm;
    let mut p = Person { is: C::Hides, calls: false, nerve: d.roll() };
    if h.kind == Kind::Squat {
        p.nerve = 0.6 + 0.4 * p.nerve;
        p.is = if d.chance(of(h.kind).armed) {
            C::Armed
        } else if d.chance(0.65) {
            C::Fights
        } else {
            C::Blusters
        };
        return p;
    }
    let spread = home.roll() + person as f32 * 0.3820;
    let a = spread - spread.floor();
    let armed = d.chance((of(h.kind).armed * 2.2).min(0.85));
    let fighter = if armed {
        C::Armed
    } else if a < 0.55 {
        C::Fights
    } else {
        C::Blusters
    };
    p.is = match mood {
        Mood::Timid => {
            if a < 0.55 { C::GivesUp } else { C::Hides }
        }
        Mood::Runners => {
            if a < 0.75 { C::Flees } else { C::Hides }
        }
        Mood::Watchful => {
            if a < 0.50 {
                C::Hides
            } else if a < 0.75 {
                C::GivesUp
            } else {
                C::Flees
            }
        }
        Mood::Defenders => {
            if person == first {
                fighter
            } else if a < 0.40 {
                C::Hides
            } else if a < 0.70 {
                C::GivesUp
            } else {
                C::Flees
            }
        }
        Mood::Hotheads => {
            if person == first || d.chance(0.65) { fighter } else { C::Flees }
        }
        Mood::Mixed => {
            if a < 0.26 {
                C::Flees
            } else if a < 0.50 {
                C::Hides
            } else if a < 0.70 {
                C::GivesUp
            } else if armed {
                C::Armed
            } else if a < 0.87 {
                C::Fights
            } else {
                C::Blusters
            }
        }
    };
    if alarm && matches!(p.is, C::Hides | C::GivesUp) && d.chance(0.7) {
        p.is = C::Flees;
    }
    if someone && person == caller && !matches!(p.is, C::Fights | C::Armed | C::Blusters) {
        p.calls = true;
        if p.is == C::GivesUp {
            p.is = C::Hides;
        }
    }
    p
}

/// How often a caller the burglar does not see picks up the phone right there.
pub const ON_THE_SPOT: f32 = 0.45;
/// From this nerve on somebody who fights does not stop for a gun.
pub const BRAVE: f32 = 0.55;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Stays,
    Bolts,
    LashesOut,
}

/// Somebody in hiding, when the burglar stands before them.
pub fn found(nerve: f32) -> Found {
    if nerve < 0.60 {
        Found::Stays
    } else if nerve < 0.82 {
        Found::Bolts
    } else {
        Found::LashesOut
    }
}

/// What somebody has noticed: 0 nothing, from here on they go and look, at 1 they know.
pub const UNEASY: f32 = 0.35;

#[derive(Clone, Copy, Debug, Default)]
pub struct Senses {
    pub sees: bool,
    pub hears: bool,
    pub asleep: bool,
    pub close: bool,
}

pub fn notice(now: f32, s: &Senses, seconds: f32) -> f32 {
    let mut up = 0.0;
    if s.sees && !s.asleep {
        up += if s.close { 2.5 } else { 1.0 };
    }
    if s.hears {
        up += if s.asleep { 0.25 } else { 0.6 };
    }
    let rate = if up > 0.0 { up } else { -0.08 };
    (now + rate * seconds).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Noise {
    DoorBroken,
    Shot,
    AlarmLoud,
    Bark,
}

/// How much of a loud noise reaches somebody, asleep or not.
pub fn wake(n: Noise, metres: f32) -> f32 {
    let reach = match n {
        Noise::DoorBroken => 30.0,
        Noise::Shot => 60.0,
        Noise::Bark => 16.0,
        Noise::AlarmLoud => 45.0,
    };
    if metres >= reach { 0.0 } else { (1.3 * (1.0 - metres / reach)).min(1.0) }
}

/// Seconds until somebody who took notice of a noise finds the burglar out; 0: they did not.
pub fn finds_out(n: Noise, metres: f32, asleep: bool, roll: f32) -> f32 {
    let w = wake(n, metres);
    if w < UNEASY {
        return 0.0;
    }
    if n != Noise::Bark {
        return (if asleep { 1.5 + 1.5 * roll } else { 0.1 }) + 0.04 * metres;
    }
    (if asleep { 9.0 } else { 3.0 }) + 7.0 * roll + 6.0 * (1.0 - w)
}

/// An open home by day: they say something after this long, then it is a burglar.
pub const ASKS: f32 = 1.5;
pub const STRANGER: f32 = 9.0;

pub fn stranger_for(k: Kind) -> f32 {
    if k == Kind::Squat { 3.5 } else { STRANGER }
}

/// Seconds with the phone before the police know.
pub const DIAL: f32 = 20.0;
/// And before they are sent.
pub const POLICE_AFTER_CALL: f32 = 25.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Alarm {
    pub there: bool,
    pub on: bool,
    pub called: bool,
    pub silent: bool,
    pub t: f32,
}

impl Alarm {
    /// The box beeps; then it is loud; then the police know.
    pub const SILENT: f32 = 12.0;
    pub const CALLS: f32 = 40.0;
    /// Seconds at the box to switch it off.
    pub const CUT: f32 = 2.0;
    pub const CUT_LOUD: f32 = 3.5;

    pub fn loud(&self) -> bool {
        self.on && !self.silent && self.t >= Self::SILENT
    }
    pub fn cut(&self) -> f32 {
        if self.loud() { Self::CUT_LOUD } else { Self::CUT }
    }
    pub fn opened(&mut self) {
        if self.there {
            self.on = true;
        }
    }
    /// True once: the police know.
    pub fn tick(&mut self, seconds: f32) -> bool {
        if !self.on || self.called {
            return false;
        }
        self.t += seconds;
        self.called = self.t >= Self::CALLS;
        self.called
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::SQUATS;

    #[test]
    fn dice_is_splitmix_and_in_range() {
        let mut d = Dice(0);
        // splitmix64(0) first output, high half.
        assert_eq!(d.next(), (0xE220_A839_7B1D_CDAFu64 >> 32) as u32);
        let mut d = Dice(42);
        for _ in 0..10_000 {
            let b = d.between(2, 5);
            assert!((2..=5).contains(&b));
            assert!((0.0..1.0).contains(&d.roll()));
        }
    }

    #[test]
    fn hashes_match_the_originals() {
        assert_eq!(hash_of(""), 1_469_598_103_934_665_603);
        // The original's seed is FNV's offset basis without its last digit: kept, so the same homes roll the same.
        assert_eq!(hash_of("a"), 0x44BD_8AD4_73CD_9906);
        assert_eq!(joaat("weapon_unarmed"), 0xA271_9263);
    }

    #[test]
    fn stock_stays_within_worth_and_count() {
        for h in HOMES.iter().chain(SQUATS.iter()) {
            for s in 0..50u64 {
                let mut d = Dice(s ^ hash_of(h.name));
                let t = stock(h.kind, &mut d);
                let r = of(h.kind);
                assert!(t.len() <= r.high as usize);
                assert!(t.iter().map(|&i| ITEMS[i].worth).sum::<i32>() <= r.most, "{}", h.name);
            }
        }
    }

    #[test]
    fn rich_homes_take_the_snap_gun_and_squats_never_call() {
        for h in HOMES.iter().filter(|h| h.kind == Kind::Rich) {
            assert!(facts(h).pick_only, "{}", h.name);
        }
        for h in &SQUATS {
            for p in 0..4 {
                let r = person_of(h, p);
                assert!(!r.calls && matches!(r.is, Character::Armed | Character::Fights | Character::Blusters));
            }
        }
    }

    #[test]
    fn notice_rises_and_falls() {
        let s = Senses { sees: true, close: true, ..Senses::default() };
        assert!((notice(0.0, &s, 0.4) - 1.0).abs() < 1e-5);
        assert!(notice(0.5, &Senses::default(), 1.0) < 0.5);
        assert_eq!(wake(Noise::Bark, 20.0), 0.0);
        assert_eq!(finds_out(Noise::Bark, 20.0, false, 0.5), 0.0);
    }

    #[test]
    fn alarm_calls_once_after_forty_seconds() {
        let mut a = Alarm { there: true, ..Alarm::default() };
        a.opened();
        let calls = (0..500).filter(|_| a.tick(0.1)).count();
        assert_eq!(calls, 1);
        assert!(a.loud());
    }

    #[test]
    fn keypad_moves() {
        assert_eq!(key_next(5, 1, 0), 6);
        assert_eq!(key_next(8, 0, 1), 0);
        assert_eq!(key_next(0, 0, -1), 8);
        assert_eq!(key_next(3, 1, 0), 3);
    }

    #[test]
    fn rhythm_squats_always_home() {
        for h in &SQUATS {
            let r = rhythm_of(h);
            assert!((0..30).all(|day| (0..24).all(|hr| !nobody_in(&r, day, hr))));
        }
    }
}
