// KINOS: world services for the split-out mods (`witness.dll`, ...), see
// `intimacy/src/addon_api.rs`. Included by `payload/src/lib.rs` (Windows) and
// `pengvin/src/sdk_more.rs` (Linux), so both cores export the same table.
// Vectors are `[f32; 3]` (x, y, z). Every call must come from a `bbc_sdk_script_frame_v1`
// callback; off it each answers 0 / false. `bbc_sdk_config_dir_v1` works anywhere.

fn addon_vec(p: *const [f32; 3]) -> Option<intimacy::math::Vec3> {
    (!p.is_null()).then(|| {
        let v = unsafe { *p };
        intimacy::math::Vec3::new(v[0], v[1], v[2])
    })
}

unsafe fn addon_put(out: *mut [f32; 3], v: Option<intimacy::math::Vec3>) -> bool {
    match v {
        Some(v) if !out.is_null() => {
            unsafe { *out = [v.x, v.y, v.z] };
            true
        }
        _ => false,
    }
}

/// The folder that holds `mods.ini` (the mods' own `.ini` files go beside it), UTF-8, written to
/// `buf`. Returns its length; a result over `cap` is a size query (nothing written).
///
/// # Safety
/// `buf` is null or writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bbc_sdk_config_dir_v1(buf: *mut u8, cap: usize) -> usize {
    let Some(dir) = bbc_mods::switches::resolved_ini_path().and_then(|p| p.parent().map(|d| d.to_path_buf())) else {
        return 0;
    };
    let s = dir.to_string_lossy();
    if !buf.is_null() && s.len() <= cap {
        unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), buf, s.len()) };
    }
    s.len()
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_player_v1() -> usize {
    intimacy::addon_api::player()
}

/// `intimacy::addon_api::flag` bits; 0 = not a live ped.
#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_ped_flags_v1(ped: usize) -> u32 {
    intimacy::addon_api::ped_flags(ped)
}

/// # Safety
/// `center` readable; `out` null or writable for `cap` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_peds_near_v1(center: *const [f32; 3], radius: f32, out: *mut usize, cap: usize) -> usize {
    let Some(c) = addon_vec(center) else { return 0 };
    if out.is_null() {
        return 0;
    }
    intimacy::addon_api::peds_near(c, radius, unsafe { std::slice::from_raw_parts_mut(out, cap) })
}

/// # Safety
/// `out` null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_entity_pos_v1(ent: usize, out: *mut [f32; 3]) -> bool {
    unsafe { addon_put(out, intimacy::addon_api::entity_pos(ent)) }
}

/// # Safety
/// `out` null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_entity_forward_v1(ent: usize, out: *mut [f32; 3]) -> bool {
    unsafe { addon_put(out, intimacy::addon_api::entity_forward(ent)) }
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_entity_handle_v1(ent: usize) -> u32 {
    intimacy::addon_api::entity_handle(ent)
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_world_busy_v1() -> bool {
    intimacy::addon_api::world_busy()
}

/// # Safety
/// `a` and `b` readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_line_clear_v1(a: *const [f32; 3], b: *const [f32; 3]) -> bool {
    match (addon_vec(a), addon_vec(b)) {
        (Some(a), Some(b)) => intimacy::addon_api::line_clear(a, b),
        _ => false,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn visf_addon_task_face_v1(ped: usize, target: usize, ms: i32) -> bool {
    intimacy::addon_api::task_face(ped, target, ms)
}

/// # Safety
/// `to` readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn visf_addon_task_walk_to_v1(ped: usize, to: *const [f32; 3], speed: f32, timeout_ms: i32) -> bool {
    addon_vec(to).is_some_and(|t| intimacy::addon_api::task_walk_to(ped, t, speed, timeout_ms))
}
