//! Drop-in `.panim` binary animation pack loader, zero-dependency `pack.json` parser,
//! and frame sampler (with cross-fade blending).

use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};

use crate::math::{Quat, Vec3};

const PANIM_MAGIC: &[u8; 4] = b"PANM";
const PANIM_VERSION: u16 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripLevel {
    None,
    StageLingerie,
    BottomsOnly,
    Bikini,
    Top,
    Full,
}

/// Direction of oral contact for a stage (`pack.json` optional `"oral_role"` field).
/// Defaults cleanly to `FemaleToMale` when `oral_mouth_open > 0.005` on existing packs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum OralRole {
    None = 0,
    FemaleToMale = 1,
    MaleToFemale = 2,
    Mutual69 = 3,
}

impl OralRole {
    #[inline]
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::FemaleToMale,
            2 => Self::MaleToFemale,
            3 => Self::Mutual69,
            _ => Self::None,
        }
    }

    #[inline]
    pub fn female_gives_oral(self) -> bool {
        matches!(self, Self::FemaleToMale | Self::Mutual69)
    }

    #[inline]
    pub fn male_gives_oral(self) -> bool {
        matches!(self, Self::MaleToFemale | Self::Mutual69)
    }
}

/// Anatomical contact mode for a stage (`pack.json` optional `"contact_mode"` field).
/// Guides live pelvic/vaginal shaft aiming, buried-distal anti-protrusion depth clamping,
/// morph clearance separation, and thrust-impact shockwave detection without false positives
/// on foreplay, kissing, fingering, or boobjob stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ContactMode {
    None = 0,
    Foreplay = 1,
    Oral = 2,
    Vaginal = 3,
    Anal = 4,
}

impl ContactMode {
    #[inline]
    pub fn is_pelvic_penetration(self) -> bool {
        matches!(self, Self::Vaginal | Self::Anal)
    }
}

#[derive(Clone, Debug)]
pub struct BoneTrack {
    pub bone_hash: u32,
    pub rot: Option<Vec<Quat>>,
    pub trans: Option<Vec<Vec3>>,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ActorClip {
    pub root_offset: Vec3,
    pub root_yaw: f32,
    pub rig_kind: u16,
    pub tracks: Vec<BoneTrack>,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct PanimClip {
    pub fps: f32,
    pub frame_count: u32,
    pub looping: bool,
    pub duration: f32,
    pub actors: Vec<ActorClip>,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct Stage {
    pub id: String,
    pub label: String,
    pub default_speed: f32,
    pub strip: StripLevel,
    pub penis_bend_deg: f32,
    pub oral_mouth_open: f32,
    pub oral_role: OralRole,
    pub contact_mode: ContactMode,
    pub depth_limit_m: f32,
    pub clip: PanimClip,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct AnimPack {
    pub id: String,
    pub name: String,
    pub anchor_type: String,
    pub first_person_pack: bool,
    pub stages: Vec<Stage>,
}

impl BoneTrack {
    #[inline]
    pub fn sample(&self, f0: usize, f1: usize, alpha: f32) -> (Option<Quat>, Option<Vec3>) {
        let q = self.rot.as_ref().map(|v| {
            let a = v[f0.min(v.len() - 1)];
            let b = v[f1.min(v.len() - 1)];
            a.slerp(b, alpha)
        });
        let t = self.trans.as_ref().map(|v| {
            let a = v[f0.min(v.len() - 1)];
            let b = v[f1.min(v.len() - 1)];
            a.lerp(b, alpha)
        });
        (q, t)
    }

    /// Smooth C1 cubic interpolation across `(f_prev, f0, f1, f_next)` so 30 fps `.panim`
    /// keyframes glide naturally at 60+ fps and slow playback speeds without linear stop-start
    /// corners at thrust reversals. Exact keyframe values are hit at `alpha = 0` and `alpha = 1`.
    #[inline]
    pub fn sample_smooth(
        &self,
        f0: usize,
        f1: usize,
        alpha: f32,
        looping: bool,
    ) -> (Option<Quat>, Option<Vec3>) {
        let t = alpha.clamp(0.0, 1.0);
        let q = self.rot.as_ref().map(|v| {
            let n = v.len();
            if n <= 2 || t <= 1e-5 {
                return v[f0.min(n - 1)];
            }
            if t >= 1.0 - 1e-5 {
                return v[f1.min(n - 1)];
            }
            let i1 = f0.min(n - 1);
            let i2 = f1.min(n - 1);
            let i0 = if i1 > 0 {
                i1 - 1
            } else if looping {
                n - 1
            } else {
                0
            };
            let i3 = if i2 + 1 < n {
                i2 + 1
            } else if looping {
                0
            } else {
                n - 1
            };
            // Hemisphere-align all 4 control quaternions around `q1` before Catmull-Rom cubic blend
            // (with tension 0.5 and monotonic safety fallback on sudden >45 deg jumps).
            let q1 = v[i1];
            let align = |ref_q: Quat, cand: Quat| -> Quat {
                let d = ref_q.x * cand.x + ref_q.y * cand.y + ref_q.z * cand.z + ref_q.w * cand.w;
                if d < 0.0 {
                    Quat::new(-cand.x, -cand.y, -cand.z, -cand.w)
                } else {
                    cand
                }
            };
            let q0 = align(q1, v[i0]);
            let q2 = align(q1, v[i2]);
            let q3 = align(q2, v[i3]);
            let dot12 = q1.x * q2.x + q1.y * q2.y + q1.z * q2.z + q1.w * q2.w;
            if dot12 < 0.92 {
                // Large single-frame jump: fall back to exact spherical slerp to avoid cubic overshoot.
                return q1.slerp(q2, t);
            }
            let t2 = t * t;
            let t3 = t2 * t;
            let w0 = -0.5 * t3 + t2 - 0.5 * t;
            let w1 = 1.5 * t3 - 2.5 * t2 + 1.0;
            let w2 = -1.5 * t3 + 2.0 * t2 + 0.5 * t;
            let w3 = 0.5 * t3 - 0.5 * t2;
            Quat::new(
                q0.x * w0 + q1.x * w1 + q2.x * w2 + q3.x * w3,
                q0.y * w0 + q1.y * w1 + q2.y * w2 + q3.y * w3,
                q0.z * w0 + q1.z * w1 + q2.z * w2 + q3.z * w3,
                q0.w * w0 + q1.w * w1 + q2.w * w2 + q3.w * w3,
            )
            .normalize()
        });
        let pos = self.trans.as_ref().map(|v| {
            let n = v.len();
            if n <= 2 || t <= 1e-5 {
                return v[f0.min(n - 1)];
            }
            if t >= 1.0 - 1e-5 {
                return v[f1.min(n - 1)];
            }
            let i1 = f0.min(n - 1);
            let i2 = f1.min(n - 1);
            let i0 = if i1 > 0 {
                i1 - 1
            } else if looping {
                n - 1
            } else {
                0
            };
            let i3 = if i2 + 1 < n {
                i2 + 1
            } else if looping {
                0
            } else {
                n - 1
            };
            let p0 = v[i0];
            let p1 = v[i1];
            let p2 = v[i2];
            let p3 = v[i3];
            let t2 = t * t;
            let t3 = t2 * t;
            let w0 = -0.5 * t3 + t2 - 0.5 * t;
            let w1 = 1.5 * t3 - 2.5 * t2 + 1.0;
            let w2 = -1.5 * t3 + 2.0 * t2 + 0.5 * t;
            let w3 = 0.5 * t3 - 0.5 * t2;
            Vec3::new(
                p0.x * w0 + p1.x * w1 + p2.x * w2 + p3.x * w3,
                p0.y * w0 + p1.y * w1 + p2.y * w2 + p3.y * w3,
                p0.z * w0 + p1.z * w1 + p2.z * w2 + p3.z * w3,
            )
        });
        (q, pos)
    }
}

impl PanimClip {
    /// Converts playback time (seconds) into `(frame0, frame1, alpha)`.
    #[allow(dead_code)]
    #[inline]
    pub fn frame_cursor(&self, time_secs: f32) -> (usize, usize, f32) {
        let fc = self.frame_count.max(1) as usize;
        if fc == 1 || self.fps <= 0.0 {
            return (0, 0, 0.0);
        }
        let max_f = (fc - 1) as f32;
        let f = if self.looping {
            let total = fc as f32;
            (time_secs * self.fps).rem_euclid(total)
        } else {
            (time_secs * self.fps).clamp(0.0, max_f)
        };
        let f0 = (f.floor() as usize) % fc;
        let f1 = if self.looping { (f0 + 1) % fc } else { (f0 + 1).min(fc - 1) };
        let alpha = f - f.floor();
        (f0, f1, alpha)
    }
}

fn rd_u16(b: &[u8], o: &mut usize) -> Result<u16, String> {
    if *o + 2 > b.len() {
        return Err("unexpected EOF reading u16".into());
    }
    let v = u16::from_le_bytes([b[*o], b[*o + 1]]);
    *o += 2;
    Ok(v)
}

fn rd_u32(b: &[u8], o: &mut usize) -> Result<u32, String> {
    if *o + 4 > b.len() {
        return Err("unexpected EOF reading u32".into());
    }
    let v = u32::from_le_bytes([b[*o], b[*o + 1], b[*o + 2], b[*o + 3]]);
    *o += 4;
    Ok(v)
}

fn rd_f32(b: &[u8], o: &mut usize) -> Result<f32, String> {
    Ok(f32::from_bits(rd_u32(b, o)?))
}

/// Parses a binary `.panim` file emitted by `tools/intimacy/compile_pack.py`.
pub fn parse_panim(data: &[u8]) -> Result<PanimClip, String> {
    if data.len() < 32 || &data[0..4] != PANIM_MAGIC {
        return Err("invalid PANM header".into());
    }
    let mut o = 4usize;
    let version = rd_u16(data, &mut o)?;
    if version != PANIM_VERSION {
        return Err(format!("unsupported panim version {version}"));
    }
    let flags = rd_u16(data, &mut o)?;
    let fps = rd_f32(data, &mut o)?;
    let frame_count = rd_u32(data, &mut o)?;
    let actor_count = rd_u16(data, &mut o)? as usize;
    let _res = rd_u16(data, &mut o)?;
    let _total_tracks = rd_u32(data, &mut o)?;
    let duration = rd_f32(data, &mut o)?;
    let _res2 = rd_u32(data, &mut o)?;

    if frame_count == 0 || frame_count > 100_000 || actor_count == 0 || actor_count > 4 {
        return Err(format!("invalid panim counts: frames={frame_count}, actors={actor_count}"));
    }

    let mut actors = Vec::with_capacity(actor_count);
    for _ in 0..actor_count {
        let ox = rd_f32(data, &mut o)?;
        let oy = rd_f32(data, &mut o)?;
        let oz = rd_f32(data, &mut o)?;
        let yaw = rd_f32(data, &mut o)?;
        let track_count = rd_u16(data, &mut o)? as usize;
        let rig_kind = rd_u16(data, &mut o)?;
        let _r0 = rd_u32(data, &mut o)?;
        let _r1 = rd_u32(data, &mut o)?;
        let _r2 = rd_u32(data, &mut o)?;

        let mut tracks = Vec::with_capacity(track_count);
        for _ in 0..track_count {
            let bone_hash = rd_u32(data, &mut o)?;
            if o + 4 > data.len() {
                return Err("unexpected EOF in track header".into());
            }
            let channels = data[o];
            o += 4;
            let rot = if channels & 1 != 0 {
                let mut v = Vec::with_capacity(frame_count as usize);
                for _ in 0..frame_count {
                    let x = rd_f32(data, &mut o)?;
                    let y = rd_f32(data, &mut o)?;
                    let z = rd_f32(data, &mut o)?;
                    let w = rd_f32(data, &mut o)?;
                    v.push(Quat::new(x, y, z, w).normalize());
                }
                Some(v)
            } else {
                None
            };
            let trans = if channels & 2 != 0 {
                let mut v = Vec::with_capacity(frame_count as usize);
                for _ in 0..frame_count {
                    let x = rd_f32(data, &mut o)?;
                    let y = rd_f32(data, &mut o)?;
                    let z = rd_f32(data, &mut o)?;
                    v.push(Vec3::new(x, y, z));
                }
                Some(v)
            } else {
                None
            };
            tracks.push(BoneTrack { bone_hash, rot, trans });
        }
        actors.push(ActorClip {
            root_offset: Vec3::new(ox, oy, oz),
            root_yaw: yaw,
            rig_kind,
            tracks,
        });
    }

    Ok(PanimClip {
        fps,
        frame_count,
        looping: (flags & 1) != 0,
        duration,
        actors,
    })
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExW(flags: u32, module_name: *const c_void, out_module: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, buf: *mut u16, size: u32) -> u32;
}

#[cfg(windows)]
const GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT: u32 = 0x0000_0002;
#[cfg(windows)]
const GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS: u32 = 0x0000_0004;

/// Returns the directory holding the binary (`bbc_mods.dll` or `larp.exe`) containing this module.
#[cfg(windows)]
fn self_module_dir() -> Option<PathBuf> {
    let mut hmod: *mut c_void = std::ptr::null_mut();
    let ok = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            self_module_dir as *const () as *const c_void,
            &mut hmod,
        )
    };
    if ok == 0 || hmod.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(hmod, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    PathBuf::from(String::from_utf16_lossy(&buf[..n])).parent().map(PathBuf::from)
}

/// Returns the directory holding the shared library (`libvisf.so` on PengVIn) containing this module.
#[cfg(not(windows))]
fn self_module_dir() -> Option<PathBuf> {
    let mut info: libc::Dl_info = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::dladdr(self_module_dir as *const () as *const c_void, &mut info) };
    if ok == 0 || info.dli_fname.is_null() {
        return None;
    }
    let path = unsafe { std::ffi::CStr::from_ptr(info.dli_fname) }.to_string_lossy().into_owned();
    PathBuf::from(path).parent().map(PathBuf::from)
}

/// Folders under `packs\` that are not animation packs (`after-finisher\getup.panim` is the
/// post-scene get-up, loaded on its own).
const RESERVED_DIRS: [&str; 1] = ["after-finisher"];

/// `dir` is a pack folder: a `pack.json`, or at least one `.panim` (and not a reserved folder).
fn is_pack_dir(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let name = dir.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    if RESERVED_DIRS.contains(&name.as_str()) {
        return false;
    }
    dir.join("pack.json").is_file() || !panim_files_in(dir).is_empty()
}

/// Returns true if `dir` is a directory containing at least one pack folder ([`is_pack_dir`]).
fn has_any_pack(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else { return false };
    entries.filter_map(|e| e.ok().map(|e| e.path())).any(|p| is_pack_dir(&p))
}

fn push_pack_candidates_for_dir(out: &mut Vec<PathBuf>, base_dir: &Path) {
    if let Some(parent) = base_dir.parent() {
        let p = parent.join("mods").join("intimacy").join("packs");
        if !out.contains(&p) {
            out.push(p);
        }
    }
    let p_direct = base_dir.join("mods").join("intimacy").join("packs");
    if !out.contains(&p_direct) {
        out.push(p_direct);
    }
    if let Some(parent) = base_dir.parent() {
        let p_packs = parent.join("packs");
        if !out.contains(&p_packs) {
            out.push(p_packs);
        }
    }
    let p_local_packs = base_dir.join("packs");
    if !out.contains(&p_local_packs) {
        out.push(p_local_packs);
    }
}

/// Ordered candidate directories where drop-in `.panim` packs may live across standard (`bin\larp.exe`),
/// flat (`larp.exe` in LARP root), and DLL-relative installs.
pub fn packs_dir_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = bbc_mods::platform::packs_dir() {
        out.push(dir);
    }
    if let Ok(v) = std::env::var("BBC_INTIMACY_PACKS") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            out.push(PathBuf::from(trimmed));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            push_pack_candidates_for_dir(&mut out, exe_dir);
        }
    }
    if let Some(dll_dir) = self_module_dir() {
        push_pack_candidates_for_dir(&mut out, &dll_dir);
    }
    out
}

fn first_populated_packs_dir(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.is_dir() && has_any_pack(p)).cloned()
}

/// Resolves the active packs directory (checking `BBC_INTIMACY_PACKS`, standard `..\mods\intimacy\packs`,
/// flat `mods\intimacy\packs`, DLL-relative paths, and `packs\`) — requiring at least one pack folder (`pack.json` or `.panim` files).
#[allow(dead_code)]
pub fn packs_dir() -> Option<PathBuf> {
    let cands = packs_dir_candidates();
    first_populated_packs_dir(&cands)
}

/// Canonical expected packs path (`<larp_root>\mods\intimacy\packs`) for error messages.
pub fn expected_packs_dir_hint() -> PathBuf {
    if let Some(dir) = bbc_mods::platform::packs_dir() {
        return dir;
    }
    let base = self_module_dir()
        .or_else(|| std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)))
        .map(|d| {
            if d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("bin")) {
                d.parent().map(PathBuf::from).unwrap_or(d)
            } else {
                d
            }
        })
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("mods").join("intimacy").join("packs")
}

/// Minimal zero-dependency extractor for string fields inside a flat JSON object slice.
fn json_str_field(obj: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = obj.find(&needle)?;
    let rest = &obj[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut esc = false;
    for ch in after[1..].chars() {
        if esc {
            out.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn json_bool_field(obj: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\"");
    let pos = obj.find(&needle)?;
    let rest = &obj[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if after.starts_with("true") {
        Some(true)
    } else if after.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn json_f32_field(obj: &str, key: &str) -> Option<f32> {
    let needle = format!("\"{key}\"");
    let pos = obj.find(&needle)?;
    let rest = &obj[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let end = after.find(|c: char| !matches!(c, '0'..='9' | '.' | '-' | '+' | 'e' | 'E')).unwrap_or(after.len());
    after[..end].parse::<f32>().ok()
}

fn json_vec3_field(obj: &str, key: &str) -> Option<Vec3> {
    let needle = format!("\"{key}\"");
    let pos = obj.find(&needle)?;
    let rest = &obj[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('[') {
        return None;
    }
    let close = after.find(']')?;
    let mut vals = [0.0f32; 3];
    let mut count = 0usize;
    for part in after[1..close].split(',') {
        if count >= 3 {
            return None;
        }
        vals[count] = part.trim().parse::<f32>().ok()?;
        count += 1;
    }
    if count == 3 { Some(Vec3::new(vals[0], vals[1], vals[2])) } else { None }
}

/// Splits top-level `{ ... }` objects inside the `"stages": [ ... ]` array.
fn split_stage_objects(manifest: &str) -> Vec<&str> {
    let Some(sp) = manifest.find("\"stages\"") else { return Vec::new() };
    let rest = &manifest[sp..];
    let Some(lb) = rest.find('[') else { return Vec::new() };
    let arr = &rest[lb + 1..];
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = None;
    let mut in_str = false;
    let mut esc = false;
    for (idx, b) in arr.bytes().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                if depth == 0 {
                    start = Some(idx);
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(s) = start.take() {
                        out.push(&arr[s..=idx]);
                    }
                }
            }
            b']' if depth == 0 => break,
            _ => {}
        }
    }
    out
}

/// Loads one pack folder. Every `.panim` in it becomes a stage:
/// - With a `pack.json`, its `stages` come first, in its order, with their settings; any `.panim`
///   it does not list is added after them, A to Z.
/// - Without one, all of them load A to Z (number the files `01_…`, `02_…` to set the order) with
///   default settings: the stage name comes from the file name, the place (`anchor_type`) and POV
///   from the folder name ([`infer_anchor_type`]). Oral / contact roles come from the names as for
///   listed stages.
pub fn load_pack_dir(dir: &Path) -> Result<AnimPack, String> {
    let manifest_path = dir.join("pack.json");
    let folder = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let text = if manifest_path.is_file() {
        fs::read_to_string(&manifest_path).map_err(|e| format!("reading {}: {e}", manifest_path.display()))?
    } else {
        String::new()
    };
    let has_manifest = !text.is_empty();
    let id = json_str_field(&text, "id").unwrap_or_else(|| folder.clone());
    let name = json_str_field(&text, "name").unwrap_or_else(|| if has_manifest { id.clone() } else { pretty_name(&folder) });
    let anchor_type = json_str_field(&text, "anchor_type").unwrap_or_else(|| infer_anchor_type(&folder).to_owned());
    let header_slice = text.find("\"stages\"").map_or(text.as_str(), |i| &text[..i]);
    let first_person_pack = json_bool_field(header_slice, "first_person_pack")
        .unwrap_or_else(|| !has_manifest && folder.to_ascii_lowercase().contains("pov"));

    let mut stages = Vec::new();
    let mut listed_files: Vec<String> = Vec::new();
    for obj in split_stage_objects(&text) {
        let Some(file) = json_str_field(obj, "file") else { continue };
        listed_files.push(file.to_ascii_lowercase());
        stages.push(load_stage(dir, obj, &file, true)?);
    }
    let mut added = 0usize;
    for file in panim_files_in(dir) {
        if listed_files.contains(&file.to_ascii_lowercase()) {
            continue;
        }
        match load_stage(dir, "", &file, false) {
            Ok(stage) => {
                stages.push(stage);
                added += 1;
            }
            Err(e) => tracing::warn!("intimacy: {folder}: skipped {file}: {e}"),
        }
    }
    if has_manifest && added > 0 {
        tracing::info!("intimacy: {folder}: added {added} .panim file(s) not listed in pack.json");
    }
    if stages.is_empty() {
        return Err(format!("{}: no valid stages loaded", dir.display()));
    }
    Ok(AnimPack { id, name, anchor_type, first_person_pack, stages })
}

/// The `.panim` file names in `dir`, A to Z (case ignored).
fn panim_files_in(dir: &Path) -> Vec<String> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<String> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("panim")))
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    files.sort_by_key(|f| f.to_ascii_lowercase());
    files
}

/// `"01_car_front_kneel_oral.panim"` -> `"01_car_front_kneel_oral"`.
fn file_stem(file: &str) -> String {
    Path::new(file).file_stem().map_or_else(|| file.to_owned(), |s| s.to_string_lossy().into_owned())
}

/// `"01_car_front_kneel_oral"` -> `"Car Front Kneel Oral"`: leading number dropped, `_` / `-` to
/// spaces, each word capitalised.
fn pretty_name(raw: &str) -> String {
    let words: Vec<String> = raw
        .split(['_', '-', ' '])
        .filter(|w| !w.is_empty())
        .skip_while(|w| w.chars().all(|c| c.is_ascii_digit()))
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        })
        .collect();
    if words.is_empty() { raw.to_owned() } else { words.join(" ") }
}

/// Where a folder without `pack.json` plays, from words in its name: `car_front`, `car_rear`,
/// `chair`, `couch` / `sofa`, `table` / `counter`, `wall`; anything else is `bed` (free roam and
/// beds, like Quick Start).
pub fn infer_anchor_type(folder: &str) -> &'static str {
    let f = folder.to_ascii_lowercase();
    if f.contains("car_front") || f.contains("car-front") {
        "car_front"
    } else if f.contains("car_rear") || f.contains("car-rear") || f.contains("car_back") {
        "car_rear"
    } else if f.contains("chair") {
        "chair"
    } else if f.contains("couch") || f.contains("sofa") {
        "couch"
    } else if f.contains("table") || f.contains("counter") {
        "table"
    } else if f.contains("wall") {
        "wall"
    } else {
        "bed"
    }
}

/// One stage: the `.panim` `file` in `dir` with the settings of its `pack.json` entry `obj`
/// (empty when the file is not `listed`).
fn load_stage(dir: &Path, obj: &str, file: &str, listed: bool) -> Result<Stage, String> {
    let panim_path = dir.join(file);
    let bytes = fs::read(&panim_path)
        .map_err(|e| format!("reading {}: {e}", panim_path.display()))?;
    let mut clip = parse_panim(&bytes)?;
    if let Some(off0) = json_vec3_field(obj, "actor0_offset") {
        if let Some(a0) = clip.actors.get_mut(0) {
            a0.root_offset = a0.root_offset.add(off0);
        }
    }
    if let Some(off1) = json_vec3_field(obj, "actor1_offset") {
        if let Some(a1) = clip.actors.get_mut(1) {
            a1.root_offset = a1.root_offset.add(off1);
        }
    }
    if let Some(yaw0_deg) = json_f32_field(obj, "actor0_yaw_deg") {
        if let Some(a0) = clip.actors.get_mut(0) {
            a0.root_yaw += yaw0_deg.to_radians();
        }
    }
    if let Some(yaw1_deg) = json_f32_field(obj, "actor1_yaw_deg") {
        if let Some(a1) = clip.actors.get_mut(1) {
            a1.root_yaw += yaw1_deg.to_radians();
        }
    }
    // Listed in pack.json: id defaults to the file name. Found in the folder: to the file
    // name without `.panim`, and the label to a readable form of it.
    let sid = json_str_field(obj, "id").unwrap_or_else(|| if listed { file.to_owned() } else { file_stem(file) });
    let label = json_str_field(obj, "label").unwrap_or_else(|| if listed { sid.clone() } else { pretty_name(&sid) });
    let default_speed = json_f32_field(obj, "default_speed").unwrap_or(1.0).clamp(0.25, 3.0);
    let penis_bend_deg = json_f32_field(obj, "penis_bend_deg").unwrap_or(0.0).clamp(-45.0, 45.0);
    let sid_l = sid.to_ascii_lowercase();
    let lbl_l = label.to_ascii_lowercase();
    let inferred_m2f = sid_l.contains("cunnilingus")
        || lbl_l.contains("cunnilingus")
        || sid_l.contains("facesit")
        || lbl_l.contains("facesit")
        || sid_l.contains("face_sit")
        || lbl_l.contains("face sit")
        || sid_l.contains("licking_pussy")
        || lbl_l.contains("eating out")
        || lbl_l.contains("pussy lick");
    let inferred_69 = sid_l.contains("69") || lbl_l.contains("69") || sid_l.contains("sixtynine");
    let inferred_f2m = !inferred_m2f
        && !inferred_69
        && (sid_l.contains("oral")
            || lbl_l.contains("oral")
            || sid_l.contains("blowjob")
            || lbl_l.contains("blowjob")
            || sid_l.contains("deepthroat")
            || lbl_l.contains("deepthroat")
            || sid_l.contains("facefuck")
            || lbl_l.contains("facefuck")
            || sid_l.contains("hj_lick"));
    let default_oral = if inferred_f2m || inferred_m2f || inferred_69 { 1.0 } else { 0.0 };
    let oral_mouth_open = json_f32_field(obj, "oral_mouth_open").unwrap_or(default_oral).clamp(0.0, 1.5);
    let oral_role = match json_str_field(obj, "oral_role").as_deref() {
        Some("none") => OralRole::None,
        Some("female_to_male") => OralRole::FemaleToMale,
        Some("male_to_female") => OralRole::MaleToFemale,
        Some("mutual_69") => OralRole::Mutual69,
        _ if inferred_69 => OralRole::Mutual69,
        _ if inferred_m2f => OralRole::MaleToFemale,
        _ if oral_mouth_open > 0.005 => OralRole::FemaleToMale,
        _ => OralRole::None,
    };
    let is_anal = sid_l.contains("anal") || lbl_l.contains("anal");
    let is_explicit_penetration = sid_l.contains("missionary")
        || lbl_l.contains("missionary")
        || sid_l.contains("cowgirl")
        || lbl_l.contains("cowgirl")
        || sid_l.contains("doggy")
        || lbl_l.contains("doggy")
        || sid_l.contains("spoon")
        || lbl_l.contains("spoon")
        || sid_l.contains("ride")
        || lbl_l.contains("ride")
        || sid_l.contains("riding")
        || lbl_l.contains("riding")
        || sid_l.contains("mating")
        || sid_l.contains("amazon")
        || sid_l.contains("prone")
        || sid_l.contains("lotus")
        || sid_l.contains("behind")
        || sid_l.contains("leg_up")
        || sid_l.contains("bent_over")
        || sid_l.contains("pinned")
        || sid_l.contains("wheelbarrow")
        || sid_l.contains("carry")
        || sid_l.contains("standing_face")
        || sid_l.contains("wall_face")
        || sid_l.contains("seated_sex")
        || sid_l.contains("bedtime")
        || sid_l.contains("side_by_side")
        || sid_l.contains("sideways");
    let is_foreplay_only = !is_explicit_penetration
        && (sid_l.contains("boobjob")
            || lbl_l.contains("boobjob")
            || sid_l.contains("titjob")
            || sid_l.contains("handjob")
            || lbl_l.contains("handjob")
            || sid_l.contains("kiss")
            || lbl_l.contains("kiss")
            || sid_l.contains("foreplay")
            || lbl_l.contains("foreplay")
            || sid_l.contains("caress")
            || lbl_l.contains("caress")
            || sid_l.contains("nipple")
            || lbl_l.contains("nipple")
            || sid_l.contains("finger")
            || lbl_l.contains("finger")
            || sid_l.contains("clit")
            || lbl_l.contains("clit")
            || sid_l.contains("seduction")
            || lbl_l.contains("seduction"));
    let contact_mode = match json_str_field(obj, "contact_mode").as_deref() {
        Some("none") => ContactMode::None,
        Some("foreplay") | Some("kiss") | Some("breast") => ContactMode::Foreplay,
        Some("oral") => ContactMode::Oral,
        Some("anal") => ContactMode::Anal,
        Some("vaginal") => ContactMode::Vaginal,
        _ if oral_role != OralRole::None => ContactMode::Oral,
        _ if is_anal => ContactMode::Anal,
        _ if is_foreplay_only => ContactMode::Foreplay,
        _ => ContactMode::Vaginal,
    };
    let default_depth = match contact_mode {
        ContactMode::Oral => 0.110,
        ContactMode::Vaginal | ContactMode::Anal => 0.145,
        _ => 0.145,
    };
    let depth_limit_m = json_f32_field(obj, "depth_limit_m")
        .unwrap_or(default_depth)
        .clamp(0.06, 0.24);
    let strip = match json_str_field(obj, "strip").as_deref() {
        Some("none") => StripLevel::None,
        Some("bottoms") => StripLevel::BottomsOnly,
        Some("bikini") => StripLevel::Bikini,
        Some("top") => StripLevel::Top,
        _ => StripLevel::Full,
    };
    Ok(Stage {
        id: sid,
        label,
        default_speed,
        strip,
        penis_bend_deg,
        oral_mouth_open,
        oral_role,
        contact_mode,
        depth_limit_m,
        clip,
    })
}

/// What the pack folders hold now (folder, file names, sizes and change times), to notice
/// dropped-in, removed or replaced files without reloading every `.panim`.
pub fn packs_fingerprint() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let Some(root) = first_populated_packs_dir(&packs_dir_candidates()) else { return 0 };
    root.hash(&mut h);
    let Ok(entries) = fs::read_dir(&root) else { return 0 };
    let mut dirs: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| is_pack_dir(p)).collect();
    dirs.sort();
    for d in dirs {
        d.hash(&mut h);
        let Ok(files) = fs::read_dir(&d) else { continue };
        let mut list: Vec<(String, u64, u128)> = files
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                if !(name.ends_with(".panim") || name == "pack.json") {
                    return None;
                }
                let md = e.metadata().ok()?;
                let mtime = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
                Some((name, md.len(), mtime))
            })
            .collect();
        list.sort();
        list.hash(&mut h);
    }
    h.finish()
}

/// Loads all external `.panim` animation packs from `packs_dir()`.
/// Never falls back to a broken partial-skeleton placeholder — if zero packs are found, logs the
/// exact expected path and searched candidates so the user can fix their install cleanly.
pub fn load_all_packs() -> Vec<AnimPack> {
    let mut packs = Vec::new();
    let candidates = packs_dir_candidates();
    if let Some(dir) = first_populated_packs_dir(&candidates) {
        if let Ok(entries) = fs::read_dir(&dir) {
            let mut dirs: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| is_pack_dir(p))
                .collect();
            dirs.sort();
            for p in dirs {
                match load_pack_dir(&p) {
                    Ok(pack) => {
                        tracing::info!(
                            "intimacy: loaded pack '{}' ({} stages) from {}",
                            pack.id,
                            pack.stages.len(),
                            p.display()
                        );
                        packs.push(pack);
                    }
                    Err(e) => tracing::warn!("intimacy: skipped pack {}: {e}", p.display()),
                }
            }
        }
    }
    if packs.is_empty() {
        let searched = candidates
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(" | ");
        tracing::error!(
            "intimacy: NO .panim animation packs found! Expected packs in '{}' (searched: {}). Extract the full VISF zip (including mods\\intimacy\\packs\\) into your LARP folder or reinstall with BBC Mod Manager.",
            expected_packs_dir_hint().display(),
            searched,
        );
    } else {
        // Keep `mandy_bedroom_core` as Jason's default Pack 0 (3rd-person Orbit), place
        // `sfm_pov_pack` next for effortless pack-switch / swipe testing, and keep
        // `lucia_pleasure_bed` as Lucia's default Pack (first `lucia_*` pack).
        packs.sort_by_key(|p| match p.id.as_str() {
            "mandy_bedroom_core" => 0u8,
            "sfm_pov_pack" => 1u8,
            "lucia_pleasure_bed" => 2u8,
            "lucia_femdom_riding" => 3u8,
            id if id.starts_with("lucia_") => 4u8,
            _ => 5u8,
        });
    }
    packs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal valid one-actor, two-frame `.panim`.
    fn tiny_panim() -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"PANM");
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&30.0f32.to_le_bytes());
        buf.extend_from_slice(&2u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&(1.0f32 / 30.0).to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        for f in [0.1f32, -0.2, 0.3, 1.5] {
            buf.extend_from_slice(&f.to_le_bytes());
        }
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&[0u8; 12]);
        buf.extend_from_slice(&0x34C5_3E77u32.to_le_bytes());
        buf.extend_from_slice(&[3u8, 0, 0, 0]);
        for q in [[0.0f32, 0.0, 0.0, 1.0], [0.0, 0.0, 0.70710677, 0.70710677]] {
            for v in q {
                buf.extend_from_slice(&v.to_le_bytes());
            }
        }
        for t in [[0.0f32, 0.0, 0.0], [0.0, 0.5, 0.0]] {
            for v in t {
                buf.extend_from_slice(&v.to_le_bytes());
            }
        }
        buf
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("visf-pack-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn folder_without_pack_json_loads_every_panim_a_to_z() {
        let root = temp_dir("dropin");
        let dir = root.join("my_wall_pack");
        fs::create_dir_all(&dir).unwrap();
        for f in ["03_wall_behind.panim", "01_wall_oral.PANIM", "02_wall_kiss.panim"] {
            fs::write(dir.join(f), tiny_panim()).unwrap();
        }
        fs::write(dir.join("notes.txt"), "x").unwrap();
        fs::write(dir.join("04_broken.panim"), b"nope").unwrap();
        assert!(is_pack_dir(&dir));
        let p = load_pack_dir(&dir).expect("loads");
        assert_eq!(p.id, "my_wall_pack");
        assert_eq!(p.name, "My Wall Pack");
        assert_eq!(p.anchor_type, "wall");
        assert!(!p.first_person_pack);
        let ids: Vec<_> = p.stages.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["01_wall_oral", "02_wall_kiss", "03_wall_behind"], "A to Z, broken file skipped");
        assert_eq!(p.stages[0].label, "Wall Oral");
        assert_eq!(p.stages[0].oral_role, OralRole::FemaleToMale, "roles still come from the name");
        assert_eq!(p.stages[1].contact_mode, ContactMode::Foreplay);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn pack_json_stages_come_first_then_unlisted_files() {
        let root = temp_dir("mixed");
        let dir = root.join("crib_couch");
        fs::create_dir_all(&dir).unwrap();
        for f in ["a_new.panim", "z_listed.panim", "b_new.panim"] {
            fs::write(dir.join(f), tiny_panim()).unwrap();
        }
        fs::write(
            dir.join("pack.json"),
            r#"{ "id": "crib_couch", "name": "Couch", "anchor_type": "couch", "stages": [ { "id": "z", "label": "Listed", "file": "z_listed.panim" } ] }"#,
        )
        .unwrap();
        let p = load_pack_dir(&dir).expect("loads");
        let ids: Vec<_> = p.stages.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["z", "a_new", "b_new"]);
        assert_eq!(p.name, "Couch");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn reserved_and_empty_folders_are_not_packs() {
        let root = temp_dir("reserved");
        let getup = root.join("after-finisher");
        fs::create_dir_all(&getup).unwrap();
        fs::write(getup.join("getup.panim"), tiny_panim()).unwrap();
        let empty = root.join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert!(!is_pack_dir(&getup));
        assert!(!is_pack_dir(&empty));
        assert!(!has_any_pack(&root));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn names_and_places_from_folder_and_file_names() {
        assert_eq!(pretty_name("01_car_front_kneel_oral"), "Car Front Kneel Oral");
        assert_eq!(pretty_name("10-sofa oral"), "Sofa Oral");
        assert_eq!(pretty_name("007"), "007");
        assert_eq!(file_stem("01_x.panim"), "01_x");
        for (folder, want) in [
            ("car_front_extra", "car_front"),
            ("my_car_rear", "car_rear"),
            ("crib_chair", "chair"),
            ("sofa_fun", "couch"),
            ("kitchen_counter", "table"),
            ("public_wall", "wall"),
            ("random_stuff", "bed"),
        ] {
            assert_eq!(infer_anchor_type(folder), want, "{folder}");
        }
    }

    #[test]
    fn panim_round_trip_binary_parser() {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"PANM");
        buf.extend_from_slice(&1u16.to_le_bytes()); // version
        buf.extend_from_slice(&1u16.to_le_bytes()); // looping
        buf.extend_from_slice(&30.0f32.to_le_bytes());
        buf.extend_from_slice(&2u32.to_le_bytes()); // 2 frames
        buf.extend_from_slice(&1u16.to_le_bytes()); // 1 actor
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes()); // 1 track
        buf.extend_from_slice(&(1.0f32 / 30.0).to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        // ActorHeader (32 bytes)
        for f in [0.1f32, -0.2, 0.3, 1.5] {
            buf.extend_from_slice(&f.to_le_bytes());
        }
        buf.extend_from_slice(&1u16.to_le_bytes()); // 1 track
        buf.extend_from_slice(&1u16.to_le_bytes()); // female
        buf.extend_from_slice(&[0u8; 12]);
        // TrackHeader (8 bytes): SKEL_Head, rot+trans
        buf.extend_from_slice(&0x34C5_3E77u32.to_le_bytes());
        buf.extend_from_slice(&[3u8, 0, 0, 0]);
        // 2 quats + 2 vec3
        for q in [[0.0f32, 0.0, 0.0, 1.0], [0.0, 0.0, 0.70710677, 0.70710677]] {
            for v in q {
                buf.extend_from_slice(&v.to_le_bytes());
            }
        }
        for t in [[0.0f32, 0.0, 0.0], [0.0, 0.5, 0.0]] {
            for v in t {
                buf.extend_from_slice(&v.to_le_bytes());
            }
        }

        let clip = parse_panim(&buf).expect("parse_panim");
        assert_eq!(clip.frame_count, 2);
        assert_eq!(clip.actors.len(), 1);
        assert_eq!(clip.actors[0].tracks[0].bone_hash, 0x34C5_3E77);
        let (q, t) = clip.actors[0].tracks[0].sample(0, 1, 0.5);
        assert!(q.is_some());
        assert!((t.unwrap().y - 0.25).abs() < 1e-5);
    }

    #[test]
    fn json_manifest_stage_splitter_works() {
        let sample = r#"{
            "id": "demo",
            "name": "Demo Pack",
            "stages": [
                { "id": "s0", "label": "Stage 0", "file": "s0.panim", "default_speed": 1.25, "strip": "top", "actor1_offset": [0.05, -0.10, 0.04], "penis_bend_deg": 10.0 },
                { "id": "s1", "label": "Stage 1", "file": "s1.panim", "strip": "full" }
            ]
        }"#;
        let objs = split_stage_objects(sample);
        assert_eq!(objs.len(), 2);
        assert_eq!(json_str_field(objs[0], "file").as_deref(), Some("s0.panim"));
        assert_eq!(json_f32_field(objs[0], "default_speed"), Some(1.25));
        assert_eq!(json_f32_field(objs[0], "penis_bend_deg"), Some(10.0));
        assert_eq!(json_vec3_field(objs[0], "actor1_offset"), Some(Vec3::new(0.05, -0.10, 0.04)));
        assert_eq!(json_vec3_field(objs[1], "actor1_offset"), None);
        assert_eq!(json_str_field(objs[1], "strip").as_deref(), Some("full"));
    }

    #[test]
    fn packs_dir_finds_flat_and_skips_empty_candidate() {
        let base = std::env::temp_dir().join(format!("visf-pack-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let empty = base.join("empty_packs");
        let populated = base.join("flat_larp").join("mods").join("intimacy").join("packs");
        let pack_sub = populated.join("mandy_bedroom_core");
        fs::create_dir_all(&empty).unwrap();
        fs::create_dir_all(&pack_sub).unwrap();
        fs::write(pack_sub.join("pack.json"), "{}").unwrap();

        let mut cands = Vec::new();
        cands.push(empty.clone());
        push_pack_candidates_for_dir(&mut cands, &base.join("flat_larp"));
        let found = first_populated_packs_dir(&cands);
        assert_eq!(found.as_deref(), Some(populated.as_path()));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn bundled_packs_parse_with_exact_oral_roles() {
        let packs_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("packs");
        if !packs_root.is_dir() {
            return;
        }
        let mut total_stages = 0usize;
        let mut m2f_count = 0usize;
        let mut mutual_count = 0usize;
        for entry in fs::read_dir(&packs_root).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("pack.json").is_file() {
                let pack = load_pack_dir(&p).unwrap_or_else(|e| panic!("failed to load {}: {e}", p.display()));
                assert!(!pack.stages.is_empty(), "empty pack {}", pack.id);
                for st in &pack.stages {
                    assert_eq!(st.clip.actors.len(), 2, "stage {}/{} must have 2 actors", pack.id, st.id);
                    if st.oral_role == OralRole::MaleToFemale {
                        assert!(st.oral_mouth_open > 0.5, "m2f stage {}/{} missing oral_mouth_open", pack.id, st.id);
                        m2f_count += 1;
                    } else if st.oral_role == OralRole::Mutual69 {
                        mutual_count += 1;
                    }
                    total_stages += 1;
                }
            }
        }
        assert!(total_stages >= 135, "expected >= 135 stages (89 classic + 46 Lucia), got {total_stages}");
        assert!(m2f_count >= 14, "expected >= 14 male_to_female oral stages, got {m2f_count}");
        assert!(mutual_count >= 2, "expected >= 2 mutual_69 stages, got {mutual_count}");
    }

    #[test]
    fn sample_smooth_hits_exact_keyframes_and_stays_normalized() {
        let tr = BoneTrack {
            bone_hash: 0x34C5_3E77,
            rot: Some(vec![
                Quat::IDENTITY,
                Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), 0.12),
                Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), 0.24),
                Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), 0.12),
            ]),
            trans: Some(vec![
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(0.0, 0.10, 0.02),
                Vec3::new(0.0, 0.20, 0.04),
                Vec3::new(0.0, 0.10, 0.02),
            ]),
        };
        let (q0, t0) = tr.sample_smooth(1, 2, 0.0, true);
        let (q1, t1) = tr.sample_smooth(1, 2, 1.0, true);
        let (qm, tm) = tr.sample_smooth(1, 2, 0.5, true);
        assert!((t0.unwrap().y - 0.10).abs() < 1e-5);
        assert!((t1.unwrap().y - 0.20).abs() < 1e-5);
        assert!(tm.unwrap().y > 0.14 && tm.unwrap().y < 0.19, "mid y={}", tm.unwrap().y);
        let qn = qm.unwrap();
        let len = (qn.x * qn.x + qn.y * qn.y + qn.z * qn.z + qn.w * qn.w).sqrt();
        assert!((len - 1.0).abs() < 1e-4);
        assert!((q0.unwrap().z - tr.rot.as_ref().unwrap()[1].z).abs() < 1e-5);
        assert!((q1.unwrap().z - tr.rot.as_ref().unwrap()[2].z).abs() < 1e-5);
    }

    #[test]
    fn contact_mode_classifies_boobjob_foreplay_oral_and_vaginal_cleanly() {
        let packs_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("packs");
        if !packs_root.is_dir() {
            return;
        }
        let bed_extra = load_pack_dir(&packs_root.join("crib_bed_extra")).unwrap();
        let bj = bed_extra.stages.iter().find(|s| s.id == "06_bed_boobjob").unwrap();
        assert_eq!(bj.contact_mode, ContactMode::Foreplay, "boobjob must NOT trigger pelvic vaginal lock");
        let core = load_pack_dir(&packs_root.join("mandy_bedroom_core")).unwrap();
        let oral = core.stages.iter().find(|s| s.id == "02_kneel_oral").unwrap();
        let miss = core.stages.iter().find(|s| s.id == "03_missionary_slow").unwrap();
        assert_eq!(oral.contact_mode, ContactMode::Oral);
        assert_eq!(miss.contact_mode, ContactMode::Vaginal);
    }

    #[test]
    fn only_sfm_pov_pack_enables_first_person_pack_flag() {
        let packs_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("packs");
        if !packs_root.is_dir() {
            return;
        }
        let mut saw_sfm_pov = false;
        let mut non_fp_count = 0usize;
        for entry in fs::read_dir(&packs_root).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("pack.json").is_file() {
                let pack = load_pack_dir(&p).unwrap();
                if pack.id == "sfm_pov_pack" {
                    assert!(pack.first_person_pack, "sfm_pov_pack must set first_person_pack=true");
                    assert_eq!(pack.stages.len(), 7);
                    saw_sfm_pov = true;
                } else {
                    assert!(
                        !pack.first_person_pack,
                        "existing 3rd-person pack '{}' must keep first_person_pack=false",
                        pack.id
                    );
                    non_fp_count += 1;
                }
            }
        }
        assert!(saw_sfm_pov, "expected bundled packs/sfm_pov_pack");
        assert!(non_fp_count >= 14, "expected >= 14 untouched 3rd-person packs, got {non_fp_count}");
    }
}
