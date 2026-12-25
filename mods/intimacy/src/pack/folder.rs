//! Loose pack folders (Kino141): every `.panim` in a pack folder loads, `pack.json` optional.
//! Files not listed in `pack.json` are added A to Z; folders without one get their name, place
//! and POV from the folder name. `packs_fingerprint` lets the game notice dropped-in files.
//! Hooked from `load_pack_dir` / `is_pack_dir` in `pack.rs`.

use std::fs;
use std::path::{Path, PathBuf};

use super::*;

/// The `.panim` file names in `dir`, A to Z (case ignored).
pub(super) fn panim_files_in(dir: &Path) -> Vec<String> {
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
pub(super) fn file_stem(file: &str) -> String {
    Path::new(file).file_stem().map_or_else(|| file.to_owned(), |s| s.to_string_lossy().into_owned())
}

/// `"01_car_front_kneel_oral"` -> `"Car Front Kneel Oral"`: leading number dropped, `_` / `-` to
/// spaces, each word capitalised.
pub(super) fn pretty_name(raw: &str) -> String {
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
pub(super) fn load_stage(dir: &Path, obj: &str, file: &str, listed: bool, anchor_type: &str) -> Result<Stage, String> {
    let panim_path = dir.join(file);
    let bytes = fs::read(&panim_path)
        .map_err(|e| format!("reading {}: {e}", panim_path.display()))?;
    let mut clip = parse_panim(&bytes)?;
    if !check_cast(anchor_type, &clip.actors) {
        return Err(format!("{file} does not match the actor count or rig order for {anchor_type}"));
    }
    if let Some(third) = clip.actors.get_mut(2) {
        if let Some(offset) = json_vec3_field(obj, "actor2_offset") {
            third.root_offset = third.root_offset.add(offset);
        }
        if let Some(deg) = json_f32_field(obj, "actor2_yaw_deg") {
            third.root_yaw += deg.to_radians();
        }
    }
    if let Some(actor) = clip.actors.get_mut(1) {
        actor.butt_jiggle_limit_pct = json_f32_field(obj, "butt_jiggle_limit_pct")
            .filter(|pct| pct.is_finite() && *pct >= 0.0);
    }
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
        baked_alignment: json_bool_field(obj, "baked_alignment").unwrap_or(false),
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

    /// A two-actor clip (man, woman), as every pair pack needs (`check_cast`).
    fn tiny_pair_panim() -> Vec<u8> {
        let one = tiny_panim();
        // The actor block starts at its root offset (0.1, -0.2, 0.3) after the 32-byte header.
        let start = one.windows(4).position(|w| w == 0.1f32.to_le_bytes()).unwrap();
        let block = one[start..].to_vec();
        let mut out = one[..start].to_vec();
        out[16..18].copy_from_slice(&2u16.to_le_bytes()); // actor_count
        let mut male = block.clone();
        male[18..20].copy_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&male);
        out.extend_from_slice(&block);
        out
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
            fs::write(dir.join(f), tiny_pair_panim()).unwrap();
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
            fs::write(dir.join(f), tiny_pair_panim()).unwrap();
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

    /// The fork's `billyy_extended/01_doggy` stage has a matched finish in `climax/` (made by
    /// `tools/intimacy/build_finish_from_template.py`). Upstream's finish test skips this stage
    /// because its stage count only covers upstream packs; this checks the same rules.
    #[test]
    fn fork_doggy_finish_matches_its_stage() {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let library = crate::pack::load_pack_dir(&here.join("climax")).unwrap();
        let pack = crate::pack::load_pack_dir(&here.join("../../packs/billyy_extended")).unwrap();
        let stage = pack.stages.iter().find(|s| s.id == "01_doggy").expect("doggy stage");
        assert!(stage.uses_paired_finish() && stage.clip.looping);
        let shot = &library.stages.iter().find(|s| s.id == "billyy_extended__01_doggy").expect("doggy finish").clip;
        assert!(!shot.looping && shot.actors.len() == 2);
        let angle = |a: crate::math::Quat, b: crate::math::Quat| a.conj().mul(b).normalize().w.abs().min(1.0).acos() * 2.0;
        for (actor, loop_actor) in shot.actors.iter().zip(&stage.clip.actors) {
            assert_eq!(actor.rig_kind, loop_actor.rig_kind);
            let head = |a: &crate::pack::ActorClip| {
                a.tracks.iter().find(|t| t.bone_hash == crate::math::joaat32("SKEL_Head")).and_then(|t| t.rot.clone()).unwrap()
            };
            let (fin, lp) = (head(actor), head(loop_actor));
            assert!(angle(fin[0], lp[0]) < 0.002, "finish starts on the loop's first frame");
            assert!(fin.iter().any(|&q| angle(fin[0], q) > 0.01), "static head");
            assert!(angle(fin[0], *fin.last().unwrap()) < 0.002, "end pose");
        }
    }
}
