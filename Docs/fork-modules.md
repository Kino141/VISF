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

## Fork-only files (whole modules)

`finisher.rs`, `tuning.rs`, `sounds.rs`, `npc_sex.rs`, `ini_menu.rs`, `cash_menu.rs`, `slap.rs`,
`voice.rs`, `cheer.rs`, `witness.rs`, `strangers_frame.rs`.

## Child modules of upstream files

| Parent | Fork module | What it holds | Hooked from |
|---|---|---|---|
| `lib.rs` | `ambient_scene.rs` | Ambient NPC scenes (`npc_sex.rs`): start, tick, stop, speed ramp | `tick_frame` (`ambient_scene::frame`), `stop_scene` |
| `lib.rs` | `getup.rs` | Get-up clip after the finisher; finisher frame step; End Scene with finishers | `tick_frame` (`getup::scene_frame`, `getup::on_end_scene_pressed`) |
| `lib.rs` | `scene_end.rs` | Scene-end rewards, panic after a random partner, Quick Start nudity | `stop_scene` (`SceneEnd::take / stop_ambient / prepare / keep_nude / finish`) |
| `lib.rs` | `arrange_scene.rs` | Arrange Scene hotkey | `tick_frame` |
| `lib.rs` | `test_strip.rs` | LT+Y test strip | `tick_frame` (`test_strip::frame`) |
| `lib.rs` | `pack_refresh.rs` | Reload packs when pack folders change | `start_scene`, `packs()` |
| `lib.rs` | `fork_settings.rs` | Mod Settings rows of fork features | `register_switches` (5 calls, at the rows' old positions so the menu order is unchanged) |
| `lib.rs` | `cash_menu::frame` | Relationship menu input | `tick_frame` |
| `pack.rs` | `pack/folder.rs` | Loose packs: `.panim` files load without `pack.json`, unlisted files added A to Z, folder fingerprint | `load_pack_dir`, `is_pack_dir` |
| `rva.rs` | `rva/police.rs` | Cop / combat / arresting natives, `is_cop_engaged_locked` | — (re-exported) |
| `rva.rs` | `rva/mission_entity.rs` | Claim / release mission entities | — |
| `rva.rs` | `rva/cash.rs` | Cash inventory read / add / remove | — |
| `rva.rs` | `rva/relationship.rs` | Jason-Lucia relationship score | — |
| `rva.rs` | `rva/health.rs` | `CHealthData` invincibility (Afterglow) | — |
| `rva.rs` | `rva/ptfx_extra.rs` | Tinted / checked / bone-attached particle spawns | — |
| `audio.rs` | `audio/own_voice.rs` | Own-voice fallback for NPCs that reject VOFX banks | `tick_actor` |
| `audio.rs` | `audio/voice_banks.rs` | Intense cues and bank ranges per voice | — |
| `audio.rs` | `audio/speech_turns.rs` | One-shot / bark turn-taking timings | — |
| `mouse.rs` | `mouse/win32.rs`, `mouse/host_feed.rs` | PengVIn port: Raw Input on Windows, host-fed mouse on Linux | `mod` lines (cfg-gated) |
| `undress.rs` | `undress/test_nude.rs` | Test-button nudity list | `request_restore_all`, `forget_destroyed_ped` |
| `undress.rs` | `undress/nude_check.rs` | `is_ped_nude` | — |
| `undress.rs` | `undress/strip_rules.rs` | Women keep accessories / shoes | `request_strip`, `enforce_keep_stripped` |
| `undress.rs` | `undress/restore_keep.rs` | Restore all but one nude woman | `stop_scene` |
| `undress.rs` | `undress/destroyed_ped.rs` | Forget a ped the game deletes | `hook_destroy_ped` |
| `undress.rs` | `undress/fork_pump.rs` | Script-thread work of fork modules | `hook_unlock` (one `has_work` / `pump_locked` pair) |
| `undress.rs` | `undress/toast_names.rs` | Character names in notifications | `pump_one_locked` |
| `skeleton.rs` | `skeleton/tremor.rs` | Finisher tremor (clock, per-bone share) | `advance_clock`, `apply_pose_to_skeleton` |
| `skeleton.rs` | `skeleton/slap_detect.rs` | Hip-contact slap detection | `rebuild_skeleton_with_physics` |
| `skeleton.rs` | `skeleton/contact.rs` | Contact point / anal-stage check | — |
| `escort.rs` | `escort/right_here.rs` | "Do it right here" and `in_paid_scene` | `tick_frame`, `pump_script_thread_locked` |
| `phone.rs` | `phone/fappages_text.rs` | Fappages client text conversation | phone list refresh / events |
| `fappages.rs` | `fappages/text_popup.rs` | Text popup body | `tick` |
| `bootycall.rs` | `bootycall/scene_info.rs` | `CompanionSource`, paid-scene checks | — |
| `strip_club.rs` | `strip_club/paid_scene.rs` | VIP paid-scene check | — |

## Still inline in upstream files (cannot move)

- **Struct fields and enum variants**, such as `SceneSession.started_ms / ambient_until_ms`,
  `EscortState.client_on_foot_tasks_cleared`, the `keybinds` `Action` / `PadAction` entries, the
  phone root-data member for the Fappages conversation, and `ThrustImpactTracker.slap`. Rust
  types are declared in one place.
- **One-line hook calls**: `sounds::fire(...)`, `voice::say(...)`, `tuning::get()` reads,
  `finisher::mark_*`.
- **PengVIn (Linux) port**: replacements like `extern "win64"` for `extern "system"/"C"`,
  `platform::key_down` for `GetAsyncKeyState`, and `cfg(windows)` splits in `dualsense.rs`,
  `gamepad.rs`, `haptics.rs`, `mandy_sink.rs`, `strangers_textures.rs`, `pack.rs::self_module_dir`,
  and the core `src/` crate. These change upstream lines in place.
- **Upstream code generalized for fork callers**: `load_pack_dir` now calls `folder::load_stage`;
  `ThrustImpactTracker::step_with`; `open_escort_booking_chat_from`.

## Known upstream issue

Upstream's `ambient/guard.rs` uses `windows_sys` directly, so the intimacy crate does not build
for `x86_64-unknown-linux-gnu` (PengVIn) until it is ported to `bbc_mods::platform`.
