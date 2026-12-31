//! `lucia_shift.dll` / `liblucia_shift.so` (Kino141 fork): playing Jason, send Lucia to work a
//! strip club shift for a set number of in-game hours.
//!
//! - **Sending her:** with Lucia close by, hold `pad_shift_menu` (D-pad Left) for "Hold to Open",
//!   or tap `shift_menu` (Ctrl+F11). The bottom-centre panel picks the club (The Jack of Hearts,
//!   Delights Cabaret, NINE1NINE), then the hours. The panel uses the Cash Menu panel binds:
//!   `pad_cash_give` / `pad_cash_take` (RT / LT) change, `pad_cash_give_all` (A) next / send,
//!   `pad_cash_close` (B) back / close.
//! - **She leaves:** she jogs away from Jason and is hidden (invisible, frozen, no collision) once
//!   out of sight. Sent from inside her club, she goes straight to the stage.
//! - **While she works:** in-game hours are counted from the game clock (*Real Minutes per Hour*,
//!   stops while paused; sleeping or skipping time does not count). Each finished hour pays *Pay
//!   per Hour* with a random *Pay Deviation* into her own wallet, up to *Wallet Cap*. Reaching the
//!   cap ends her shift early. When her game wallet cannot be found the pay waits in memory and is
//!   paid when it can be (nothing is saved to disk).
//! - **Visiting her:** when Jason walks into her club she is shown on the stage pole (the cage at
//!   Delights Cabaret when its dancer is in, the sky stage at NINE1NINE) in her stage lingerie,
//!   through intimacy's stage show in shift mode: its tips go to her wallet too. When Jason
//!   leaves she is hidden there again; *Stop Lucia* on the stage ends her shift.
//! - **Coming back:** when the hours are done (or Jason calls her back from the panel) she is
//!   shown out of Jason's sight behind him, dressed in her own clothes, and runs to him.
//!
//! Every button is a bind in `intimacy-keys.ini` (Mod Settings > Controls). Settings: Mod Settings
//! > Lucia Shift, `lucia-shift.ini` beside `mods.ini`. Delete the library and nothing of it is left.

use std::ffi::CString;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use addon_sdk::settings::{self, Kind, Row, Table};
use addon_sdk::world::{self, flag, menu_bit, menu_owner, stage_end, stage_start_result};
use addon_sdk::{Vec3, core, now_ms};

// ---- Settings --------------------------------------------------------------------------------

const ENABLED: usize = 0;
const PAY_PER_HOUR: usize = 1;
const DEVIATION_PCT: usize = 2;
const DEFAULT_HOURS: usize = 3;
const MAX_HOURS: usize = 4;
const MINUTES_PER_HOUR: usize = 5;
const WALLET_CAP: usize = 6;
const OPEN_HOLD_MS: usize = 7;
const RADIUS_M: usize = 8;
const HIDE_M: usize = 9;
const CLOSE_S: usize = 10;

static TABLE: Table = Table {
    tab: "Lucia Shift",
    file: "lucia-shift.ini",
    section: "lucia_shift",
    title: "Lucia Shift (lucia_shift.dll): Jason sends Lucia to work a strip club shift.",
    rows: &[
        Row {
            key: "enabled",
            mods_ini_key: "visf.lucia_shift.enabled",
            label: "Lucia Shift",
            help: "Playing Jason, hold D-pad Left (Ctrl+F11) near Lucia to send her to work a strip club shift. Buttons: Mod Settings > Controls.",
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
            key: "default_hours",
            mods_ini_key: "visf.lucia_shift.default_hours",
            label: "Default Shift Hours",
            help: "The hours the panel starts at.",
            kind: Kind::Slider { min: 1, max: 24, step: 1, suffix: " h", default: 3 },
        },
        Row {
            key: "max_hours",
            mods_ini_key: "visf.lucia_shift.max_hours",
            label: "Longest Shift",
            help: "The most hours the panel offers.",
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
            key: "open_hold_ms",
            mods_ini_key: "visf.lucia_shift.open_hold_ms",
            label: "Hold to Open",
            help: "Hold the pad open button this long to open the panel; a tap is left to the game (the keyboard key opens on a tap).",
            kind: Kind::Slider { min: 200, max: 2_000, step: 50, suffix: " ms", default: 500 },
        },
        Row {
            key: "radius_meters",
            mods_ini_key: "visf.lucia_shift.radius_meters",
            label: "Send Radius",
            help: "Lucia must be this close to send her.",
            kind: Kind::Slider { min: 2, max: 25, step: 1, suffix: " m", default: 6 },
        },
        Row {
            key: "hide_meters",
            mods_ini_key: "visf.lucia_shift.hide_meters",
            label: "Hide Distance",
            help: "Leaving, she is hidden this far from Jason (sooner once a wall is between them).",
            kind: Kind::Slider { min: 10, max: 100, step: 1, suffix: " m", default: 30 },
        },
        Row {
            key: "close_seconds",
            mods_ini_key: "visf.lucia_shift.close_seconds",
            label: "Close After",
            help: "The panel closes by itself after this long without input.",
            kind: Kind::Slider { min: 3, max: 600, step: 1, suffix: " s", default: 30 },
        },
    ],
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Tuning {
    enabled: bool,
    pay_per_hour: u32,
    deviation: f32,
    default_hours: u32,
    max_hours: u32,
    hour_ms: u64,
    wallet_cap: i64,
    open_hold_ms: u64,
    radius_m: f32,
    hide_m: f32,
    close_ms: u64,
}

fn tuning() -> Tuning {
    let max_hours = settings::get(MAX_HOURS).max(1) as u32;
    Tuning {
        enabled: settings::on(ENABLED),
        pay_per_hour: settings::get(PAY_PER_HOUR).max(0) as u32,
        deviation: settings::get(DEVIATION_PCT).clamp(0, 100) as f32 / 100.0,
        default_hours: (settings::get(DEFAULT_HOURS).max(1) as u32).min(max_hours),
        max_hours,
        hour_ms: settings::get(MINUTES_PER_HOUR).max(1) as u64 * 60_000,
        wallet_cap: i64::from(settings::get(WALLET_CAP).max(0)),
        open_hold_ms: settings::get(OPEN_HOLD_MS).max(0) as u64,
        radius_m: settings::get(RADIUS_M) as f32,
        hide_m: settings::get(HIDE_M) as f32,
        close_ms: settings::get(CLOSE_S).max(1) as u64 * 1_000,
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

// ---- Menu ------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Club,
    Hours,
    /// A shift is on: what she is doing; A calls her back.
    Status,
}

/// One frame of panel input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Input {
    toggle: bool,
    next: bool,
    prev: bool,
    confirm: bool,
    back: bool,
}

impl Input {
    fn any(&self) -> bool {
        self.toggle || self.next || self.prev || self.confirm || self.back
    }
}

/// What the panel asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    Send { club: usize, hours: u32 },
    CallBack,
}

#[derive(Debug)]
struct Menu {
    open: bool,
    step: Step,
    club: usize,
    hours: u32,
    last_input_ms: u64,
    open_hold_since: u64,
    dirty: bool,
    shown: bool,
    last_display_ms: u64,
}

const HOLD_FIRED: u64 = u64::MAX;
const DISPLAY_REFRESH_MS: u64 = 1_000;
const DISPLAY_SHOW_MS: u32 = 4_000;

impl Menu {
    const fn new() -> Self {
        Self {
            open: false,
            step: Step::Club,
            club: 0,
            hours: 3,
            last_input_ms: 0,
            open_hold_since: 0,
            dirty: false,
            shown: false,
            last_display_ms: 0,
        }
    }

    fn close(&mut self, why: &str) {
        if self.open {
            self.open = false;
            self.dirty = true;
            core::log(&format!("panel closed ({why})"));
        }
    }
}

/// Hold-to-open for the pad button while the panel is shut: the new `since` and whether to open
/// now. A press made while blocked never counts; a hold that fired must be let go first.
fn open_hold(since: u64, now: u64, pressed: bool, held: bool, allowed: bool, hold_ms: u64) -> (u64, bool) {
    match since {
        HOLD_FIRED if held => (HOLD_FIRED, false),
        HOLD_FIRED => (0, false),
        0 if pressed && allowed => (now.max(1), false),
        0 => (0, false),
        _ if !held || !allowed => (0, false),
        t if now.saturating_sub(t) >= hold_ms => (HOLD_FIRED, true),
        t => (t, false),
    }
}

fn read_input(m: &mut Menu, t: &Tuning, now: u64, held: u32, pressed: u32, allowed: bool) -> Input {
    let pad_held = held & menu_bit::SHIFT_PAD != 0;
    let pad_pressed = pressed & menu_bit::SHIFT_PAD != 0;
    let pad_toggle = if m.open {
        pad_pressed
    } else {
        let (next, fire) = open_hold(m.open_hold_since, now, pad_pressed, pad_held, allowed, t.open_hold_ms);
        m.open_hold_since = next;
        fire
    };
    if m.open && !pad_held {
        m.open_hold_since = 0;
    }
    Input {
        toggle: pad_toggle || pressed & menu_bit::SHIFT_KEY != 0,
        next: m.open && pressed & menu_bit::GIVE != 0,
        prev: m.open && pressed & menu_bit::TAKE != 0,
        confirm: m.open && pressed & menu_bit::GIVE_ALL != 0,
        back: m.open && pressed & menu_bit::CLOSE != 0,
    }
}

/// What the panel may open on now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Can {
    /// Nothing (not Jason, blocked, no Lucia close by, switched off).
    No,
    /// Lucia is close by and free: pick a club.
    Send,
    /// A shift is on: show it.
    Status,
}

/// Runs the panel for one frame; returns an order for the shift.
fn step_menu(m: &mut Menu, t: &Tuning, now: u64, input: Input, can: Can, clubs: usize) -> Option<Order> {
    if !m.open {
        if input.toggle && can != Can::No {
            m.open = true;
            m.step = if can == Can::Status { Step::Status } else { Step::Club };
            m.hours = t.default_hours;
            m.club = m.club.min(clubs.saturating_sub(1));
            m.last_input_ms = now;
            m.dirty = true;
            core::log(&format!("panel opened ({:?})", m.step));
        }
        return None;
    }
    let lost = match m.step {
        Step::Club | Step::Hours => can != Can::Send,
        Step::Status => can != Can::Status,
    };
    if lost {
        m.close("no longer possible");
        return None;
    }
    if input.toggle {
        m.close("closed");
        return None;
    }
    if now.saturating_sub(m.last_input_ms) >= t.close_ms {
        m.close("timed out");
        return None;
    }
    if input.any() {
        m.last_input_ms = now;
        m.dirty = true;
    }
    match m.step {
        Step::Club => {
            let n = clubs.max(1);
            if input.next {
                m.club = (m.club + 1) % n;
            }
            if input.prev {
                m.club = (m.club + n - 1) % n;
            }
            if input.confirm {
                m.step = Step::Hours;
            } else if input.back {
                m.close("closed");
            }
            None
        }
        Step::Hours => {
            if input.next {
                m.hours = if m.hours >= t.max_hours { 1 } else { m.hours + 1 };
            }
            if input.prev {
                m.hours = if m.hours <= 1 { t.max_hours } else { m.hours - 1 };
            }
            if input.confirm {
                let order = Order::Send { club: m.club, hours: m.hours };
                m.close("sent");
                Some(order)
            } else {
                if input.back {
                    m.step = Step::Club;
                }
                None
            }
        }
        Step::Status => {
            if input.confirm {
                m.close("called back");
                Some(Order::CallBack)
            } else {
                if input.back {
                    m.close("closed");
                }
                None
            }
        }
    }
}

/// The labels shown for next, previous, confirm and back (the Cash Menu panel binds).
struct Labels([String; 4]);

impl Labels {
    fn read() -> Self {
        let one = |pad: &std::ffi::CStr, key: &std::ffi::CStr| {
            let p = world::bind_label(pad).filter(|s| s != "None");
            let k = world::bind_label(key).filter(|s| s != "None");
            match (p, k) {
                (Some(p), Some(k)) => format!("{p} / {k}"),
                (Some(x), None) | (None, Some(x)) => x,
                (None, None) => "unbound".to_owned(),
            }
        };
        Self([
            one(c"pad_cash_give", c"cash_give"),
            one(c"pad_cash_take", c"cash_take"),
            one(c"pad_cash_give_all", c"cash_give_all"),
            one(c"pad_cash_close", c"cash_close"),
        ])
    }
}

fn panel_text(m: &Menu, t: &Tuning, club_names: &[String], shift: Option<&Shift>, l: &Labels) -> String {
    let club = |i: usize| club_names.get(i).cloned().unwrap_or_else(|| format!("Club {}", i + 1));
    let [next, prev, ok, back] = &l.0;
    match m.step {
        Step::Club => format!(
            "Send Lucia to work: < {} > ({}/{})   [{next} / {prev}] Club   [{ok}] Next   [{back}] Close",
            club(m.club),
            m.club + 1,
            club_names.len().max(1)
        ),
        Step::Hours => format!(
            "{}: < {} h > about {}   [{next} / {prev}] Hours   [{ok}] Send Her   [{back}] Back",
            club(m.club),
            m.hours,
            dollars(i64::from(t.pay_per_hour) * i64::from(m.hours))
        ),
        Step::Status => match shift {
            Some(s) if matches!(s.phase, Phase::Returning { .. }) => {
                format!("Lucia is on her way back ({} earned)   [{back}] Close", dollars(s.earned))
            }
            Some(s) => format!(
                "Lucia at {}: {} of {} h, {} earned   [{ok}] Call Her Back   [{back}] Close",
                club(s.venue),
                hours_done(s.worked_ms, t.hour_ms, s.hours),
                s.hours,
                dollars(s.earned)
            ),
            None => format!("Lucia is not working   [{back}] Close"),
        },
    }
}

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

static SHIFT: Mutex<Option<Shift>> = Mutex::new(None);
static MENU: Mutex<Menu> = Mutex::new(Menu::new());
static CLUBS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static WORLD_OK: AtomicBool = AtomicBool::new(false);

fn toast(title: &str, body: &str) {
    world::toast(title, body, 4.0);
}

fn is_live(ped: usize) -> bool {
    ped != 0 && world::ped_flags(ped) & flag::LIVE != 0 && world::ped_flags(ped) & flag::DEAD_OR_DYING == 0
}

/// The same Lucia as when the shift started (her ped slot was not reused).
fn same_lucia(s: &Shift) -> bool {
    is_live(s.lucia) && world::entity_handle(s.lucia) == s.handle && world::ped_flags(s.lucia) & flag::LUCIA != 0
}

/// Lucia anywhere in the world (not the player), for when her ped was replaced.
fn find_lucia_anywhere(center: Vec3) -> Option<usize> {
    world::peds_near(center, 5_000.0)
        .into_iter()
        .find(|&p| world::ped_flags(p) & (flag::LUCIA | flag::PLAYER) == flag::LUCIA && is_live(p))
}

fn wallet_balance(lucia: usize) -> Option<(usize, i64)> {
    let inv = world::ped_wallet(lucia)?;
    Some((inv, world::wallet_cash(inv)?))
}

/// Pays `usd` into her wallet, clamped to the cap; returns `true` when the cap is reached.
fn pay(s: &mut Shift, t: &Tuning, usd: u32, why: &str) -> bool {
    let wallet = if same_lucia(s) { wallet_balance(s.lucia) } else { None };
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

/// Starts a shift for `lucia` at `club` for `hours`.
fn start(t: &Tuning, player: usize, lucia: usize, club: usize, hours: u32, now: u64) -> Option<Shift> {
    if let Some((_, bal)) = wallet_balance(lucia)
        && bal >= t.wallet_cap
    {
        toast("LUCIA", &format!("Lucia already has {}: she does not need to work", dollars(bal)));
        return None;
    }
    if !world::claim(lucia, true) {
        toast("LUCIA", "Lucia can't go now");
        core::log("could not claim Lucia");
        return None;
    }
    let was_in_group = world::in_player_group(lucia).unwrap_or(false);
    if was_in_group {
        world::set_player_group(lucia, false);
    }
    let jpos = world::entity_pos(player).unwrap_or(Vec3::ZERO);
    let lpos = world::entity_pos(lucia).unwrap_or(jpos);
    let fwd = world::entity_forward(player).unwrap_or(Vec3::new(0.0, 1.0, 0.0));
    let in_club = world::club_at(jpos) == Some(club);
    let phase = if in_club {
        // Sent from inside her club: straight to the stage.
        world::hide_ped(lucia, true);
        Phase::Working
    } else {
        let to = leave_target(jpos, lpos, fwd, LEAVE_DIST_M);
        world::task_go_to(lucia, to, 2.0, -1, 2.0);
        Phase::Leaving { since_ms: now, tasked_ms: now, to }
    };
    core::log(&format!("shift started: club {club}, {hours} h, lucia {lucia:#x}, in her club now: {in_club}, was in group: {was_in_group}"));
    Some(Shift {
        phase,
        lucia,
        handle: world::entity_handle(lucia),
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
        rng: Rng::new(now ^ (lucia as u64).rotate_left(17)),
    })
}

/// Lets her go: shown, her own clothes, back in Jason's group if she was.
fn release(s: &Shift, dress: bool) {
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
        body.push_str(&format!(", {} not in her wallet yet", dollars(s.pending)));
    }
    toast("SHIFT OVER", &body);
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

    // Her ped was replaced (the game respawned her): take the new one and hide it too.
    if !same_lucia(s) {
        if let Some(p) = find_lucia_anywhere(jpos)
            && world::claim(p, true)
        {
            core::log(&format!("Lucia's ped changed {:#x} -> {p:#x}", s.lucia));
            s.lucia = p;
            s.handle = world::entity_handle(p);
            if matches!(s.phase, Phase::Leaving { .. } | Phase::OnStage) {
                s.phase = Phase::Working;
            }
            if s.phase == Phase::Working {
                world::hide_ped(p, true);
            }
        } else if matches!(s.phase, Phase::Returning { .. }) {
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
                if jason_on_foot && same_lucia(s) {
                    let fwd = world::entity_forward(player).unwrap_or(Vec3::new(0.0, 1.0, 0.0));
                    let spot = return_spot(jpos, fwd);
                    world::hide_ped(s.lucia, false);
                    world::set_ped_pos(s.lucia, spot, 0.0);
                    world::restore_outfit(s.lucia);
                    world::task_go_to(s.lucia, jpos, 3.0, -1, RETURN_NEAR_M * 0.6);
                    summary(s, club_names, why);
                    s.phase = Phase::Returning { since_ms: now, tasked_ms: now };
                }
                return true;
            }
            let in_her_club = world::club_at(jpos) == Some(s.venue);
            if in_her_club && jason_on_foot && now >= s.next_stage_try_ms && same_lucia(s) {
                s.next_stage_try_ms = now + STAGE_RETRY_MS;
                world::hide_ped(s.lucia, false);
                match world::stage_start(s.lucia, s.venue) {
                    stage_start_result::STARTED => {
                        let _ = world::stage_end_reason();
                        s.phase = Phase::OnStage;
                        core::log("on the stage");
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
    release(s, true);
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
    let Ok(mut m) = MENU.lock() else { return };

    // Not Jason any more (switched to Lucia, or no player): end it where she is.
    if let Some(s) = shift.as_ref()
        && (!is_jason || !t.enabled)
    {
        abort(s, if t.enabled { "Jason is not the player" } else { "switched off" });
        *shift = None;
    }

    let (held, pressed) = world::menu_input();
    let holder = world::menu_captured_by();
    let allowed = world::menu_free() && is_jason && t.enabled && (holder == menu_owner::NONE || holder == menu_owner::SHIFT);
    let lucia_near = (allowed && shift.is_none())
        .then(world::partner_protag)
        .filter(|&p| p != 0 && world::ped_flags(p) & flag::LUCIA != 0)
        .filter(|&p| match (world::entity_pos(player), world::entity_pos(p)) {
            (Some(a), Some(b)) => a.dist(b) <= t.radius_m,
            _ => false,
        });
    let can = if !allowed {
        Can::No
    } else if shift.is_some() {
        Can::Status
    } else if lucia_near.is_some() {
        Can::Send
    } else {
        Can::No
    };
    let input = read_input(&mut m, &t, now, held, pressed, allowed);
    let order = step_menu(&mut m, &t, now, input, can, clubs.len());
    if !world::menu_capture_as(menu_owner::SHIFT, m.open) && m.open {
        m.close("another panel is open");
    }

    match order {
        Some(Order::Send { club, hours }) => {
            if let Some(lucia) = lucia_near
                && let Some(s) = start(&t, player, lucia, club, hours, now)
            {
                let name = clubs.get(club).map_or("the club", |c| c.as_str());
                toast("LUCIA", &format!("Lucia is off to work at {name} for {hours} h"));
                *shift = Some(s);
            }
        }
        Some(Order::CallBack) => {
            if let Some(s) = shift.as_mut()
                && s.over.is_none()
            {
                s.over = Some("called back");
                if matches!(s.phase, Phase::Leaving { .. })
                    && let Some(jpos) = world::entity_pos(player)
                {
                    // Not gone yet: she turns around and comes back.
                    world::task_go_to(s.lucia, jpos, 3.0, -1, RETURN_NEAR_M * 0.6);
                    s.phase = Phase::Returning { since_ms: now, tasked_ms: now };
                }
            }
        }
        None => {}
    }

    if let Some(s) = shift.as_mut()
        && is_jason
        && !step_shift(s, &t, player, now, &clubs)
    {
        *shift = None;
    }

    // The panel line.
    let dirty = std::mem::take(&mut m.dirty);
    if m.open {
        if dirty || now.saturating_sub(m.last_display_ms) >= DISPLAY_REFRESH_MS {
            let text = panel_text(&m, &t, &clubs, shift.as_ref(), &Labels::read());
            if let Ok(c) = CString::new(text)
                && world::objective_text(Some(&c), DISPLAY_SHOW_MS)
            {
                m.shown = true;
            }
            m.last_display_ms = now;
        }
    } else if std::mem::take(&mut m.shown) {
        world::objective_text(None, 0);
    }
}

fn init(_base: usize) {
    core::set_name("lucia-shift");
    if !core::present() {
        return;
    }
    settings::install(&TABLE);
    if !world::available() || !world::cash_available() || !world::scene_available() || !world::shift_available() {
        core::log("this BBC Mods core lacks the visf_addon Lucia Shift services (update bbc_mods): Lucia Shift stays off");
        return;
    }
    WORLD_OK.store(true, Ordering::Relaxed);
    core::join_script_frame(frame);
    core::log(&format!("loaded v{} (Lucia Shift)", env!("CARGO_PKG_VERSION")));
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
            default_hours: 3,
            max_hours: 8,
            hour_ms: 120_000,
            wallet_cap: 20_000,
            open_hold_ms: 500,
            radius_m: 6.0,
            hide_m: 30.0,
            close_ms: 30_000,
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

    fn press(bits: u32) -> (u32, u32) {
        (0, bits)
    }

    #[test]
    fn the_panel_picks_a_club_then_hours_then_sends() {
        let t = t();
        let mut m = Menu::new();
        let (h, p) = press(menu_bit::SHIFT_KEY);
        let i = read_input(&mut m, &t, 1_000, h, p, true);
        assert_eq!(step_menu(&mut m, &t, 1_000, i, Can::Send, 3), None);
        assert!(m.open && m.step == Step::Club && m.hours == 3);
        let i = read_input(&mut m, &t, 1_100, 0, menu_bit::GIVE, true);
        step_menu(&mut m, &t, 1_100, i, Can::Send, 3);
        assert_eq!(m.club, 1);
        let i = read_input(&mut m, &t, 1_200, 0, menu_bit::TAKE, true);
        step_menu(&mut m, &t, 1_200, i, Can::Send, 3);
        let i = read_input(&mut m, &t, 1_250, 0, menu_bit::TAKE, true);
        step_menu(&mut m, &t, 1_250, i, Can::Send, 3);
        assert_eq!(m.club, 2, "wraps backwards");
        let i = read_input(&mut m, &t, 1_300, 0, menu_bit::GIVE_ALL, true);
        step_menu(&mut m, &t, 1_300, i, Can::Send, 3);
        assert_eq!(m.step, Step::Hours);
        let i = read_input(&mut m, &t, 1_400, 0, menu_bit::GIVE, true);
        step_menu(&mut m, &t, 1_400, i, Can::Send, 3);
        assert_eq!(m.hours, 4);
        let i = read_input(&mut m, &t, 1_500, 0, menu_bit::CLOSE, true);
        step_menu(&mut m, &t, 1_500, i, Can::Send, 3);
        assert_eq!(m.step, Step::Club, "B goes back a step");
        let i = read_input(&mut m, &t, 1_600, 0, menu_bit::GIVE_ALL, true);
        step_menu(&mut m, &t, 1_600, i, Can::Send, 3);
        let i = read_input(&mut m, &t, 1_700, 0, menu_bit::GIVE_ALL, true);
        assert_eq!(step_menu(&mut m, &t, 1_700, i, Can::Send, 3), Some(Order::Send { club: 2, hours: 4 }));
        assert!(!m.open);
    }

    #[test]
    fn hours_wrap_between_one_and_the_longest_shift() {
        let t = t();
        let mut m = Menu::new();
        let i = read_input(&mut m, &t, 0, 0, menu_bit::SHIFT_KEY, true);
        step_menu(&mut m, &t, 0, i, Can::Send, 3);
        m.step = Step::Hours;
        m.hours = 8;
        let i = read_input(&mut m, &t, 10, 0, menu_bit::GIVE, true);
        step_menu(&mut m, &t, 10, i, Can::Send, 3);
        assert_eq!(m.hours, 1);
        let i = read_input(&mut m, &t, 20, 0, menu_bit::TAKE, true);
        step_menu(&mut m, &t, 20, i, Can::Send, 3);
        assert_eq!(m.hours, 8);
    }

    #[test]
    fn while_she_works_the_panel_shows_her_shift_and_calls_her_back() {
        let t = t();
        let mut m = Menu::new();
        let i = read_input(&mut m, &t, 0, 0, menu_bit::SHIFT_KEY, true);
        step_menu(&mut m, &t, 0, i, Can::Status, 3);
        assert_eq!(m.step, Step::Status);
        let i = read_input(&mut m, &t, 10, 0, menu_bit::GIVE_ALL, true);
        assert_eq!(step_menu(&mut m, &t, 10, i, Can::Status, 3), Some(Order::CallBack));
    }

    #[test]
    fn the_panel_never_opens_when_it_may_not_and_closes_when_lucia_walks_off() {
        let t = t();
        let mut m = Menu::new();
        let i = read_input(&mut m, &t, 0, 0, menu_bit::SHIFT_KEY, false);
        step_menu(&mut m, &t, 0, i, Can::No, 3);
        assert!(!m.open);
        let i = read_input(&mut m, &t, 10, 0, menu_bit::SHIFT_KEY, true);
        step_menu(&mut m, &t, 10, i, Can::Send, 3);
        assert!(m.open);
        step_menu(&mut m, &t, 20, Input::default(), Can::No, 3);
        assert!(!m.open);
    }

    #[test]
    fn a_pad_tap_does_nothing_a_hold_opens() {
        assert_eq!(open_hold(0, 1_000, true, true, true, 500), (1_000, false));
        assert_eq!(open_hold(1_000, 1_200, false, false, true, 500), (0, false));
        assert_eq!(open_hold(1_000, 1_500, false, true, true, 500), (HOLD_FIRED, true));
        assert_eq!(open_hold(HOLD_FIRED, 1_600, false, true, true, 500), (HOLD_FIRED, false));
        assert_eq!(open_hold(0, 1_000, true, true, false, 500), (0, false), "blocked");
    }
}
