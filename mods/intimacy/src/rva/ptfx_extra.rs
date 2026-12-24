//! Extra particle effects: tinted, checked and bone-attached spawns (finisher mess).
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// `_START_PARTICLE_FX_NON_LOOPED_ON_ENTITY_BONE` body (`0x143C22240`, from handler `0x143C17950`,
/// hash `0x57CE79C1E5D77DA6`, verified against 1.0.2.1): `fn(effect, &ent_ref16, bone_index,
/// &offset4, &rot4, scale, axis_x, axis_y, axis_z, 0)`. Same inner spawn as the coord version
/// (`0x143C220E0`, entity branch on), so the one-shot tint applies too. The effect is attached to
/// the bone: it moves with her. Offset and rotation are in the bone's space; `bone_index -1` = root.
pub const RVA_START_PTFX_NL_ON_ENT_BONE: usize = 0x03C2_2240;
pub const ENTRY_START_PTFX_NL_ON_ENT_BONE: &[u8] = &[0x56, 0x53, 0x48, 0x81, 0xEC, 0x98, 0x00, 0x00, 0x00, 0x48, 0x8B, 0x84, 0x24, 0xD0, 0x00, 0x00, 0x00];

/// Tints and fades the next non-looped effect spawned (`SET_PARTICLE_FX_NON_LOOPED_COLOUR` /
/// `_ALPHA`). `rgb[0] < 0` or `alpha < 0` leaves that part as the effect's own. Only plain float
/// stores in the game; the spawn consumes and resets them.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`, right before the spawn it is for.
pub unsafe fn set_next_ptfx_tint_locked(rgb: [f32; 3], alpha: f32) {
    let b = base();
    if b == 0 {
        return;
    }
    // SAFETY: both bodies verified in `verify_all_entries`; each only stores its float arguments.
    unsafe {
        if rgb[0] >= 0.0 && rgb.iter().all(|c| c.is_finite()) {
            let colour: unsafe extern "win64" fn(f32, f32, f32) = std::mem::transmute(b + RVA_SET_PTFX_NL_COLOUR);
            colour(rgb[0], rgb[1], rgb[2]);
        }
        if alpha >= 0.0 && alpha.is_finite() {
            let fade: unsafe extern "win64" fn(f32) = std::mem::transmute(b + RVA_SET_PTFX_NL_ALPHA);
            fade(alpha);
        }
    }
}

/// Like [`spawn_ptfx_at_coord_locked`], but returns what the game reported:
/// `START_PARTICLE_FX_NON_LOOPED_AT_COORD` returns a BOOL (`false` for an unknown effect name or an
/// asset that is not loaded). `None` = not called (no script handler / bad input).
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
pub unsafe fn spawn_ptfx_at_coord_checked_locked(
    asset_hash: u32,
    effect_hash: u32,
    pos: Vec3,
    rot_deg: Vec3,
    scale: f32,
) -> Option<bool> {
    let b = base();
    if b == 0
        || asset_hash == 0
        || effect_hash == 0
        || !(pos.x.is_finite() && pos.y.is_finite() && pos.z.is_finite())
        || !unsafe { has_current_script_handler_locked() }
    {
        return None;
    }
    #[repr(C, align(16))]
    struct Vec4A([f32; 4]);
    let p4 = Vec4A([pos.x, pos.y, pos.z, 0.0]);
    let r4 = Vec4A([rot_deg.x, rot_deg.y, rot_deg.z, 0.0]);
    let use_asset: unsafe extern "win64" fn(u32) = unsafe { std::mem::transmute(b + RVA_USE_PTFX_ASSET) };
    let start_fx: unsafe extern "win64" fn(u32, *const [f32; 4], *const [f32; 4], f32, u8, u8, u8, u32) -> u8 =
        unsafe { std::mem::transmute(b + RVA_START_PTFX_NL_COORD) };
    unsafe {
        use_asset(asset_hash);
        Some(start_fx(effect_hash, &p4.0, &r4.0, scale, 0, 0, 0, 0) != 0)
    }
}

/// Spawns a non-looped effect attached to `ent`'s bone `bone_tag`, at `offset` (metres, bone
/// space). Returns `false` if the bone or entity could not be resolved.
///
/// # Safety
/// Script thread, under `RVA_NATIVES_LOCK`.
pub unsafe fn spawn_ptfx_on_entity_bone_locked(
    asset_hash: u32,
    effect_hash: u32,
    ent: usize,
    bone_tag: u32,
    offset: Vec3,
    rot_deg: Vec3,
    scale: f32,
) -> bool {
    let b = base();
    if b == 0 || asset_hash == 0 || effect_hash == 0 || !(offset.x.is_finite() && offset.y.is_finite() && offset.z.is_finite()) {
        return false;
    }
    if !unsafe { has_current_script_handler_locked() } {
        return false;
    }
    let Some(bone) = entity_skeleton(ent).and_then(|s| bone_index_from_tag(s, bone_tag)) else { return false };
    let Some(r) = (unsafe { entity_to_ref16_locked(ent) }) else { return false };
    #[repr(C, align(16))]
    struct Vec4A([f32; 4]);
    let o4 = Vec4A([offset.x, offset.y, offset.z, 0.0]);
    let r4 = Vec4A([rot_deg.x, rot_deg.y, rot_deg.z, 0.0]);
    // SAFETY: both bodies verified in `verify_all_entries`; vectors 16-aligned as the body's
    // `vmovaps` loads need; `r` is a live entity reference made this call.
    unsafe {
        let use_asset: unsafe extern "win64" fn(u32) = std::mem::transmute(b + RVA_USE_PTFX_ASSET);
        let start_fx: unsafe extern "win64" fn(u32, *const EntityRef16, i32, *const [f32; 4], *const [f32; 4], f32, u8, u8, u8, u32) =
            std::mem::transmute(b + RVA_START_PTFX_NL_ON_ENT_BONE);
        use_asset(asset_hash);
        start_fx(effect_hash, &r, bone, &o4.0, &r4.0, scale, 0, 0, 0, 0);
    }
    true
}
