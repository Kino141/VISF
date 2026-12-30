//! `cash_menu.dll` / `libcash_menu.so` (Kino141 fork): the Cash Menu (Relationship menu), split
//! out of intimacy.
//!
//! With the other protagonist close by and the player on foot, holding `pad_cash_menu` (D-pad
//! Right) for "Hold to Open", or tapping `cash_menu` (Ctrl+F6), opens a bottom-centre panel with
//! both wallets and the relationship score. A tap of the pad button is left to the game. While open:
//! - `cash_give` / `pad_cash_give` (PageUp / RT): give a cash step; hold to keep giving.
//! - `cash_take` / `pad_cash_take` (PageDown / LT): take a step back; hold to keep taking.
//! - `cash_give_all` / `pad_cash_give_all` (Home / A): give the whole wallet.
//! - `cash_close` / `pad_cash_close` (Backspace / B), or a tap of the open button: close.
//!
//! Every button is a bind in `intimacy-keys.ini` (Mod Settings > Intimacy rows). The core reads
//! them (`visf_addon_menu_input_v1`) and, while the panel is open, keeps them from its other
//! hotkeys and from the game's own actions (`visf_addon_menu_capture_v1`). It opens only when the
//! open button is held alone (no LB / RB / LT / RT), with no scene, phone, story scene, modal,
//! dance, escort prompt or name box up (`visf_addon_menu_free_v1`); any of those closes it.
//!
//! Where the other protagonist's cash goes: their own game wallet when the game keeps one for
//! that ped (checked by reading the balance back), otherwise a purse kept for them in
//! `intimacy-purses.ini` (beside `intimacy-keys.ini`, the same file as before the split). A purse
//! is paid into that character's wallet the next time the player is that character.
//!
//! Runs on the core's script frame. Settings: Mod Settings > Cash Menu, `cash-menu.ini` beside
//! `mods.ini` (values carry over from `mods.ini`). Delete the library and nothing of it is left.

use std::collections::VecDeque;
use std::ffi::CString;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use addon_sdk::settings::{self, Kind, Row, Table};
use addon_sdk::world::{self, flag, menu_bit};
use addon_sdk::{core, now_ms};

// ---- Settings --------------------------------------------------------------------------------

const ENABLED: usize = 0;
const OPEN_HOLD_MS: usize = 1;
const STEP_USD: usize = 2;
const HOLD_DELAY_MS: usize = 3;
const REPEAT_MS: usize = 4;
const RADIUS_M: usize = 5;
const CLOSE_S: usize = 6;
const WALLET: usize = 7;

static TABLE: Table = Table {
    tab: "Cash Menu",
    file: "cash-menu.ini",
    section: "cash_menu",
    title: "Cash Menu (cash_menu.dll): Jason and Lucia give each other cash.",
    rows: &[
        Row {
            key: "enabled",
            mods_ini_key: "visf.cash_menu.enabled",
            label: "Relationship Cash Menu",
            help: "Jason and Lucia give each other cash (hold D-pad Right / Ctrl+F6 near each other). Buttons: Mod Settings > Intimacy, Cash Menu rows.",
            kind: Kind::Switch { default: true },
        },
        Row {
            key: "open_hold_ms",
            mods_ini_key: "visf.cash_menu.open_hold_ms",
            label: "Hold to Open",
            help: "Hold the pad open button this long to open the menu; a tap does nothing (the keyboard key opens on a tap).",
            kind: Kind::Slider { min: 200, max: 2_000, step: 50, suffix: " ms", default: 500 },
        },
        Row {
            key: "step_usd",
            mods_ini_key: "visf.cash_menu.step_usd",
            label: "Cash Step",
            help: "Give moves this much, Take takes it back.",
            kind: Kind::Slider { min: 10, max: 10_000, step: 10, suffix: " $", default: 100 },
        },
        Row {
            key: "hold_delay_ms",
            mods_ini_key: "visf.cash_menu.hold_delay_ms",
            label: "Hold Before Repeat",
            help: "Hold Give / Take this long before it repeats.",
            kind: Kind::Slider { min: 100, max: 3_000, step: 50, suffix: " ms", default: 400 },
        },
        Row {
            key: "repeat_ms",
            mods_ini_key: "visf.cash_menu.repeat_ms",
            label: "Repeat Every",
            help: "One step this often while held.",
            kind: Kind::Slider { min: 30, max: 2_000, step: 10, suffix: " ms", default: 110 },
        },
        Row {
            key: "radius_meters",
            mods_ini_key: "visf.cash_menu.radius_meters",
            label: "Cash Menu Radius",
            help: "The other protagonist must be this close.",
            kind: Kind::Slider { min: 2, max: 25, step: 1, suffix: " m", default: 6 },
        },
        Row {
            key: "close_seconds",
            mods_ini_key: "visf.cash_menu.close_seconds",
            label: "Close After",
            help: "The menu closes by itself after this long without input.",
            kind: Kind::Slider { min: 3, max: 600, step: 1, suffix: " s", default: 20 },
        },
        Row {
            key: "partner_wallet",
            mods_ini_key: "visf.cash_menu.partner_wallet",
            label: "Partner's Cash Goes To",
            help: "Auto = their game wallet when the game keeps one, else a purse. Purse = always the purse.",
            kind: Kind::Choice { words: &["Auto", "Purse"], default: 0 },
        },
    ],
};

struct Tuning {
    enabled: bool,
    open_hold_ms: u64,
    step_usd: u32,
    hold_delay_ms: u64,
    repeat_ms: u64,
    radius_m: f32,
    close_ms: u64,
    wallet_auto: bool,
}

fn tuning() -> Tuning {
    Tuning {
        enabled: settings::on(ENABLED),
        open_hold_ms: settings::get(OPEN_HOLD_MS).max(0) as u64,
        step_usd: settings::get(STEP_USD).max(1) as u32,
        hold_delay_ms: settings::get(HOLD_DELAY_MS).max(0) as u64,
        repeat_ms: settings::get(REPEAT_MS).max(1) as u64,
        radius_m: settings::get(RADIUS_M) as f32,
        close_ms: settings::get(CLOSE_S).max(1) as u64 * 1_000,
        wallet_auto: settings::get(WALLET) == 0,
    }
}

// ---- Who -------------------------------------------------------------------------------------

/// Which protagonist a purse belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Jason,
    Lucia,
}

impl Who {
    fn of_ped(ped: usize) -> Self {
        if world::ped_flags(ped) & flag::JASON != 0 { Self::Jason } else { Self::Lucia }
    }

    /// The story name; the core's toast shows the chosen one.
    fn name(self) -> &'static str {
        match self {
            Self::Jason => "Jason",
            Self::Lucia => "Lucia",
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Jason => Self::Lucia,
            Self::Lucia => Self::Jason,
        }
    }

    fn purse(self) -> &'static AtomicI64 {
        match self {
            Self::Jason => &PURSE_JASON,
            Self::Lucia => &PURSE_LUCIA,
        }
    }
}

// ---- Menu state ------------------------------------------------------------------------------

/// One frame of menu input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct MenuInput {
    /// Open / close this frame.
    toggle: bool,
    give_held: bool,
    take_held: bool,
    give_all: bool,
    close: bool,
}

impl MenuInput {
    fn any(&self) -> bool {
        self.toggle || self.give_held || self.take_held || self.give_all || self.close
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Give(u32),
    Take(u32),
    GiveAll,
}

/// Hold-to-repeat timing for Give / Take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Repeat {
    /// When the button went down (0 = up).
    since_ms: u64,
    /// When it next fires while held.
    next_ms: u64,
}

impl Repeat {
    /// `true` when a step should fire this frame: on the press, then after `delay_ms`, then every
    /// `every_ms` while held.
    fn step(&mut self, held: bool, now: u64, delay_ms: u64, every_ms: u64) -> bool {
        if !held {
            *self = Self::default();
            return false;
        }
        if self.since_ms == 0 {
            self.since_ms = now.max(1);
            self.next_ms = now.saturating_add(delay_ms);
            return true;
        }
        if now >= self.next_ms {
            self.next_ms = now.saturating_add(every_ms.max(1));
            return true;
        }
        false
    }
}

struct Menu {
    open: bool,
    partner: usize,
    last_input_ms: u64,
    give: Repeat,
    take: Repeat,
    ops: VecDeque<Op>,
    /// When the pad open button went down while shut (0 = not held, [`HOLD_FIRED`] = opened,
    /// waiting for release).
    open_hold_since: u64,
    next_purse_check_ms: u64,
    last_display_ms: u64,
    /// The panel must be redrawn (or cleared) this frame.
    display_dirty: bool,
    /// The panel text is on screen (so closing clears it, and only then).
    display_shown: bool,
}

static MENU: Mutex<Menu> = Mutex::new(Menu {
    open: false,
    partner: 0,
    last_input_ms: 0,
    give: Repeat { since_ms: 0, next_ms: 0 },
    take: Repeat { since_ms: 0, next_ms: 0 },
    ops: VecDeque::new(),
    open_hold_since: 0,
    next_purse_check_ms: 0,
    last_display_ms: 0,
    display_dirty: false,
    display_shown: false,
});

const HOLD_FIRED: u64 = u64::MAX;
const PURSE_CHECK_EVERY_MS: u64 = 3_000;
/// The panel is redrawn this often while open (the game hides objective text after its timer).
const DISPLAY_REFRESH_MS: u64 = 2_500;
const DISPLAY_SHOW_MS: u32 = 4_000;
/// Most queued wallet operations (a held trigger never piles up more than this).
const MAX_OPS: usize = 8;

/// The partner's game wallet failed a read-back this session: use their purse instead.
static REAL_WALLET_BROKEN: AtomicBool = AtomicBool::new(false);
static WORLD_OK: AtomicBool = AtomicBool::new(false);

/// Runs the menu for one frame. `partner` = the other protagonist within reach (or `None`);
/// `allowed` = nothing else owns the screen or the buttons now. Returns whether it is open.
fn step(m: &mut Menu, t: &Tuning, now: u64, input: MenuInput, partner: Option<usize>, allowed: bool) -> bool {
    if !m.open {
        if input.toggle
            && allowed
            && t.enabled
            && let Some(p) = partner
        {
            m.open = true;
            m.partner = p;
            m.last_input_ms = now;
            m.give = Repeat::default();
            m.take = Repeat::default();
            m.ops.clear();
            m.display_dirty = true;
            core::log(&format!("opened (partner {p:#x})"));
        }
        return m.open;
    }
    let timed_out = now.saturating_sub(m.last_input_ms) >= t.close_ms;
    let reason = if !t.enabled {
        Some("disabled")
    } else if !allowed {
        Some("blocked")
    } else if partner != Some(m.partner) {
        Some("partner gone")
    } else if input.close || input.toggle {
        Some("closed")
    } else if timed_out {
        Some("timed out")
    } else {
        None
    };
    if let Some(why) = reason {
        close(m, why);
        return false;
    }
    if input.any() {
        m.last_input_ms = now;
    }
    if m.give.step(input.give_held && !input.take_held, now, t.hold_delay_ms, t.repeat_ms) {
        push_op(m, Op::Give(t.step_usd));
    }
    if m.take.step(input.take_held && !input.give_held, now, t.hold_delay_ms, t.repeat_ms) {
        push_op(m, Op::Take(t.step_usd));
    }
    if input.give_all {
        push_op(m, Op::GiveAll);
    }
    true
}

fn push_op(m: &mut Menu, op: Op) {
    if m.ops.len() < MAX_OPS {
        m.ops.push_back(op);
    }
}

fn close(m: &mut Menu, why: &str) {
    m.open = false;
    m.ops.clear();
    m.give = Repeat::default();
    m.take = Repeat::default();
    m.display_dirty = true;
    core::log(&format!("closed ({why})"));
}

/// Hold-to-open for the pad button while the menu is shut. `since` = `Menu::open_hold_since`;
/// `pressed` = the button went down alone; `held` = it is still down alone. Returns the new
/// `since` and whether the menu should open now. A press made while blocked (phone, story
/// scene, ...) never counts, and a hold that fired must be let go first.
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

/// This frame's [`MenuInput`] from the core's `(held, pressed)` bits.
fn read_input(m: &mut Menu, t: &Tuning, now: u64, held: u32, pressed: u32, allowed: bool) -> MenuInput {
    let pad_held = held & menu_bit::OPEN_PAD != 0;
    let pad_pressed = pressed & menu_bit::OPEN_PAD != 0;
    let pad_toggle = if m.open {
        // Closing is a tap; the hold that opened it is still down, so it needs a new press.
        pad_pressed
    } else {
        let (next, fire) = open_hold(m.open_hold_since, now, pad_pressed, pad_held, allowed, t.open_hold_ms);
        m.open_hold_since = next;
        fire
    };
    if m.open && !pad_held {
        m.open_hold_since = 0;
    }
    let both = held | pressed;
    MenuInput {
        toggle: pad_toggle || pressed & menu_bit::OPEN_KEY != 0,
        give_held: m.open && both & menu_bit::GIVE != 0,
        take_held: m.open && both & menu_bit::TAKE != 0,
        give_all: m.open && pressed & menu_bit::GIVE_ALL != 0,
        close: m.open && pressed & menu_bit::CLOSE != 0,
    }
}

// ---- Wallets ---------------------------------------------------------------------------------

/// Where the partner's cash is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wallet {
    /// Their own game inventory.
    Real(usize),
    /// Their purse.
    Purse(Who),
}

fn partner_wallet(t: &Tuning, partner: usize) -> Wallet {
    if t.wallet_auto
        && !REAL_WALLET_BROKEN.load(Ordering::Relaxed)
        && let Some(inv) = world::ped_wallet(partner)
    {
        return Wallet::Real(inv);
    }
    Wallet::Purse(Who::of_ped(partner))
}

fn wallet_balance(w: Wallet) -> i64 {
    match w {
        Wallet::Real(inv) => world::wallet_cash(inv).unwrap_or(0),
        Wallet::Purse(who) => who.purse().load(Ordering::Relaxed).max(0),
    }
}

fn player_cash() -> i64 {
    world::player_cash().unwrap_or(0)
}

fn run_op(op: Op, me: Who, them: Who, wallet: Wallet) {
    let mine = player_cash();
    match op {
        Op::Give(_) | Op::GiveAll => {
            let want = match op {
                Op::Give(usd) => usd,
                _ => mine.clamp(0, i64::from(u32::MAX)) as u32,
            };
            let amount = give_amount(want, mine);
            if amount == 0 {
                toast("RELATIONSHIP", "Your wallet is empty");
                return;
            }
            let Some(taken) = world::player_cash_take(amount) else {
                core::log(&format!("could not take ${amount} from the player's wallet"));
                return;
            };
            let paid = taken.clamp(0, i64::from(u32::MAX)) as u32;
            if paid == 0 {
                return;
            }
            credit_partner(them, wallet, paid);
            core::log(&format!("{me:?} gave {them:?} ${paid} ({wallet:?})"));
            if op == Op::GiveAll {
                toast("RELATIONSHIP", &format!("Gave {} ${paid}", them.name()));
            }
        }
        Op::Take(usd) => {
            let amount = give_amount(usd, wallet_balance(wallet));
            if amount == 0 {
                toast("RELATIONSHIP", &format!("{} has no cash to give you", them.name()));
                return;
            }
            let taken = match wallet {
                Wallet::Real(inv) => match world::wallet_change(inv, -i64::from(amount)) {
                    Some((before, after)) if before - after > 0 => (before - after) as u32,
                    other => {
                        core::log(&format!(
                            "{them:?}'s game wallet did not go down (read back {other:?}); using the purse from now on"
                        ));
                        REAL_WALLET_BROKEN.store(true, Ordering::Relaxed);
                        return;
                    }
                },
                Wallet::Purse(who) => {
                    let left = who.purse().load(Ordering::Relaxed).saturating_sub(i64::from(amount)).max(0);
                    who.purse().store(left, Ordering::Relaxed);
                    save_purses();
                    amount
                }
            };
            if !world::player_cash_add(taken) {
                // Put it back where it came from.
                core::log(&format!("could not add ${taken} to the player's wallet; returning it"));
                credit_partner(them, wallet, taken);
                return;
            }
            core::log(&format!("{me:?} took ${taken} from {them:?} ({wallet:?})"));
        }
    }
}

/// Puts `usd` in the partner's wallet; when their game wallet does not read back the raise, the
/// money goes to their purse instead (nothing is lost) and the purse is used from then on.
fn credit_partner(them: Who, wallet: Wallet, usd: u32) {
    if let Wallet::Real(inv) = wallet {
        match world::wallet_change(inv, i64::from(usd)) {
            Some((before, after)) if after - before >= i64::from(usd) => return,
            other => {
                core::log(&format!(
                    "{them:?}'s game wallet did not go up by ${usd} (read back {other:?}); using the purse from now on"
                ));
                REAL_WALLET_BROKEN.store(true, Ordering::Relaxed);
            }
        }
    }
    let p = them.purse();
    p.store(p.load(Ordering::Relaxed).saturating_add(i64::from(usd)), Ordering::Relaxed);
    save_purses();
}

/// Pays the player character's own purse (cash the other one gave them while they were not
/// being played) into their wallet.
fn pay_out_own_purse(me: Who) {
    let owed = me.purse().load(Ordering::Relaxed);
    if owed <= 0 {
        return;
    }
    let usd = owed.min(i64::from(u32::MAX)) as u32;
    if world::player_cash_add(usd) {
        me.purse().store(owed - i64::from(usd), Ordering::Relaxed);
        save_purses();
        toast("PURSE", &format!("+${usd} from {}", me.other().name()));
        core::log(&format!("paid {me:?}'s purse into the wallet (+${usd})"));
    }
}

fn toast(title: &str, body: &str) {
    world::toast(title, body, 3.0);
}

/// Dollars to move: `want`, but never more than `available` (0 when either is 0 or less).
fn give_amount(want: u32, available: i64) -> u32 {
    if want == 0 || available <= 0 { 0 } else { i64::from(want).min(available) as u32 }
}

/// `1234567` -> `1,234,567`.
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

/// The labels shown for Give, Take, Give All, Close.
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

/// The bottom-centre panel.
#[allow(clippy::too_many_arguments)]
fn panel_text(me: &str, mine: i64, them: &str, theirs: i64, purse: bool, rel: Option<i32>, step_usd: u32, l: &Labels) -> String {
    let theirs_label = if purse { format!("{them}'s purse") } else { them.to_owned() };
    let rel = rel.map_or(String::new(), |r| format!("   Relationship {r}"));
    let step = dollars(i64::from(step_usd));
    format!(
        "{me} {}   |   {theirs_label} {}{rel}   |   [{}] Give {step}   [{}] Take {step}   [{}] Give All   [{}] Close",
        dollars(mine),
        dollars(theirs),
        l.0[0],
        l.0[1],
        l.0[2],
        l.0[3],
    )
}

// ---- Purses (`intimacy-purses.ini`) ----------------------------------------------------------

static PURSE_JASON: AtomicI64 = AtomicI64::new(0);
static PURSE_LUCIA: AtomicI64 = AtomicI64::new(0);
static PURSES_LOADED: AtomicBool = AtomicBool::new(false);

fn purses_path() -> Option<PathBuf> {
    Some(world::keys_dir()?.join("intimacy-purses.ini"))
}

/// Reads `intimacy-purses.ini` once (missing file = both purses empty).
fn ensure_purses_loaded() {
    if PURSES_LOADED.swap(true, Ordering::AcqRel) {
        return;
    }
    let Some(path) = purses_path() else { return };
    let text = fs::read_to_string(&path).unwrap_or_default();
    let (j, l) = parse_purses(&text);
    PURSE_JASON.store(j, Ordering::Relaxed);
    PURSE_LUCIA.store(l, Ordering::Relaxed);
    core::log(&format!("purses Jason ${j}, Lucia ${l} ({})", path.display()));
}

fn parse_purses(text: &str) -> (i64, i64) {
    let (mut j, mut l) = (0, 0);
    for line in text.lines() {
        let line = line.split([';', '#']).next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim().parse::<i64>().unwrap_or(0).max(0);
        match k.trim().to_ascii_lowercase().as_str() {
            "jason" => j = v,
            "lucia" => l = v,
            _ => {}
        }
    }
    (j, l)
}

fn purses_text(jason: i64, lucia: i64) -> String {
    format!(
        "; VISF Cash Menu purses: cash given to the character you were not playing, paid into their wallet\r\n\
         ; the next time you play them (cash_menu.dll). Dollars.\r\n\
         jason = {jason}\r\n\
         lucia = {lucia}\r\n"
    )
}

fn save_purses() {
    let Some(path) = purses_path() else { return };
    let text = purses_text(PURSE_JASON.load(Ordering::Relaxed), PURSE_LUCIA.load(Ordering::Relaxed));
    if let Err(e) = fs::write(&path, text) {
        core::log(&format!("could not write {}: {e}", path.display()));
    }
}

// ---- Script frame ----------------------------------------------------------------------------

extern "C" fn frame() {
    if !WORLD_OK.load(Ordering::Relaxed) {
        return;
    }
    let now = now_ms();
    let t = tuning();
    let (held, pressed) = world::menu_input();
    let allowed = world::menu_free();
    let player = world::player();
    let partner = (player != 0)
        .then(world::partner_protag)
        .filter(|&p| p != 0)
        .filter(|&p| match (world::entity_pos(player), world::entity_pos(p)) {
            (Some(a), Some(b)) => a.dist(b) <= t.radius_m,
            _ => false,
        });

    let Ok(mut m) = MENU.lock() else { return };
    let input = read_input(&mut m, &t, now, held, pressed, allowed);
    let open = step(&mut m, &t, now, input, partner, allowed);
    world::menu_capture(open);
    if player == 0 {
        return;
    }

    ensure_purses_loaded();
    let me = Who::of_ped(player);
    if now >= m.next_purse_check_ms {
        m.next_purse_check_ms = now.saturating_add(PURSE_CHECK_EVERY_MS);
        pay_out_own_purse(me);
    }

    let ops: Vec<Op> = m.ops.drain(..).collect();
    if open {
        let wallet = partner_wallet(&t, m.partner);
        let them = Who::of_ped(m.partner);
        for op in ops {
            run_op(op, me, them, wallet);
            m.display_dirty = true;
        }
    }

    let dirty = std::mem::take(&mut m.display_dirty);
    if open {
        if dirty || now.saturating_sub(m.last_display_ms) >= DISPLAY_REFRESH_MS {
            let wallet = partner_wallet(&t, m.partner);
            let text = panel_text(
                me.name(),
                player_cash(),
                Who::of_ped(m.partner).name(),
                wallet_balance(wallet),
                matches!(wallet, Wallet::Purse(_)),
                world::relationship(),
                t.step_usd,
                &Labels::read(),
            );
            if let Ok(c) = CString::new(text)
                && world::objective_text(Some(&c), DISPLAY_SHOW_MS)
            {
                m.display_shown = true;
            }
            m.last_display_ms = now;
        }
    } else if std::mem::take(&mut m.display_shown) {
        world::objective_text(None, 0);
    }
}

fn init(_base: usize) {
    core::set_name("cash-menu");
    if !core::present() {
        return;
    }
    settings::install(&TABLE);
    if !world::available() || !world::cash_available() {
        core::log("this BBC Mods core lacks the visf_addon cash and menu services (update bbc_mods): the Cash Menu stays off");
        return;
    }
    WORLD_OK.store(true, Ordering::Relaxed);
    core::join_script_frame(frame);
    core::log(&format!("loaded v{} (Cash Menu)", env!("CARGO_PKG_VERSION")));
}

addon_sdk::addon_entry!("cash-menu", init);

#[cfg(test)]
mod tests {
    use super::*;

    fn t() -> Tuning {
        Tuning {
            enabled: true,
            open_hold_ms: 500,
            step_usd: 100,
            hold_delay_ms: 400,
            repeat_ms: 100,
            radius_m: 6.0,
            close_ms: 20_000,
            wallet_auto: true,
        }
    }

    fn menu() -> Menu {
        Menu {
            open: false,
            partner: 0,
            last_input_ms: 0,
            give: Repeat::default(),
            take: Repeat::default(),
            ops: VecDeque::new(),
            open_hold_since: 0,
            next_purse_check_ms: 0,
            last_display_ms: 0,
            display_dirty: false,
            display_shown: false,
        }
    }

    #[test]
    fn repeat_fires_on_press_then_after_delay_then_every_step() {
        let mut r = Repeat::default();
        assert!(r.step(true, 1_000, 400, 100), "press");
        assert!(!r.step(true, 1_200, 400, 100));
        assert!(r.step(true, 1_400, 400, 100), "after the hold delay");
        assert!(!r.step(true, 1_450, 400, 100));
        assert!(r.step(true, 1_500, 400, 100), "repeat");
        assert!(!r.step(false, 1_600, 400, 100), "release");
        assert!(r.step(true, 1_700, 400, 100), "next press fires at once");
    }

    #[test]
    fn give_amount_clamps_to_what_is_there() {
        assert_eq!(give_amount(100, 1_000), 100);
        assert_eq!(give_amount(100, 40), 40);
        assert_eq!(give_amount(100, 0), 0);
        assert_eq!(give_amount(100, -5), 0);
        assert_eq!(give_amount(0, 500), 0);
    }

    #[test]
    fn dollars_groups_thousands() {
        assert_eq!(dollars(0), "$0");
        assert_eq!(dollars(999), "$999");
        assert_eq!(dollars(1_000), "$1,000");
        assert_eq!(dollars(1_234_567), "$1,234,567");
        assert_eq!(dollars(-2_500), "-$2,500");
    }

    #[test]
    fn panel_names_the_purse_and_the_bound_buttons() {
        let l = Labels(["RT / PageUp".into(), "LT".into(), "A".into(), "B".into()]);
        let t = panel_text("Jason", 1_250, "Lucia", 300, true, Some(45), 100, &l);
        assert!(t.starts_with("Jason $1,250   |   Lucia's purse $300   Relationship 45   |   [RT / PageUp]"));
        assert!(t.ends_with("[RT / PageUp] Give $100   [LT] Take $100   [A] Give All   [B] Close"));
        let t = panel_text("Lucia", 0, "Jason", 50, false, None, 25, &l);
        assert!(t.starts_with("Lucia $0   |   Jason $50   |   [RT / PageUp] Give $25"));
    }

    #[test]
    fn purses_round_trip_and_ignore_junk() {
        assert_eq!(parse_purses(&purses_text(120, 0)), (120, 0));
        assert_eq!(parse_purses("jason = -5\nlucia = abc\nother = 9\n"), (0, 0));
        assert_eq!(parse_purses("; c\nLUCIA = 75 ; note\n"), (0, 75));
    }

    #[test]
    fn tap_does_nothing_hold_opens_once() {
        let (s, f) = open_hold(0, 1_000, true, true, true, 500);
        assert!(!f);
        assert_eq!(open_hold(s, 1_200, false, false, true, 500), (0, false));
        let (s, _) = open_hold(0, 2_000, true, true, true, 500);
        assert_eq!(open_hold(s, 2_499, false, true, true, 500), (s, false));
        let (s, f) = open_hold(s, 2_500, false, true, true, 500);
        assert!(f && s == HOLD_FIRED);
        assert_eq!(open_hold(s, 3_500, false, true, true, 500), (HOLD_FIRED, false));
        assert_eq!(open_hold(s, 3_600, false, false, true, 500), (0, false));
    }

    #[test]
    fn blocked_press_or_hold_never_opens() {
        assert_eq!(open_hold(0, 1_000, true, true, false, 500), (0, false));
        let (s, _) = open_hold(0, 1_000, true, true, true, 500);
        assert_eq!(open_hold(s, 1_600, false, true, false, 500), (0, false));
        assert_eq!(open_hold(0, 2_000, false, true, true, 500), (0, false));
    }

    #[test]
    fn key_tap_opens_then_close_bind_closes() {
        let t = t();
        let mut m = menu();
        let i = read_input(&mut m, &t, 1_000, 0, menu_bit::OPEN_KEY, true);
        assert!(step(&mut m, &t, 1_000, i, Some(7), true), "opens with the partner close");
        let i = read_input(&mut m, &t, 1_100, menu_bit::GIVE, menu_bit::GIVE, true);
        assert!(step(&mut m, &t, 1_100, i, Some(7), true));
        assert_eq!(m.ops.drain(..).collect::<Vec<_>>(), vec![Op::Give(100)]);
        let i = read_input(&mut m, &t, 1_200, 0, menu_bit::CLOSE, true);
        assert!(!step(&mut m, &t, 1_200, i, Some(7), true), "closed");
    }

    #[test]
    fn pad_hold_opens_and_the_opening_hold_does_not_close_it() {
        let t = t();
        let mut m = menu();
        let p = menu_bit::OPEN_PAD;
        let i = read_input(&mut m, &t, 1_000, p, p, true);
        assert!(!step(&mut m, &t, 1_000, i, Some(7), true), "a press alone does not open");
        let i = read_input(&mut m, &t, 1_500, p, 0, true);
        assert!(step(&mut m, &t, 1_500, i, Some(7), true), "the hold opens it");
        let i = read_input(&mut m, &t, 1_700, p, 0, true);
        assert!(step(&mut m, &t, 1_700, i, Some(7), true), "still held: stays open");
        let i = read_input(&mut m, &t, 1_800, 0, 0, true);
        assert!(step(&mut m, &t, 1_800, i, Some(7), true), "let go: stays open");
        let i = read_input(&mut m, &t, 1_900, p, p, true);
        assert!(!step(&mut m, &t, 1_900, i, Some(7), true), "a new tap closes it");
    }

    #[test]
    fn closes_when_blocked_or_the_partner_walks_off() {
        let t = t();
        let mut m = menu();
        let i = read_input(&mut m, &t, 1_000, 0, menu_bit::OPEN_KEY, true);
        assert!(step(&mut m, &t, 1_000, i, Some(7), true));
        assert!(!step(&mut m, &t, 1_100, MenuInput::default(), Some(7), false), "blocked");
        let i = read_input(&mut m, &t, 2_000, 0, menu_bit::OPEN_KEY, true);
        assert!(step(&mut m, &t, 2_000, i, Some(7), true));
        assert!(!step(&mut m, &t, 2_100, MenuInput::default(), None, true), "partner gone");
    }
}
