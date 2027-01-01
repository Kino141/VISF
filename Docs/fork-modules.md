# Fork Modules (Kino141/VISF)

This fork adds features on top of upstream VISF (`fxceless/VISF`). The rule:

- **New logic goes in new files.** Upstream files get only hook lines: a `mod` line, a `use` /
  `pub use` line, and one-line calls.
- Fork code that belongs to an upstream file lives in a **child module** next to it
  (`foo.rs` + `foo/bar.rs`), declared in `foo.rs` with a comment that names the file. A child
  module sees its parent's private items through `use super::*;`, so nothing upstream has to
  become `pub`.
- Re-exports keep the old paths (`crate::rva::boost_relationship_locked`, `crate::undress::is_ped_nude`, ...), so callers did not change.

When an upstream merge conflicts in an upstream file, the conflict should be on a hook line only:
keep upstream's side and put the hook line back.

## Rule for upstream code

Upstream code (fxceless/VISF and fxceless/bbc-mods) is not edited. Fork code goes in fork files and
uses upstream's public API. Upstream files hold only the hook lines listed below (and the PengVIn
port lines); merge conflicts are resolved by keeping upstream's code and re-adding the hook.

## Fork-only files (whole modules)

`finisher.rs`, `rewards.rs`, `extra_switches.rs`, `extra_ini.rs`, `sounds.rs`, `npc_sex.rs`, `cash_menu.rs`, `slap.rs`,
`voice.rs`, `witness.rs` (now only the shared "who may a crowd feature task" rules), `strangers_frame.rs`.

## Upstream crates added to the payload

- **`mods/undress-wardrobe`**: copied unchanged from `bbc-mods/mods/undress-wardrobe` (v1.0.5): Undress
  tab in the clothes wheel, Character Swap (`character-swap.ini`), Mandy & Vicki safehouse wardrobe tab.
  It also exports `bbc_wardrobe_naked_v1` / `bbc_wardrobe_preview_v1`, which vi-body (`mods/vi-body`)
  uses for its naked sync and live-preview pins. Hooks: one dependency line in `payload/Cargo.toml`,
  `undress_wardrobe::install(base)` before `intimacy::install` in `payload/src/lib.rs` (upstream's order),
  and upstream's `payload/src/wardrobe_test.rs`. To update it, copy the folder from bbc-mods again.

- **`mods/vi-body`** (VI Body Studio 1.5.5, copied from bbc-mods; builds `vi_body.dll`). Fork additions live in
  `crates/vi-body/src/kino/`: `face_bones.rs` (logs head / face bone names once per character to `logs\vi-body.log`),
  `face_sculpt.rs` + `face_settings.rs` (48 percent sliders, -300 .. +300 %: head shape (width / height / depth / size, `SKEL_Head` scaled from
  the neck, listed first because it rebuilds every face bone), chin, jaw, cheek, ear, back-of-head with
  left / right and width / height / depth rows, three left / right asymmetry rows, eyes (size, L / R size, spacing, height, depth on
  `FB_L_Eyeball` / `FB_R_Eyeball`; the lids don't follow), plus nose / brow test rows;
  edits of one bone merge into one rebuild, per character; child bones get the parent's full 3x3
  stretch (not its scale copied axis by axis), so a side squeeze of the head reaches the eyes and teeth,
  which hang off turned bones (`BM_Head` -> `FACIAL_C_FacialRoot`), on the right axis; values in
  `mods\body_studio\kino_face.ini`, a `; values: percent` line marks the format, older -5 .. +5 files load x 20),
  `ranges.rs` ("Extreme Slider Limits" switch: body morphs to +-400 %, lips to +-300 %; hook lines in `morphs.rs`,
  `wardrobe_studio.rs` `morph_bounds` and lip rows, `face_lips.rs` clamps; `mod_settings.rs` morph rows list -400 .. +400 %;
  `wardrobe_studio.rs` `MAX_ROWS` raised to 192 for the extra rows), `wardrobe_face.rs` (the same sliders as Wardrobe Body Studio rows, via `WardrobeRowKind::Kino(i)` in `wardrobe_studio.rs`), `guard.rs` (panic guard), `settings.rs` (testing switch); rows in Mod Settings tab "Body Studio Extras". Hooks in vi-body's `lib.rs`: `mod kino;`,
  `kino::install(base)` after `mod_settings::register_all()`, `kino::refresh(...)` after
  `face_lips::refresh_tracked_faces`.

## Settings

- **`extra_switches.rs`**: every fork setting that is a number, on/off or pick is a Mod Settings
  row (`Switch` / `Slider` / `Choice`, the bbc-mods way), saved in `mods.ini` under `visf.<area>.<key>`.
  One tab per area: Scene, Finisher, After Finisher, Rewards, Jason Pays, Lucia Earns, Arrange,
  Quick Start, Strip, Sound, Aftermath, NPC Sex, Camera. (Witness, Sex Crowd and Cash Menu moved to `witness.dll`, `sex_crowd.dll` and `cash_menu.dll`, see *Split-out mods*.) Rows hold display
  units (ms, %, m, cm, $); `extra_switches::get()` returns them as one `Tuning` in game units,
  clamped.
- **`extra_ini.rs`** (`intimacy-extras.ini`, next to `intimacy-keys.ini`): the text settings only:
  `[names]`, `[toasts] style`, `[hurt_anim]` game animations, `[sounds]` files.
  Written on first run with every line commented out; re-read when it changes.
- **Toasts** (`undress::post_toast_locked`): every VISF toast (intimacy's and the add-ons' through
  `visf_addon_toast_v1`) shows as one line `Title: body` in the game's small hint-text box
  (`rva::post_hint_text_locked`: `UiMsgQueue_ShowTextTimed` `0x0225_CAA0` on the UI message queue
  `0x078A_EF28`, the same object as the feed; addresses from VIper's `viper-layout`). A newer toast
  replaces one still up (`UiMsgQueue_ClearKind` `0x0225_D2C0`, kind 4; this also takes down a game
  hint showing then). `[toasts] style = feed` in `intimacy-extras.ini` brings back the big feed card
  (`post_feed_toast_locked`); the feed is also used when the hint functions' prologues do not match
  (logged once) or the queue is not up yet.
- **Old `intimacy-tuning.ini`**: still read first for its text settings (`intimacy-extras.ini` wins).
  Its numbers are copied into Mod Settings once, when `intimacy-extras.ini` is first created.
- `tuning.rs`, `ini_menu.rs` and the core's `Indexed` switch/choice kinds are gone; `src/switches.rs`
  is upstream's again apart from the PengVIn `config_root` lines.

- **No mess:** the finisher's particle mess and its Mess tab are gone; upstream's OCum (`climax.rs`) is
  the only climax visual. An old `[mess]` INI section is ignored.

## Split-out mods (one mod, one library, one `.ini`)

Tier-B features leave intimacy one at a time, each as its own library that links the shared
`mods/addon-sdk` crate (`addon_sdk`). Done so far: **Witness**, **Sex Crowd**, **Cash Menu** (Windows only for now: no Linux build of it yet).

| Mod | Windows | Linux (PengVIn) | Settings | Was |
|---|---|---|---|---|
| Witness (Bystanders Notice Nudity) | `mods\witness.dll` | `<title.mods>/witness/libwitness.so` | `witness.ini` + Mod Settings > Witness | `witness.rs` runtime, `intimacy.nude_witness`, `visf.witness.*` |
| Sex Crowd | `mods\sex_crowd.dll` | `<title.mods>/sex-crowd/libsex_crowd.so` | `sex-crowd.ini` + Mod Settings > Sex Crowd | `cheer.rs`, `intimacy.sex_crowd`, `visf.sex_crowd.*` (`watch_meters` is `watch_cm` now; new: cheer clip length, walk give-up time) |
| Lucia Shift (new, see `Docs/lucia-shift.md`) | `mods\lucia_shift.dll` | `<title.mods>/lucia-shift/liblucia_shift.so` | `lucia-shift.ini` + Mod Settings > Lucia Shift; no binds (the **Lucia Shift** phone app, the core's add-on app) | new feature (not split out): drives `lucia_stage.rs` in shift mode |
| Cash Menu (Relationship menu) | `mods\cash_menu.dll` | not yet | `cash-menu.ini` + Mod Settings > Cash Menu; buttons in `intimacy-keys.ini` | `cash_menu.rs`, `visf.cash_menu.*`; purses still in `intimacy-purses.ini` beside `intimacy-keys.ini`. Its panel buttons were fixed (RT / LT / A / B, PageUp / PageDown / Home / Backspace); now binds `cash_give`, `cash_take`, `cash_give_all`, `cash_close` and their `pad_` ones |

`mods/addon-sdk`:

- `core`: finds the core (`GetModuleHandleA("bbc_mods.dll")`; on Linux the `pengvin_addon` look-alike
  opens `bbc-mods/libbbc_mods.so`) and wraps its `bbc_sdk_*` exports: log, `register_switch` /
  `register_slider` / `register_choice`, `join_script_frame` (retries until the frame bus is up),
  `config_dir` (new core export `bbc_sdk_config_dir_v1`: the folder of `mods.ini`).
- `world`: VISF's world services (new core exports `visf_addon_player_v1`, `_ped_flags_v1`,
  `_peds_near_v1`, `_entity_pos_v1`, `_entity_forward_v1`, `_entity_handle_v1`, `_world_busy_v1`,
  `_line_clear_v1`, `_task_face_v1`, `_task_walk_to_v1`; `intimacy/src/addon_api.rs`, exported from
  `payload/src/addon_world.rs`, which `pengvin/src/sdk_more.rs` includes too). `ped_flags` carries
  VISF's own knowledge: nude, protagonist, and `FREE` (`witness::can_be_tasked`: no VISF feature owns
  them). The two task calls refuse a ped that is not `FREE`.
- `world` scene services (Sex Crowd): `visf_addon_scene_v1` (kind player / NPC, centre, the two
  actors; "none" while VISF is off or a dance, lap dance or club shift runs), `_claim_ped_v1` (an
  add-on takes a `FREE` ped: `witness::can_be_tasked` then refuses it, so Witness, NPC Sex and the
  stage show leave it alone; `addon_api::is_claimed`), `_hold_ped_v1` (claimed ped stops and ignores
  events, or is let go), `_task_go_to_v1` (navmesh walk with arrival radius), `_play_anim_v1` /
  `_stop_anim_v1` (loads the dictionary, then plays; 1 playing, 0 loading, -1 failed). The task and
  anim calls accept a `FREE` or claimed ped.
- `world` cash and menu services (Cash Menu): `visf_addon_player_cash_v1` / `_player_cash_take_v1` /
  `_player_cash_add_v1`, `_ped_wallet_v1` (the ped's own game cash inventory, 0 = none),
  `_wallet_cash_v1`, `_wallet_change_v1` (add or take, balance read back), `_relationship_v1`,
  `_partner_protag_v1`, `_objective_text_v1` (bottom-centre line; null clears), `_bind_label_v1` (a bind's
  label from `intimacy-keys.ini`), `_keys_dir_v1`, and the add-on menu input of
  `intimacy/src/addon_menu.rs`: `_menu_input_v1` (the menu binds held now + pressed since the last read,
  so no tap is lost between the core's input pass and the script frame), `_menu_free_v1` (nothing
  else owns the screen: no scene, modal, name box, dance, escort prompt, phone, story scene; on foot,
  not paused), `_menu_capture_v1` (while the add-on's panel is open, refreshed every frame: the core
  skips its other free-roam hotkeys and `mandy_sink::hook_control_update` switches the game's actions
  on those pad buttons off; lapses after 500 ms without a refresh, and at once when a scene or the
  name box starts).
- `world` phone app (`intimacy/src/fappages/addon_app.rs`): one add-on's home screen tile on the
  game's classifieds screens (lists, an article page with a prompt): `visf_addon_app_define_v1`,
  `_app_page_v1`, `_app_row_v1`, `_app_show_v1`, `_app_poll_v1` (see `Docs/lucia-shift.md`).
- `world` Lucia Shift services: `visf_addon_game_ms_v1`, `_club_at_v1`, `_club_name_v1`,
  `_hide_ped_v1`, `_set_ped_pos_v1`, `_in_player_group_v1`, `_set_player_group_v1`,
  `_restore_outfit_v1`, `_stage_start_v1` / `_stage_on_v1` / `_stage_stop_v1` / `_stage_tips_v1` /
  `_stage_end_reason_v1` (see `Docs/lucia-shift.md`). `_claim_ped_v1` also takes the other
  protagonist now.
- `settings`: a `Table` of rows → the mod's own Mod Settings tab and `<mod>.ini` beside `mods.ini`.
  The `.ini` is re-read within a second of a save (also in game); a menu change rewrites it. On first
  start the values come from `mods.ini` under each row's old intimacy key (`mods_ini_key`), so
  nothing is lost. The core still keeps a copy in `mods.ini`; the `.ini` wins at start.
- `addon_entry!(id, init)`: `bbc_mod_init` on Windows, plus `pengvin_addon::addon_mod!` on Linux.

PengVIn launcher rows: `pengvin_addon::addon_mod!` now calls the core's new
`visf_pengvin_bridge_v1(config)` after the mod's init, so the rows that mod registered show (and
save) in its own section of Settings > PengVIn > Mods. Before, the core mirrored rows only in its
own `register()`, which runs before any add-on loads, so ragdoll / car-wardrobe / vi-body rows never
reached the launcher. PengVIn applies its own saved copy at start (it wins over the `.ini` on
Linux).

## Child modules of upstream files

| Parent | Fork module | What it holds | Hooked from |
|---|---|---|---|
| `lib.rs` | `ambient_scene.rs` | Ambient NPC scenes (`npc_sex.rs`): start, tick, stop, speed ramp | `tick_frame` (`ambient_scene::frame`), `stop_scene` |
| `lib.rs` | `getup.rs` | Finisher frame step; End Scene with finishers; ends the scene into the limp | `tick_frame` (`getup::scene_frame`, `getup::on_end_scene_pressed`) |
| `bootycall.rs`, `scene_end.rs` | `partner_trio.rs` | Partner threesome: your partner nearby is the second trio guest when there is no second follower; Mod Settings > Threesome (`extra_switches.rs`); the guest pays after (`rewards.rs`, `Completion::partner_trio`) | `SceneGuests::from_followers` (`or_else`), `group_nearby`, `GuestId` fields `pub(crate)` |
| `lib.rs`, `mandy_sink.rs` | `name_entry.rs` | Mod Settings > Names: a row arms a rename; after the pause menu a typing box (objective-text panel) takes keyboard and `pad_name_*` input and writes `[names]` in `intimacy-extras.ini` | `lib.rs` input frame (owns input while open), `install` (`register`); `mandy_sink::hook_control_update` (full control lock); `undress/fork_pump.rs` (panel) |
| `src/lang.rs` (`tr`, `static_label`), `payload/src/lib.rs` + `pengvin/src/sdk_more.rs` (`bbc_sdk_translate_utf8`: no language gate), `mods/ui_language.rs` (asks in every language), `mods/intimacy/src/phone.rs` (rebuilds its texts on a name change) | `src/display_names.rs` | The chosen protagonist names on every VISF screen: after any translation, "Jason"/"JASON" and "Lucia"/"LUCIA" become the `[names]` ones. Fed by `extra_ini::reload`; `keep` (static rows) and a leading `AS_WRITTEN` (built texts) show a text as written (the Names tab). Renamed static labels are cached per source pointer and leaked once per set of names. Not the game's own text | one line in each |
| `src/switches.rs` | `src/fork_tabs.rs` | Mod Settings tab placement: Intimacy's `intimacy.pad_*` / `intimacy.key_*` pickers and input presets go to **Controls** | `register_choice_entry` (one line) |
| `lib.rs` | `prompt_row.rs` | Context prompt row buttons (`pad_row_*` in `intimacy-keys.ini`): rewrites `prompt.rs` slots 6-8's native controls when rebound; VIP accept follows the secondary | `prompt.rs` `set_escort_prompts` / `set_vip_prompt` (sync loop); `lib.rs` VIP input |
| `lib.rs` | `limp.rs` | After the finisher she (and he, when *His Limp Time* > 0) goes limp: `TASK_KNOCKED_OUT` called directly, IDs checked; queued by `finisher::queue_after_scene_anims`, run in `finisher::pump_script_thread_locked` | `mod limp;` |
| `lib.rs` | `scene_end.rs` | Scene-end rewards (`rewards.rs`), panic after a random partner, Quick Start nudity | `stop_scene` (`SceneEnd::take / stop_ambient / prepare / keep_nude / finish`) |
| `lib.rs` | `arrange_scene.rs` | Arrange Scene hotkey; Just Watch (`intimacy.arrange_watch`: the pair as an NPC scene, `npc_sex::watch_plan`, paid from `stop_ambient_scene`) | `tick_frame` |
| `undress/fork_pump.rs` | `lucia_stage.rs` | Lucia's stage show while playing Jason: clock-in modal, at a stage pole, the Delights cage (paired with the club's cage dancer, `strip_club::{DELIGHTS_CAGE_CENTER, CAGE_DICTS, DELIGHTS_CAGE_MOVE_CLIPS}`) or the NINE1NINE sky stage (put up on it, `escort::TWERK_MOVES`, `strip_club::NINE1NINE_STAGE_*`), moves played once each with a pause, stage crowd + bills, stage tips (Jason hype bonus), ends when Jason leaves the club and she runs after him. Finds poles from `strip_club::CLUB_VENUES[..].stage_poles` and stage dancers (`is_stage_dancer_pos`), pinned with `escort::probe_physical_stage_brass_pole`. Uses upstream's `escort::{POLE_MOVES, probe_stage_deck_floor_z, compute_pole_transforms_live, compute_native_pole_origin}` and `strip_club::{compute_crowd_watch_slots, patron_hand_throw_origin, is_patron_on_lower_floor, detect_current_club_venue, CROWD_RAIN_CLIPS, compute_stage_tip_usd}` (made `pub(crate)`). `strip_club::tick_frame` skips Jason's patron tick while its prompts are up (`lucia_stage::owns_prompts`) | `fork_pump::pump_locked` (script thread) |
| `payload/src/lib.rs` (`visf_addon_*_v1` exports), `undress/fork_pump.rs` (stale-prompt cleanup) | `addon_api.rs` | Services for the fork's add-on DLLs: `lt_held`, `lt_ped(reach)` (the person LT is on), `y_prompt(label)` / `y_pressed` (one `[Y]` on the escort row that gives way to every VISF feature), `why_not`, `ped_ref` (native entity ref, mode 0), `toast`. Call from a `bbc_sdk_script_frame_v1` callback | `payload` exports |
| — (own crate `mods/ragdoll`, `ragdoll.dll`) | `mods/ragdoll/src/lib.rs` | LT+Y Knock Down (testing, default Off), loaded by the loader's `mods\*.dll` pass (`bbc_mod_init`), runs on `bbc_sdk_script_frame_v1`, settings via `bbc_sdk_register_*`: `TASK_KNOCKED_OUT` / `_SET_DURATION` / `WAS_PED_KNOCKED_OUT` / `IS_PED_RAGDOLL` / `IS_PED_FALLING_OVER` / `SET_PED_CAN_RAGDOLL` called through their wrappers (BBCVIHook `index.inc` RVAs, embedded IDs verified first, `ambient/guard.rs`'s Context ABI). Gives way to every other prompt (`prompt::has_escort_prompts`, `lucia_stage::owns_prompts`, `bootycall::crib_prompts_visible`, clubs, scenes, missions) | `bbc_sdk_script_frame_v1` (script thread) |
| `bootycall.rs`, `lucia_stage.rs` | `look_target.rs` | Hold the Look button (`pad_look` / `look` in `intimacy-keys.ini`, default LT / the game's aim key; read per frame by `look_target::poll` next to `focus::poll`) and look at a thing: camera ray vs an upright column (stage pole, the other lead). `bootycall.rs` gates its on-foot Jason & Lucia prompts on `lt_on_ped`; `flirt.rs` stands down while `lucia_stage::owns_prompts` | one hook line in each |
| `lib.rs` | `pack_refresh.rs` | Reload packs when pack folders change | `start_scene`, `packs()` |
| `lib.rs` | `fork_settings.rs` | Mod Settings rows of fork features | `register_switches` (5 calls, at the rows' old positions so the menu order is unchanged) |
| `lib.rs`, `ambient.rs` + `ambient/guard.rs` (`story_running`: the story flag, `false` on an unknown layout) | `cash_menu::frame` | Relationship menu input: hold the pad button `open_hold_ms` to open (a tap is left to the game), KB tap; blocked and closed by the phone (`rva::is_cellphone_active`) and story missions / scripted scenes (`ambient::story_running`) | `tick_frame`; `ambient::story_running` (one wrapper), `guard::story_running` / `story_clear_checked` (split out of `free_roam`, same result) |
| `pack.rs` | `pack/folder.rs` | Loose packs: `.panim` files load without `pack.json`, unlisted files added A to Z, folder fingerprint | `load_pack_dir`, `is_pack_dir` |
| `rva.rs` | `rva/police.rs` | Cop / combat / arresting natives, `is_cop_engaged_locked` | — (re-exported) |
| `rva.rs` | `rva/mission_entity.rs` | Claim / release mission entities | — |
| `rva.rs` | `rva/cash.rs` | Cash inventory read / add / remove | — |
| `rva.rs` | `rva/relationship.rs` | Jason-Lucia relationship score | — |
| `audio.rs` | `audio/own_voice.rs` | Own-voice fallback for NPCs that reject VOFX banks | `tick_actor` |
| `audio.rs` | `audio/voice_banks.rs` | Intense cues and bank ranges per voice | — |
| `audio.rs` | `audio/speech_turns.rs` | One-shot / bark turn-taking timings | — |
| `mouse.rs` | `mouse/win32.rs`, `mouse/host_feed.rs` | PengVIn port: Raw Input on Windows, host-fed mouse on Linux | `mod` lines (cfg-gated) |
| `undress.rs` | `undress/test_nude.rs` | Test-button nudity list | `request_restore_all`, `forget_destroyed_ped` |
| `undress.rs` | `undress/nude_check.rs` | `is_ped_nude` | — |
| `undress.rs` | `undress/strip_rules.rs` | Women keep accessories / shoes | `request_strip`, `enforce_keep_stripped` |
| `undress.rs` | `undress/restore_keep.rs` | Restore all but one nude woman | `stop_scene` |
| `undress.rs` | `undress/destroyed_ped.rs` | Forget a ped the game deletes | `hook_destroy_ped` |
| `undress.rs` | `undress/fork_pump.rs` | Script-thread work of fork modules | `script_frame` (one `has_work` / `pump_locked` pair) |
| `undress.rs` | `undress/toast_names.rs` | The player character's name in front of notification titles (the names themselves come from `lang::tr`) | `pump_one_locked` |
| `skeleton.rs` | `skeleton/tremor.rs` | Finisher tremor (clock, per-bone share) | `advance_clock`, `apply_pose_to_skeleton` |
| `skeleton.rs` | `skeleton/slap_detect.rs` | Hip-contact slap detection | `rebuild_skeleton_with_physics` |
| `escort.rs` | `escort/right_here.rs` | "Do it right here" and `in_paid_scene` | `tick_frame`, `pump_script_thread_locked` |
| `phone.rs` | `phone/fappages_text.rs` | Fappages client text conversation | phone list refresh / events |
| `fappages.rs` | `fappages/text_popup.rs` | Text popup body | `tick` |
| `fappages.rs` | `fappages/client_ping.rs` | Periodic incoming client texts while Lucia's listing is Online (upstream removed its ping toasts) | `tick` (`client_ping::tick`) |
| `prompt.rs` | `prompt/npc_offer.rs` | Show / hide / poll the Flirt slot for `npc_sex`'s "Accept His Offer" (upstream's flirt prompt is now `update_flirt_prompt` only) | — (re-exported) |
| `climax.rs` | `climax/linger.rs` | Stuck OCum stays on the recipient after the scene for its 30-60 s: binds each mark's surface frame to her `SKEL_Head` / `SKEL_Spine3` / `SKEL_Pelvis` and follows the game's live skeleton | `on_scene_stop` calls `linger::begin` instead of wiping; `lib.rs` tick calls `climax::linger_tick(now)` every frame |
| `bootycall.rs` | `bootycall/scene_info.rs` | `CompanionSource`, paid-scene checks | — |
| `strip_club.rs` | `strip_club/paid_scene.rs` | VIP paid-scene check | — |

## Still inline in upstream files (cannot move)

- **Struct fields and enum variants**, such as `SceneSession.started_ms / ambient_until_ms`,
  `EscortState.client_on_foot_tasks_cleared`, the `keybinds` `Action` / `PadAction` entries, the
  phone root-data member for the Fappages conversation, and `ThrustImpactTracker.slap`. Rust
  types are declared in one place.
- **One-line hook calls**: `sounds::fire(...)`, `voice::say(...)`, `extra_switches::get()` reads,
  `rewards::mark_*`.
- **PengVIn (Linux) port**: replacements like `extern "win64"` for `extern "system"/"C"`,
  `platform::key_down` for `GetAsyncKeyState`, and `cfg(windows)` splits in `dualsense.rs`,
  `gamepad.rs`, `haptics.rs`, `mandy_sink.rs`, `strangers_textures.rs`, `pack.rs::self_module_dir`,
  and the core `src/` crate. These change upstream lines in place.
- **Upstream code generalized for fork callers**: `load_pack_dir` now calls `folder::load_stage`;
  `ThrustImpactTracker::step_with`; `open_escort_booking_chat_from`.

## Upstream sources

The fork merges two upstreams by fxceless:

- **fxceless/VISF** (git remote `upstream`): the standalone VISF repo.
- **fxceless/bbc-mods** (`D:\CodeStuff\GTAVI-dev-mods\bbc-mods`): carries a newer copy of VISF in
  `mods/intimacy` and of the core in `src/`. Merge it with a 3-way merge per file: base = the last
  VISF upstream commit both share, theirs = bbc-mods' `mods/intimacy`, `src/`, `loader/` and
  `payload/src/self_bootstrap.rs`. VISF keeps its own layout: packs in the repo-root `packs/`,
  climax clips and OCum assets in `mods/intimacy/climax/` (shipped as `mods\intimacy\climax\`).
- `payload/src/lib.rs` carries bbc-mods' `bbc_sdk_*` C-ABI exports, so VI-Body, Car Wardrobe and
  Lucia Emotes DLLs can use VISF's `bbc_mods.dll` as their core. bbc-mods' Classic Mode, First
  Person and Undress-Wardrobe are not part of VISF's payload.
- Endings follow the finisher, and upstream's `climax.rs` / its `tick_frame` block stay exactly as
  upstream wrote them. From fork files only: `finisher.rs` calls the public
  `climax::trigger_climax` at its climax beat (OCum effect), and `getup::scene_frame` keeps
  climax's Auto-Climax Timer on Manual and End Scene After Climax off while finishers are on.
  Side effects of using only the public API: climax's peak moan and its speed envelope still
  play with the OCum burst, and the Climax key (C / LB+RS) is still upstream's paired climax clip.
- The finisher's climax clip: at the climax beat `finisher.rs` asks for the clip
  (`finisher::ClipState`); `getup::finisher_clip_step` (player and NPC scenes) starts it with
  `lib.rs`'s own `activate_climax_body_clip` only when the stage has an exact `<pack>__<stage>`
  clip (no legacy fallback), returns to the loop with `restore_stage_after_climax` at its last
  frame, and the recovery counts from there. No upstream code changed for it.

## Linux (PengVIn) build

Upstream files that call Win32 directly build on Linux through fork look-alikes, with only a
`#[cfg(windows)]` / `#[cfg(not(windows))]` pair on their `use` line:

| Fork file | Stands in for | Used by (upstream) |
|---|---|---|
| `mods/intimacy/src/win_compat.rs` | `ReadProcessMemory`, `GetCurrentProcess`, `VK_*` key codes | `ambient/guard.rs`, `live_mesh.rs`, `focus.rs`, `prompt.rs`, `outfit.rs` |
| `mods/intimacy/src/vip_hud_off.rs` | `vip_hud.rs` (GDI screen reads): never samples | `encore.rs`, `vip_cash.rs` |
| `mods/intimacy/src/ocum_d3d12_off.rs` | `ocum_d3d12.rs` + `present_queue.rs` (D3D12 / DXGI): OCum off | `climax.rs`, `lib.rs` |
| `src/pause_entries.rs` (`is_committed_exec`, Linux twin) | `VirtualQuery` | the same file |

### Separate mods on Linux

Each Windows DLL is its own PengVIn mod folder, so players still pick them one by one:

| Folder (`<title.mods>/`) | Library | Source | Notes |
|---|---|---|---|
| `bbc-mods/` | `libbbc_mods.so` | `pengvin/` | the core: VISF + Undress Wardrobe + the full BBC SDK (`pengvin/src/sdk_more.rs`) |
| `ragdoll/` | `libragdoll.so` | `mods/ragdoll/` | `requires = ["bbc-mods"]` |
| `witness/` | `libwitness.so` | `mods/witness/` (+ `mods/addon-sdk`) | `requires = ["bbc-mods"]` |
| `sex-crowd/` | `libsex_crowd.so` | `mods/sex-crowd/` (+ `mods/addon-sdk`) | `requires = ["bbc-mods"]` |
| `lucia-shift/` | `liblucia_shift.so` | `mods/lucia-shift/` (+ `mods/addon-sdk`) | `requires = ["bbc-mods"]` |
| `car-wardrobe/` | `libcar_wardrobe.so` | `mods/car-wardrobe/` (copy of upstream's) | `requires = ["bbc-mods"]` |
| `vi-body/` | `libvi_body.so` | `mods/vi-body/` | `requires = ["bbc-mods"]`; `build.rs` wraps `acosf` / `asinf` / `atan2f` (glibc) |

Shared Linux glue:

- `pengvin/addon/` (`pengvin_addon`): `addon_mod!(id, bbc_mod_init)` turns a mod's `bbc_mod_init` into a PengVIn entry (finds the core with `dlopen(.../bbc-mods/libbbc_mods.so)`); `win32` look-alikes with windows-sys signatures (`ReadProcessMemory` = `process_vm_readv`, `VirtualQuery` / `VirtualProtect` from `/proc/self/maps`, `VirtualAlloc` = `mmap`, `GetAsyncKeyState` / `XInputGetState` = PengVIn input, `GetModuleHandleA("bbc_mods.dll")` = the core); `log_file(name)` = `.pengvin/logs/<name>`; feature `glibc-wrap`.
- `pengvin_addon::detour(target, entry, hook, original)`: a mod's detour through its own PengVIn host (`install_detour_into`, or chain in front of an existing `E9` / `FF 25` jump through `alloc_near_stub`). VI-Body's and Car Wardrobe's `detour_or_chain` call it on Linux: their own `VirtualAlloc`-near-the-title search finds nothing there (PengVIn holds that range).
- `pengvin/windows-sys-shim/`: a crate named `windows_sys` re-exporting those under windows-sys's module paths. A mod adds it for `cfg(not(windows))` and builds unchanged; a Win32 call it lacks fails the Linux build.
- In upstream code the only edits are hook lines: `extern "system"` → `extern "win64"` on game routines and hooks (the same ABI on Windows x64), `#[cfg]` pairs on `use` lines, and `.hidden` for `global_asm!` stubs that `jmp [rip + STATIC]`.

After each upstream merge, check that Linux still builds (a new direct Win32 call breaks it):

```
wsl.exe -d Ubuntu -- bash -lc 'cd /mnt/d/CodeStuff/GTAVI-dev-mods/VISF && cargo check --manifest-path pengvin/Cargo.toml --target-dir /tmp/visf-linux-check'
```

`VISF-packager-linux.ps1` builds all six and checks each `.so` (glibc version, `pengvin_mod_entry`, `mod.toml` library name).

Known on Linux: two upstream intimacy tests use Windows paths and fail there (`sounds::tests::entry_paths_resolve_relative_to_the_sounds_folder`, `strangers_textures::tests::run_uses_only_the_launcher_target`); the packager runs the tests on Windows.

## intimacy kino (butt smack, oral sounds)

- `mods/intimacy/src/kino/`: `butt_smack.rs` (Y alone in a scene where one actor is behind the other: that actor's nearer hand swings onto the nearer cheek, then a `butt-smack*.wav` (or `slap::trigger` without any) plus the thrust jiggle; own chained crSkeleton hooks), `suck.rs` (`suck*.wav` from `mods\intimacy\sounds\` on each inward stroke of oral stages where actor 1 gives, one at a time, never cut off), `wav.rs` (WAV decode, `<prefix>*.wav` clip sets, PlaySound one-voice player), `guard.rs` (panic guard: logged once, no toast). `body_physics.rs` (always-on breast/butt springs outside scenes on the player and up to 4 nearby women, world-motion driven; own chained crSkeleton hooks; `kino::frame` from `tick_frame`).
- Mod Settings > Intimacy: Butt Smack (Y), Butt Smack Strength, Butt Smack Sound Volume, Oral Sounds, Oral Sound Volume (1% .. 100%), Body Physics (outside scenes), Body Physics: Breast / Butt Strength (0-200%).
- Upstream lines: `mod kino;`, `kino::install(base)`, `kino::tick(...)` in `lib.rs`; `KinoScene` / `kino_scene` / `kino_butt_impact` at the end of `skeleton.rs`.
