//! Linux (PengVIn): `ocum_d3d12.rs` draws the OCum effect by hooking D3D12 / DXGI, which PengVIn
//! does not expose to mods, so the effect is off there: never ready, nothing to subscribe to.
//! Compiled in place of `ocum_d3d12.rs` off Windows (`lib.rs`). (Kino141 fork addition.)

use crate::math::Vec3;

/// Same shape as `ocum_d3d12::MeshExtent` (`climax.rs` names it).
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub(crate) struct MeshExtent {
    pub tip: Vec3,
    pub length: f32,
}

/// Never ready off Windows.
pub fn is_ready() -> bool {
    false
}

/// Logs once that the effect is off.
pub fn install() {
    tracing::info!("intimacy[ocum_d3d12]: off on Linux (no D3D12 / DXGI hooks under PengVIn)");
}

pub(super) fn on_scene_start() {}

/// No renderer to subscribe to.
pub(super) fn subscribe(_cb: Option<crate::bbc_video::Frame>) -> bool {
    false
}
