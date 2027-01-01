# Lucia Shift (`lucia_shift.dll` / `liblucia_shift.so`)

Playing Jason, send Lucia to work a strip club shift for a set number of in-game hours from the
**Lucia Shift** app on his phone. She earns into her own wallet; walk into her club to see her on
the stage.

- Source: `mods/lucia-shift/` (links `mods/addon-sdk`). The phone app itself is the core's
  add-on app (`mods/intimacy/src/fappages/addon_app.rs`, below).
- Windows: `mods\lucia_shift.dll`. Linux (PengVIn): `<title.mods>/lucia-shift/liblucia_shift.so`.
- Settings: `lucia-shift.ini` beside `mods.ini`, and **Mod Settings > Lucia Shift**.
- No binds of its own: the app uses the phone's buttons. Delete the library and nothing of it is left.

## How it plays

1. **Open the app**: Jason's phone, home screen, the **Lucia Shift** tile (Lucia's contact picture
   for now). Shown while Jason is the player, off mission.
2. **Pick the club**: The Jack of Hearts, Delights Cabaret or NINE1NINE.
3. **Pick the hours**: one row per shift length, 1 to *Longest Shift*, each with its expected pay.
   Picking one opens a page with the club, the hours and the pay, and the **Send Lucia (N h)**
   prompt. Back returns to the hours, then to the clubs, then leaves the app.
4. **She leaves, from anywhere**. Not sent (a toast says why) while:
   - she is Jason's partner (in his group): *Split up with Lucia before sending her to work*.
     Sent as his partner, the game kept bringing her to him, still hidden (fifth test, 2027-01-01).
   - she dances in Jason's own Lucia Stage Show: *end the stage show first*. One thing at a time:
     `lucia_stage::LuciaBusy` is `Free`, `StageShow` (Jason's show, from its clock-in modal) or
     `Shift` (the whole Lucia Shift, marked by the add-on through `visf_addon_lucia_shift_busy_v1`).
     While a shift is on, Jason's stage show prompt is not offered (*Lucia is at work*, once).
   - Within *Walk-Out Radius* of Jason (and not in that club): she jogs away (on the side she
     stands) and is hidden once she is *Hide Distance* away, or 10 m away with a wall between
     them, or after 25 s.
   - Sent while she is with Jason inside that club (he on foot): straight onto the pole, never
     hidden. When no pole can be used she is hidden as below.
   - Farther away: hidden at once where she is.
   - Not loaded by the game at all: the shift runs without her; she is looked for once a second
     and hidden as soon as she shows up.
   - Hidden = invisible, frozen, no collision, ignores events; she is not deleted, so her wallet
     stays reachable.
5. **While she works**: her hours run on the game clock (`sm_GameClock`): *Real Minutes per Hour*
   of play is one in-game hour (default 2). The clock stops while the game is paused, so pausing,
   sleeping or skipping time does not pay. Each finished hour pays *Pay per Hour* (default $1,167,
   about $3,500 for 3 hours) moved by up to *Pay Deviation* (default 15%) at random.
6. **Her shift in the app**: while she works the app opens on her status row (club, hours done,
   earned); its page has the **Call Lucia back** prompt.
7. **Visiting her**: when Jason walks into her club on foot, she is shown on the stage in her stage
   lingerie: the cage at Delights Cabaret when its cage dancer is in it, the sky stage at
   NINE1NINE, otherwise the stage pole nearest Jason. This is intimacy's Lucia Stage Show in shift
   mode, so its prompts work (Next Pole Move, Strip / Restore Outfit, Stop Lucia), and its tips go
   to her wallet, not Jason's. When Jason leaves the club she is hidden there again and the shift
   goes on. **Stop Lucia** ends her shift.
   - When the game has no Lucia loaded (usual while she is away: third test, 2026-12-31), the core
     spawns a **stand-in Lucia** from her own model and default look (`lucia_standin.rs`, the way
     the booty call spawns Mandy), hidden 3 m behind Jason, and the stage show puts her on the pole.
     *Lucia is getting ready backstage...* shows while her model loads. The stand-in is deleted when
     Jason leaves the club, when the shift ends (she does not walk back with him: the shift ends with
     the summary toast, as when no Lucia is loaded), when Jason is no longer the player, and when the
     game loads its own Lucia (who then takes over, hidden). The game's own Lucia loaded but more
     than 100 m away and not yet claimable (in a car, say: fourth test) does not stop the stand-in.
     Pay never goes into the stand-in's
     wallet. Her model or look not loading in 20 s: asked again every 10 s.
8. **Coming back** (hours done, wallet full, called back): once Jason is on foot she is shown about
   10 m behind him (6 m, then 2 m, when a wall is in the way), in her own clothes, and runs to him.
   A summary toast shows what she made. When the game has
   no Lucia loaded at that moment, the shift just ends (summary toast) and she meets him later.

## Money

- Pay goes into her own game cash inventory (`visf_addon_ped_wallet_v1`), read back after each pay.
- **Wallet Cap** (default $20,000): pay is clamped so her wallet never goes past it, and reaching
  it ends her shift early. She refuses to go when her wallet is already at the cap.
- When the game keeps no wallet for her at that moment (or no Lucia is loaded), the pay waits in
  memory and goes in at the next pay. What still waits when the shift ends (or is cut short) goes
  into **her wallet the next time you play Lucia** (the player's wallet is hers then; checked every
  2 s, clamped to the cap, a *SHIFT PAY* toast says how much). Playing Jason, it still goes in if
  the game ever has a wallet for her. Nothing is saved to disk: quitting loses it.
- There is no bank: the game's bank balance is not reachable from VISF.
- First test (2026-12-31): her ped was loaded but the core found no game wallet for her, so all pay
  stayed waiting (the game seems to keep none for the character not played; Cash Menu uses a purse
  for the same reason). The core now logs why, once per ped:
  `intimacy/addon_api: no game wallet for ped ...: <reason>`.

## Log lines (`logs/visf.log`)

- `lucia-shift: shift started: ... lucia 0x... at (x, y, z), N m from Jason` (or `(not loaded)`).
- `lucia-shift: Lucia's ped changed 0x0 -> 0x... at (x, y, z), N m from Jason (Working, hidden there)`:
  where the game put her and where she now waits, hidden.
- `lucia-shift: Lucia hidden N m away`, `on the stage at ...`, `shown for the run back at ...`.
- `lucia-shift: Jason is in her club, her ped is not loaded yet`.
- `lucia-shift: her ped ... is loaded but the core finds no game wallet for her`.
- `lucia-shift: paid owed $N into Lucia's wallet (playing Lucia; ...)`.
- `lucia-shift: not sent: Lucia is in Jason's group (split up first)` / `not sent: Jason's stage show runs`.
- `intimacy[lucia_stage]: Lucia busy: Shift` / `Lucia busy: Free` (the shift marked on / over).

## Ends at once

- Jason is no longer the player (switched to Lucia), or the mod is switched off: she is shown where
  she is, dressed, and let go.
- Lucia Stage Show switched off (Mod Settings > Intimacy): she works hidden and is not shown on the
  stage (a toast says so once).

## Settings

| Setting | Default | |
|---|---|---|
| Lucia Shift | on | the app tile and the mod |
| Pay per Hour | $1,167 | per in-game hour |
| Pay Deviation | 15% | each hour, at random |
| Longest Shift | 8 h | rows on the hours page; **a change shows after the game is restarted** (the app's row counts are fixed once declared) |
| Real Minutes per Hour | 2 | game-clock minutes per in-game hour |
| Wallet Cap | $20,000 | |
| Walk-Out Radius | 15 m | closer than this she walks out of sight first |
| Hide Distance | 30 m | walking out, hidden this far away |

## The core's add-on phone app (`fappages/addon_app.rs`)

A home screen tile that opens the game's own classifieds screens (`app_news`, the screens Fappages
and Siren use): lists of rows and a row's article page with a `CUiPrompt`. Built like Siren: its own
data model (`0xBBC8_2000..`), bound once on the UI thread the first time the tile is shown, with
fixed list lengths. One add-on app at a time (the first definition wins).

| Export (`payload/src/addon_world.rs`) | What |
|---|---|
| `visf_addon_app_define_v1(app_id, icon, name, counts, pages)` | once, before the phone is first opened: tile id, tile icon (`ttdb_ui` tiled texture id), name, rows per page (1..=4 pages, 40 rows in all) |
| `visf_addon_app_page_v1(page, heading, crumb)` | the banner over a list and the back path text |
| `visf_addon_app_row_v1(page, row, &VisfAppRowV1)` | title, subtitle, article text, prompt (empty = none), image, target (a page, or `u32::MAX` = its article page) |
| `visf_addon_app_show_v1(visible, home)` | shows the tile; the page the app opens on |
| `visf_addon_app_poll_v1(out)` | next event `[kind, page, row]`: 1 = row picked, 2 = prompt accepted (the app has left) |

Texts are served as dynamic labels (255 bytes each, `~n~` = new line). Back walks back along the
pages opened; from the first page it leaves the app. SDK: `world::app_define` / `app_page` /
`app_row` / `app_show` / `app_poll` / `app_available`.

## Other core services it uses (`intimacy/src/addon_api.rs`, exported from `payload/src/addon_world.rs`)

| Export | What |
|---|---|
| `visf_addon_game_ms_v1` | `sm_GameClock.timeMs` (`rva::game_clock_ms`) |
| `visf_addon_club_at_v1` / `_club_name_v1` | `strip_club::detect_current_club_venue` / `CLUB_VENUES` names |
| `visf_addon_hide_ped_v1` | claimed ped: `SetIsVisibleForModule` bit 15 (`rva::set_ped_visible_locked`), collision, freeze, blocking events |
| `visf_addon_set_ped_pos_v1` | claimed ped: `SET_ENTITY_COORDS` |
| `visf_addon_in_player_group_v1` / `_set_player_group_v1` | Jason's group |
| `visf_addon_restore_outfit_v1` | `undress::request_restore_ped` |
| `visf_addon_stage_start_v1` / `_stage_on_v1` / `_stage_stop_v1` / `_stage_tips_v1` / `_stage_end_reason_v1` | `lucia_stage` shift mode |
| `visf_addon_lucia_busy_v1` / `_lucia_shift_busy_v1` | `lucia_stage::LuciaBusy` (0 free, 1 Jason's stage show, 2 a shift); marking the shift on is refused while Jason's show runs |

| `visf_addon_standin_request_v1` / `_standin_release_v1` | `lucia_standin` (stand-in Lucia: model request, look stream, `spawn_world_ped_stock_locked`, `queue_destroy_entity_locked`); `ped_flags` bit `STAND_IN` (1 << 12) marks her |

`claim` also takes the other protagonist (not the player, on foot, no scene, dance or stage crowd).
A claimed Lucia is skipped by the stage show's own LT prompt and by the live-partner scan
(`bootycall.rs`), so the Cash Menu, trio and partner prompts do not see her while she works.

## Not verified yet (first in-game test)

- The app: the tile shows, the club / hours / status pages open, Back works, the prompts fire.
- Second test (2026-12-31): `SetIsVisibleForModule` bit 15 hid her, but showing her again on bit 15
  left her invisible on the stage (the show ran: moves, tips). Showing now reads `IS_VISIBLE` back and,
  when still off, sets every module 0..=15 visible. Log: `intimacy/addon_api: show ped ...: IS_VISIBLE a -> b`.
- That the game leaves a hidden, frozen Lucia alone while Jason is far away (no respawn, no story
  re-task). If her ped is replaced, the mod takes the new one and hides it.
- Whether the game has Lucia loaded at all while Jason is elsewhere (if not, the shift runs without
  her and she is not on the stage when Jason visits).
- That Real Minutes per Hour = 2 matches the game's own clock speed.
- That a pole is found from the club door at The Jack of Hearts and Delights Cabaret (45 m reach).
