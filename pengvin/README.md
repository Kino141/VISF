# VISF on PengVIn (native Linux)

`libbbc_mods.so`: VISF built as a native mod for [PengVIn](https://git.gtahub.st/Panzanella/PengVIn), the Linux-only host for the Xbox title (build **1.0.2.1**). No Wine or Proton is involved. The gameplay code is the same as in the Windows `bbc_mods.dll`; this crate only replaces the host glue.

**VISF is the BBC Mods core on Linux.** It installs as `<title.mods>/bbc-mods/libbbc_mods.so`, the folder and library the PengVIn builds of the separate BBC mods (**VI-Body**, **Ragdoll**, **Car Wardrobe**, and others; they declare `requires = ["bbc-mods"]`) look for. It exports the same C SDK as the Windows `bbc_mods.dll` (`bbc_sdk_*`, `bbc_wardrobe_*_v1`, the `_v1` renderer / pose / pause / notice / phone ... APIs, `visf_addon_*_v1`, `visf_sound_event`), so their switches appear in the same **Pause → Mod Settings** screen.

**The separate mods are built here too**, each its own folder so players pick which to run: `ragdoll/`, `car-wardrobe/`, `vi-body/` (see `Docs/fork-modules.md`, "Separate mods on Linux").

- **Replaces the bbc-mods repo's own core.** That core bundles an older VISF; install only one `bbc-mods/` folder.
- **Included:** the Undress & Character Swap Wardrobe and its exports (`bbc_wardrobe_preview_v1`, `bbc_wardrobe_naked_v1`), so VI-Body's wardrobe preview and naked wardrobe work.
- **Not included:** BBCVIHook / `zz_BBCVIFrame.dll` (a Windows plugin host), the OCum effect and the strip-club VIP HUD (D3D12 / GDI).

## Requirements

- PengVIn with Native Mod ABI **1.4** or later (commit `bd66bed` / workspace 0.3.0 or newer), with `title.mods` set.
- Game executable `game_scarlett_master.exe` **1.0.2.1**. Every VISF hook checks its entry bytes before patching, so a different build installs nothing.
- To build: Rust 1.98+, a C toolchain (`cc`), and git access to the PengVIn repo for the `pengvin-mod` crate.

## Build and install

**From Windows (WSL):** run `.\VISF-packager-linux.ps1 -Label <name>` in the repo root. It checks WSL, Rust and the C compiler, runs the tests, builds `libbbc_mods.so` inside WSL Ubuntu, checks it exports the SDK, and writes `dist\linux\VISF-<version>-<label>\` (`bbc-mods\`, `ragdoll\`, `car-wardrobe\`, `vi-body\`) plus a `.zip` to unzip into `title.mods`. It also checks each `.so` against PengVIn's glibc minimum.

**On Linux:**

```sh
# Build libbbc_mods.so and assemble dist/bbc-mods/
sh pengvin/package.sh

# ...or build and install straight into PengVIn's mods folder (title.mods)
sh pengvin/package.sh ~/Games/PengVIn/mods
```

Resulting layout:

```
<title.mods>/
  bbc-mods/
    mod.toml              # library = "libbbc_mods.so", abi = "1.4"
    libbbc_mods.so
    packs/                # the drop-in .panim packs
  ragdoll/, car-wardrobe/, vi-body/   # optional: the separate mods, each mod.toml + lib*.so
                        # (vi-body keeps presets in <game>/mods/body_studio, as on Windows)
  .pengvin/
    config/bbc-mods.toml  # PengVIn's copy of the Mod Settings switches
    data/bbc-mods/        # mods.ini, intimacy-keys.ini, intimacy-tuning.ini
    logs/bbc-mods.log     # the log
```

1. Set the mods folder in `~/.config/PengVIn/config.toml`:
   ```toml
   [title]
   mods = "/home/you/Games/PengVIn/mods"
   ```
2. Delete an old `visf/` folder from an earlier VISF install (two copies would both hook the game). On first launch, settings from `.pengvin/data/visf/` are copied to `.pengvin/data/bbc-mods/`.
3. Enable **BBC Mods (VISF)** in PengVIn's launcher. Toggles take effect at the next launch.
4. In game, turn on **Intimacy Framework** in **Pause → Mod Settings → Intimacy**, or in **Settings → PengVIn → Mods**. The two stay in sync.

To build against a local PengVIn checkout instead of the pinned git revision, see the `[patch]` note at the top of [Cargo.toml](Cargo.toml).

## Windows build vs. PengVIn build

| | Windows (LARP / VODKA) | PengVIn |
|---|---|---|
| Loading | `xinput1_4.dll` proxy → `bbc_mod_init` | PengVIn `dlopen`s `bbc-mods/libbbc_mods.so` → `pengvin_mod_entry` (pre-boot) |
| Hooks | VISF's own inline detours | `hooks.install_detour_into`, chaining ahead of existing `E9`/`FF 25` jumps |
| Keyboard / mouse buttons | `GetAsyncKeyState` | `input.is_key_down` (Win32 VK codes) + `on_mouse` buttons |
| Mouse look / wheel | Raw Input | `on_mouse` deltas; wheel notches × 120 |
| Controller | XInput | `input.pad_state`, mapped to XInput masks |
| Memory writes | `VirtualProtect` | `memory.write`, falling back to `mprotect` |
| Settings files | `<launcher root>/mods.ini`, `intimacy-keys.ini` | `<title.mods>/.pengvin/data/bbc-mods/` |
| Packs | `mods/intimacy/packs/` | `<title.mods>/bbc-mods/packs/` |
| Log | `logs/visf.log` | `<title.mods>/.pengvin/logs/bbc-mods.log` |

The OS-specific code lives in [`src/platform.rs`](../src/platform.rs) (`bbc_mods::platform`), with `cfg(windows)` / `cfg(not(windows))` backends. All calls into the title, and all hooks it calls, are `extern "win64"`.

## Known gaps

- **Keycap icons in prompts:** on Windows, VISF reads VODKA's `bindings.ini` / LARP's `controls.ini` to draw the exact keycaps. PengVIn has no such file, so prompts show VISF's default keycaps.
- **Patchers:** `Pester-UI-Patcher` and `Mandy-Areola-Patcher` have no Windows code. Build them on Linux with `cargo build --release --manifest-path tools/<name>/Cargo.toml`. Their file-picker dependency (`rfd`) needs the GTK3/Wayland development packages, e.g. `libgtk-3-dev libwayland-dev pkg-config` on Debian/Ubuntu. Then run them in CLI mode with your game folder: `Pester-UI-Patcher --patch <game-dir>` and `Mandy-Areola-Patcher --patch <game-dir>` (`--status` / `--restore` also work).
- **Untested in game.** This build type-checks against the Linux target, and the Windows build still passes its tests. Check `.pengvin/logs/bbc-mods.log` on first launch: each hook logs whether it was installed.
