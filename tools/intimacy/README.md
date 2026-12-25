# the Xbox title Intimacy Framework — Animation Pack Authoring Guide

This toolchain converts paired two-character Blender animations (authored from scratch or retargeted from Skyrim XP32, Sims 4, GTA V, or Mixamo rigs) into compact `.panim` binary files loaded at runtime by `bbc-mods/mods/intimacy`.

## Folder Layout (Drop-in Packs)

Place animation packs in `<launcher_dir>\..\mods\intimacy\packs\<pack_id>\` (or set `BBC_INTIMACY_PACKS=<dir>`):

```text
mods/intimacy/packs/
  mandy_bedroom_core/
    pack.json
    stage0_foreplay.panim
    stage1_position_a.panim
    stage2_position_b.panim
    stage3_position_c.panim
```

## Quick Start (Retargeting a Pack in Blender)

1. Export the the Xbox title template rig and bone-mapping presets once:
   ```powershell
   python tools\intimacy\export_rigs.py
   ```
   This writes `tools\intimacy\rigs\retarget_presets.json` (Skyrim XP32 / Sims 4 / Mixamo -> the Xbox title `SKEL_*`) and exports the `fr1` template rig.
2. In Blender, duplicate the the Xbox title rig into two armatures named `Actor0_Jason` and `Actor1_Mandy` (standing on `Z = 0` relative to the bed anchor).
3. Import your source paired animation (e.g., Skyrim `.hkx` converted to `.fbx`, Sims 4 `.blend`, or GTA V `.ycd` via Sollumz) and retarget onto `Actor0_Jason` and `Actor1_Mandy` using Rokoko Studio Live (free Blender add-on) or Auto-Rig Pro with the bone names from `retarget_presets.json`.
4. Export both armatures + their baked animation to a single `.glb` (glTF 2.0 Binary, with Animations checked).
5. Compile `.glb` -> `.panim`:
   ```powershell
   python tools\intimacy\compile_pack.py --glb my_position.glb --out mods\intimacy\packs\my_pack\stage1.panim --fps 30
   ```
6. Add the stage entry to `pack.json` and test in-game! Use the live alignment nudge controls (`Numpad 4/6/8/2/7/9` or Mod Settings) to fine-tune actor offsets without reopening Blender.

## Building a Two-Person Stage From One Mocap File

For a `.glb` holding two Mixamo-style armatures (`Person 1` / `Person 2`, bones `Hips`, `Spine`,
`LeftUpLeg`, ...), such as `tools\Glb-clean\doggyStyle.glb`:

```powershell
python tools\intimacy\build_pair_from_mocap.py --glb tools\Glb-clean\doggyStyle.glb --out packs\billyy_extended\01_doggy.panim
```

- **Who is who:** the one lying / on all fours at frame 0 becomes the female rig (actor1). Override with `--male "Person 1"` or `--female "Person 2"`.
- **Placement:** both share one turn, scale and origin, so their spacing from the mocap is kept. The receiver faces the packs' forward and the hips' midpoint sits on the anchor.
- **Loop:** the last 15 frames ease into frame 0 (`--seam-frames`, `--no-loop` for a one-shot).
- **Why not `compile_pack.py`:** it keeps only `SKEL_*` / `FB_*` / `PH_*` bones, so Mixamo files come out as empty 96-byte clips.

## Making a Stage's Finish Clip From a Template

Every two-person stage needs a matched finish in `mods\intimacy\climax\{pack}__{stage}.panim` (plus an
entry in that folder's `pack.json`). To make one, move an existing finish whose actors stand the same
way onto the new stage's first frame:

```powershell
python tools\intimacy\build_finish_from_template.py --stage packs\billyy_extended\01_doggy.panim --template mods\intimacy\climax\mandy_bedroom_core__08_doggystyle_slow.panim --out mods\intimacy\climax\billyy_extended__01_doggy.panim
```

Each bone keeps the template's push-in, shakes and pull-out, measured from the template's first
frame; the result starts and ends on the stage's frame 0. Rebuild it whenever the stage clip changes.

## Building the Post-Finisher Get-Up From Mocap

The get-up that plays after a finisher comes from two single-actor mocap `.glb` files (Mixamo-style
bone names: `Hips`, `Spine`, `LeftUpLeg`, `LeftHandIndex1`, ...), retargeted onto the `SKEL_*` rigs:

```powershell
python tools\intimacy\build_getup_from_mocap.py --report
#   --male   tools\Glb-clean\male-getup.glb     (default)
#   --female tools\Glb-clean\female-getup.glb   (default)
# writes mods\intimacy\assets\getup.panim (embedded in the DLL)
#    and packs\after-finisher\getup.panim  (loaded instead when present: no rebuild needed)
cargo build --release --manifest-path payload\Cargo.toml
```

- **Starting poses:** the male clip should start kneeling. The female clip should start lying down: her head is pointed away from him.
- **Length:** the shorter clip holds its last frame until the longer one ends.
- **Why `compile_pack.py` gave empty files:** it keeps only `SKEL_*` / `FB_*` / `PH_*` bones, so these rigs need this script.

## Rebuilding the Old Pose-Blend Get-Up Clip (superseded)

The get-up that plays after a finisher (male: kneel -> one knee -> stand; female: prone -> all fours ->
kneel -> one knee -> stand) is generated from poses in `packs/` and embedded in the DLL:

```powershell
python tools\intimacy\build_getup_clip.py --report   # writes mods\intimacy\assets\getup.panim
cargo build --release --manifest-path payload\Cargo.toml
```

Key poses, their timing and the floor height are at the top of `keyframes()` in the script.

## Rebuilding the three Foot Play additions

From the VISF repository root, point `--sources` at the folders holding your original Anub, Billyy, Drago, FlufyFox and Open Animations RE archives. The rig directory needs `skeleton.hkx` and `skeleton_female.hkx`.

```powershell
python tools/intimacy/expand.py --sources ./archives --rigs ./rigs/skyrim --out ./rebuilt --packs foot_balance foot_edge foot_tandem
```

The builder checks the source tracks against the hashes in `foot_alignment.py` before applying the fitted rotations and root positions. If the tracks change, review the fit against the new motion. Omitting `--packs` rebuilds every pack listed in `expand.py` and also requires Open Animations 3P Plus.

## Generating the Built-in Verification Pack

```powershell
python tools\intimacy\compile_pack.py --generate-sample mods\intimacy\packs
```
