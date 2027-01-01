//! The game, through the core's natives by hash (`world::native`). An entity is its 16-byte ref (`[u64; 2]`, as VI
//! Interiors gives its people too). Headings are radians, as the original reads them. Script frame only: off it every call
//! answers `None` (and the queries below their "nothing" value).

use addon_sdk::world::{self, Cells, Ret, Vec3};

use crate::ways::At;

pub type Ref = [u64; 2];

pub const IS_ENTITY_DEAD: u64 = 0x18AF_B445_82A4_E077;
pub const IS_PED_RAGDOLL: u64 = 0xA7E3_A4AA_B81B_1688;
pub const WAS_PED_KNOCKED_OUT: u64 = 0x1531_12DE_9E89_808C;
pub const IS_PLAYER_FREE_AIMING_AT_ENTITY: u64 = 0x978E_C2DA_7398_3EE3;
pub const IS_PLAYER_FREE_AIMING: u64 = 0xB41E_3162_6C90_6982;
pub const IS_PED_IN_COMBAT: u64 = 0x9959_D871_B7A6_0E03;
pub const TASK_HANDS_UP: u64 = 0x8658_06EF_0D15_4CE6;
pub const SET_PED_SHOULD_PLAY_NORMAL_SCENARIO_EXIT: u64 = 0xB0D5_2467_5C56_D663;
pub const IS_PED_USING_SCENARIO_HASH: u64 = 0xA837_DD93_CB29_53EE;
pub const HAS_ENTITY_CLEAR_LOS_TO_ENTITY: u64 = 0xD2DC_5E53_0320_0848;
pub const GET_ENTITY_HEADING: u64 = 0x91D0_AAF8_3DCF_226A;
pub const SET_ENTITY_HEADING: u64 = 0xBA3B_9AE4_30D4_63F9;
pub const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
pub const IS_PED_SHOOTING: u64 = 0x32F8_0E5E_CB9E_97D7;
pub const TASK_TURN_PED_TO_FACE_ENTITY: u64 = 0xEEAC_AC53_A52D_C2BF;
pub const IS_PED_ARMED: u64 = 0xF5C1_568E_3496_F097;
pub const TASK_FLEE_PED: u64 = 0x9202_8316_02BA_E8A5;
pub const TASK_COWER: u64 = 0x716F_71EA_C14E_0161;
pub const SET_BLOCKING_OF_NON_TEMPORARY_EVENTS: u64 = 0x9268_240B_6075_56B2;
pub const CLEAR_PED_TASKS: u64 = 0xE950_0D32_1E10_C3ED;
/// (ped, 1, 1): without it nobody leaves what VI Interiors has them do.
pub const CLEAR_AT_ONCE: u64 = 0x834C_DF67_555C_B075;
pub const TASK_COMBAT_PED: u64 = 0xF845_3B7B_0E99_1B7B;
pub const SET_PED_COMBAT_ATTRIBUTES: u64 = 0xF86A_1FE6_6088_6B8C;
pub const SET_PED_COMBAT_ABILITY: u64 = 0xC94D_0257_389D_D3F2;
pub const SET_PED_COMBAT_MOVEMENT: u64 = 0x6504_2FA8_B263_5EFF;
pub const GET_DEFAULT_UNARMED_WEAPON_HASH: u64 = 0x12D1_91DE_F700_EF66;
/// SET_CURRENT_PED_WEAPON: (ped, weapon, 1, 0, 0, 0, 0).
pub const IN_HAND: u64 = 0xAB68_83F3_5209_6D4D;
pub const GET_ENTITY_HEALTH: u64 = 0x158C_3F08_7DC9_7878;
pub const APPLY_DAMAGE_TO_PED: u64 = 0x29C0_E72B_968E_A831;
pub const PLAY_PAIN: u64 = 0xFC75_A313_4365_1E99;
pub const REQUEST_ANIM_DICT: u64 = 0xCDE0_6B4B_579D_5D52;
pub const HAS_ANIM_DICT_LOADED: u64 = 0xFF64_BF35_D800_9017;
pub const PLAY_ENTITY_SCRIPTED_ANIM: u64 = 0xB818_030E_885E_113A;
/// A line of the game in the ped's own voice: (ped, pointer to the request).
pub const SPEAK: u64 = 0xD72B_DB9D_71FB_0122;
/// TASK_GO_STRAIGHT_TO_COORD as the game's scripts fill it: (ped, then ten cells).
pub const GO_STRAIGHT: u64 = 0xB0E1_9074_2894_A84B;
const START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE: u64 = 0x5CE1_AA79_C886_F927;
const GET_SHAPE_TEST_RESULT: u64 = 0xAEF7_04E2_1217_5383;

/// The scenario VI Interiors has people lie in bed with at night.
pub const ASLEEP: u32 = 0xCFA7_64BC;
pub const UNARMED: u32 = 0xA271_9263;

fn call(hash: u64, c: &Cells) -> Option<Ret> {
    // SAFETY: every wrapper below passes what its native takes (the signatures of the NativeDB, as the original).
    unsafe { world::native(hash, c) }
}

pub fn run(hash: u64, c: Cells) {
    call(hash, &c);
}

pub fn yes(hash: u64, c: Cells) -> bool {
    call(hash, &c).is_some_and(|r| r.bool())
}

pub fn int(hash: u64, c: Cells) -> Option<i32> {
    call(hash, &c).map(|r| r.int())
}

pub fn e(r: Ref) -> Cells {
    Cells::new().entity(r)
}

pub fn v3(a: At) -> Vec3 {
    Vec3::new(a.x, a.y, a.z)
}

pub fn pos(r: Ref) -> Option<At> {
    call(GET_ENTITY_COORDS, &e(r).bool(true)).map(|x| {
        let v = x.vec3();
        At::new(v.x, v.y, v.z)
    })
}

pub fn heading(r: Ref) -> f32 {
    call(GET_ENTITY_HEADING, &e(r)).map_or(0.0, |x| x.float())
}

pub fn set_heading(r: Ref, h: f32) {
    run(SET_ENTITY_HEADING, e(r).float(h));
}

pub fn dead(r: Ref) -> bool {
    yes(IS_ENTITY_DEAD, e(r))
}

pub fn ragdoll(r: Ref) -> bool {
    yes(IS_PED_RAGDOLL, e(r))
}

pub fn aimed_at(r: Ref) -> bool {
    yes(IS_PLAYER_FREE_AIMING_AT_ENTITY, Cells::new().int(0).entity(r))
}

pub fn aiming() -> bool {
    yes(IS_PLAYER_FREE_AIMING, Cells::new().int(0))
}

pub fn shooting(r: Ref) -> bool {
    yes(IS_PED_SHOOTING, e(r))
}

pub fn armed(r: Ref) -> bool {
    yes(IS_PED_ARMED, e(r).int(4))
}

pub fn health(r: Ref) -> i32 {
    int(GET_ENTITY_HEALTH, e(r)).unwrap_or(0)
}

pub fn in_scenario(r: Ref, scenario: u32) -> bool {
    yes(IS_PED_USING_SCENARIO_HASH, e(r).uint(u64::from(scenario)))
}

pub fn clear_at_once(r: Ref) {
    run(CLEAR_AT_ONCE, e(r).bool(true).bool(true));
}

pub fn clear_tasks(r: Ref) {
    run(CLEAR_PED_TASKS, e(r).bool(false).bool(false));
}

pub fn blocking(r: Ref, on: bool) {
    run(SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, e(r).bool(on));
}

pub fn flee(r: Ref, from: Ref) {
    run(TASK_FLEE_PED, e(r).entity(from).int(0).int(-1));
}

pub fn cower(r: Ref, from: Ref) {
    run(TASK_COWER, e(r).int(90_000).entity(from).int(0));
}

pub fn hands_up(r: Ref, to: Ref) {
    run(TASK_HANDS_UP, e(r).int(12_000).entity(to).int(-1).int(0));
}

pub fn face(r: Ref, to: Ref, ms: i32) {
    run(TASK_TURN_PED_TO_FACE_ENTITY, e(r).entity(to).int(i64::from(ms)).float(0.0).float(0.0).float(0.0));
}

/// Two 32-bit values in one cell, the low one first.
fn two(lo: u32, hi: u32) -> u64 {
    u64::from(lo) | (u64::from(hi) << 32)
}

/// A straight line: the homes have no paths of the game's own (the way VI Interiors walks its people).
pub fn straight_to(r: Ref, to: At, speed: f32, ms: i32) {
    let c = e(r)
        .uint(two(to.x.to_bits(), to.y.to_bits()))
        .uint(two(to.z.to_bits(), 0))
        .uint(two(speed.to_bits(), ms as u32))
        .uint(two(0, 40_000f32.to_bits()))
        .uint(two(0.5f32.to_bits(), 0))
        .uint(0)
        .uint(0)
        .uint(0)
        .uint(0)
        .uint(0);
    run(GO_STRAIGHT, c);
}

/// A line of the game, in their own voice: the request as the game's own scripts fill it. False: refused.
pub fn speak(r: Ref, line: u32) -> bool {
    #[repr(C, align(16))]
    struct Q([u64; 10]);
    let mut q = Q([0, 0, u64::from(line), 0xA7D9_38A5_FFFF_FFFF, 0x4_0000_0000, 2, 0, 0, 0x0001_0101_0000_0002, 0]);
    yes(SPEAK, e(r).ptr(&raw mut q))
}

/// Not every voice has every line, and the game refuses some: the first it takes. GENERIC_ SHOCKED_HIGH, FRIGHTENED_HIGH,
/// SHOCKED_MED, FRIGHTENED_MED; CURSE_HIGH, CURSE_MED.
pub const FEAR: [u32; 4] = [0x3780_E306, 0xCC88_2343, 0x7F1A_575A, 0x5826_C8E7];
pub const ANGER: [u32; 2] = [0xD24F_F087, 0xE49E_566B];

pub fn say_one(r: Ref, lines: &[u32], from: usize) -> bool {
    (0..lines.len()).any(|i| speak(r, lines[(from + i) % lines.len()]))
}

/// One synchronous ray (flags 1|16|256), ignoring `ignore`: where it struck and the normal there.
pub fn ray(from: At, to: At, ignore: Ref) -> Option<(At, At)> {
    #[repr(C, align(16))]
    #[derive(Default)]
    struct C16([u32; 4]);
    let test = call(START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE, &Cells::new().vec3(v3(from)).vec3(v3(to)).int(1 | 16 | 256).entity(ignore).int(7))?.int();
    let (mut hit, mut end, mut normal, mut ent) = (C16::default(), C16::default(), C16::default(), C16::default());
    call(
        GET_SHAPE_TEST_RESULT,
        &Cells::new().int(i64::from(test)).ptr(&raw mut hit).ptr(&raw mut end).ptr(&raw mut normal).ptr(&raw mut ent).bool(false),
    )?;
    let f = |c: &C16, i: usize| f32::from_bits(c.0[i]);
    (hit.0[0] != 0).then(|| (At::new(f(&end, 0), f(&end, 1), f(&end, 2)), At::new(f(&normal, 0), f(&normal, 1), f(&normal, 2))))
}

// ---- Fists: the game's own punches, thrown by the mod (inside a home the game's fights stop at the stance).

pub const PUNCHES: &str = "gameplay@melee@unarmed@chr_avg@male@combat";
pub const PUNCH: [&str; 4] = ["att_d2_jab_v1", "att_d2_straight_v1", "att_d2_hook_v1", "att_d2_uppercut_v1"];

pub fn punches_loaded() -> bool {
    let d = i64::from(crate::rules::joaat(PUNCHES) as i32);
    run(REQUEST_ANIM_DICT, Cells::new().int(d));
    yes(HAS_ANIM_DICT_LOADED, Cells::new().int(d))
}

/// The block as the game's scripts fill it.
pub fn swing(r: Ref, clip: &str) {
    #[repr(C, align(16))]
    struct B([u8; 0x100]);
    let mut b = B([0; 0x100]);
    let mut put = |at: usize, v: &[u8]| b.0[8 + at..8 + at + v.len()].copy_from_slice(v);
    put(0, &crate::rules::joaat(PUNCHES).to_le_bytes());
    put(4, &crate::rules::joaat(clip).to_le_bytes());
    put(12, &1f32.to_le_bytes());
    put(16, &1f32.to_le_bytes());
    put(24, &0.125f32.to_le_bytes());
    put(28, &0.125f32.to_le_bytes());
    put(32, &(-1i32).to_le_bytes());
    put(48, &0u64.to_le_bytes());
    put(56, &1u64.to_le_bytes());
    put(64, &0x8000u64.to_le_bytes());
    put(72, &(-1f32).to_le_bytes());
    run(PLAY_ENTITY_SCRIPTED_ANIM, e(r).ptr(&raw mut b));
}

pub fn hurt(who: Ref, by: Ref, amount: i32) {
    run(APPLY_DAMAGE_TO_PED, e(who).int(i64::from(amount)).int(0).entity(by).bool(false).uint(u64::from(UNARMED)));
    run(PLAY_PAIN, e(who).int(1).float(0.0).bool(false).bool(false));
}

/// Some have a gun of their own on them: who comes with their fists leaves it where it is.
pub fn bare_hands(r: Ref) {
    if !armed(r) {
        return;
    }
    let fists = int(GET_DEFAULT_UNARMED_WEAPON_HASH, e(r)).map_or(0, |h| h as u32);
    run(SET_PED_COMBAT_ATTRIBUTES, e(r).int(6).bool(false));
    run(IN_HAND, e(r).uint(u64::from(if fists != 0 { fists } else { UNARMED })).bool(true).int(0).bool(false).bool(false).int(0));
}

/// Somebody who goes for the player. Left to itself the game makes ordinary people run from this very order.
pub fn attack(r: Ref, me: Ref, fists: bool) {
    blocking(r, true);
    if fists {
        bare_hands(r);
        run(SET_PED_COMBAT_ABILITY, e(r).int(2));
        run(SET_PED_COMBAT_MOVEMENT, e(r).int(2));
    }
    run(TASK_COMBAT_PED, e(r).entity(me).uint(0).int(2).int(0).int(0));
    for f in [7, 23, 43] {
        run(SET_PED_COMBAT_ATTRIBUTES, e(r).int(f).bool(true));
    }
    for f in [8, 15, 76, 90, 145] {
        run(SET_PED_COMBAT_ATTRIBUTES, e(r).int(f).bool(false));
    }
    if fists {
        run(SET_PED_COMBAT_ATTRIBUTES, e(r).int(6).bool(false));
    }
}

// ---- Pure geometry -----------------------------------------------------------------------------

/// 1: `b` right before somebody at `a` facing `heading` (radians, 0 = +y); -1 behind.
pub fn facing(a: At, heading: f32, b: At) -> f32 {
    ((-(b.x - a.x)).atan2(b.y - a.y) - heading).cos()
}

/// The heading that faces `b` from `a`.
pub fn heading_to(a: At, b: At) -> f32 {
    (-(b.x - a.x)).atan2(b.y - a.y)
}

/// The gun points right beside somebody at `b`, from close by: that is a threat as well (a caller, step 5).
#[allow(dead_code)]
pub fn aimed_past(me: At, heading: f32, b: At) -> bool {
    let (x, y) = (b.x - me.x, b.y - me.y);
    let ahead = -heading.sin() * x + heading.cos() * y;
    let aside = heading.cos() * x + heading.sin() * y;
    ahead > 0.3 && ahead < 6.0 && aside.abs() < 0.9 && (b.z - me.z).abs() < 1.2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facing_and_aiming_agree_with_the_headings_of_the_game() {
        let a = At::new(0.0, 0.0, 0.0);
        // Heading 0 looks along +y.
        assert!((facing(a, 0.0, At::new(0.0, 5.0, 0.0)) - 1.0).abs() < 1e-5);
        assert!((facing(a, 0.0, At::new(0.0, -5.0, 0.0)) + 1.0).abs() < 1e-5);
        assert!((facing(a, heading_to(a, At::new(3.0, 4.0, 0.0)), At::new(3.0, 4.0, 0.0)) - 1.0).abs() < 1e-5);
        assert!(aimed_past(a, 0.0, At::new(0.5, 3.0, 0.2)));
        assert!(!aimed_past(a, 0.0, At::new(2.0, 3.0, 0.0)));
        assert!(!aimed_past(a, 0.0, At::new(0.0, 8.0, 0.0)));
        assert!(!aimed_past(a, std::f32::consts::PI, At::new(0.0, 3.0, 0.0)));
    }
}
