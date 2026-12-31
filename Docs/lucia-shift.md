# Lucia Shift (`lucia_shift.dll` / `liblucia_shift.so`)

Playing Jason, send Lucia to work a strip club shift for a set number of in-game hours. She earns
into her own wallet; walk into her club to see her on the stage.

- Source: `mods/lucia-shift/` (links `mods/addon-sdk`).
- Windows: `mods\lucia_shift.dll`. Linux (PengVIn): `<title.mods>/lucia-shift/liblucia_shift.so`.
- Settings: `lucia-shift.ini` beside `mods.ini`, and **Mod Settings > Lucia Shift**.
- Buttons: `intimacy-keys.ini` (Mod Settings > Controls). Delete the library and nothing of it is left.

## How it plays

1. **Open the panel**: with Lucia within *Send Radius*, on foot, hold `pad_shift_menu` (D-pad Left)
   for *Hold to Open*, or tap `shift_menu` (Ctrl+F11). A tap of the pad button is left to the game.
2. **Pick the club**: The Jack of Hearts, Delights Cabaret or NINE1NINE (`pad_cash_give` /
   `pad_cash_take`, RT / LT), `pad_cash_give_all` (A) for next, `pad_cash_close` (B) to close.
3. **Pick the hours**: 1 to *Longest Shift*, starting at *Default Shift Hours*. A sends her, B goes
   back to the club.
4. **She leaves**: she jogs away from Jason (on the side she stands) and is hidden once she is
   *Hide Distance* away, or 10 m away with a wall between them, or after 25 s. Hidden = invisible,
   frozen, no collision, ignores events; she is not deleted, so her wallet stays reachable. Sent
   from inside her club, she goes straight to the stage.
5. **While she works**: her hours run on the game clock (`sm_GameClock`): *Real Minutes per Hour*
   of play is one in-game hour (default 2). The clock stops while the game is paused, so pausing,
   sleeping or skipping time does not pay. Each finished hour pays *Pay per Hour* (default $1,167,
   about $3,500 for 3 hours) moved by up to *Pay Deviation* (default 15%) at random.
6. **Visiting her**: when Jason walks into her club on foot, she is shown on the stage in her stage
   lingerie: the cage at Delights Cabaret when its cage dancer is in it, the sky stage at
   NINE1NINE, otherwise the stage pole nearest Jason. This is intimacy's Lucia Stage Show in shift
   mode, so its prompts work (Next Pole Move, Strip / Restore Outfit, Stop Lucia), and its tips go
   to her wallet, not Jason's. When Jason leaves the club she is hidden there again and the shift
   goes on. **Stop Lucia** ends her shift.
7. **While she works**, hold the open button anywhere: the panel shows her club, hours done and
   earnings; A calls her back.
8. **Coming back** (hours done, wallet full, called back): once Jason is on foot she is shown about
   10 m behind him (6 m, then 2 m, when a wall is in the way), in her own clothes, and runs to him.
   She rejoins his group if she was in it. A summary toast shows what she made.

## Money

- Pay goes into her own game cash inventory (`visf_addon_ped_wallet_v1`), read back after each pay.
- **Wallet Cap** (default $20,000): pay is clamped so her wallet never goes past it, and reaching
  it ends her shift early. She refuses to go when her wallet is already at the cap.
- When the game keeps no wallet for her at that moment, the pay waits in memory and goes in at the
  next pay. Nothing is saved to disk: quitting mid-shift loses the shift and what was waiting.
- There is no bank: the game's bank balance is not reachable from VISF.

## Ends at once

- Jason is no longer the player (switched to Lucia), or the mod is switched off: she is shown where
  she is, dressed, and let go.
- Lucia Stage Show switched off (Mod Settings > Intimacy): she works hidden and is not shown on the
  stage (a toast says so once).

## Core services it uses (`intimacy/src/addon_api.rs`, exported from `payload/src/addon_world.rs`)

| Export | What |
|---|---|
| `visf_addon_menu_capture_as_v1(who, on)` / `_menu_captured_by_v1` | panels have owners (1 Cash Menu, 2 Lucia Shift): one open at a time, the other's open bind is not reported meanwhile |
| `visf_addon_game_ms_v1` | `sm_GameClock.timeMs` (`rva::game_clock_ms`) |
| `visf_addon_club_at_v1` / `_club_name_v1` | `strip_club::detect_current_club_venue` / `CLUB_VENUES` names |
| `visf_addon_hide_ped_v1` | claimed ped: `SetIsVisibleForModule` bit 15 (`rva::set_ped_visible_locked`), collision, freeze, blocking events |
| `visf_addon_set_ped_pos_v1` | claimed ped: `SET_ENTITY_COORDS` |
| `visf_addon_in_player_group_v1` / `_set_player_group_v1` | Jason's group |
| `visf_addon_restore_outfit_v1` | `undress::request_restore_ped` |
| `visf_addon_stage_start_v1` / `_stage_on_v1` / `_stage_stop_v1` / `_stage_tips_v1` / `_stage_end_reason_v1` | `lucia_stage` shift mode |

`claim` now also takes the other protagonist (not the player, on foot, no scene, dance or stage
crowd). A claimed Lucia is skipped by the stage show's own LT prompt and by the live-partner scan
(`bootycall.rs`), so the Cash Menu, trio and partner prompts do not see her while she works.

## Binds (`intimacy-keys.ini`)

| Bind | Default | Use |
|---|---|---|
| `pad_shift_menu` | DpadLeft (held) | open the panel |
| `shift_menu` | Ctrl+F11 | open the panel |
| `pad_cash_give` / `cash_give` | RT / PageUp | next club / one more hour |
| `pad_cash_take` / `cash_take` | LT / PageDown | previous club / one hour less |
| `pad_cash_give_all` / `cash_give_all` | A / Home | next step / send her / call her back |
| `pad_cash_close` / `cash_close` | B / Backspace | back / close |

## Not verified yet (first in-game test)

- That `SetIsVisibleForModule` (used for objects so far) hides a ped.
- That the game leaves a hidden, frozen Lucia alone while Jason is far away (no respawn, no story
  re-task). If her ped is replaced, the mod takes the new one and hides it.
- That Real Minutes per Hour = 2 matches the game's own clock speed.
- That a pole is found from the club door at The Jack of Hearts and Delights Cabaret (45 m reach).
