//! An add-on DLL's phone app (Kino141 fork): a home screen tile that opens the game's own
//! classifieds screens (`app_news`: lists of rows, and an article page with a prompt), laid out
//! by the add-on through `visf_addon_app_*_v1` (`payload/src/addon_world.rs`). First user: Lucia
//! Shift (`lucia_shift.dll`).
//!
//! Built the way Siren is (`siren.rs`): one data model, bound once on the UI thread the first time
//! the tile is shown, with fixed list lengths. So the add-on declares its pages and their row
//! counts once ([`define`]) before the phone is first opened; texts, images, prompts, the tile's
//! visibility and the page the app opens on may change at any time.
//!
//! - A row either opens another page (its target) or its own article page ([`DETAIL`]). Back
//!   returns along the pages opened; from the first page it leaves the app.
//! - Every row pick is reported ([`event::PICKED`]); accepting an article page's prompt leaves the
//!   app and is reported ([`event::PROMPT`]). The add-on reads them with [`poll`].
//! - One add-on app at a time (the first [`define`] wins).
use super::*;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::OnceLock;

pub const MAX_PAGES: usize = 4;
pub const MAX_ROWS: usize = 40;
/// Row target: the row opens its own article page.
pub const DETAIL: u32 = u32::MAX;
const MEMBERS: usize = 1 + MAX_PAGES + MAX_ROWS;
const ROOT: u32 = 0xBBC8_2000;
const TILE: u32 = ROOT + 1;
const FEED: u32 = ROOT + 2;
const FIELD: u32 = ROOT + 0x100;
const UID: u32 = ROOT + 0x200;
const TITLE: u32 = ROOT + 0x300;
const SUBTITLE: u32 = ROOT + 0x400;
const BODY: u32 = ROOT + 0x500;
const APP_LABEL: u32 = ROOT + 0x700;
const CLOSED: u8 = u8::MAX;
const MAX_EVENTS: usize = 16;

/// What [`poll`] reports: `[kind, page, row]`.
pub mod event {
    /// A row was picked.
    pub const PICKED: u32 = 1;
    /// An article page's prompt was accepted (the app has left).
    pub const PROMPT: u32 = 2;
}

struct Config {
    app_id: u32,
    icon: u64,
    counts: [u8; MAX_PAGES],
    pages: usize,
    target: [u32; MAX_ROWS],
    image: [u64; MAX_ROWS],
    prompt: [String; MAX_ROWS],
    heading: [String; MAX_PAGES],
    crumb: [String; MAX_PAGES],
    events: VecDeque<[u32; 3]>,
    /// Pages opened before the one shown (Back returns along them).
    stack: Vec<u8>,
}

static CFG: Mutex<Config> = Mutex::new(Config {
    app_id: 0,
    icon: 0,
    counts: [0; MAX_PAGES],
    pages: 0,
    target: [DETAIL; MAX_ROWS],
    image: [0; MAX_ROWS],
    prompt: [const { String::new() }; MAX_ROWS],
    heading: [const { String::new() }; MAX_PAGES],
    crumb: [const { String::new() }; MAX_PAGES],
    events: VecDeque::new(),
    stack: Vec::new(),
});

static DEFINED: AtomicBool = AtomicBool::new(false);
static VISIBLE: AtomicBool = AtomicBool::new(false);
static HOME: AtomicU8 = AtomicU8::new(0);
static APP_ID: AtomicU32 = AtomicU32::new(0);
/// Each page's `(first row slot, rows)`, fixed when the data model is bound.
static RANGES: OnceLock<[(usize, usize); MAX_PAGES]> = OnceLock::new();

fn cfg() -> std::sync::MutexGuard<'static, Config> {
    CFG.lock().unwrap_or_else(|e| e.into_inner())
}

/// First row slot of each page and the total, for `counts` (pages past `pages` get no rows).
fn layout(counts: &[u8; MAX_PAGES], pages: usize) -> ([(usize, usize); MAX_PAGES], usize) {
    let mut out = [(0, 0); MAX_PAGES];
    let mut next = 0;
    for (p, slot) in out.iter_mut().enumerate().take(pages) {
        *slot = (next, counts[p] as usize);
        next += counts[p] as usize;
    }
    (out, next)
}

fn slot(page: usize, row: usize) -> Option<usize> {
    let c = cfg();
    if page >= c.pages || row >= c.counts[page] as usize {
        return None;
    }
    Some(layout(&c.counts, c.pages).0[page].0 + row)
}

// ---- Add-on side (any thread) ----------------------------------------------------------------

/// Declares the app: its tile id (unique, not 0), tile icon (a `ttdb_ui` tiled texture id), name
/// and the row count of each page (1..=4 pages, each 1.. rows, at most [`MAX_ROWS`] in all).
/// `false` = another app is defined, the phone was already set up, or the layout is invalid.
pub fn define(app_id: u32, icon: u64, name: &str, counts: &[u8]) -> bool {
    if counts.is_empty() || counts.len() > MAX_PAGES || counts.contains(&0) || app_id == 0 {
        return false;
    }
    if counts.iter().map(|&n| n as usize).sum::<usize>() > MAX_ROWS || RANGES.get().is_some() {
        return false;
    }
    if [FAPPAGES_APP_ID, crate::pester::PESTER_APP_ID].contains(&app_id) {
        return false;
    }
    let mut c = cfg();
    if DEFINED.load(Ordering::Acquire) && c.app_id != app_id {
        return false;
    }
    c.app_id = app_id;
    c.icon = icon;
    c.counts = [0; MAX_PAGES];
    c.counts[..counts.len()].copy_from_slice(counts);
    c.pages = counts.len();
    APP_ID.store(app_id, Ordering::Release);
    DEFINED.store(true, Ordering::Release);
    bbc_mods::pause_entries::set_dynamic_label(APP_LABEL, Some(name));
    tracing::info!("intimacy/addon_app: '{name}' defined ({counts:?} rows)");
    true
}

/// Page `page`'s heading (the banner over its list) and its back path text.
pub fn set_page(page: usize, heading: &str, crumb: &str) -> bool {
    let mut c = cfg();
    if page >= c.pages {
        return false;
    }
    c.heading[page] = heading.to_owned();
    c.crumb[page] = crumb.to_owned();
    if PAGE.load(Ordering::Acquire) == page as u8 {
        banner(&c, page);
    }
    true
}

/// Row `row` of page `page`: its texts (`body` is its article page's text), its article page's
/// prompt (empty = none), image and target (a page, or [`DETAIL`]).
#[allow(clippy::too_many_arguments)]
pub fn set_row(page: usize, row: usize, title: &str, sub: &str, body: &str, prompt: &str, image: u64, target: u32) -> bool {
    let Some(i) = slot(page, row) else { return false };
    {
        let mut c = cfg();
        if target != DETAIL && target as usize >= c.pages {
            return false;
        }
        c.target[i] = target;
        c.image[i] = image;
        if c.prompt[i] != prompt {
            c.prompt[i] = prompt.to_owned();
        }
    }
    let id = i as u32;
    bbc_mods::pause_entries::set_dynamic_label(TITLE + id, Some(title));
    bbc_mods::pause_entries::set_dynamic_label(SUBTITLE + id, Some(sub));
    bbc_mods::pause_entries::set_dynamic_label(BODY + id, Some(body));
    if RANGES.get().is_some() {
        // SAFETY: an aligned u64 the UI thread only reads.
        unsafe {
            let r = core::ptr::addr_of_mut!((*DATA.get()).rows[i].image_tiled_tex_id);
            if r.read() != image {
                r.write(image);
            }
        }
    }
    true
}

/// Shows the tile (`visible`) and sets the page the app opens on.
pub fn show(visible: bool, home: usize) {
    VISIBLE.store(visible && DEFINED.load(Ordering::Acquire), Ordering::Release);
    HOME.store(home.min(MAX_PAGES - 1) as u8, Ordering::Release);
}

/// The next event (`[kind, page, row]`, [`event`]).
pub fn poll() -> Option<[u32; 3]> {
    cfg().events.pop_front()
}

fn push(kind: u32, page: usize, row: usize) {
    let mut c = cfg();
    if c.events.len() >= MAX_EVENTS {
        c.events.pop_front();
    }
    c.events.push_back([kind, page as u32, row as u32]);
}

// ---- Data model (UI thread) -------------------------------------------------------------------

#[repr(C, align(8))]
struct Data {
    home: HomeTileData,
    feeds: [NewsAppData; MAX_PAGES],
    rows: [AdItemData; MAX_ROWS],
}
#[repr(C, packed)]
struct Blob {
    flags: u8,
    count: u16,
    offsets: [u16; MEMBERS],
    fields: [ParMemberStructData; MEMBERS],
}
const fn feed() -> NewsAppData {
    NewsAppData {
        enable_inputs: 1,
        _pad: [0; 3],
        back_prompt_text_label: TXT_FAPPAGES_BACK,
        details_header_text: 0,
        details_image_txn: 0,
        details_author_txn: 0,
        details_author_name: 0,
        details_body_text: 0,
        _pad2: 0,
        details_image_tiled_tex_id: 0,
        details_image_txd: 0,
        details_author_tiled_tex_id: 0,
        details_author_txd: 0,
        articles_list: DynamicListStorage { raw: [0; 0x138] },
    }
}
static DATA: SyncCell<Data> = SyncCell::new(Data {
    home: HomeTileData {
        cellphone_app_id: 0,
        is_app_enabled: 1,
        app_tiled_tex_id: 0,
        notification_visible: 0,
        trigger_pulse_anim: 0,
        _pad: [0; 6],
    },
    feeds: [const { feed() }; MAX_PAGES],
    rows: [AdItemData {
        unique_id: 0,
        header_text: 0,
        author_name: 0,
        _pad: 0,
        image_tiled_tex_id: 0,
        author_tiled_tex_id: 0,
    }; MAX_ROWS],
});
static BLOB: SyncCell<Blob> = SyncCell::new(Blob {
    flags: 0,
    count: MEMBERS as u16,
    offsets: [0; MEMBERS],
    fields: [ParMemberStructData::new_embedded(0); MEMBERS],
});
static PAR: SyncCell<ParStructureStaticData<MEMBERS>> = SyncCell::new(ParStructureStaticData {
    par_struct: 0,
    blob_ptr: 0,
    struct_name_hash: ROOT,
    struct_size: size_of::<Data>() as u32,
    flags: 0x0180,
    member_offsets: [0; MEMBERS],
});
static NODE: SyncCell<SharedPtr16> = SyncCell::new(SharedPtr16 { ptr: 0, ctrl: 0 });
static READY: OnceLock<bool> = OnceLock::new();

fn list_addr(page: usize) -> usize {
    unsafe { core::ptr::addr_of!((*DATA.get()).feeds[page].articles_list) as usize }
}
/// `(first row slot, rows)` of the list at `ptr`, when it is one of ours.
pub(super) fn list_range(ptr: usize) -> Option<(usize, usize)> {
    let ranges = RANGES.get()?;
    (0..MAX_PAGES).find(|&p| list_addr(p) == ptr).map(|p| ranges[p])
}
pub(super) fn row_path(first: usize, idx: usize) -> UiDataModelPathBuf {
    UiDataModelPathBuf::pair(ROOT, FIELD + (first + idx) as u32)
}

fn member(i: usize) -> (u32, usize) {
    match i {
        0 => (TILE, core::mem::offset_of!(Data, home)),
        1..=MAX_PAGES => (
            FEED + (i - 1) as u32,
            core::mem::offset_of!(Data, feeds) + (i - 1) * size_of::<NewsAppData>(),
        ),
        _ => (
            FIELD + (i - 1 - MAX_PAGES) as u32,
            core::mem::offset_of!(Data, rows) + (i - 1 - MAX_PAGES) * size_of::<AdItemData>(),
        ),
    }
}

/// Every page's range for binding: a page without rows gets a one-row list on slot 0 (never shown).
fn bound_ranges(counts: &[u8; MAX_PAGES], pages: usize) -> [(usize, usize); MAX_PAGES] {
    let (mut r, _) = layout(counts, pages);
    for x in r.iter_mut() {
        if x.1 == 0 {
            *x = (0, 1);
        }
    }
    r
}

// UI thread only, after the common phone structures have been registered.
unsafe fn register(b: usize, mgr: usize) -> bool {
    let (ranges, icon, app_id, images) = {
        let c = cfg();
        (bound_ranges(&c.counts, c.pages), c.icon, c.app_id, c.image)
    };
    if RANGES.set(ranges).is_err() {
        return false;
    }
    unsafe {
        let common = ROOT_BLOB.get();
        let home = core::ptr::read_unaligned(core::ptr::addr_of!((*common).m_home_tile.structure_ptr));
        let news = core::ptr::read_unaligned(core::ptr::addr_of!((*common).m_news.structure_ptr));
        let card = core::ptr::read_unaligned(core::ptr::addr_of!((*common).m_ad0.structure_ptr));
        if ![home, news, card].into_iter().all(|v| is_valid_ptr(v as usize)) {
            return false;
        }
        let data = &mut *DATA.get();
        data.home.cellphone_app_id = app_id;
        data.home.app_tiled_tex_id = icon;
        for f in data.feeds.iter_mut() {
            f.details_author_tiled_tex_id = icon;
        }
        for (i, r) in data.rows.iter_mut().enumerate() {
            let id = i as u32;
            *r = AdItemData {
                unique_id: UID + id,
                header_text: TITLE + id,
                author_name: SUBTITLE + id,
                _pad: 0,
                image_tiled_tex_id: images[i],
                author_tiled_tex_id: icon,
            };
        }
        for (p, (_, count)) in ranges.iter().enumerate() {
            if init_articles_dynamic_list(b, list_addr(p), *count as u32).is_none() {
                return false;
            }
        }
        let blob = BLOB.get();
        for i in 0..MEMBERS {
            let (field, offset) = member(i);
            let mut m = ParMemberStructData::new_embedded(field);
            m.structure_ptr = match i {
                0 => home,
                1..=MAX_PAGES => news,
                _ => card,
            };
            let off = core::mem::offset_of!(Blob, fields) + i * size_of::<ParMemberStructData>();
            core::ptr::addr_of_mut!((*blob).offsets).cast::<u16>().add(i).write_unaligned(off as u16);
            core::ptr::addr_of_mut!((*blob).fields).cast::<ParMemberStructData>().add(i).write_unaligned(m);
            core::ptr::addr_of_mut!((*PAR.get()).member_offsets).cast::<u32>().add(i).write_unaligned(offset as u32);
        }
        let Some(ps) = register_par_structure(b, PAR.get(), blob.cast(), b + RVA_PAR_ATTR_BINDING_RW) else {
            return false;
        };
        bind_and_register_node(b, mgr, ROOT, ps, DATA.get() as usize, NODE.get())
    }
}

// ---- Phone side (UI thread, and `tick` on the main frame) -------------------------------------

static TILE_VISIBLE: AtomicBool = AtomicBool::new(false);
static FOCUS: AtomicBool = AtomicBool::new(false);
static PAGE: AtomicU8 = AtomicU8::new(CLOSED);
static FOCUSED_ROW: AtomicU32 = AtomicU32::new(0);
/// The row slot + 1 whose article page is open (0 = a list).
static DETAIL_ROW: AtomicU32 = AtomicU32::new(0);
static MOUNTED: AtomicBool = AtomicBool::new(false);
static REOPEN: AtomicBool = AtomicBool::new(false);
static DEADLINE: AtomicU64 = AtomicU64::new(0);
static REFRESH: AtomicBool = AtomicBool::new(false);
static SELECTED: AtomicBool = AtomicBool::new(false);
static RETRY_AT: AtomicU64 = AtomicU64::new(0);

fn player_ok() -> bool {
    if !crate::phone::enabled() || !crate::is_enabled() || !VISIBLE.load(Ordering::Acquire) {
        return false;
    }
    local_player_ped().is_some_and(|ped| is_ped_live(ped) && !is_on_mission() && !crate::rva::is_ped_dead_or_dying(ped))
}

pub(crate) unsafe fn inject(b: usize, creator: usize, container: usize) {
    TILE_VISIBLE.store(false, Ordering::Release);
    clear_focus();
    if !DEFINED.load(Ordering::Acquire) || !player_ok() || !ensure_registered_ui_thread() {
        return;
    }
    let Some(mgr) = get_ui_datamodel_mgr(b) else { return };
    let Some(before) = (unsafe { rd::<u32>(container + 0x16C) }) else { return };
    if before >= 24 {
        tracing::warn!("intimacy/addon_app: no free home slot ({before})");
        return;
    }
    if !*READY.get_or_init(|| unsafe { register(b, mgr) }) {
        tracing::warn!("intimacy/addon_app: unable to bind the add-on app's data model");
        return;
    }
    unsafe { insert_tile(b, creator, container, before, ROOT, TILE) };
    let after = unsafe { rd::<u32>(container + 0x16C) };
    if after == Some(before + 1) {
        TILE_VISIBLE.store(true, Ordering::Release);
        tracing::info!("intimacy/addon_app: home tile added ({before} -> {})", before + 1);
    } else {
        tracing::warn!("intimacy/addon_app: tile insertion failed before={before} after={after:?}");
    }
}

fn clear_focus() {
    if FOCUS.swap(false, Ordering::AcqRel) && CUSTOM_BANNER_LABEL.load(Ordering::Acquire) == APP_LABEL {
        set_custom_home_banner(None);
    }
}

pub(crate) fn open() -> bool {
    PAGE.load(Ordering::Acquire) != CLOSED
}

pub(super) fn binding(prop: u32) -> Option<(u32, u32)> {
    let page = PAGE.load(Ordering::Acquire);
    if page == CLOSED || REOPEN.load(Ordering::Acquire) {
        return None;
    }
    let detail = DETAIL_ROW.load(Ordering::Acquire) != 0;
    if prop == if detail { HASH_DETAILS_BODY_TEXT } else { HASH_ITEM_SOURCE_ARTICLES_LIST }
        && !MOUNTED.swap(true, Ordering::AcqRel)
    {
        tracing::info!("intimacy/addon_app: bound page={page} detail={detail}");
    }
    Some((ROOT, FEED + page as u32))
}

/// The row (`page`, slot) a list uid belongs to on page `page`.
fn row_of(page: u8, uid: u32) -> Option<usize> {
    let (first, n) = *RANGES.get()?.get(page as usize)?;
    let i = uid.checked_sub(UID)? as usize;
    (first..first + n).contains(&i).then_some(i)
}

fn banner(c: &Config, page: usize) {
    use bbc_mods::pause_entries::set_dynamic_label;
    let text = |s: &str| (!s.is_empty()).then_some(s.to_owned());
    set_dynamic_label(STOCK_LABEL_BREAKING_NEWS, text(&c.heading[page]).as_deref());
    set_dynamic_label(STOCK_LABEL_CAF_GOBACK, text(&c.crumb[page]).as_deref());
}

fn close() {
    if PAGE.swap(CLOSED, Ordering::AcqRel) != CLOSED {
        REOPEN.store(false, Ordering::Release);
        REFRESH.store(false, Ordering::Release);
        MOUNTED.store(false, Ordering::Release);
        DETAIL_ROW.store(0, Ordering::Release);
        BOOK_INPUT_ARMED.store(false, Ordering::Release);
        cfg().stack.clear();
        bbc_mods::pause_entries::set_dynamic_label(STOCK_LABEL_BREAKING_NEWS, None);
        bbc_mods::pause_entries::set_dynamic_label(STOCK_LABEL_CAF_GOBACK, None);
    }
}

fn await_mount() {
    MOUNTED.store(false, Ordering::Release);
    DEADLINE.store(crate::now_ms().saturating_add(4000), Ordering::Release);
}

fn show_page(page: u8, remount: bool) {
    // app_news_main has no transition to a second list: leave this one first (as Siren does).
    if remount && !request_cellphone_transition(TRANS_EXIT_APP) {
        tracing::warn!("intimacy/addon_app: exit declined before page {page}");
        return;
    }
    let Some(&(first, _)) = RANGES.get().and_then(|r| r.get(page as usize)) else { return };
    REOPEN.store(remount, Ordering::Release);
    DETAIL_ROW.store(0, Ordering::Release);
    FOCUSED_ROW.store(UID + first as u32, Ordering::Release);
    await_mount();
    banner(&cfg(), page as usize);
    PAGE.store(page, Ordering::Release);
    if !remount && !request_cellphone_transition(TRANS_TO_APP_NEWS) {
        tracing::warn!("intimacy/addon_app: opening transition declined");
        close();
    }
}

fn show_detail(page: u8, i: usize) {
    let image = cfg().image[i];
    unsafe {
        let news = &mut (*DATA.get()).feeds[page as usize];
        news.details_header_text = TITLE + i as u32;
        news.details_author_name = SUBTITLE + i as u32;
        news.details_body_text = BODY + i as u32;
        news.details_image_tiled_tex_id = image;
    }
    SELECTED.store(false, Ordering::Release);
    AD_OPENED_AT_MS.store(crate::now_ms(), Ordering::Release);
    BOOK_INPUT_ARMED.store(false, Ordering::Release);
    await_mount();
    DETAIL_ROW.store(i as u32 + 1, Ordering::Release);
    if request_cellphone_transition(TRANS_TO_NEWS_ARTICLE) {
        REFRESH.store(true, Ordering::Release);
    } else {
        DETAIL_ROW.store(0, Ordering::Release);
        MOUNTED.store(true, Ordering::Release);
        tracing::warn!("intimacy/addon_app: article page declined (row {i})");
    }
}

fn back() {
    if DETAIL_ROW.load(Ordering::Acquire) != 0 {
        if request_cellphone_transition(TRANS_ARTICLE_BACK) {
            BOOK_INPUT_ARMED.store(false, Ordering::Release);
            BACK_RETURNED_AT_MS.store(crate::now_ms(), Ordering::Release);
            DETAIL_ROW.store(0, Ordering::Release);
            REFRESH.store(false, Ordering::Release);
            MOUNTED.store(true, Ordering::Release);
        } else {
            tracing::warn!("intimacy/addon_app: article back declined");
        }
        return;
    }
    let prev = cfg().stack.pop();
    match prev {
        Some(p) => show_page(p, true),
        None if request_cellphone_transition(TRANS_EXIT_APP) => close(),
        None => tracing::warn!("intimacy/addon_app: exit declined"),
    }
}

/// A row was picked on `page`: report it, then open its page or its article page.
fn pick(page: u8, i: usize) {
    let (first, _) = RANGES.get().map_or((0, 0), |r| r[page as usize]);
    push(event::PICKED, page as usize, i - first);
    let target = cfg().target[i];
    if target == DETAIL {
        show_detail(page, i);
    } else if (target as usize) < MAX_PAGES && target as u8 != page {
        cfg().stack.push(page);
        show_page(target as u8, true);
    }
}

pub(crate) fn handle(event: u32, value: u32) -> bool {
    let page = PAGE.load(Ordering::Acquire);
    let clicked = event == EV_TYPE_ITEM_SELECTED;
    let focus = event == EV_TYPE_ITEM_FOCUSED;
    let launch = matches!(event, EV_LAUNCH_FOCUSED_CI | EV_LAUNCH_FOCUSED_CS)
        || matches!(value, EV_LAUNCH_FOCUSED_CI | EV_LAUNCH_FOCUSED_CS);
    let app_id = APP_ID.load(Ordering::Acquire);
    if page == CLOSED {
        if app_id == 0 {
            return false;
        }
        if focus && value != app_id {
            clear_focus();
            return false;
        }
        if !TILE_VISIBLE.load(Ordering::Acquire) || is_open() || siren::open() || crate::pester::is_open() {
            return false;
        }
        if focus {
            if !player_ok() {
                return true;
            }
            clear_tile_focus();
            crate::pester::clear_tile_focus();
            FOCUS.store(true, Ordering::Release);
            set_custom_home_banner(Some(APP_LABEL));
            return true;
        }
        if (clicked && value == app_id) || (launch && FOCUS.load(Ordering::Acquire)) {
            clear_focus();
            if player_ok() {
                cfg().stack.clear();
                let home = HOME.load(Ordering::Acquire);
                let pages = cfg().pages as u8;
                show_page(if home < pages { home } else { 0 }, false);
            }
            return true;
        }
        return false;
    }
    let exit = is_exit_event_hash(event) || is_exit_event_hash(value);
    let accept = matches!(event, EV_ACCEPT_CI | EV_ACCEPT_CS) || matches!(value, EV_ACCEPT_CI | EV_ACCEPT_CS);
    if REOPEN.load(Ordering::Acquire) {
        if exit {
            close();
        }
        return exit || accept || clicked || launch;
    }
    if exit {
        back();
        return true;
    }
    if DETAIL_ROW.load(Ordering::Acquire) != 0 {
        // A mouse click may arrive as a native ACCEPT without a key edge.
        if accept && MOUNTED.load(Ordering::Acquire) && BOOK_INPUT_ARMED.load(Ordering::Acquire) {
            SELECTED.store(true, Ordering::Release);
        }
        return accept || clicked || launch;
    }
    if focus && row_of(page, value).is_some() {
        FOCUSED_ROW.store(value, Ordering::Release);
        MOUNTED.store(true, Ordering::Release);
        return true;
    }
    if !accept && !clicked {
        return launch;
    }
    let uid = if row_of(page, value).is_some() {
        value
    } else if accept {
        FOCUSED_ROW.load(Ordering::Acquire)
    } else {
        0
    };
    if let Some(i) = row_of(page, uid)
        && MOUNTED.load(Ordering::Acquire)
        && crate::now_ms().saturating_sub(BACK_RETURNED_AT_MS.load(Ordering::Acquire)) >= 250
    {
        FOCUSED_ROW.store(uid, Ordering::Release);
        pick(page, i);
    }
    true
}

fn detail_slot() -> Option<usize> {
    (DETAIL_ROW.load(Ordering::Acquire) as usize).checked_sub(1)
}

pub(super) fn wants_prompt() -> bool {
    open()
        && MOUNTED.load(Ordering::Acquire)
        && is_cellphone_active()
        && detail_slot().is_some_and(|i| !cfg().prompt[i].is_empty())
}
pub(super) fn prompt() -> Option<String> {
    let i = detail_slot()?;
    let p = cfg().prompt[i].clone();
    (!p.is_empty()).then_some(p)
}
pub(super) fn take_accept() -> bool {
    SELECTED.swap(false, Ordering::AcqRel)
}
/// The prompt was accepted: leave the app and report it.
pub(super) fn book() {
    if !wants_prompt() {
        return;
    }
    let Some(i) = detail_slot() else { return };
    let page = PAGE.load(Ordering::Acquire);
    let first = RANGES.get().map_or(0, |r| r[page as usize].0);
    if !request_cellphone_transition(TRANS_EXIT_APP) {
        tracing::warn!("intimacy/addon_app: unable to leave the app for the prompt (row {i})");
        return;
    }
    close();
    push(event::PROMPT, page as usize, i - first);
    tracing::info!("intimacy/addon_app: prompt accepted page={page} row={}", i - first);
}

pub(crate) fn tick() {
    if !is_cellphone_active() {
        clear_focus();
        close();
        return;
    }
    let page = PAGE.load(Ordering::Acquire);
    if page == CLOSED {
        return;
    }
    if !player_ok() {
        // The add-on hid its tile (or the player changed): leave.
        let _ = request_cellphone_transition(TRANS_EXIT_APP);
        close();
        return;
    }
    let now = crate::now_ms();
    if !MOUNTED.load(Ordering::Acquire) && now >= DEADLINE.load(Ordering::Acquire) {
        tracing::warn!(
            "intimacy/addon_app: mount timed out page={page} row={} reopen={}",
            DETAIL_ROW.load(Ordering::Acquire),
            REOPEN.load(Ordering::Acquire)
        );
        if !REOPEN.load(Ordering::Acquire) {
            let _ = request_cellphone_transition(TRANS_EXIT_APP);
        }
        close();
        return;
    }
    if REOPEN.load(Ordering::Acquire) && now >= RETRY_AT.load(Ordering::Acquire) {
        REOPEN.store(false, Ordering::Release);
        if !request_cellphone_transition(TRANS_TO_APP_NEWS) {
            REOPEN.store(true, Ordering::Release);
            RETRY_AT.store(now.saturating_add(80), Ordering::Release);
        }
    }
    if REFRESH.swap(false, Ordering::AcqRel) && detail_slot().is_some() {
        for key in [
            HASH_DETAILS_HEADER_TEXT,
            HASH_DETAILS_AUTHOR_NAME,
            HASH_DETAILS_BODY_TEXT,
            HASH_DETAILS_IMAGE_TILED_TEX_ID,
            HASH_DETAILS_AUTHOR_TILED_TEX_ID,
        ] {
            notify_datamodel_property(&[ROOT, FEED + page as u32, key]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn fields_match_the_row_storage() {
        assert!(size_of::<Blob>() < u16::MAX as usize);
        let mut ids = HashSet::new();
        let mut prev = 0;
        for i in 0..MEMBERS {
            let (id, offset) = member(i);
            assert!(ids.insert(id));
            assert_eq!(prev, offset);
            prev += match i {
                0 => size_of::<HomeTileData>(),
                1..=MAX_PAGES => size_of::<NewsAppData>(),
                _ => size_of::<AdItemData>(),
            };
        }
        assert_eq!(prev, size_of::<Data>());
        for p in 0..MAX_PAGES {
            assert_eq!(list_addr(p) % 8, 0);
        }
    }

    #[test]
    fn pages_get_consecutive_rows_and_empty_pages_a_hidden_one() {
        let counts = [3, 8, 1, 0];
        assert_eq!(layout(&counts, 3).0, [(0, 3), (3, 8), (11, 1), (0, 0)]);
        assert_eq!(layout(&counts, 3).1, 12);
        assert_eq!(bound_ranges(&counts, 3), [(0, 3), (3, 8), (11, 1), (0, 1)]);
    }

    #[test]
    fn ids_stay_clear_of_the_other_apps() {
        for id in [ROOT, TILE, FEED, FIELD, UID, TITLE, SUBTITLE, BODY, APP_LABEL] {
            assert!(!(0xBBC8_1000..0xBBC8_1800).contains(&id), "Siren's range");
            assert!(!(0xBBC7_0000..0xBBC7_2000).contains(&id), "script tiles");
        }
        assert!(!define(FAPPAGES_APP_ID, 0, "x", &[1]));
        assert!(!define(0x1234, 0, "x", &[]));
        assert!(!define(0x1234, 0, "x", &[0]));
        assert!(!define(0x1234, 0, "x", &[20, 21]));
        assert!(!define(0x1234, 0, "x", &[1, 1, 1, 1, 1]));
    }
}
