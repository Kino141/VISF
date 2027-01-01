//! The ransom drop spots: a list the player builds in game (`ransom_mark_spot`, default 8), kept in `ransom-spots.ini`
//! beside `mods.ini`, one `spot = x, y, z` line each (where the player stood).

use std::path::PathBuf;

use addon_sdk::world::{self, Vec3};

pub const FILE: &str = "ransom-spots.ini";
const HEADER: &str = "; Ransom drop spots (ransom.dll): where a ransom bag can be left.\r\n\
; Add one in game with ransom_mark_spot (intimacy-keys.ini, default 8) where you stand, or by hand: spot = x, y, z\r\n\
[spots]\r\n";

/// The spots in a file's text (anything else is skipped).
pub fn parse(text: &str) -> Vec<Vec3> {
    text.lines().filter_map(parse_line).collect()
}

fn parse_line(line: &str) -> Option<Vec3> {
    let (key, value) = line.split_once('=')?;
    if key.trim() != "spot" {
        return None;
    }
    let n: Vec<f32> = value.split(',').map(|p| p.trim().parse::<f32>()).collect::<Result<_, _>>().ok()?;
    match n[..] {
        [x, y, z] if x.is_finite() && y.is_finite() && z.is_finite() => Some(Vec3::new(x, y, z)),
        _ => None,
    }
}

pub fn line(v: Vec3) -> String {
    format!("spot = {:.2}, {:.2}, {:.2}\r\n", v.x, v.y, v.z)
}

fn path() -> Option<PathBuf> {
    Some(world::keys_dir()?.join(FILE))
}

/// The saved spots (none when there is no file yet).
pub fn load() -> Vec<Vec3> {
    path().and_then(|p| std::fs::read_to_string(p).ok()).map_or_else(Vec::new, |t| parse(&t))
}

/// Adds `v` to the file (made with its header if new): how many spots there are now.
pub fn save(v: Vec3) -> std::io::Result<usize> {
    let p = path().ok_or_else(|| std::io::Error::other("no settings folder"))?;
    let mut text = std::fs::read_to_string(&p).unwrap_or_else(|_| HEADER.to_string());
    text.push_str(&line(v));
    std::fs::write(&p, &text)?;
    Ok(parse(&text).len())
}

/// A spot for a drop seen from `from`: one between `min_m` and `max_m` away, chosen by `roll`; else the nearest farther
/// than `min_m`; else the farthest there is. `None`: no spots.
pub fn pick(spots: &[Vec3], from: Vec3, min_m: f32, max_m: f32, roll: u64) -> Option<Vec3> {
    let d = |s: &Vec3| s.dist(from);
    let fit: Vec<Vec3> = spots.iter().copied().filter(|s| (min_m..=max_m).contains(&d(s))).collect();
    if !fit.is_empty() {
        return Some(fit[(roll % fit.len() as u64) as usize]);
    }
    let by = |a: &&Vec3, b: &&Vec3| d(a).total_cmp(&d(b));
    spots.iter().filter(|s| d(s) > min_m).min_by(by).or_else(|| spots.iter().max_by(by)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_round_trip_and_junk_is_skipped() {
        let v = Vec3::new(-1234.5, 678.25, 9.0);
        let text = format!("{HEADER}{}junk\r\nspot = 1, 2\r\nother = 1, 2, 3\r\nspot = a, 2, 3\r\n", line(v));
        assert_eq!(parse(&text), vec![v]);
    }

    #[test]
    fn pick_prefers_the_band_then_the_nearest_beyond_then_the_farthest() {
        let o = Vec3::new(0.0, 0.0, 0.0);
        let at = |x: f32| Vec3::new(x, 0.0, 0.0);
        let s = [at(100.0), at(800.0), at(1200.0), at(5000.0)];
        assert!(matches!(pick(&s, o, 500.0, 2000.0, 0), Some(v) if v == at(800.0)));
        assert!(matches!(pick(&s, o, 500.0, 2000.0, 1), Some(v) if v == at(1200.0)));
        assert_eq!(pick(&s, o, 2500.0, 3000.0, 7), Some(at(5000.0)), "nearest beyond the band");
        assert_eq!(pick(&[at(100.0), at(200.0)], o, 500.0, 900.0, 0), Some(at(200.0)), "all too close: the farthest");
        assert_eq!(pick(&[], o, 0.0, 1.0, 0), None);
    }
}
