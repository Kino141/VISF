//! Persistent OCum impact sticking (`ocumstick.rs`).
//!
//! Tracks simulated OCum splatters that stick to the recipient at the exact point of impact
//! (mouth area for oral/facial, butt/pelvic area for vaginal/anal, chest for external) for
//! 30–60 seconds before smoothly fading away.

use crate::camera::LiveCamera;
use crate::climax::{
    BoneSlot, CumDroplet, GRID, LiveAnchors, Profile, SpriteInstanceGpu, SurfaceAnchor, blocked,
    surface_anchor,
};
use crate::math::Vec3;

/// Minimum and maximum persistence duration (seconds) for stuck OCum marks.
pub(crate) const MIN_STICK_LIFETIME_S: f32 = 30.0;
pub(crate) const MAX_STICK_LIFETIME_S: f32 = 60.0;
/// Maximum simultaneous stuck marks on the recipient.
pub(crate) const MAX_STICK_MARKS: usize = 48;

fn panic_msg(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_owned()
    }
}

pub(crate) fn toast_error(title: &str, ctx: &str, err: &str) {
    let msg = format!("{ctx}: {err}");
    tracing::error!("intimacy[ocum]: {msg}");
    crate::undress::request_toast(title, &msg, 4.0);
}

pub(crate) fn try_catch<T, F>(title: &str, ctx: &str, f: F) -> Option<T>
where
    F: FnOnce() -> Result<T, String>,
{
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(val)) => Some(val),
        Ok(Err(err)) => {
            toast_error(title, ctx, &err);
            None
        }
        Err(e) => {
            toast_error(title, ctx, &panic_msg(e));
            None
        }
    }
}

pub(crate) struct StickySplatter {
    pub patch: Option<crate::live_mesh::Patch>,
    pub bone: BoneSlot,
    pub local_pos: Vec3,
    pub half_w: f32,
    pub half_h: f32,
    pub quadrant: u8, // 0..4 quadrant in DecalCumSplash.dds (2x2 atlas)
    pub drip_rate: f32,
    pub age_s: f32,
    pub max_life_s: f32,
}

impl StickySplatter {
    /// Smooth fade-in (first 60 ms) and smooth fade-out over the final 18% of `max_life_s`.
    #[inline]
    pub fn alpha(&self) -> f32 {
        let life_u = (self.age_s / self.max_life_s.max(0.001)).clamp(0.0, 1.0);
        if self.age_s < 0.06 {
            (self.age_s / 0.06).clamp(0.0, 1.0)
        } else if life_u > 0.82 {
            ((1.0 - life_u) / 0.18).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

pub(crate) struct OcumStick {
    marks: Vec<StickySplatter>,
}

impl OcumStick {
    pub const fn new() -> Self {
        Self { marks: Vec::new() }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.marks.clear();
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.marks.len()
    }

    #[inline]
    pub fn marks(&self) -> &[StickySplatter] {
        &self.marks
    }

    #[cfg(test)]
    #[inline]
    pub fn marks_mut(&mut self) -> &mut Vec<StickySplatter> {
        &mut self.marks
    }

    /// Draws every mark on the surface grid instead of a captured skin patch (the scene's mesh
    /// capture ends with the scene; `climax/linger.rs`).
    pub fn detach_patches(&mut self) {
        for m in &mut self.marks {
            m.patch = None;
        }
    }

    /// Retains marks matching `pred`.
    pub fn retain<F: FnMut(&StickySplatter) -> bool>(&mut self, pred: F) {
        self.marks.retain(pred);
    }

    /// Sticks a simulated OCum mark to the recipient at the exact point of impact
    /// (`surf_offset_world` relative to `surf.pos`) for `max_life_s` (30–60s), fading out at max time.
    /// Falls back cleanly to the `SurfaceAnchor` 8×8 grid when `live_mesh` has no captured geometry.
    #[allow(clippy::too_many_arguments)]
    pub fn stick_at_impact(
        &mut self,
        female_ped: usize,
        slot: BoneSlot,
        surf: SurfaceAnchor,
        surf_offset_world: Vec3,
        half_w: f32,
        half_h: f32,
        quadrant: u8,
        drip_rate: f32,
        max_life_s: f32,
    ) {
        let _ = try_catch("OCUM STICK ERROR", "stick_at_impact", || {
            self.try_stick_at_impact(
                female_ped,
                slot,
                surf,
                surf_offset_world,
                half_w,
                half_h,
                quadrant,
                drip_rate,
                max_life_s,
            )
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn try_stick_at_impact(
        &mut self,
        female_ped: usize,
        slot: BoneSlot,
        surf: SurfaceAnchor,
        surf_offset_world: Vec3,
        half_w: f32,
        half_h: f32,
        quadrant: u8,
        drip_rate: f32,
        max_life_s: f32,
    ) -> Result<(), String> {
        let local_pos = surf.coordinates(surf_offset_world);
        if !local_pos.x.is_finite() || !local_pos.y.is_finite() {
            return Err("non-finite impact coordinates".to_owned());
        }
        let life_s = max_life_s.clamp(MIN_STICK_LIFETIME_S, MAX_STICK_LIFETIME_S);

        // Merge repeat hits on the same point of impact and refresh their stick timer.
        if let Some(hit) = self
            .marks
            .iter_mut()
            .find(|s| s.bone == slot && s.local_pos.dist(local_pos) < 0.80 * s.half_w.min(half_w))
        {
            hit.age_s = 0.06;
            hit.half_w = hit.half_w.max(half_w);
            hit.half_h = hit.half_h.max(half_h);
            hit.max_life_s = hit.max_life_s.max(life_s);
            return Ok(());
        }

        let patch = crate::live_mesh::current(female_ped, slot as usize)
            .and_then(|mesh| mesh.patch(surf, surf_offset_world, half_w, half_h));

        if self.marks.len() >= MAX_STICK_MARKS {
            self.marks.remove(0);
        }
        self.marks.push(StickySplatter {
            patch,
            bone: slot,
            local_pos,
            half_w,
            half_h,
            quadrant,
            drip_rate,
            age_s: 0.0,
            max_life_s: life_s,
        });
        Ok(())
    }

    /// Ages all stuck marks, slides grid marks gently along skin under gravity,
    /// removes marks whose 30–60s timer has expired, and returns any dripping droplets.
    pub fn step(
        &mut self,
        anchors: &LiveAnchors,
        dt: f32,
        scale_m: f32,
        rand01: &mut dyn FnMut() -> f32,
    ) -> Vec<CumDroplet> {
        try_catch("OCUM STICK ERROR", "step", || {
            self.try_step(anchors, dt, scale_m, rand01)
        })
        .unwrap_or_default()
    }

    fn try_step(
        &mut self,
        anchors: &LiveAnchors,
        dt: f32,
        scale_m: f32,
        rand01: &mut dyn FnMut() -> f32,
    ) -> Result<Vec<CumDroplet>, String> {
        if !dt.is_finite() || dt < 0.0 {
            return Err("invalid dt in OcumStick::step".to_owned());
        }
        let mut drips = Vec::new();
        self.marks.retain_mut(|s| {
            s.age_s += dt;
            if s.age_s >= s.max_life_s {
                return false;
            }
            if s.patch.is_some() {
                return true;
            }
            if let Some(surf) = surface_anchor(anchors, s.bone) {
                let down_w = Vec3::new(0.0, 0.0, -1.0);
                let tangent_down = down_w.sub(surf.normal.scale(down_w.dot(surf.normal)));
                if tangent_down.len_sq() > 1e-4 {
                    let local_slide = surf.coordinates(tangent_down);
                    let remaining = 1.0 - s.age_s / s.max_life_s;
                    let next = s
                        .local_pos
                        .add(local_slide.scale(s.drip_rate * dt * remaining.powi(2)));
                    let limit = match surf.profile {
                        Profile::Rounded(r) => r * 0.65,
                        _ => 0.125,
                    };
                    if next.len_sq() <= limit * limit {
                        s.local_pos = next;
                    }
                }
                s.half_h = (s.half_h + s.drip_rate * 0.40 * dt).min(s.half_w * 2.0);
                if s.age_s < 10.0 && rand01() < dt * 0.35 {
                    let wpos = surf.pos.add(surf.offset(s.local_pos));
                    let cell = ((rand01() * 16.0) as u8) & 15;
                    let vx = (rand01() - 0.5) * 0.05;
                    let vy = (rand01() - 0.5) * 0.05;
                    drips.push(CumDroplet {
                        pos: wpos,
                        vel: Vec3::new(vx, vy, -0.14),
                        size_m: 0.007 * scale_m,
                        cell,
                        age_s: 0.0,
                        max_life_s: 0.42,
                    });
                }
            }
            true
        });
        Ok(drips)
    }

    /// Emits all live stuck marks into `sortable` for depth-sorted D3D12 sprite rendering.
    pub fn emit_render_sprites(
        &self,
        cam: &LiveCamera,
        anchors: &LiveAnchors,
        foreground: Option<[Vec3; 3]>,
        sortable: &mut Vec<(f32, SpriteInstanceGpu)>,
    ) {
        let _ = try_catch("OCUM STICK ERROR", "emit_render_sprites", || {
            self.try_emit_render_sprites(cam, anchors, foreground, sortable)
        });
    }

    fn try_emit_render_sprites(
        &self,
        cam: &LiveCamera,
        anchors: &LiveAnchors,
        foreground: Option<[Vec3; 3]>,
        sortable: &mut Vec<(f32, SpriteInstanceGpu)>,
    ) -> Result<(), String> {
        for s in &self.marks {
            let Some(surf) = surface_anchor(anchors, s.bone) else {
                continue;
            };
            let wpos = surf.pos.add(surf.offset(s.local_pos));
            let rel = wpos.sub(cam.pos);
            let depth = rel.dot(cam.fwd);
            if depth <= cam.near_clip || depth > 30.0 {
                continue;
            }
            if foreground.is_some_and(|body| blocked(cam.pos, rel, body)) {
                continue;
            }
            let life_alpha = s.alpha();
            if life_alpha <= 0.0 {
                continue;
            }
            if let Some(patch) = &s.patch {
                if let Some(mesh) = crate::live_mesh::current(anchors.female_ped, s.bone as usize) {
                    mesh.emit(
                        patch,
                        cam.pos,
                        cam.fwd,
                        cam.near_clip,
                        s.quadrant,
                        life_alpha,
                        sortable,
                    );
                }
                continue;
            }

            let u0 = (s.quadrant & 1) as f32 * 0.5;
            let v0 = ((s.quadrant >> 1) & 1) as f32 * 0.5;
            let origin = surf.pos.sub(cam.pos);
            let step = 1.0 / GRID as f32;
            let mut grid = [[Vec3::ZERO; GRID + 1]; GRID + 1];
            for (y, row) in grid.iter_mut().enumerate() {
                for (x, p) in row.iter_mut().enumerate() {
                    let uv = s.local_pos.add(Vec3::new(
                        (2.0 * x as f32 * step - 1.0) * s.half_w,
                        (1.0 - 2.0 * y as f32 * step) * s.half_h,
                        0.0,
                    ));
                    *p = origin.add(surf.offset(uv));
                }
            }
            for y in 0..GRID {
                for x in 0..GRID {
                    let p = grid[y][x];
                    let u = grid[y][x + 1].sub(p);
                    let v = grid[y + 1][x].sub(p);
                    let mixed = grid[y + 1][x + 1].sub(p).sub(u).sub(v);
                    let n = u.cross(v).normalize();
                    let sign = if n.dot(surf.normal) < 0.0 { -1.0 } else { 1.0 };
                    let facing = -sign * n.dot(p.normalize());
                    if facing <= 0.0 || p.dot(cam.fwd) <= cam.near_clip {
                        continue;
                    }
                    let du = 0.5 * step;
                    sortable.push((
                        p.dot(cam.fwd),
                        SpriteInstanceGpu {
                            center_scale: [p.x, p.y, p.z, mixed.x],
                            axis_u_h: [u.x, u.y, u.z, mixed.y],
                            axis_v_a: [v.x, v.y, v.z, life_alpha],
                            uv_rect: [u0 + x as f32 * du, v0 + y as f32 * du, du, du],
                            meta: [1.0, 1.0, mixed.z, sign],
                        },
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_anchor(pos: Vec3) -> SurfaceAnchor {
        SurfaceAnchor {
            pos,
            normal: Vec3::new(0.0, -1.0, 0.0),
            right: Vec3::new(1.0, 0.0, 0.0),
            up: Vec3::new(0.0, 0.0, 1.0),
            profile: Profile::Rounded(0.08),
        }
    }

    #[test]
    fn sticks_at_impact_for_30_to_60s_and_fades_out() {
        let mut stick = OcumStick::new();
        let mouth = test_anchor(Vec3::new(0.0, 0.0, 1.6));
        let impact_off = Vec3::new(0.01, 0.0, -0.005);
        stick.stick_at_impact(1234, BoneSlot::Head, mouth, impact_off, 0.02, 0.02, 0, 0.0, 45.0);
        assert_eq!(stick.len(), 1);
        assert!((stick.marks()[0].local_pos.x - 0.01).abs() < 1e-5);
        assert!((stick.marks()[0].local_pos.y - (-0.005)).abs() < 1e-5);
        assert_eq!(stick.marks()[0].max_life_s, 45.0);

        let anchors = LiveAnchors {
            female_ped: 1234,
            female_head: Some(mouth),
            ..Default::default()
        };
        let mut rng = || 0.99;
        stick.step(&anchors, 20.0, 1.0, &mut rng);
        assert_eq!(stick.len(), 1);
        assert!((stick.marks()[0].alpha() - 1.0).abs() < 1e-4);

        // Inside final 18% fade window (45 * 0.82 = 36.9s)
        stick.step(&anchors, 20.0, 1.0, &mut rng);
        assert_eq!(stick.len(), 1);
        let a = stick.marks()[0].alpha();
        assert!(a > 0.0 && a < 0.7, "expected fade-out alpha, got {a}");

        // Past max_life_s -> removed
        stick.step(&anchors, 6.0, 1.0, &mut rng);
        assert!(stick.is_empty());
    }

    #[test]
    fn butt_vaginal_impact_sticks_on_pelvis_without_live_mesh() {
        let mut stick = OcumStick::new();
        let pelvis = test_anchor(Vec3::new(0.0, 0.0, 0.95));
        stick.stick_at_impact(
            999,
            BoneSlot::Pelvis,
            pelvis,
            Vec3::new(-0.015, 0.0, 0.01),
            0.02,
            0.02,
            2,
            0.003,
            35.0,
        );
        assert_eq!(stick.len(), 1);
        assert!(stick.marks()[0].patch.is_none());
        assert_eq!(stick.marks()[0].bone, BoneSlot::Pelvis);
    }
}
