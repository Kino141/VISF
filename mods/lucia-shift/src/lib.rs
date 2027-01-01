//! `lucia_shift.dll` / `liblucia_shift.so` (Kino141 fork): playing Jason, send Lucia to work a
//! strip club shift for a set number of in-game hours, from his phone.
//!
//! - **The app:** a *Lucia Shift* tile on Jason's phone home screen (core: `fappages/addon_app.rs`,
//!   the game's own classifieds screens). Pick the club (The Jack of Hearts, Delights Cabaret,
//!   NINE1NINE), then the hours; the hours page opens a page with the expected pay and the
//!   **Send Lucia** prompt. While she works, the app opens on her shift (hours done, earned) with
//!   a **Call Lucia back** prompt. The phone's own buttons; no binds of its own.
//! - **She leaves:** from anywhere. Close by (*Walk-Out Radius*), she jogs away from Jason and is
//!   hidden (invisible, frozen, no collision) once out of sight; anywhere else she is hidden where
//!   she is. When the game has not loaded her at all, her shift runs without her and she is
//!   hidden as soon as she shows up.
//! - **While she works:** in-game hours are counted from the game clock (*Real Minutes per Hour*,
//!   stops while paused; sleeping or skipping time does not count). Each finished hour pays *Pay
//!   per Hour* with a random *Pay Deviation* into her own wallet, up to *Wallet Cap*. Reaching the
//!   cap ends her shift early. When her game wallet cannot be found the pay waits in memory and is
//!   paid when it can be (nothing is saved to disk).
//! - **Visiting her:** when Jason walks into her club she is shown on the stage pole (the cage at
//!   Delights Cabaret when its dancer is in, the sky stage at NINE1NINE) in her stage lingerie,
//!   through intimacy's stage show in shift mode: its tips go to her wallet too. When Jason
//!   leaves she is hidden there again; *Stop Lucia* on the stage ends her shift.
//! - **Coming back:** when the hours are done (or Jason calls her back) she is shown out of
//!   Jason's sight behind him, dressed in her own clothes, and runs to him.
//!
//! Settings: Mod Settings > Lucia Shift, `lucia-shift.ini` beside `mods.ini`. Delete the library
//! and nothing of it is left.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use addon_sdk::settings::{self, Kind, Row, Table};
use addon_sdk::world::{self, APP_DETAIL, AppRow, app_event, busy, flag, stage_end, stage_start_result};
use addon_sdk::{Vec3, core, now_ms};

// ---- Settings --------------------------------------------------------------------------------

const ENABLED: usize = 0;
const PAY_PER_HOUR: usize = 1;
const DEVIATION_PCT: usize = 2;
const MAX_HOURS: usize = 3;
const MINUTES_PER_HOUR: usize = 4;
const WALLET_CAP: usize = 5;
const RADIUS_M: usize = 6;
const HIDE_M: usize = 7;

static TABLE: Table = Table {
    tab: "Lucia Shift",
    file: "lucia-shift.ini",
    section: "lucia_shift",
    title: "Lucia Shift (lucia_shift.dll): Jason sends Lucia to work a strip club shift from his phone.",
    rows: &[
        Row {
            key: "enabled",
            mods_ini_key: "visf.lucia_shift.enabled",
            label: "Lucia Shift",
            help: "Playing Jason, open the Lucia Shift app on his phone to send Lucia to work a strip club shift, see her shift, or call her back.",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "pay_per_hour",
            mods_ini_key: "visf.lucia_shift.pay_per_hour",
            label: "Pay per Hour",
            help: "Dollars she makes per in-game hour (1167 = about $3,500 for 3 hours). Stage tips while Jason watches come on top.",
            kind: Kind::Slider { min: 0, max: 20_000, step: 1, suffix: " $", default: 1_167 },
        },
        Row {
            key: "deviation_pct",
            mods_ini_key: "visf.lucia_shift.deviation_pct",
            label: "Pay Deviation",
            help: "Each hour's pay is up to this much more or less, at random (15 = 85% to 115%).",
            kind: Kind::Slider { min: 0, max: 50, step: 1, suffix: " %", default: 15 },
        },
        Row {
            key: "max_hours",
            mods_ini_key: "visf.lucia_shift.max_hours",
            label: "Longest Shift",
            help: "The most hours the app offers (1 to this). A change shows in the app after the game is restarted.",
            kind: Kind::Slider { min: 1, max: 24, step: 1, suffix: " h", default: 8 },
        },
        Row {
            key: "real_minutes_per_hour",
            mods_ini_key: "visf.lucia_shift.real_minutes_per_hour",
            label: "Real Minutes per Hour",
            help: "How long one in-game hour of her shift lasts, in minutes of play (the game clock; paused time does not count).",
            kind: Kind::Slider { min: 1, max: 60, step: 1, suffix: " min", default: 2 },
        },
        Row {
            key: "wallet_cap",
            mods_ini_key: "visf.lucia_shift.wallet_cap",
            label: "Wallet Cap",
            help: "Her wallet never goes past this. Reaching it ends her shift early.",
            kind: Kind::Slider { min: 1_000, max: 200_000, step: 500, suffix: " $", default: 20_000 },
        },
        Row {
            key: "radius_meters",
            mods_ini_key: "visf.lucia_shift.radius_meters",
            label: "Walk-Out Radius",
            help: "Sent while she is this close to Jason, she walks out of sight first; farther away she just goes.",
            kind: Kind::Slider { min: 2, max: 50, step: 1, suffix: " m", default: 15 },
        },
        Row {
            key: "hide_meters",
            mods_ini_key: "visf.lucia_shift.hide_meters",
            label: "Hide Distance",
            help: "Walking out, she is hidden this far from Jason (sooner once a wall is between them).",
            kind: Kind::Slider { min: 10, max: 100, step: 1, suffix: " m", default: 30 },
        },
    ],
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Tuning {
    enabled: bool,
    pay_per_hour: u32,
    deviation: f32,
    max_hours: u32,
    hour_ms: u64,
    wallet_cap: i64,
    radius_m: f32,
    hide_m: f32,
}

fn tuning() -> Tuning {
    Tuning {
        enabled: settings::on(ENABLED),
        pay_per_hour: settings::get(PAY_PER_HOUR).max(0) as u32,
        deviation: settings::get(DEVIATION_PCT).clamp(0, 100) as f32 / 100.0,
        max_hours: settings::get(MAX_HOURS).clamp(1, 24) as u32,
        hour_ms: settings::get(MINUTES_PER_HOUR).max(1) as u64 * 60_000,
        wallet_cap: i64::from(settings::get(WALLET_CAP).max(0)),
        radius_m: settings::get(RADIUS_M) as f32,
        hide_m: settings::get(HIDE_M) as f32,
    }
}

// ---- Pure helpers ----------------------------------------------------------------------------

/// xorshift64*: a small random source (no crate needed).
#[derive(Clone, Copy, Debug)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in `[-1, 1]`.
    fn signed_unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / ((1u64 << 24) - 1) as f32 * 2.0 - 1.0
    }
}

/// One hour's pay: `rate` moved by up to `deviation` (0.15 = +-15%) by `r` in `[-1, 1]`.
fn hour_pay(rate: u32, deviation: f32, r: f32) -> u32 {
    let f = 1.0 + deviation.clamp(0.0, 1.0) * r.clamp(-1.0, 1.0);
    (rate as f32 * f).round().max(0.0) as u32
}

/// How much of `usd` fits under `cap` when the wallet holds `balance` and `pending` is still to
/// be paid into it.
fn room_for(usd: u32, balance: i64, pending: i64, cap: i64) -> i64 {
    let room = cap - balance.max(0) - pending.max(0);
    i64::from(usd).min(room).max(0)
}

/// Game-clock ms since `last` (`None` = first read: 0). A jump of more than [`MAX_STEP_MS`]
/// (a load screen, a clock reset) counts as one frame's worth.
fn clock_step(last: Option<u32>, now: u32) -> u64 {
    match last {
        None => 0,
        Some(l) => {
            let d = u64::from(now.wrapping_sub(l));
            if d > MAX_STEP_MS { FALLBACK_STEP_MS } else { d }
        }
    }
}

const MAX_STEP_MS: u64 = 5_000;
const FALLBACK_STEP_MS: u64 = 33;

/// Whole hours finished after `worked_ms` of hours `hour_ms` long, at most `hours`.
fn hours_done(worked_ms: u64, hour_ms: u64, hours: u32) -> u32 {
    ((worked_ms / hour_ms.max(1)) as u32).min(hours)
}

/// `1234567` -> `$1,234,567`.
fn dollars(v: i64) -> String {
    let digits = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if v < 0 { format!("-${out}") } else { format!("${out}") }
}

/// Where she jogs to when she leaves: `dist` m from Jason, on the side she stands (behind Jason
/// when she is right on top of him).
fn leave_target(jason: Vec3, lucia: Vec3, jason_fwd: Vec3, dist: f32) -> Vec3 {
    let (mut dx, mut dy) = (lucia.x - jason.x, lucia.y - jason.y);
    let mut len = (dx * dx + dy * dy).sqrt();
    if len < 0.5 {
        dx = -jason_fwd.x;
        dy = -jason_fwd.y;
        len = (dx * dx + dy * dy).sqrt();
    }
    if len < 1e-3 {
        dx = 1.0;
        dy = 0.0;
        len = 1.0;
    }
    Vec3::new(jason.x + dx / len * dist, jason.y + dy / len * dist, jason.z)
}

/// A spot `dist` m behind Jason (opposite where he faces), slightly raised so she drops onto the
/// ground.
fn behind(jason: Vec3, fwd: Vec3, dist: f32) -> Vec3 {
    let len = (fwd.x * fwd.x + fwd.y * fwd.y).sqrt();
    let (fx, fy) = if len < 1e-3 { (0.0, 1.0) } else { (fwd.x / len, fwd.y / len) };
    Vec3::new(jason.x - fx * dist, jason.y - fy * dist, jason.z + 0.5)
}

// ---- The phone app -----------------------------------------------------------------------------

/// The tile id (`LSFT`), apart from the game's and the other apps'.
const APP_ID: u32 = 0x4C53_4654;
/// Lucia's contact picture (`CONTACT_LUCIA`, stock `ttdb_ui`): the tile icon until it gets its own.
const ICON_LUCIA: u64 = 0x36EE_9397_EF89_C669;
/// A stage dancer card from each club (`GRID_SML_P_CARD_DANCE_J/D/N_*`, stock `ttdb_ui`), in
/// the core's club order (The Jack of Hearts, Delights Cabaret, NINE1NINE).
const CLUB_CARDS: [u64; 3] = [0xB709_8AE7_3F56_FB6C, 0x4A07_524D_4663_AD30, 0xFA7F_8EFC_38EA_66C0];

const PAGE_CLUBS: usize = 0;
const PAGE_HOURS: usize = 1;
const PAGE_STATUS: usize = 2;
const APP_REFRESH_MS: u64 = 500;

fn club_card(i: usize) -> u64 {
    CLUB_CARDS.get(i).copied().unwrap_or(ICON_LUCIA)
}

fn plural(n: u32) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// The rows on the club page.
fn club_row(t: &Tuning, i: usize, name: &str) -> AppRow {
    AppRow {
        title: name.to_owned(),
        sub: format!("About {} per hour  |  Pick the hours next", dollars(i64::from(t.pay_per_hour))),
        body: String::new(),
        prompt: String::new(),
        image: club_card(i),
        target: PAGE_HOURS as u32,
    }
}

/// Row `h - 1` on the hours page, for `club`.
fn hours_row(t: &Tuning, h: u32, club: usize, club_name: &str) -> AppRow {
    let pay = dollars(i64::from(t.pay_per_hour) * i64::from(h));
    let dev = (t.deviation * 100.0).round() as u32;
    AppRow {
        title: format!("{h} hour{}", plural(h)),
        sub: format!("About {pay}"),
        body: format!(
            "Lucia works {h} in-game hour{} at {club_name}.~n~~n~Pay: about {pay} ({dev}% more or less each hour), into her own wallet, which stops at {}.~n~~n~Tips when Jason watches her on the pole come on top.",
            plural(h),
            dollars(t.wallet_cap)
        ),
        prompt: format!("Send Lucia ({h} h)"),
        image: club_card(club),
        target: APP_DETAIL,
    }
}

/// The one row on the status page.
fn status_row(t: &Tuning, s: Option<&Shift>, club_names: &[String]) -> AppRow {
    let Some(s) = s else {
        return AppRow {
            title: "Lucia is not working".to_owned(),
            sub: "Send her from the club list".to_owned(),
            body: "Lucia is not on a shift.".to_owned(),
            prompt: String::new(),
            image: ICON_LUCIA,
            target: APP_DETAIL,
        };
    };
    let club = club_names.get(s.venue).map_or("the club", |c| c.as_str());
    let done = hours_done(s.worked_ms, t.hour_ms, s.hours);
    let returning = matches!(s.phase, Phase::Returning { .. });
    let title = match s.phase {
        Phase::Leaving { .. } => format!("Lucia is heading to {club}"),
        Phase::Returning { .. } => "Lucia is on her way back".to_owned(),
        _ => format!("Lucia is working at {club}"),
    };
    let mut body = format!(
        "{done} of {} in-game hour{} done at {club}.~n~Earned: {}.",
        s.hours,
        plural(s.hours),
        dollars(s.earned)
    );
    if s.pending > 0 {
        body.push_str(&format!(" {} of it goes in her wallet when you play Lucia.", dollars(s.pending)));
    }
    if !returning && s.over.is_none() {
        body.push_str("~n~~n~Calling her back ends her shift; she keeps what she made.");
    }
    AppRow {
        title,
        sub: format!("{done} of {} h  |  {} earned", s.hours, dollars(s.earned)),
        body,
        prompt: if returning || s.over.is_some() { String::new() } else { "Call Lucia back".to_owned() },
        image: club_card(s.venue),
        target: APP_DETAIL,
    }
}

/// What the app shows; only changes are sent to the core.
struct App {
    hours_rows: usize,
    club: usize,
    sent: Vec<Vec<Option<AppRow>>>,
    headings: [Option<(String, String)>; 3],
    last_ms: u64,
}

impl App {
    fn new(clubs: usize, hours_rows: usize) -> Self {
        Self {
            hours_rows,
            club: 0,
            sent: vec![vec![None; clubs], vec![None; hours_rows], vec![None; 1]],
            headings: [None, None, None],
            last_ms: 0,
        }
    }

    fn row(&mut self, page: usize, row: usize, r: AppRow) {
        let Some(slot) = self.sent.get_mut(page).and_then(|p| p.get_mut(row)) else { return };
        if slot.as_ref() != Some(&r) && world::app_row(page, row, &r) {
            *slot = Some(r);
        }
    }

    fn page(&mut self, page: usize, heading: String, crumb: &str) {
        let want = (heading, crumb.to_owned());
        if self.headings[page].as_ref() != Some(&want) && world::app_page(page, &want.0, &want.1) {
            self.headings[page] = Some(want);
        }
    }

    fn refresh(&mut self, t: &Tuning, club_names: &[String], s: Option<&Shift>) {
        let club_name = club_names.get(self.club).cloned().unwrap_or_else(|| "the club".to_owned());
        self.page(PAGE_CLUBS, "LUCIA SHIFT  |  PICK A CLUB".to_owned(), "Lucia Shift");
        self.page(PAGE_HOURS, format!("LUCIA SHIFT  |  {}", club_name.to_uppercase()), "Lucia Shift > Hours");
        self.page(PAGE_STATUS, "LUCIA SHIFT  |  HER SHIFT".to_owned(), "Lucia Shift");
        for (i, name) in club_names.iter().enumerate() {
            self.row(PAGE_CLUBS, i, club_row(t, i, name));
        }
        for h in 0..self.hours_rows {
            self.row(PAGE_HOURS, h, hours_row(t, h as u32 + 1, self.club, &club_name));
        }
        self.row(PAGE_STATUS, 0, status_row(t, s, club_names));
    }
}

static APP: Mutex<Option<App>> = Mutex::new(None);

// ---- Shift -----------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// She jogs away from Jason; hidden once out of sight.
    Leaving { since_ms: u64, tasked_ms: u64, to: Vec3 },
    /// Hidden, at work.
    Working,
    /// On the stage (intimacy's stage show in shift mode).
    OnStage,
    /// The shift is over: she runs back to Jason.
    Returning { since_ms: u64, tasked_ms: u64 },
}

#[derive(Debug)]
struct Shift {
    phase: Phase,
    lucia: usize,
    handle: u32,
    venue: usize,
    hours: u32,
    /// Game-clock ms worked so far.
    worked_ms: u64,
    last_clock: Option<u32>,
    hours_paid: u32,
    /// Paid into her wallet (or waiting in `pending`) this shift.
    earned: i64,
    /// Earned but not yet in her wallet (her wallet could not be found).
    pending: i64,
    was_in_group: bool,
    /// The shift is over (hours done, cap, called back): end it at the next safe moment.
    over: Option<&'static str>,
    next_stage_try_ms: u64,
    stage_refused_logged: bool,
    /// When to look for her again while her ped is not loaded (or was replaced).
    next_find_ms: u64,
    /// Jason is in her club while her ped is not loaded: said so once this visit.
    club_wait_told: bool,
    /// Her game wallet could not be found: logged once this shift.
    wallet_missing_logged: bool,
    /// `lucia` is the core's stand-in Lucia (the game had none loaded when Jason walked in).
    standin: bool,
    /// When to ask for a stand-in again after one failed.
    next_standin_ms: u64,
    rng: Rng,
}

const LEAVE_DIST_M: f32 = 60.0;
const LEAVE_MIN_HIDE_M: f32 = 10.0;
const LEAVE_TIMEOUT_MS: u64 = 25_000;
const RETASK_MS: u64 = 2_000;
const RETURN_BEHIND_M: f32 = 10.0;
const RETURN_NEAR_M: f32 = 4.0;
const RETURN_TIMEOUT_MS: u64 = 45_000;
const STAGE_RETRY_MS: u64 = 750;
const STAGE_REFUSED_RETRY_MS: u64 = 10_000;
const HEAD_UP_M: f32 = 0.7;
const FIND_EVERY_MS: u64 = 1_000;
const OWED_EVERY_MS: u64 = 2_000;
/// After a stand-in failed to load: ask again this much later.
const STANDIN_RETRY_MS: u64 = 10_000;
/// Where the stand-in is made (hidden at once, then put on the pole): this far behind Jason.
const STANDIN_BEHIND_M: f32 = 3.0;

static SHIFT: Mutex<Option<Shift>> = Mutex::new(None);
static CLUBS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static WORLD_OK: AtomicBool = AtomicBool::new(false);
/// Pay from a finished shift that never reached her wallet (her ped was not loaded): paid in when
/// she shows up. Memory only.
static OWED: Mutex<(i64, u64)> = Mutex::new((0, 0));
/// The core can spawn a stand-in Lucia (older cores cannot: she is then only seen when the game
/// has her loaded).
static STANDIN_OK: AtomicBool = AtomicBool::new(false);
/// The core was last told a shift is on ([`world::shift_busy`]).
static BUSY_SENT: AtomicBool = AtomicBool::new(false);

fn toast(title: &str, body: &str) {
    world::toast(title, body, 4.0);
}

fn is_live(ped: usize) -> bool {
    ped != 0 && world::ped_flags(ped) & flag::LIVE != 0 && world::ped_flags(ped) & flag::DEAD_OR_DYING == 0
}

/// The same Lucia as when the shift started (her ped slot was not reused).
fn same_lucia(s: &Shift) -> bool {
    s.lucia != 0
        && is_live(s.lucia) && world::entity_handle(s.lucia) == s.handle && world::ped_flags(s.lucia) & flag::LUCIA != 0
}

/// Lucia: Jason's partner ped when it is her, else Lucia anywhere in the world (not the player).
fn find_lucia(center: Vec3) -> Option<usize> {
    let p = world::partner_protag();
    if p != 0 && world::ped_flags(p) & (flag::LUCIA | flag::PLAYER | flag::STAND_IN) == flag::LUCIA && is_live(p) {
        return Some(p);
    }
    find_lucia_anywhere(center)
}

/// Lucia anywhere in the world (not the player), for when her ped was replaced.
fn find_lucia_anywhere(center: Vec3) -> Option<usize> {
    world::peds_near(center, 5_000.0)
        .into_iter()
        .find(|&p| world::ped_flags(p) & (flag::LUCIA | flag::PLAYER | flag::STAND_IN) == flag::LUCIA && is_live(p))
}

/// `(x, y, z)` and metres from Jason, for the log.
fn where_is(ped: usize, jpos: Vec3) -> String {
    match world::entity_pos(ped) {
        Some(p) => format!("at ({:.1}, {:.1}, {:.1}), {:.0} m from Jason", p.x, p.y, p.z, p.dist(jpos)),
        None => "at an unknown spot".to_owned(),
    }
}

fn wallet_balance(lucia: usize) -> Option<(usize, i64)> {
    let inv = world::ped_wallet(lucia)?;
    Some((inv, world::wallet_cash(inv)?))
}

/// Pays `usd` into her wallet, clamped to the cap; returns `true` when the cap is reached.
fn pay(s: &mut Shift, t: &Tuning, usd: u32, why: &str) -> bool {
    // Never the stand-in's wallet: it goes when she is deleted.
    let real = same_lucia(s) && !s.standin;
    let wallet = if real { wallet_balance(s.lucia) } else { None };
    if wallet.is_none() && real && !s.wallet_missing_logged {
        s.wallet_missing_logged = true;
        core::log(&format!(
            "her ped {:#x} is loaded but the core finds no game wallet for her (ped_wallet {:?}): pay waits",
            s.lucia,
            world::ped_wallet(s.lucia)
        ));
    }
    let balance = wallet.map_or(0, |w| w.1);
    let fits = room_for(usd, balance, s.pending, t.wallet_cap);
    if fits > 0 {
        s.pending += fits;
        s.earned += fits;
    }
    flush_pending(s, wallet);
    let now_balance = wallet.and_then(|w| world::wallet_cash(w.0)).unwrap_or(balance);
    let full = now_balance.max(0) + s.pending.max(0) >= t.wallet_cap;
    core::log(&format!(
        "{why}: ${usd} -> ${fits} fits (wallet {}, pending ${}, earned ${}, cap ${})",
        wallet.map_or("unknown".to_owned(), |w| format!("${}", w.1)),
        s.pending,
        s.earned,
        t.wallet_cap
    ));
    full
}

/// Puts what is waiting into her wallet when it can be found.
fn flush_pending(s: &mut Shift, wallet: Option<(usize, i64)>) {
    if s.pending <= 0 {
        return;
    }
    let Some((inv, _)) = wallet else { return };
    match world::wallet_change(inv, s.pending) {
        Some((before, after)) if after > before => {
            s.pending -= after - before;
            s.pending = s.pending.max(0);
        }
        other => core::log(&format!("her wallet did not go up by ${} (read back {other:?}); kept waiting", s.pending)),
    }
}

/// Counts game-clock time and pays each finished hour.
fn tick_pay(s: &mut Shift, t: &Tuning) {
    let Some(now) = world::game_ms() else { return };
    s.worked_ms += clock_step(s.last_clock, now);
    s.last_clock = Some(now);
    let tips = world::stage_tips();
    if tips > 0 && pay(s, t, tips, "stage tips") && s.over.is_none() {
        s.over = Some("cap");
    }
    let done = hours_done(s.worked_ms, t.hour_ms, s.hours);
    while s.hours_paid < done {
        s.hours_paid += 1;
        let usd = hour_pay(t.pay_per_hour, t.deviation, s.rng.signed_unit());
        let full = pay(s, t, usd, &format!("hour {} of {}", s.hours_paid, s.hours));
        if full && s.over.is_none() {
            s.over = Some("cap");
        }
    }
    if s.hours_paid >= s.hours && s.over.is_none() {
        s.over = Some("hours done");
    }
}

/// Starts a shift at `club` for `hours`, wherever she is. `None` = she can't go (a toast said why).
fn start(t: &Tuning, player: usize, club: usize, hours: u32, now: u64) -> Option<Shift> {
    // One thing at a time: not while she dances in Jason's own stage show.
    if world::lucia_busy() == busy::STAGE_SHOW {
        toast("LUCIA", "Lucia is dancing for Jason: end the stage show first");
        core::log("not sent: Jason's stage show runs");
        return None;
    }
    let jpos = world::entity_pos(player).unwrap_or(Vec3::ZERO);
    let lucia = find_lucia(jpos);
    if let Some(l) = lucia {
        // Sent while his partner, the game keeps bringing her to him (hidden): split up first.
        if world::in_player_group(l) == Some(true) {
            toast("LUCIA", "Split up with Lucia before sending her to work");
            core::log("not sent: Lucia is in Jason's group (split up first)");
            return None;
        }
        if let Some((_, bal)) = wallet_balance(l)
            && bal >= t.wallet_cap
        {
            toast("LUCIA", &format!("Lucia already has {}: she does not need to work", dollars(bal)));
            return None;
        }
        if !world::claim(l, true) {
            toast("LUCIA", "Lucia can't go now");
            core::log("could not claim Lucia");
            return None;
        }
    }
    let was_in_group = false;
    let phase = match lucia {
        None => Phase::Working,
        Some(l) => {
            let lpos = world::entity_pos(l).unwrap_or(jpos);
            let near = lpos.dist(jpos) <= t.radius_m;
            let in_that_club = world::club_at(jpos) == Some(club);
            if near
                && in_that_club
                && world::ped_flags(player) & flag::IN_VEHICLE == 0
                && world::stage_start(l, club) == stage_start_result::STARTED
            {
                // With him in that club: straight onto the pole, never hidden.
                let _ = world::stage_end_reason();
                Phase::OnStage
            } else if near && !in_that_club {
                let fwd = world::entity_forward(player).unwrap_or(Vec3::new(0.0, 1.0, 0.0));
                let to = leave_target(jpos, lpos, fwd, LEAVE_DIST_M);
                world::task_go_to(l, to, 2.0, -1, 2.0);
                Phase::Leaving { since_ms: now, tasked_ms: now, to }
            } else {
                // Far away (or sent from inside her club, for the stage): gone at once.
                world::hide_ped(l, true);
                Phase::Working
            }
        }
    };
    core::log(&format!(
        "shift started: club {club}, {hours} h, lucia {:#x} {}, {:?}, was in group: {was_in_group}",
        lucia.unwrap_or(0),
        lucia.map_or("(not loaded)".to_owned(), |l| where_is(l, jpos)),
        phase
    ));
    let l = lucia.unwrap_or(0);
    Some(Shift {
        phase,
        lucia: l,
        handle: if l != 0 { world::entity_handle(l) } else { 0 },
        venue: club,
        hours,
        worked_ms: 0,
        last_clock: None,
        hours_paid: 0,
        earned: 0,
        pending: 0,
        was_in_group,
        over: None,
        next_stage_try_ms: 0,
        stage_refused_logged: false,
        next_find_ms: 0,
        club_wait_told: false,
        wallet_missing_logged: false,
        standin: false,
        next_standin_ms: 0,
        rng: Rng::new(now ^ (l as u64).rotate_left(17) ^ u64::from(world::game_ms().unwrap_or(7))),
    })
}

/// Keeps what never reached her wallet for when she shows up.
fn owe(s: &Shift) {
    if s.pending > 0
        && let Ok(mut o) = OWED.lock()
    {
        o.0 += s.pending;
        core::log(&format!("owed to her wallet: ${} (in all ${})", s.pending, o.0));
    }
}

/// Pays what is owed into her wallet (every few seconds, no shift on). Playing Lucia: into the
/// player's wallet, which is hers. Playing Jason: into her own game wallet, when the game keeps one
/// for her (it usually keeps none for the character not played, so the pay waits for Lucia).
fn flush_owed(player: usize, playing_lucia: bool, cap: i64, now: u64) {
    let Ok(mut o) = OWED.lock() else { return };
    if o.0 <= 0 || now < o.1 {
        return;
    }
    o.1 = now + OWED_EVERY_MS;
    if playing_lucia {
        let Some(bal) = world::player_cash() else { return };
        let usd = o.0.min((cap - bal.max(0)).max(0)).min(i64::from(u32::MAX));
        if usd > 0 {
            if !world::player_cash_add(usd as u32) {
                // Not now (no wallet this frame): try again in a few seconds.
                return;
            }
            core::log(&format!("paid owed ${usd} into Lucia's wallet (playing Lucia; owed ${})", o.0));
            toast("SHIFT PAY", &format!("{} from your shifts is in your wallet", dollars(usd)));
        } else {
            core::log(&format!("owed ${} dropped: Lucia's wallet is at the cap", o.0));
        }
        // What would pass the cap is dropped, like any pay.
        o.0 = 0;
        return;
    }
    let Some(jpos) = world::entity_pos(player) else { return };
    let Some((inv, bal)) = find_lucia(jpos).and_then(wallet_balance) else { return };
    let usd = o.0.min((cap - bal.max(0)).max(0));
    if usd > 0 {
        match world::wallet_change(inv, usd) {
            Some((before, after)) if after > before => {
                core::log(&format!("paid owed ${} into her wallet", after - before));
            }
            // Did not go in: keep it for when Lucia is played.
            _ => return,
        }
    }
    o.0 = 0;
}

/// Deletes the stand-in Lucia, if `s` has one: the shift goes on without a ped, as when the game
/// has no Lucia loaded.
fn drop_standin(s: &mut Shift, why: &str) {
    if !s.standin {
        return;
    }
    if s.phase == Phase::OnStage {
        world::stage_stop();
        s.phase = Phase::Working;
    }
    world::standin_release();
    core::log(&format!("stand-in Lucia {:#x} deleted ({why})", s.lucia));
    s.standin = false;
    s.lucia = 0;
    s.handle = 0;
}

/// Lets her go: shown, her own clothes, back in Jason's group if she was.
fn release(s: &Shift, dress: bool) {
    if s.standin {
        world::standin_release();
        return;
    }
    if !is_live(s.lucia) {
        return;
    }
    world::hide_ped(s.lucia, false);
    if dress {
        world::restore_outfit(s.lucia);
    }
    if s.was_in_group {
        world::set_player_group(s.lucia, true);
    }
    world::claim(s.lucia, false);
}

fn summary(s: &Shift, club_names: &[String], why: &str) {
    let club = club_names.get(s.venue).map_or("the club", |c| c.as_str());
    let mut body = format!("Lucia made {} at {club}", dollars(s.earned));
    if why == "cap" {
        body.push_str(" (her wallet is full)");
    }
    if s.pending > 0 {
        body.push_str(&format!(", {} goes in her wallet when you play Lucia", dollars(s.pending)));
    }
    toast("SHIFT OVER", &body);
    owe(s);
    core::log(&format!("shift over ({why}): earned ${}, pending ${}", s.earned, s.pending));
}

/// Where she reappears for the run back: behind Jason with no wall between, else right behind him.
fn return_spot(jpos: Vec3, fwd: Vec3) -> Vec3 {
    let up = |p: Vec3| Vec3::new(p.x, p.y, p.z + HEAD_UP_M);
    for d in [RETURN_BEHIND_M, RETURN_BEHIND_M * 0.6] {
        let p = behind(jpos, fwd, d);
        if world::line_clear(up(jpos), up(p)) {
            return p;
        }
    }
    behind(jpos, fwd, 2.0)
}

/// Runs the shift for one frame. Returns `false` when it is finished.
fn step_shift(s: &mut Shift, t: &Tuning, player: usize, now: u64, club_names: &[String]) -> bool {
    let Some(jpos) = world::entity_pos(player) else { return true };
    let jflags = world::ped_flags(player);
    let jason_on_foot = jflags & flag::IN_VEHICLE == 0;

    // Her ped is not loaded, or was replaced (the game respawned her): take the new one and hide
    // it too. Looked for once a second.
    if (!same_lucia(s) || s.standin) && now >= s.next_find_ms {
        s.next_find_ms = now + FIND_EVERY_MS;
        if let Some(p) = find_lucia(jpos)
            && world::claim(p, true)
        {
            // The game loaded its own Lucia: she takes over from the stand-in.
            drop_standin(s, "the game's own Lucia is loaded");
            if s.was_in_group || world::in_player_group(p).unwrap_or(false) {
                s.was_in_group = true;
                world::set_player_group(p, false);
            }
            let old = s.lucia;
            s.lucia = p;
            s.handle = world::entity_handle(p);
            if matches!(s.phase, Phase::Leaving { .. } | Phase::OnStage) {
                s.phase = Phase::Working;
            }
            if s.phase == Phase::Working {
                world::hide_ped(p, true);
            }
            core::log(&format!(
                "Lucia's ped changed {:#x} -> {p:#x} {} ({:?}{})",
                old,
                where_is(p, jpos),
                s.phase,
                if s.phase == Phase::Working { ", hidden there" } else { "" }
            ));
        } else if matches!(s.phase, Phase::Returning { .. }) && !s.standin {
            summary(s, club_names, s.over.unwrap_or("over"));
            return false;
        }
    }

    if !matches!(s.phase, Phase::Leaving { .. } | Phase::Returning { .. }) {
        tick_pay(s, t);
    }

    match s.phase {
        Phase::Leaving { since_ms, tasked_ms, to } => {
            let lpos = world::entity_pos(s.lucia).unwrap_or(to);
            let d = lpos.dist(jpos);
            let unseen = d >= LEAVE_MIN_HIDE_M
                && !world::line_clear(Vec3::new(jpos.x, jpos.y, jpos.z + HEAD_UP_M), Vec3::new(lpos.x, lpos.y, lpos.z + HEAD_UP_M));
            if d >= t.hide_m || unseen || now.saturating_sub(since_ms) >= LEAVE_TIMEOUT_MS {
                world::hide_ped(s.lucia, true);
                s.phase = Phase::Working;
                core::log(&format!("Lucia hidden {d:.0} m away (out of sight: {unseen})"));
            } else if now.saturating_sub(tasked_ms) >= RETASK_MS * 3 {
                world::task_go_to(s.lucia, to, 2.0, -1, 2.0);
                s.phase = Phase::Leaving { since_ms, tasked_ms: now, to };
            }
        }
        Phase::Working => {
            if let Some(why) = s.over {
                // The stand-in does not walk back with him: she goes, and the shift ends as when
                // the game has no Lucia loaded.
                drop_standin(s, "shift over");
                if !same_lucia(s) {
                    // Not loaded: she meets him later; what she made goes in when she shows up.
                    summary(s, club_names, why);
                    return false;
                }
                if jason_on_foot {
                    let fwd = world::entity_forward(player).unwrap_or(Vec3::new(0.0, 1.0, 0.0));
                    let spot = return_spot(jpos, fwd);
                    world::hide_ped(s.lucia, false);
                    world::set_ped_pos(s.lucia, spot, 0.0);
                    world::restore_outfit(s.lucia);
                    world::task_go_to(s.lucia, jpos, 3.0, -1, RETURN_NEAR_M * 0.6);
                    core::log(&format!("shown for the run back {}", where_is(s.lucia, jpos)));
                    summary(s, club_names, why);
                    s.phase = Phase::Returning { since_ms: now, tasked_ms: now };
                }
                return true;
            }
            let in_her_club = world::club_at(jpos) == Some(s.venue);
            if !in_her_club {
                s.club_wait_told = false;
                drop_standin(s, "Jason left her club");
            } else if !same_lucia(s) && jason_on_foot && STANDIN_OK.load(Ordering::Relaxed) && now >= s.next_standin_ms {
                let fwd = world::entity_forward(player).unwrap_or(Vec3::new(0.0, 1.0, 0.0));
                let at = behind(jpos, fwd, STANDIN_BEHIND_M);
                match world::standin_request(at, 0.0) {
                    world::StandIn::Ready(p) => {
                        world::hide_ped(p, true);
                        s.lucia = p;
                        s.handle = world::entity_handle(p);
                        s.standin = true;
                        s.next_stage_try_ms = 0;
                        core::log(&format!("stand-in Lucia {p:#x} {}, hidden until the stage", where_is(p, jpos)));
                    }
                    world::StandIn::Loading => {}
                    world::StandIn::Failed => {
                        s.next_standin_ms = now + STANDIN_RETRY_MS;
                        core::log("no stand-in Lucia this time (her model did not load, or the game has its own): asking again in 10 s");
                    }
                }
            }
            if in_her_club && !same_lucia(s) && jason_on_foot && !s.club_wait_told {
                // The game has not loaded her: she is looked for every second while he is here,
                // and put on the pole as soon as she is.
                s.club_wait_told = true;
                core::log("Jason is in her club, her ped is not loaded yet: the stage starts once it is");
                toast("LUCIA", "Lucia is getting ready backstage...");
            }
            if in_her_club && jason_on_foot && now >= s.next_stage_try_ms && same_lucia(s) {
                s.next_stage_try_ms = now + STAGE_RETRY_MS;
                world::hide_ped(s.lucia, false);
                match world::stage_start(s.lucia, s.venue) {
                    stage_start_result::STARTED => {
                        let _ = world::stage_end_reason();
                        s.phase = Phase::OnStage;
                        core::log(&format!("on the stage {}", where_is(s.lucia, jpos)));
                    }
                    r => {
                        world::hide_ped(s.lucia, true);
                        if r == stage_start_result::REFUSED {
                            s.next_stage_try_ms = now + STAGE_REFUSED_RETRY_MS;
                            if !s.stage_refused_logged {
                                s.stage_refused_logged = true;
                                core::log("stage show refused (Lucia Stage Show switched off, or another show runs)");
                                toast("LUCIA", "She is working in the back (turn on Lucia Stage Show to see her dance)");
                            }
                        }
                    }
                }
            }
        }
        Phase::OnStage => {
            if s.over.is_some() {
                world::stage_stop();
            }
            if !world::stage_on() {
                let reason = world::stage_end_reason();
                let why = s.over.or((reason == stage_end::STOPPED).then_some("stopped by Jason"));
                match why {
                    Some(why) if s.standin => {
                        // The stand-in does not stay with him: she goes; the shift ends.
                        s.over = Some(why);
                        drop_standin(s, why);
                        summary(s, club_names, why);
                        return false;
                    }
                    Some(why) => {
                        // Over, or Jason took her off the stage: she is in the club with him.
                        world::restore_outfit(s.lucia);
                        world::task_go_to(s.lucia, jpos, 3.0, -1, RETURN_NEAR_M * 0.6);
                        s.over = Some(why);
                        summary(s, club_names, why);
                        s.phase = Phase::Returning { since_ms: now, tasked_ms: now };
                    }
                    None => {
                        world::hide_ped(s.lucia, true);
                        s.phase = Phase::Working;
                        s.next_stage_try_ms = now + STAGE_RETRY_MS * 4;
                        core::log(&format!("off the stage (reason {reason}): hidden again"));
                    }
                }
            }
        }
        Phase::Returning { since_ms, tasked_ms } => {
            let Some(lpos) = world::entity_pos(s.lucia) else {
                release(s, true);
                return false;
            };
            if lpos.dist(jpos) <= RETURN_NEAR_M || now.saturating_sub(since_ms) >= RETURN_TIMEOUT_MS || !jason_on_foot {
                core::log(&format!("Lucia is back ({:.1} m)", lpos.dist(jpos)));
                release(s, false);
                return false;
            }
            if now.saturating_sub(tasked_ms) >= RETASK_MS {
                world::task_go_to(s.lucia, jpos, 3.0, -1, RETURN_NEAR_M * 0.6);
                s.phase = Phase::Returning { since_ms, tasked_ms: now };
            }
        }
    }
    true
}

/// Ends a shift at once (Jason is no longer the player, or the mod was switched off): she is shown
/// where she is, dressed, and let go.
fn abort(s: &Shift, why: &str) {
    if s.phase == Phase::OnStage {
        world::stage_stop();
    }
    if s.standin {
        world::standin_release();
    }
    release(s, true);
    owe(s);
    core::log(&format!("shift ended ({why}): earned ${}, pending ${}", s.earned, s.pending));
}

// ---- Script frame ----------------------------------------------------------------------------

fn club_names() -> Vec<String> {
    let Ok(mut c) = CLUBS.lock() else { return Vec::new() };
    if c.is_empty() {
        let mut i = 0;
        while let Some(n) = world::club_name(i) {
            c.push(n);
            i += 1;
            if i > 16 {
                break;
            }
        }
    }
    c.clone()
}

/// Acts on what Jason did in the app.
fn app_events(app: &mut App, shift: &mut Option<Shift>, t: &Tuning, player: usize, now: u64, clubs: &[String]) {
    while let Some([kind, page, row]) = world::app_poll() {
        let (page, row) = (page as usize, row as usize);
        match (kind, page) {
            (app_event::PICKED, PAGE_CLUBS) if row < clubs.len() => {
                app.club = row;
                core::log(&format!("app: picked {}", clubs[row]));
            }
            (app_event::PROMPT, PAGE_HOURS) => {
                let hours = row as u32 + 1;
                if shift.is_some() {
                    toast("LUCIA", "Lucia is already on a shift");
                } else if let Some(s) = start(t, player, app.club, hours, now) {
                    let name = clubs.get(app.club).map_or("the club", |c| c.as_str());
                    toast("LUCIA", &format!("Lucia is off to work at {name} for {hours} h"));
                    *shift = Some(s);
                }
            }
            (app_event::PROMPT, PAGE_STATUS) => {
                if let Some(s) = shift.as_mut()
                    && s.over.is_none()
                {
                    s.over = Some("called back");
                    core::log("app: called her back");
                    if matches!(s.phase, Phase::Leaving { .. })
                        && let Some(jpos) = world::entity_pos(player)
                    {
                        // Not gone yet: she turns around and comes back.
                        world::task_go_to(s.lucia, jpos, 3.0, -1, RETURN_NEAR_M * 0.6);
                        s.phase = Phase::Returning { since_ms: now, tasked_ms: now };
                    }
                }
            }
            _ => {}
        }
    }
}

extern "C" fn frame() {
    if !WORLD_OK.load(Ordering::Relaxed) {
        return;
    }
    let now = now_ms();
    let t = tuning();
    let clubs = club_names();
    let player = world::player();
    let is_jason = player != 0 && world::ped_flags(player) & flag::JASON != 0;

    let Ok(mut shift) = SHIFT.lock() else { return };
    let Ok(mut app) = APP.lock() else { return };

    // Not Jason any more (switched to Lucia, or no player): end it where she is.
    if let Some(s) = shift.as_ref()
        && (!is_jason || !t.enabled)
    {
        abort(s, if t.enabled { "Jason is not the player" } else { "switched off" });
        *shift = None;
    }

    if let Some(app) = app.as_mut() {
        app_events(app, &mut shift, &t, player, now, &clubs);
    }

    if let Some(s) = shift.as_mut()
        && is_jason
        && !step_shift(s, &t, player, now, &clubs)
    {
        *shift = None;
    }
    let is_lucia = player != 0 && world::ped_flags(player) & (flag::LUCIA | flag::PLAYER) == (flag::LUCIA | flag::PLAYER);
    if shift.is_none() && (is_jason || is_lucia) {
        flush_owed(player, is_lucia, t.wallet_cap, now);
    }

    // The core knows a shift is on, so Jason's stage show waits for it.
    let on = shift.is_some();
    if BUSY_SENT.swap(on, Ordering::Relaxed) != on {
        world::shift_busy(on);
    }

    if let Some(app) = app.as_mut() {
        world::app_show(is_jason && t.enabled, if shift.is_some() { PAGE_STATUS } else { PAGE_CLUBS });
        if now.saturating_sub(app.last_ms) >= APP_REFRESH_MS {
            app.last_ms = now;
            app.refresh(&t, &clubs, shift.as_ref());
        }
    }
}

fn init(_base: usize) {
    core::set_name("lucia-shift");
    if !core::present() {
        return;
    }
    settings::install(&TABLE);
    if !world::available()
        || !world::cash_available()
        || !world::scene_available()
        || !world::shift_available()
        || !world::app_available()
    {
        core::log("this BBC Mods core lacks the visf_addon Lucia Shift services (update bbc_mods): Lucia Shift stays off");
        return;
    }
    let clubs = club_names();
    let t = tuning();
    let hours_rows = t.max_hours as usize;
    if clubs.is_empty() || !world::app_define(APP_ID, ICON_LUCIA, "Lucia Shift", &[clubs.len() as u8, hours_rows as u8, 1]) {
        core::log("the core would not take the Lucia Shift phone app (another add-on app?): Lucia Shift stays off");
        return;
    }
    let mut app = App::new(clubs.len(), hours_rows);
    app.refresh(&t, &clubs, None);
    app.last_ms = now_ms();
    if let Ok(mut a) = APP.lock() {
        *a = Some(app);
    }
    STANDIN_OK.store(world::standin_available(), Ordering::Relaxed);
    if !STANDIN_OK.load(Ordering::Relaxed) {
        core::log("this core cannot spawn a stand-in Lucia: she is only on the stage when the game has her loaded");
    }
    WORLD_OK.store(true, Ordering::Relaxed);
    core::join_script_frame(frame);
    core::log(&format!("loaded v{} (Lucia Shift, phone app: {} clubs, 1-{hours_rows} h)", env!("CARGO_PKG_VERSION"), clubs.len()));
}

addon_sdk::addon_entry!("lucia-shift", init);

#[cfg(test)]
mod tests {
    use super::*;

    fn t() -> Tuning {
        Tuning {
            enabled: true,
            pay_per_hour: 1_167,
            deviation: 0.15,
            max_hours: 8,
            hour_ms: 120_000,
            wallet_cap: 20_000,
            radius_m: 15.0,
            hide_m: 30.0,
        }
    }

    #[test]
    fn hour_pay_stays_inside_the_deviation() {
        assert_eq!(hour_pay(1_167, 0.15, 0.0), 1_167);
        assert_eq!(hour_pay(1_000, 0.15, 1.0), 1_150);
        assert_eq!(hour_pay(1_000, 0.15, -1.0), 850);
        assert_eq!(hour_pay(1_000, 0.0, 1.0), 1_000);
        assert_eq!(hour_pay(500, 0.15, 0.0) * 3, 1_500, "the user's $1,500 for 3 hours");
        let mut r = Rng::new(42);
        for _ in 0..1_000 {
            let v = r.signed_unit();
            assert!((-1.0..=1.0).contains(&v));
            let p = hour_pay(1_167, 0.15, v);
            assert!((991..=1_343).contains(&p), "{p}");
        }
    }

    #[test]
    fn three_hours_at_the_default_rate_is_about_3500() {
        assert_eq!(hour_pay(1_167, 0.15, 0.0) * 3, 3_501);
    }

    #[test]
    fn the_cap_clamps_and_counts_what_is_still_waiting() {
        assert_eq!(room_for(1_000, 12_000, 0, 20_000), 1_000);
        assert_eq!(room_for(1_000, 19_500, 0, 20_000), 500);
        assert_eq!(room_for(1_000, 20_000, 0, 20_000), 0);
        assert_eq!(room_for(1_000, 25_000, 0, 20_000), 0);
        assert_eq!(room_for(1_000, 18_000, 1_500, 20_000), 500);
        assert_eq!(room_for(1_000, -5, 0, 500), 500);
    }

    #[test]
    fn hours_count_from_the_game_clock_and_stop_at_the_shift_length() {
        assert_eq!(hours_done(0, 120_000, 3), 0);
        assert_eq!(hours_done(119_999, 120_000, 3), 0);
        assert_eq!(hours_done(120_000, 120_000, 3), 1);
        assert_eq!(hours_done(10_000_000, 120_000, 3), 3);
        assert_eq!(clock_step(None, 500), 0);
        assert_eq!(clock_step(Some(1_000), 1_016), 16);
        assert_eq!(clock_step(Some(u32::MAX - 5), 10), 16, "wraps");
        assert_eq!(clock_step(Some(1_000), 900_000), FALLBACK_STEP_MS, "a jump counts as one frame");
    }

    #[test]
    fn she_leaves_on_her_side_or_behind_jason() {
        let j = Vec3::new(0.0, 0.0, 5.0);
        let p = leave_target(j, Vec3::new(3.0, 0.0, 5.0), Vec3::new(0.0, 1.0, 0.0), 60.0);
        assert!((p.x - 60.0).abs() < 1e-3 && p.y.abs() < 1e-3 && p.z == 5.0);
        let p = leave_target(j, j, Vec3::new(0.0, 1.0, 0.0), 60.0);
        assert!((p.y + 60.0).abs() < 1e-3, "on top of him: behind him");
        let b = behind(j, Vec3::new(0.0, 2.0, 0.0), 10.0);
        assert!((b.y + 10.0).abs() < 1e-3 && (b.z - 5.5).abs() < 1e-3);
    }

    #[test]
    fn dollars_groups_thousands() {
        assert_eq!(dollars(3_501), "$3,501");
        assert_eq!(dollars(20_000), "$20,000");
        assert_eq!(dollars(0), "$0");
    }


    fn shift(phase: Phase) -> Shift {
        Shift {
            phase,
            lucia: 0,
            handle: 0,
            venue: 1,
            hours: 3,
            worked_ms: 250_000,
            last_clock: None,
            hours_paid: 2,
            earned: 2_300,
            pending: 0,
            was_in_group: false,
            over: None,
            next_stage_try_ms: 0,
            stage_refused_logged: false,
            next_find_ms: 0,
            club_wait_told: false,
            wallet_missing_logged: false,
            standin: false,
            next_standin_ms: 0,
            rng: Rng::new(1),
        }
    }

    #[test]
    fn club_rows_open_the_hours_and_hours_rows_send_her() {
        let t = t();
        let c = club_row(&t, 2, "NINE1NINE");
        assert_eq!(c.target, PAGE_HOURS as u32);
        assert_eq!(c.image, CLUB_CARDS[2]);
        assert!(c.prompt.is_empty());
        let h = hours_row(&t, 3, 0, "The Jack of Hearts");
        assert_eq!(h.title, "3 hours");
        assert_eq!(h.sub, "About $3,501");
        assert_eq!(h.prompt, "Send Lucia (3 h)");
        assert_eq!(h.target, APP_DETAIL);
        assert_eq!(h.image, CLUB_CARDS[0]);
        assert!(h.body.contains("The Jack of Hearts") && h.body.contains("$20,000"));
        assert_eq!(hours_row(&t, 1, 0, "x").title, "1 hour");
    }

    #[test]
    fn every_text_fits_the_cores_255_byte_label() {
        let mut t = t();
        t.pay_per_hour = 20_000;
        t.wallet_cap = 200_000;
        t.deviation = 0.5;
        let long = "The Longest Club Name In Vice City";
        for h in 1..=24 {
            let r = hours_row(&t, h, 0, long);
            assert!(r.body.len() < 255 && r.sub.len() < 255 && r.title.len() < 255, "{}", r.body.len());
        }
        let mut s = shift(Phase::Working);
        s.hours = 24;
        s.earned = 199_999;
        s.pending = 199_999;
        let names = vec![long.to_owned(); 3];
        assert!(status_row(&t, Some(&s), &names).body.len() < 255);
    }

    #[test]
    fn the_status_row_calls_her_back_until_the_shift_is_over() {
        let t = t();
        let names = vec!["The Jack of Hearts".to_owned(), "Delights Cabaret".to_owned(), "NINE1NINE".to_owned()];
        let idle = status_row(&t, None, &names);
        assert!(idle.prompt.is_empty() && idle.title == "Lucia is not working");
        let mut s = shift(Phase::Working);
        let r = status_row(&t, Some(&s), &names);
        assert_eq!(r.title, "Lucia is working at Delights Cabaret");
        assert_eq!(r.sub, "2 of 3 h  |  $2,300 earned");
        assert_eq!(r.prompt, "Call Lucia back");
        assert_eq!(r.image, CLUB_CARDS[1]);
        s.over = Some("hours done");
        assert!(status_row(&t, Some(&s), &names).prompt.is_empty());
        let back = shift(Phase::Returning { since_ms: 0, tasked_ms: 0 });
        let r = status_row(&t, Some(&back), &names);
        assert_eq!(r.title, "Lucia is on her way back");
        assert!(r.prompt.is_empty());
    }
}
