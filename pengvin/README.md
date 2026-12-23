# VISF on PengVIn (native Linux)

`libvisf.so`: VISF built as a native mod for [PengVIn](https://git.gtahub.st/Panzanella/PengVIn), the Linux-only host for the Xbox title (build **1.0.2.1**). No Wine or Proton is involved. The gameplay code is the same as in the Windows `bbc_mods.dll`; this crate only replaces the host glue.

## Requirements

- PengVIn with Native Mod ABI **1.4** or later (commit `bd66bed` / workspace 0.3.0 or newer), with `title.mods` set.
- Game executable `game_scarlett_master.exe` **1.0.2.1**. Every VISF hook checks its entry bytes before patching, so a different build installs nothing.
- To build: Rust 1.98+, a C toolchain (`cc`), and git access to the PengVIn repo for the `pengvin-mod` crate.

## Build and install

**From Windows (WSL):** run `.\VISF-packager-linux.ps1 -Label <name>` in the repo root. It checks WSL, Rust and the C compiler, runs the tests, builds `libvisf.so` inside WSL Ubuntu, and writes `dist\linux\VISF-<version>-<label>\visf\` plus a `.zip` to unzip into `title.mods`.

**On Linux:**

```sh
# Build libvisf.so and assemble dist/visf/
sh pengvin/package.sh

# ...or build and install straight into PengVIn's mods folder (title.mods)
sh pengvin/package.sh ~/Games/PengVIn/mods
```

Resulting layout:

```
<title.mods>/
  visf/
    mod.toml          # library = "libvisf.so", abi = "1.4"
    libvisf.so
    packs/            # the 14 drop-in .panim packs
  .pengvin/
    config/visf.toml  # PengVIn's copy of VISF settings
    data/visf/        # mods.ini, intimacy-keys.ini (VISF's own settings files)
    logs/visf.log     # VISF log
```

1. Set the mods folder in `~/.config/PengVIn/config.toml`:
   ```toml
   [title]
   mods = "/home/you/Games/PengVIn/mods"
   ```
2. Enable **VISF** in PengVIn's launcher. Toggles take effect at the next launch.
3. In game, turn on **Intimacy Framework** in **Pause → Mod Settings → Intimacy**, or in **Settings → PengVIn → Mods → VISF**. The two stay in sync.

To build against a local PengVIn checkout instead of the pinned git revision, see the `[patch]` note at the top of [Cargo.toml](Cargo.toml).

## Windows build vs. PengVIn build

| | Windows (LARP / VODKA) | PengVIn |
|---|---|---|
| Loading | `xinput1_4.dll` proxy → `bbc_mod_init` | PengVIn `dlopen`s `libvisf.so` → `pengvin_mod_entry` (pre-boot) |
| Hooks | VISF's own inline detours | `hooks.install_detour_into`, chaining ahead of existing `E9`/`FF 25` jumps |
| Keyboard / mouse buttons | `GetAsyncKeyState` | `input.is_key_down` (Win32 VK codes) + `on_mouse` buttons |
| Mouse look / wheel | Raw Input | `on_mouse` deltas; wheel notches × 120 |
| Controller | XInput | `input.pad_state`, mapped to XInput masks |
| Memory writes | `VirtualProtect` | `memory.write`, falling back to `mprotect` |
| Settings files | `<launcher root>/mods.ini`, `intimacy-keys.ini` | `<title.mods>/.pengvin/data/visf/` |
| Packs | `mods/intimacy/packs/` | `<title.mods>/visf/packs/` |
| Log | `logs/visf.log` | `<title.mods>/.pengvin/logs/visf.log` |

The OS-specific code lives in [`src/platform.rs`](../src/platform.rs) (`bbc_mods::platform`), with `cfg(windows)` / `cfg(not(windows))` backends. All calls into the title, and all hooks it calls, are `extern "win64"`.

## Known gaps

- **Keycap icons in prompts:** on Windows, VISF reads VODKA's `bindings.ini` / LARP's `controls.ini` to draw the exact keycaps. PengVIn has no such file, so prompts show VISF's default keycaps.
- **Patchers:** `Pester-UI-Patcher` and `Mandy-Areola-Patcher` have no Windows code. Build them on Linux with `cargo build --release --manifest-path tools/<name>/Cargo.toml`. Their file-picker dependency (`rfd`) needs the GTK3/Wayland development packages, e.g. `libgtk-3-dev libwayland-dev pkg-config` on Debian/Ubuntu. Then run them in CLI mode with your game folder: `Pester-UI-Patcher --patch <game-dir>` and `Mandy-Areola-Patcher --patch <game-dir>` (`--status` / `--restore` also work).
- **Untested in game.** This build type-checks against the Linux target, and the Windows build still passes its tests. Check `.pengvin/logs/visf.log` on first launch: each hook logs whether it was installed.
