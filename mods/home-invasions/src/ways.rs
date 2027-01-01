//! The homes have no paths of the game's own. VI Interiors has a net of places its people walk over; this reads it from the
//! player's own copy and finds a way. A port of Home Invasions' `ways.h` (MIT).

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct At {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl At {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
}

pub fn flat(a: At, b: At) -> f32 {
    ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).sqrt()
}

pub fn apart(a: At, b: At) -> f32 {
    ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y) + (a.z - b.z) * (a.z - b.z)).sqrt()
}

#[derive(Clone, Debug, Default)]
pub struct Net {
    pub at: Vec<At>,
    pub next: Vec<Vec<usize>>,
}

impl Net {
    pub fn is_empty(&self) -> bool {
        self.at.is_empty()
    }
}

/// All numbers in the list behind `"key"`.
fn numbers(text: &str, key: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let pat = format!("\"{key}\"");
    let Some(k) = text.find(&pat) else { return out };
    let b = text.as_bytes();
    let Some(open) = text[k..].find('[') else { return out };
    let mut i = k + open;
    let mut depth = 0;
    while i < b.len() {
        match b[i] {
            b'[' => {
                depth += 1;
                i += 1;
            }
            b']' => {
                i += 1;
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            c if c == b'-' || c.is_ascii_digit() => {
                let start = i;
                i += 1;
                while i < b.len() && matches!(b[i], b'0'..=b'9' | b'.' | b'e' | b'E' | b'-' | b'+') {
                    i += 1;
                }
                if let Ok(v) = text[start..i].parse::<f64>() {
                    out.push(v);
                }
            }
            _ => i += 1,
        }
    }
    out
}

/// The net of a people file: `"places": [[x, y, z], ...]`, `"links": [[a, b], ...]`. Empty when it does not make sense.
pub fn read(text: &str) -> Net {
    let p = numbers(text, "places");
    let l = numbers(text, "links");
    if p.is_empty() || !p.len().is_multiple_of(3) || !l.len().is_multiple_of(2) {
        return Net::default();
    }
    let at: Vec<At> = p.chunks(3).map(|c| At::new(c[0] as f32, c[1] as f32, c[2] as f32)).collect();
    let mut next = vec![Vec::new(); at.len()];
    for c in l.chunks(2) {
        let (a, b) = (c[0] as i64, c[1] as i64);
        if a < 0 || b < 0 || a as usize >= at.len() || b as usize >= at.len() {
            return Net::default();
        }
        next[a as usize].push(b as usize);
        next[b as usize].push(a as usize);
    }
    Net { at, next }
}

pub fn nearest(n: &Net, to: At) -> Option<usize> {
    let mut best = None;
    let mut bd = 6.0;
    for (i, &a) in n.at.iter().enumerate() {
        let d = flat(a, to) + 3.0 * (a.z - to.z).abs();
        if d < bd {
            bd = d;
            best = Some(i);
        }
    }
    best
}

pub struct Reach {
    pub cost: Vec<f32>,
    pub from: Vec<Option<usize>>,
}

const FAR: f32 = 1e9;

/// What it costs to get everywhere; past somebody to avoid costs a lot.
pub fn reach(n: &Net, start: Option<usize>, avoid: Option<At>) -> Reach {
    let mut r = Reach { cost: vec![FAR; n.at.len()], from: vec![None; n.at.len()] };
    let Some(start) = start else { return r };
    let mut done = vec![false; n.at.len()];
    r.cost[start] = 0.0;
    loop {
        let mut at = None;
        for i in 0..n.at.len() {
            if !done[i] && r.cost[i] < 1e8 && at.is_none_or(|a: usize| r.cost[i] < r.cost[a]) {
                at = Some(i);
            }
        }
        let Some(at) = at else { return r };
        done[at] = true;
        for &o in &n.next[at] {
            let near = avoid.is_some_and(|w| apart(n.at[o], w) < 1.6);
            let c = r.cost[at] + apart(n.at[at], n.at[o]) + if near { 12.0 } else { 0.0 };
            if c < r.cost[o] {
                r.cost[o] = c;
                r.from[o] = Some(at);
            }
        }
    }
}

/// The way to `to`; small steps on one line become one.
pub fn way(n: &Net, r: &Reach, to: Option<usize>) -> Vec<At> {
    let Some(to) = to.filter(|&t| r.cost[t] <= 1e8) else { return Vec::new() };
    let mut all = Vec::new();
    let mut i = Some(to);
    while let Some(k) = i {
        all.push(n.at[k]);
        i = r.from[k];
    }
    all.reverse();
    let mut out = Vec::new();
    let mut i = 0;
    while i < all.len() {
        out.push(all[i]);
        let mut next = i + 1;
        let mut j = i + 2;
        while j < all.len() && flat(all[i], all[j]) < 8.0 {
            let (dx, dy) = (all[j].x - all[i].x, all[j].y - all[i].y);
            let len = (dx * dx + dy * dy).sqrt();
            let mut straight = len > 0.01 && (all[j].z - all[i].z).abs() < 0.3;
            for k in i + 1..j {
                if !straight {
                    break;
                }
                straight = ((all[k].x - all[i].x) * dy - (all[k].y - all[i].y) * dx).abs() / len < 0.12;
            }
            if !straight {
                break;
            }
            next = j;
            j += 1;
        }
        i = next;
    }
    out
}

/// How far somebody stands from the line between two places.
pub fn between(a: At, b: At, p: At) -> f32 {
    if (p.z - a.z).abs() > 2.0 {
        return 99.0;
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((p.x - a.x) * dx + (p.y - a.y) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    let (qx, qy) = (a.x + t * dx - p.x, a.y + t * dy - p.y);
    (qx * qx + qy * qy).sqrt()
}

/// Does the way lead past somebody? Not when it starts beside them.
pub fn blocked(n: &Net, r: &Reach, to: usize, who: At) -> bool {
    let mut i = to;
    while let Some(f) = r.from[i] {
        if between(n.at[f], n.at[i], who) < 0.9 && r.cost[f] > 1.5 {
            return true;
        }
        i = f;
    }
    false
}

/// Out of the home by the door that is quickest to reach; the last step is through it.
pub fn out(n: &Net, from: At, avoid: Option<At>, doors: &[At]) -> Vec<At> {
    let r = reach(n, nearest(n, from), avoid);
    let mut best = None;
    let mut bc = 1e8;
    let mut step = At::default();
    for &d in doors {
        let Some(i) = nearest(n, d) else { continue };
        if r.cost[i] > bc {
            continue;
        }
        let len = flat(n.at[i], d).max(0.05);
        let through = At::new(d.x + (d.x - n.at[i].x) / len * 2.5, d.y + (d.y - n.at[i].y) / len * 2.5, n.at[i].z);
        if let Some(w) = avoid
            && (between(n.at[i], through, w) < 1.1 || blocked(n, &r, i, w))
        {
            continue;
        }
        best = Some(i);
        bc = r.cost[i];
        step = through;
    }
    let mut w = way(n, &r, best);
    if !w.is_empty() {
        w.push(step);
    }
    w
}

/// As far from them as one gets without passing them.
pub fn hide(n: &Net, from: At, who: At) -> Vec<At> {
    let r = reach(n, nearest(n, from), Some(who));
    let mut best = None;
    let mut bs = -1e9;
    for i in 0..n.at.len() {
        if r.cost[i] < 1e8 {
            let s = apart(n.at[i], who).min(12.0) - 0.35 * r.cost[i];
            if s > bs {
                bs = s;
                best = Some(i);
            }
        }
    }
    way(n, &r, best)
}

pub fn to(n: &Net, from: At, who: At) -> Vec<At> {
    way(n, &reach(n, nearest(n, from), None), nearest(n, who))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = r#"{"places": [[0, 0, 1], [1, 0, 1], [2, 0, 1], [2, 2, 1], [5, 2, 1]], "links": [[0, 1], [1, 2], [2, 3], [3, 4]], "exits": []}"#;

    #[test]
    fn reads_a_net() {
        let n = read(LINE);
        assert_eq!(n.at.len(), 5);
        assert_eq!(n.next[2], vec![1, 3]);
        assert!(read(r#"{"places": [[0, 0]], "links": []}"#).is_empty());
        assert!(read(r#"{"places": [[0, 0, 0]], "links": [[0, 7]]}"#).is_empty());
        assert_eq!(read(r#"{"places": [[-1.5e0, 2.25, 3]]}"#).at[0], At::new(-1.5, 2.25, 3.0));
    }

    #[test]
    fn straight_steps_merge() {
        let n = read(LINE);
        let w = to(&n, At::new(0.0, 0.0, 1.0), At::new(5.0, 2.0, 1.0));
        assert_eq!(w, vec![At::new(0.0, 0.0, 1.0), At::new(2.0, 0.0, 1.0), At::new(2.0, 2.0, 1.0), At::new(5.0, 2.0, 1.0)]);
    }

    #[test]
    fn hides_away_and_gets_out() {
        let n = read(LINE);
        let h = hide(&n, At::new(2.0, 0.0, 1.0), At::new(0.0, 0.0, 1.0));
        assert_eq!(h.last().copied(), Some(At::new(5.0, 2.0, 1.0)));
        let o = out(&n, At::new(2.0, 0.0, 1.0), None, &[At::new(6.0, 2.0, 1.0)]);
        assert!(o.last().is_some_and(|s| s.x > 6.0));
    }
}
