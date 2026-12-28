//! Relationship menu: Jason and Lucia give each other cash (additions #18).
//!
//! With the other protagonist close by and the player on foot, holding D-pad Right for
//! `[cash_menu] open_hold_ms` (KB: a Ctrl+F6 tap) opens a bottom-center panel with both wallets and
//! the relationship score. A D-pad Right tap is left to the game (phone, menus, interactions):
//! - RT (KB PageUp): give `[cash_menu] step_usd`; hold to keep giving.
//! - LT (KB PageDown): take `step_usd` back; hold to keep taking.
//! - A (KB Home): give the whole wallet.
//! - B (KB Backspace) or a D-pad Right tap: close.
//!
//! It opens only when D-pad Right is held alone (no LB / RB / LT / RT held, so the game's own
//! lock-on interactions such as giving a weapon or food keep their buttons), out of a scene, with
//! no phone, story mission / scripted scene (`ambient::story_running`), modal, pole dance, lap dance
//! or escort prompt up; any of those starting closes it. While it is open the game's aim / attack /
//! sprint / jump / reload inputs on those buttons are switched off for the frame
//! (`mandy_sink::hook_control_update`).
//!
//! Where the other protagonist's cash goes: their own game wallet when the game keeps one for
//! that ped (`rva::own_cash_inventory_locked`, checked by reading the balance back), otherwise a
//! purse VISF keeps for them in `intimacy-purses.ini`. A purse is paid into that character's real
//! wallet the next time the player is that character.
//!
//! Input runs on the game's input pass ([`step`]); every wallet read and write runs on the script
//! thread under `RVA_NATIVES_LOCK` ([`pump_script_thread_locked`], from `undress::hook_unlock`).

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};

use crate::extra_switches;

/// Which protagonist a purse belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Jason,
    Lucia,
}

impl Who {
    fn of_ped(ped: usize) -> Self {
        if crate::rva::is_jason_ped(ped) { Self::Jason } else { Self::Lucia }
    }

    /// The story name; `request_toast` (`lang::tr`) shows the chosen one.
    fn name(self) -> &'static str {
        match self {
            Self::Jason => "Jason",
            Self::Lucia => "Lucia",
        }
    }

    fn purse(self) -> &'static AtomicI64 {
        match self {
            Self::Jason => &PURSE_JASON,
            Self::Lucia => &PURSE_LUCIA,
        }
    }
}

/// One frame of menu input, read by `lib.rs` from the pad and the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuInput {
    /// Open / close this frame: the pad button held for `open_hold_ms` (open), tapped (close), or
    /// the keyboard hotkey pressed (`pad_cash_menu` / `cash_menu`).
    pub toggle: bool,
    /// RT / PageUp is held.
    pub give_held: bool,
    /// LT / PageDown is held.
    pub take_held: bool,
    /// A / Home went down this frame.
    pub give_all: bool,
    /// B / Backspace went down this frame.
    pub close: bool,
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

/// Hold-to-repeat timing for RT / LT.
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
}

static MENU: Mutex<Menu> = Mutex::new(Menu {
    open: false,
    partner: 0,
    last_input_ms: 0,
    give: Repeat { since_ms: 0, next_ms: 0 },
    take: Repeat { since_ms: 0, next_ms: 0 },
    ops: VecDeque::new(),
});

/// Lock-free copy of `Menu::open` (control-lock hook, script-thread work check).
static OPEN: AtomicBool = AtomicBool::new(false);
/// The panel text must be redrawn (or cleared) on the next script tick.
static DISPLAY_DIRTY: AtomicBool = AtomicBool::new(false);
/// Script-thread work queued from [`step`].
static HAS_WORK: AtomicBool = AtomicBool::new(false);
/// When the pad open button went down while the menu was shut (0 = not held,
/// [`HOLD_FIRED`] = already opened, waiting for release).
static OPEN_HOLD_SINCE: AtomicU64 = AtomicU64::new(0);
const HOLD_FIRED: u64 = u64::MAX;
/// Next time the script thread checks for a purse waiting for the player character.
static NEXT_PURSE_CHECK_MS: AtomicU64 = AtomicU64::new(0);
const PURSE_CHECK_EVERY_MS: u64 = 3_000;
/// The panel is redrawn this often while open (the game hides objective text after its timer).
const DISPLAY_REFRESH_MS: u64 = 2_500;
const DISPLAY_SHOW_MS: u32 = 4_000;
/// Most queued wallet operations (a held trigger never piles up more than this).
const MAX_OPS: usize = 8;

/// The menu is open (the control hook switches the game's actions on its buttons off).
pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

/// Runs the menu for one input frame. `partner` = the other protagonist within reach (or `None`);
/// `allowed` = nothing else owns the screen or the buttons now (no scene, pause, modal, dance or
/// escort prompt; player on foot). Returns `true` while the menu is open: the caller then skips
/// its other free-roam hotkeys this frame so A / B / RT / LT reach only the menu.
pub fn step(now: u64, input: MenuInput, partner: Option<usize>, allowed: bool) -> bool {
    let t = extra_switches::get();
    let Ok(mut m) = MENU.lock() else { return false };
    if !m.open {
        if input.toggle && allowed && t.cash_menu {
            if let Some(p) = partner {
                m.open = true;
                m.partner = p;
                m.last_input_ms = now;
                m.give = Repeat::default();
                m.take = Repeat::default();
                m.ops.clear();
                OPEN.store(true, Ordering::Release);
                DISPLAY_DIRTY.store(true, Ordering::Release);
                HAS_WORK.store(true, Ordering::Release);
                tracing::info!("intimacy[cash_menu]: opened (partner {p:#x})");
                return true;
            }
        }
        return false;
    }
    let timed_out = now.saturating_sub(m.last_input_ms) >= t.cash_close_secs.saturating_mul(1_000);
    let reason = if !t.cash_menu {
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
        close_locked(&mut m, why);
        // Swallow the closing press itself.
        return input.close || input.toggle;
    }
    if input.any() {
        m.last_input_ms = now;
    }
    let step_usd = t.cash_step_usd;
    if m.give.step(input.give_held && !input.take_held, now, t.cash_hold_delay_ms, t.cash_repeat_ms) {
        push_op(&mut m, Op::Give(step_usd));
    }
    if m.take.step(input.take_held && !input.give_held, now, t.cash_hold_delay_ms, t.cash_repeat_ms) {
        push_op(&mut m, Op::Take(step_usd));
    }
    if input.give_all {
        push_op(&mut m, Op::GiveAll);
    }
    true
}

fn push_op(m: &mut Menu, op: Op) {
    if m.ops.len() < MAX_OPS {
        m.ops.push_back(op);
        HAS_WORK.store(true, Ordering::Release);
    }
}

fn close_locked(m: &mut Menu, why: &str) {
    m.open = false;
    m.ops.clear();
    m.give = Repeat::default();
    m.take = Repeat::default();
    OPEN.store(false, Ordering::Release);
    DISPLAY_DIRTY.store(true, Ordering::Release);
    HAS_WORK.store(true, Ordering::Release);
    tracing::info!("intimacy[cash_menu]: closed ({why})");
}

/// Closes the menu (a scene starting, the mod switching off).
pub fn close(why: &str) {
    if let Ok(mut m) = MENU.lock() {
        if m.open {
            close_locked(&mut m, why);
        }
    }
}

/// Script-thread work is pending (a transfer, a panel redraw, or a purse to pay out).
pub fn has_script_work() -> bool {
    if HAS_WORK.load(Ordering::Acquire) || DISPLAY_DIRTY.load(Ordering::Acquire) {
        return true;
    }
    if !purses_loaded() {
        // First tick: read the purse file so a purse left from an earlier session is paid out.
        return true;
    }
    let now = crate::now_ms();
    if is_open() && now.saturating_sub(LAST_DISPLAY_MS.load(Ordering::Relaxed)) >= DISPLAY_REFRESH_MS {
        return true;
    }
    (PURSE_JASON.load(Ordering::Relaxed) > 0 || PURSE_LUCIA.load(Ordering::Relaxed) > 0)
        && now >= NEXT_PURSE_CHECK_MS.load(Ordering::Relaxed)
}

static LAST_DISPLAY_MS: AtomicU64 = AtomicU64::new(0);
/// The panel text is on screen (so closing clears it, and only then).
static DISPLAY_SHOWN: AtomicBool = AtomicBool::new(false);
/// The partner's game wallet failed a read-back this session: use their purse instead.
static REAL_WALLET_BROKEN: AtomicBool = AtomicBool::new(false);

/// Where the partner's cash is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wallet {
    /// Their own game inventory.
    Real(usize),
    /// Their VISF purse.
    Purse(Who),
}

/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn partner_wallet_locked(partner: usize) -> Wallet {
    let who = Who::of_ped(partner);
    if extra_switches::get().cash_partner_wallet_auto && !REAL_WALLET_BROKEN.load(Ordering::Relaxed) {
        if let Some(inv) = unsafe { crate::rva::own_cash_inventory_locked(partner) } {
            return Wallet::Real(inv);
        }
    }
    Wallet::Purse(who)
}

/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn wallet_balance_locked(w: Wallet) -> i64 {
    match w {
        Wallet::Real(inv) => unsafe { crate::rva::inventory_cash_locked(inv) }.max(0),
        Wallet::Purse(who) => who.purse().load(Ordering::Relaxed).max(0),
    }
}

/// Pays the menu's queued transfers, pays out a purse waiting for the player character, and
/// draws or clears the panel.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK` (`undress::hook_unlock`).
pub unsafe fn pump_script_thread_locked(now_ms: u64) {
    HAS_WORK.store(false, Ordering::Release);
    ensure_purses_loaded();
    let Some(player) = crate::rva::local_player_ped() else { return };
    let me = Who::of_ped(player);

    if now_ms >= NEXT_PURSE_CHECK_MS.load(Ordering::Relaxed) {
        NEXT_PURSE_CHECK_MS.store(now_ms.saturating_add(PURSE_CHECK_EVERY_MS), Ordering::Relaxed);
        unsafe { pay_out_own_purse_locked(me) };
    }

    let (open, partner, ops) = match MENU.lock() {
        Ok(mut m) => (m.open, m.partner, m.ops.drain(..).collect::<Vec<_>>()),
        Err(_) => return,
    };
    if open && crate::bootycall::live_partner_protag_ped() == Some(partner) {
        let wallet = unsafe { partner_wallet_locked(partner) };
        let them = Who::of_ped(partner);
        for op in ops {
            unsafe { run_op_locked(op, me, them, wallet) };
            DISPLAY_DIRTY.store(true, Ordering::Release);
        }
    }

    let dirty = DISPLAY_DIRTY.swap(false, Ordering::AcqRel);
    if open {
        let stale = now_ms.saturating_sub(LAST_DISPLAY_MS.load(Ordering::Relaxed)) >= DISPLAY_REFRESH_MS;
        if dirty || stale {
            let mine = unsafe { crate::rva::snapshot_player_cash_locked() }.map_or(0, |c| c.sp_96f2.max(0));
            let wallet = unsafe { partner_wallet_locked(partner) };
            let theirs = unsafe { wallet_balance_locked(wallet) };
            let rel = unsafe { crate::rva::relationship_score_locked() };
            let text = panel_text(
                &me.name(),
                mine,
                &Who::of_ped(partner).name(),
                theirs,
                matches!(wallet, Wallet::Purse(_)),
                rel,
                extra_switches::get().cash_step_usd,
            );
            if crate::rva::set_native_objective_text(&text, DISPLAY_SHOW_MS) {
                DISPLAY_SHOWN.store(true, Ordering::Release);
            }
            LAST_DISPLAY_MS.store(now_ms, Ordering::Relaxed);
        }
    } else if DISPLAY_SHOWN.swap(false, Ordering::AcqRel) {
        crate::rva::clear_native_objective_text();
    }
}

/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn run_op_locked(op: Op, me: Who, them: Who, wallet: Wallet) {
    let mine = unsafe { crate::rva::snapshot_player_cash_locked() }.map_or(0, |c| c.sp_96f2.max(0));
    match op {
        Op::Give(_) | Op::GiveAll => {
            let want = match op {
                Op::Give(usd) => usd,
                _ => mine.clamp(0, i64::from(u32::MAX)) as u32,
            };
            let amount = give_amount(want, mine);
            if amount == 0 {
                toast(me, "RELATIONSHIP", "Your wallet is empty");
                return;
            }
            let Some(r) = (unsafe { crate::rva::remove_player_cash_locked(amount) }) else {
                tracing::warn!("intimacy[cash_menu]: could not take ${amount} from the player's wallet");
                return;
            };
            let paid = r.deducted_usd.clamp(0, i64::from(u32::MAX)) as u32;
            if paid == 0 {
                return;
            }
            unsafe { credit_partner_locked(them, wallet, paid) };
            tracing::info!("intimacy[cash_menu]: {me:?} gave {them:?} ${paid} ({wallet:?})");
            if op == Op::GiveAll {
                toast(me, "RELATIONSHIP", &format!("Gave {} ${paid}", them.name()));
            }
        }
        Op::Take(usd) => {
            let theirs = unsafe { wallet_balance_locked(wallet) };
            let amount = give_amount(usd, theirs);
            if amount == 0 {
                toast(me, "RELATIONSHIP", &format!("{} has no cash to give you", them.name()));
                return;
            }
            let taken = match wallet {
                Wallet::Real(inv) => match unsafe { crate::rva::inventory_remove_cash_locked(inv, amount) } {
                    Some((before, after)) if before - after > 0 => (before - after) as u32,
                    other => {
                        tracing::warn!(
                            "intimacy[cash_menu]: {them:?}'s game wallet did not go down (read back {other:?}); using the purse from now on"
                        );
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
            if unsafe { crate::rva::add_player_cash_locked(taken) }.is_none() {
                // Put it back where it came from.
                tracing::warn!("intimacy[cash_menu]: could not add ${taken} to the player's wallet; returning it");
                unsafe { credit_partner_locked(them, wallet, taken) };
                return;
            }
            tracing::info!("intimacy[cash_menu]: {me:?} took ${taken} from {them:?} ({wallet:?})");
        }
    }
}

/// Puts `usd` in the partner's wallet; when their game wallet does not read back the raise, the
/// money goes to their purse instead (nothing is lost) and the purse is used from then on.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn credit_partner_locked(them: Who, wallet: Wallet, usd: u32) {
    if let Wallet::Real(inv) = wallet {
        match unsafe { crate::rva::inventory_add_cash_locked(inv, usd) } {
            Some((before, after)) if after - before >= i64::from(usd) => return,
            other => {
                tracing::warn!(
                    "intimacy[cash_menu]: {them:?}'s game wallet did not go up by ${usd} (read back {other:?}); using the purse from now on"
                );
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
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
unsafe fn pay_out_own_purse_locked(me: Who) {
    let owed = me.purse().load(Ordering::Relaxed);
    if owed <= 0 {
        return;
    }
    let usd = owed.min(i64::from(u32::MAX)) as u32;
    if unsafe { crate::rva::add_player_cash_locked(usd) }.is_some() {
        me.purse().store(owed - i64::from(usd), Ordering::Relaxed);
        save_purses();
        let from = match me {
            Who::Jason => Who::Lucia,
            Who::Lucia => Who::Jason,
        };
        toast(me, "PURSE", &format!("+${usd} from {}", from.name()));
        tracing::info!("intimacy[cash_menu]: paid {me:?}'s purse into the wallet (+${usd})");
    }
}

/// `me` is the player, whose name the toast pump puts in front (`undress/toast_names.rs`).
fn toast(_me: Who, title: &str, body: &str) {
    crate::undress::request_toast(title, body, 3.0);
}

/// Dollars to move: `want`, but never more than `available` (0 when either is 0 or less).
fn give_amount(want: u32, available: i64) -> u32 {
    if want == 0 || available <= 0 {
        0
    } else {
        i64::from(want).min(available) as u32
    }
}

/// `1234567` -> `1,234,567`.
fn dollars(v: i64) -> String {
    let digits = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if v < 0 { format!("-${out}") } else { format!("${out}") }
}

/// The bottom-center panel.
fn panel_text(me: &str, mine: i64, them: &str, theirs: i64, purse: bool, rel: Option<i32>, step_usd: u32) -> String {
    let theirs_label = if purse { format!("{them}'s purse") } else { them.to_owned() };
    let rel = rel.map_or(String::new(), |r| format!("   Relationship {r}"));
    format!(
        "{me} {}   |   {theirs_label} {}{rel}   |   [RT] Give {}   [LT] Take {}   [A] Give All   [B] Close",
        dollars(mine),
        dollars(theirs),
        dollars(i64::from(step_usd)),
        dollars(i64::from(step_usd)),
    )
}

// ---------------------------------------------------------------------------------------------
// Purses (`intimacy-purses.ini`)
// ---------------------------------------------------------------------------------------------

static PURSE_JASON: AtomicI64 = AtomicI64::new(0);
static PURSE_LUCIA: AtomicI64 = AtomicI64::new(0);
static PURSES_LOADED: AtomicBool = AtomicBool::new(false);

fn purses_loaded() -> bool {
    PURSES_LOADED.load(Ordering::Acquire)
}

fn purses_path() -> Option<PathBuf> {
    Some(crate::keybinds::ini_path()?.with_file_name("intimacy-purses.ini"))
}

/// Reads `intimacy-purses.ini` once (missing file = both purses empty).
pub fn ensure_purses_loaded() {
    if PURSES_LOADED.swap(true, Ordering::AcqRel) {
        return;
    }
    let Some(path) = purses_path() else { return };
    let Ok(text) = fs::read_to_string(&path) else { return };
    let (j, l) = parse_purses(&text);
    PURSE_JASON.store(j, Ordering::Relaxed);
    PURSE_LUCIA.store(l, Ordering::Relaxed);
    tracing::info!("intimacy[cash_menu]: purses Jason ${j}, Lucia ${l} ({})", path.display());
}

fn parse_purses(text: &str) -> (i64, i64) {
    let (mut j, mut l) = (0i64, 0i64);
    for raw in text.lines() {
        let line = raw.split([';', '#']).next().unwrap_or("").trim();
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
        "; VISF: cash Jason and Lucia gave each other through the Relationship menu (D-pad Right)\r\n\
         ; while the game kept no wallet for the one not being played. Each purse is paid into that\r\n\
         ; character's wallet the next time you play as them. Written by the DLL.\r\n\
         jason = {jason}\r\n\
         lucia = {lucia}\r\n"
    )
}

fn save_purses() {
    let Some(path) = purses_path() else { return };
    let text = purses_text(PURSE_JASON.load(Ordering::Relaxed), PURSE_LUCIA.load(Ordering::Relaxed));
    if let Err(e) = fs::write(&path, text) {
        tracing::warn!("intimacy[cash_menu]: could not write {}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn panel_names_the_purse_and_the_buttons() {
        let t = panel_text("Jason", 1_250, "Lucia", 300, true, Some(45), 100);
        assert!(t.starts_with("Jason $1,250   |   Lucia's purse $300   Relationship 45   |   [RT]"));
        assert!(t.ends_with("[RT] Give $100   [LT] Take $100   [A] Give All   [B] Close"));
        let t = panel_text("Lucia", 0, "Jason", 50, false, None, 25);
        assert!(t.starts_with("Lucia $0   |   Jason $50   |   [RT] Give $25"));
    }

    #[test]
    fn purses_round_trip_and_ignore_junk() {
        assert_eq!(parse_purses(&purses_text(120, 0)), (120, 0));
        assert_eq!(parse_purses("jason = -5\nlucia = abc\nother = 9\n"), (0, 0));
        assert_eq!(parse_purses("; c\nLUCIA = 75 ; note\n"), (0, 75));
    }
}

/// The Relationship menu's input for this frame (`lib.rs::tick_frame`, free roam). Holding D-pad
/// Right (or a Ctrl+F6 tap) opens it with Jason or Lucia close by; while it is open, RT / LT / A / B (PageUp /
/// PageDown / Home / Backspace) reach only the menu. Returns `true` when the menu used the frame.
#[allow(clippy::too_many_arguments)]
pub(crate) fn frame(
    now: u64,
    binds: &crate::keybinds::Bindings,
    pad: &crate::gamepad::PadState,
    keys: &crate::KeyLatch,
    foreground: bool,
    game_paused: bool,
    freeroam_mods: u32,
    freeroam_kb_mods: &crate::keybinds::KbModSet,
) -> bool {
    use crate::{gamepad, keybinds};
    let partner = crate::local_player_ped().and_then(|player| {
        let ppos = crate::entity_world_pos(player)?;
        let ped = crate::bootycall::live_partner_protag_ped()?;
        let pos = crate::entity_world_pos(ped)?;
        (ppos.dist(pos) <= extra_switches::get().cash_radius_m).then_some(ped)
    });
    let on_foot = crate::local_player_ped().is_some_and(|p| crate::rva::ped_current_vehicle(p).is_none());
    let allowed = foreground
        && !game_paused
        && !crate::native_ui::is_modal_open()
        && on_foot
        && crate::escort::is_pole_dancing().is_none()
        && !crate::strip_club::is_lap_dancing()
        && !crate::prompt::has_escort_prompts()
        && !crate::rva::is_cellphone_active()
        && !crate::ambient::story_running();
    // Only D-pad Right alone: with LB / RB / LT / RT held it belongs to other combos and to
    // the game's own lock-on interactions (give weapon, give food, ...).
    let open_exclude = freeroam_mods | gamepad::BTN_LB | gamepad::BTN_RB | gamepad::BTN_LT | gamepad::BTN_RT;
    let menu_open = is_open();
    let pb = binds.get_pad(keybinds::PadAction::CashMenu);
    let pad_toggle = if menu_open {
        // Closing is a tap; the hold that opened it is still down, so it needs a new press.
        pad.bind_pressed_ex(pb.modifier, pb.button, 0)
    } else {
        let others = open_exclude & !(pb.modifier | pb.button);
        let held = pad.held(pb.modifier | pb.button) && (pb.modifier != 0 || !pad.any_held(others));
        let since = OPEN_HOLD_SINCE.load(Ordering::Acquire);
        let (next, fire) = open_hold(
            since,
            now,
            pad.bind_pressed_ex(pb.modifier, pb.button, open_exclude),
            held,
            allowed,
            extra_switches::get().cash_open_hold_ms,
        );
        OPEN_HOLD_SINCE.store(next, Ordering::Release);
        fire
    };
    if menu_open && !pad.held(pb.modifier | pb.button) {
        OPEN_HOLD_SINCE.store(0, Ordering::Release);
    }
    let input = MenuInput {
        toggle: pad_toggle || keys.action_pressed_ex(binds, keybinds::Action::CashMenu, freeroam_kb_mods.as_slice()),
        give_held: menu_open && (pad.held(gamepad::BTN_RT) || keys.held(0x21)), // PageUp
        take_held: menu_open && (pad.held(gamepad::BTN_LT) || keys.held(0x22)), // PageDown
        give_all: menu_open && (pad.bind_pressed_ex(0, gamepad::BTN_A, 0) || keys.pressed(0x24)), // Home
        close: menu_open && (pad.bind_pressed_ex(0, gamepad::BTN_B, 0) || keys.pressed(0x08)), // Backspace
    };
    step(now, input, partner, allowed)
}

/// Hold-to-open for the pad button while the menu is shut. `since` = [`OPEN_HOLD_SINCE`];
/// `pressed` = the button went down alone this frame; `held` = it is still down alone. Returns
/// the new `since` and whether the menu should open this frame. A press made while blocked
/// (phone, story scene, ...) never counts, and a hold that fired must be let go first.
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

#[cfg(test)]
mod open_hold_tests {
    use super::{HOLD_FIRED, open_hold};

    #[test]
    fn tap_does_nothing_hold_opens_once() {
        // Tap: press, release before the hold time.
        let (s, f) = open_hold(0, 1_000, true, true, true, 500);
        assert!(!f);
        assert_eq!(open_hold(s, 1_200, false, false, true, 500), (0, false));
        // Hold: fires at 500 ms, then waits for release.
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
        // Still holding after the block clears: no new press, no open.
        assert_eq!(open_hold(0, 2_000, false, true, true, 500), (0, false));
    }
}
