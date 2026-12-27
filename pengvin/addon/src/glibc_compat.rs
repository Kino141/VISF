//! Link-time stand-ins for `acosf` / `asinf` / `atan2f`, for a separate mod's Linux build (feature
//! `glibc-wrap`; the mod's `build.rs` adds `-Wl,--wrap=acosf,--wrap=asinf,--wrap=atan2f`). A copy of
//! the core's `pengvin/src/glibc_compat.rs`: linking on glibc 2.43 would bind them to 2.43 symbol
//! versions, and the `.so` would not load on PengVIn's minimum, 2.39.
//!
//! They call glibc's `acos` / `asin` / `atan2` (versioned `GLIBC_2.2.5`) and round to `f32`, which
//! is at least as accurate as the `f32` versions.

unsafe extern "C" {
    fn acos(x: f64) -> f64;
    fn asin(x: f64) -> f64;
    fn atan2(y: f64, x: f64) -> f64;
}

#[unsafe(no_mangle)]
pub extern "C" fn __wrap_acosf(x: f32) -> f32 {
    unsafe { acos(f64::from(x)) as f32 }
}

#[unsafe(no_mangle)]
pub extern "C" fn __wrap_asinf(x: f32) -> f32 {
    unsafe { asin(f64::from(x)) as f32 }
}

#[unsafe(no_mangle)]
pub extern "C" fn __wrap_atan2f(y: f32, x: f32) -> f32 {
    unsafe { atan2(f64::from(y), f64::from(x)) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrappers_match_std() {
        for &v in &[-1.0f32, -0.5, 0.0, 0.3, 1.0] {
            assert!((__wrap_acosf(v) - v.acos()).abs() < 1e-6);
            assert!((__wrap_asinf(v) - v.asin()).abs() < 1e-6);
        }
        assert!((__wrap_atan2f(1.0, -2.0) - 1.0f32.atan2(-2.0)).abs() < 1e-6);
    }
}
