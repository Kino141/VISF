//! Linux (PengVIn): `vip_hud.rs` reads the screen with Windows GDI, which PengVIn does not have,
//! so the screen is never sampled there (the callers treat it as "nothing read").
//! Compiled in place of `vip_hud.rs` off Windows (`lib.rs`). (Kino141 fork addition.)

/// Never reads anything off Windows.
pub(super) fn sample<T>(
    _right: i32,
    _y: i32,
    _width: usize,
    _height: usize,
    _read: impl FnOnce(&[u8]) -> Option<T>,
) -> Option<T> {
    None
}
