# Ransom (`mods/ransom`, `ransom.dll`)

Take someone hostage at gunpoint and trade them for a bag of marked bills or jewelry. A VISF add-on of its own (Kino141
fork): delete `ransom.dll` and nothing of it is left. Settings: Mod Settings > Ransom, `ransom.ini` beside `mods.ini`.
Windows only for now (no Linux packager entry).

## The plan

| Step | What | State |
|---|---|---|
| 1 | Take a hostage (LT + `[X]` Take Ransom). They follow like a flirt pickup, into and out of the car. Release, death (stars), lost, player down. | works in game (2027-01-01) |
| 2a | Drop spots: the player's own list (`ransom_mark_spot`, `ransom-spots.ini`). | built, not tested in game |
| 2b | The drop: blip + GPS, the bag (a pile of the game's marked bills or jewelry pickups, up to $10,000), the pickup. A text-style toast stands in for the text. Test the fence. | built, not tested in game |
| 2c | The family's text as a real WhatUp! thread. | not started |
| 3 | The ending: drive them to the release point, where the family's security waits (calm unless you threaten them), for a second bag. Or let them out anywhere, and a text tells the family where they are (no bonus). | not started |
| 4 | Tuning, a Linux `.so`. | not started |

## Step 1: how it works

- **Take Ransom**: with a gun out (`IS_PED_ARMED`, guns), LT on a person within *Take Reach* (`visf_addon_lt_ped_v1`)
  puts **Take Ransom** on the `[X]` of VISF's prompt row (`visf_addon_x_prompt_v1`), as the reference kidnap mod does.
  `[Y]` stays Flirt's and Ragdoll's Knock Down. The row gives way to every VISF feature. Each add-on has its own
  slot on it (`[Y]` / `[X]`), with its own press, and it is taken down whenever a VISF feature, a car or a modal comes
  first, as long as it still shows only the add-ons' labels.
- **The hostage** is claimed (`visf_addon_claim_ped_v1`). Every VISF feature skips claimed peds:
  `witness::can_be_tasked` checks `addon_api::is_claimed`, so Witness, NPC Sex and Sex Crowd never task them.
- **The follow** is VISF's own companion code, the one a flirt pickup gets (`visf_addon_companion_v1` ->
  `bootycall::join_player_group_locked`):
  1. player-ally relationship and the ally-companion flag;
  2. ambient events blocked, so no fleeing, panic or 911 calls;
  3. the player's group, with the separation range and formation set, and *never leaves group* on.

  The game then walks them after the player and into and out of the car. If they drop out of the group, they are put back
  in every 2 s.
- **Quiet**: while a hostage is held, NPC Sex and Sex Crowd stay off altogether
  (`visf_addon_quiet_npc_scenes_v1`, refreshed every frame, lapses 2 s after the last refresh). An NPC Sex encounter under
  way ends as if switched off, and the crowd is let go.
- **Release**: `ransom_release` / `pad_ransom_release` in `intimacy-keys.ini` (default `6` / D-pad Left; D-pad Right
  alone is the Cash Menu's). It works on foot or in a car, and is also in Mod Settings > Intimacy. The core reads it on
  its input pass into a latch of its own (`visf_addon_ransom_release_v1`). They get out of the car if they are in one
  (`TASK_LEAVE_ANY_VEHICLE`), then run (`TASK_FLEE_PED`). Leaving the group undoes all of the companion setup and gives
  back their old relationship group (`release_ped_from_player_group_locked`).
- **Death**: the wanted level goes to at least *Stars If the Hostage Dies* (default 3; `visf_addon_wanted_at_least_v1`,
  VIper's verified `WANTED_SET_LEVEL` / `WANTED_COMPONENT`, entry bytes checked before the call).
- **Lost**: despawned, slot reused, or farther than *Lost Distance* (150 m). **Player down**: let go quietly.
- The bottom-centre line shows `Hostage: [D-pad Left] / [6] Release` while one is held.

## Step 2: the drop

- **Drop spots** (`spots.rs`) are the player's own list.
  - Stand where a bag could be left and press `ransom_mark_spot` (`intimacy-keys.ini`, default `8`, no pad default;
    also in Mod Settings > Intimacy). The spot goes into `ransom-spots.ini` beside `mods.ini` as a `spot = x, y, z` line.
    Lines can also be added by hand.
  - A drop is picked between 400 m and 2,500 m from the player. If none is in that range, the nearest one farther than
    400 m is used, and failing that the farthest.
- **The text** (`drop.rs`) comes 30 s after the take. For now it is a toast headed *Text: The Family*; the WhatUp!
  thread is step 2c.
  - With no spots saved, the toast says to save some. The hostage is still held, but no ransom is asked.
- **The blip** is "Ransom Drop", with the GPS route (`visf_addon_blip_v1`, the core's own companion-pickup blip code).
  Its sprite is the partner one for now: it is the only sprite known to draw in VI.
- **The bag** (`bag.rs`) is a pile of the game's own pickups.
  - Its sum is random, between 40% of *Ransom Up To* (default $10,000) and all of it, in $100 steps. It holds one kind:
    - marked bills: fat clip $196, fat envelope $185, fat roll $168;
    - or jewelry: $300 each.
  - It holds at most 40 pieces, laid in a tight spiral on the ground (a ray down, `world::ground_below`) once the player
    is within 120 m.
  - A piece that is gone was picked up. The bag is paid when every piece is gone, or when the player walks 60 m off with
    some of it; the rest is cleared away.
  - The fence buys what the game lets it buy (to be tested).
- Releasing, losing or the death of the hostage before the pickup clears the bag and the blip.

## Core services added for it

In `intimacy/src/addon_api.rs`, exported from `payload/src/addon_world.rs`:

| Export | What it does |
|---|---|
| `visf_addon_companion_v1` | companion join/leave |
| `visf_addon_quiet_npc_scenes_v1` / `visf_addon_npc_scenes_quiet_v1` | pause NPC Sex and Sex Crowd |
| `visf_addon_wanted_at_least_v1` | raise the wanted level |
| `visf_addon_ransom_release_v1` | the release bind (`addon_menu.rs`) |
| `visf_addon_x_prompt_v1` / `visf_addon_x_pressed_v1` | the row's `[X]`, beside an add-on's `[Y]` |
| `visf_addon_ransom_bind_v1` | Ransom's binds by index (0 = release, 1 = save a drop spot) |
| `visf_addon_blip_v1` / `visf_addon_blip_remove_v1` | an objective blip with a GPS route |

Shared in the SDK: `world::ray`, `world::ground_below` and `world::entity_exists`. Home Invasions uses them now, in place of its own copies.

## Log

`ransom:` lines in `visf.log`:
- `hostage taken (ped ..., companion join ok|refused)`
- `hold ended: Released|Died|Lost|PlayerDown`
- `hostage died: wanted level now Some(3)`
- `rejoin ok|refused`
- `ransom asked: Bills up to $N ($M in the bag) at ..., D m off; blip Some(id)`
- `bag: laying N pieces`
- `drop spot N saved at ...`

## Fixes

- 2027-01-01, first test:
  - Flirt and Ragdoll both sat on `[Y]`, so pressing it never took a hostage.
  - An orphaned **Take Ransom** label stayed on the row after Flirt's dialog opened. It showed on any NPC, and in a car
    it took the exit button.
  - Fix: Ransom moved to `[X]`; the core's add-on row now has one slot per add-on and clears its own labels when gated.

## History

A first try was a VIper mod (`viper/mods/ransom`, branch `ransom` of the viper repo). It was dropped on 2027-01-01.
- On Suspect its direct group calls never ran, so the hostage got VIper's scripted squad and never got into the car.
- VISF's nudity reactions still sent the hostage off, because nothing told VISF they were taken.
