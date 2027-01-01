//! Circles that overlap: what belongs to one, and to several.

use super::collect::Drawing;
use super::geom::{P, dist, dist_path, inside};

pub fn read(d: &mut Drawing) -> Option<String> {
    let mut rounds: Vec<(usize, P, f64)> = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        let (b, c) = (path.bbox, path.bbox.center());
        let r = b.w().max(b.h()) / 2.0;
        let round = path.closed
            && path.visible()
            && !path.used
            && path.points.len() > 8
            && r > 20.0
            && b.w().min(b.h()) > 0.55 * b.w().max(b.h())
            && bulges(&path.points)
            && path.points.iter().all(|p| {
                let (x, y) = ((p.0 - c.0) / b.w() * 2.0, (p.1 - c.1) / b.h() * 2.0);
                (0.85..1.15).contains(&libm::hypot(x, y)) || b.w() / b.h() > 1.05
            })
            && mirrors(&path.points, c, 0.1 * r);
        if round
            && !rounds
                .iter()
                .any(|(_, o, s)| dist(*o, c) < 1.0 && (s - r).abs() < 1.0)
        {
            rounds.push((i, c, r));
        }
    }
    let mut outlines: Vec<Vec<P>> = d.paths.iter().map(|p| p.points.clone()).collect();
    if rounds.len() < 2 {
        // Each piece of the plane can be an outline of its own.
        rounds.clear();
        for (c, r) in circles_of_arcs(d) {
            rounds.push((outlines.len(), c, r));
            let turn = |i: usize| std::f64::consts::TAU * i as f64 / 64.0;
            let at =
                |i: usize| (c.0 + r * libm::cos(turn(i)), c.1 + r * libm::sin(turn(i)));
            outlines.push((0..64).map(at).collect());
        }
    }
    // Each one overlaps another, and none is in another.
    let meets = |a: &(usize, P, f64), b: &(usize, P, f64)| {
        let far = dist(a.1, b.1);
        far < 0.95 * (a.2 + b.2) && far > 0.8 * (a.2 - b.2).abs() + 1.0
    };
    rounds.retain({
        let all = rounds.clone();
        move |a| all.iter().any(|b| b.0 != a.0 && meets(a, b))
    });
    if !(2..=5).contains(&rounds.len()) {
        return None;
    }

    let mut names: Vec<Option<usize>> = vec![None; rounds.len()];
    let mut parts: Vec<(Vec<usize>, usize)> = Vec::new();
    for (l, label) in d.labels.iter().enumerate() {
        if label.used {
            continue;
        }
        let c = label.bbox.center();
        let of: Vec<usize> = (0..rounds.len())
            .filter(|&r| inside(c, &outlines[rounds[r].0]))
            .collect();
        match of[..] {
            [] => {}
            // The first text of its own names a circle.
            [r] if names[r].is_none() => names[r] = Some(l),
            _ => parts.push((of, l)),
        }
    }
    // A name set outside goes to the circle it is closest to.
    for (l, label) in d.labels.iter().enumerate() {
        let c = label.bbox.center();
        if label.used || names.contains(&Some(l)) || parts.iter().any(|p| p.1 == l) {
            continue;
        }
        let near = (0..rounds.len()).min_by(|&a, &b| {
            let far = |r: usize| dist(rounds[r].1, c) - rounds[r].2;
            far(a).total_cmp(&far(b))
        })?;
        if dist(rounds[near].1, c) > 1.8 * rounds[near].2 {
            continue;
        }
        if let Some(inner) = names[near].replace(l)
            && inner != l
        {
            parts.push((vec![near], inner));
        }
    }
    if names.iter().any(Option::is_none) {
        return None;
    }
    let name = |r: usize| names[r].map_or("", |l| d.labels[l].text.as_str());
    let all: Vec<&str> = (0..rounds.len()).map(name).collect();
    let mut text = format!("Circles that overlap: {}", all.join(", "));
    let mut merged: Vec<(Vec<usize>, Vec<&str>)> = Vec::new();
    for (of, l) in &parts {
        let own = d.labels[*l].text.as_str();
        match merged.iter_mut().find(|m| m.0 == *of) {
            Some(m) => m.1.push(own),
            None => merged.push((of.clone(), vec![own])),
        }
    }
    for (of, texts) in merged {
        let of: Vec<&str> = of.into_iter().map(name).collect();
        let place = if of.len() == 1 {
            format!("in {} only", of[0])
        } else {
            format!("in {}", of.join(" and "))
        };
        text.push_str(&format!("; {place}: {}", texts.join(", ")));
    }
    for l in names.iter().flatten().chain(parts.iter().map(|p| &p.1)) {
        d.labels[*l].used = true;
    }
    for (i, ..) in rounds {
        if let Some(path) = d.paths.get_mut(i) {
            path.used = true;
            continue;
        }
        for path in &mut d.paths {
            path.used = true;
        }
    }
    Some(text)
}

/// The circles whose arcs bound the pieces of a drawing: each is seen nearly
/// whole, a part of it here and another there.
fn circles_of_arcs(d: &Drawing) -> Vec<(P, f64)> {
    /// A circle, and which twelfths of it are drawn.
    struct Round {
        c: P,
        r: f64,
        seen: [bool; 12],
    }
    let mut found: Vec<Round> = Vec::new();
    let pieces = d
        .paths
        .iter()
        .filter(|p| !p.used && p.visible() && p.points.len() > 8);
    for w in pieces.flat_map(|path| path.points.windows(3)) {
        let Some((c, r)) = through(w[0], w[1], w[2]) else { continue };
        if !(20.0..400.0).contains(&r) {
            continue;
        }
        let angle = libm::atan2(w[1].1 - c.1, w[1].0 - c.0) + std::f64::consts::PI;
        let part = (angle / std::f64::consts::TAU * 12.0) as usize % 12;
        let same = |o: &Round| dist(o.c, c) < 1.5 && (o.r - r).abs() < 1.5;
        match found.iter().position(same) {
            Some(round) => found[round].seen[part] = true,
            None if found.len() < 60 => {
                let mut seen = [false; 12];
                seen[part] = true;
                found.push(Round { c, r, seen });
            }
            None => return Vec::new(),
        }
    }
    found.retain(|round| round.seen.iter().filter(|seen| **seen).count() > 10);
    found.into_iter().map(|round| (round.c, round.r)).collect()
}

/// The circle through three points, unless they are on a line.
fn through(a: P, b: P, c: P) -> Option<(P, f64)> {
    let (b, c) = ((b.0 - a.0, b.1 - a.1), (c.0 - a.0, c.1 - a.1));
    let cross = 2.0 * (b.0 * c.1 - b.1 * c.0);
    if cross.abs() < 1e-6 {
        return None;
    }
    let (p, q) = (b.0 * b.0 + b.1 * b.1, c.0 * c.0 + c.1 * c.1);
    let (x, y) = ((c.1 * p - b.1 * q) / cross, (b.0 * q - c.0 * p) / cross);
    Some(((a.0 + x, a.1 + y), libm::hypot(x, y)))
}

/// Whether each point has one across the center, as in a circle seen at any
/// angle and not in the area under a curve.
fn mirrors(outline: &[P], c: P, slack: f64) -> bool {
    outline
        .iter()
        .all(|p| dist_path((2.0 * c.0 - p.0, 2.0 * c.1 - p.1), outline) < slack)
}

/// Whether the outline turns one way only, as a circle seen at any angle.
fn bulges(outline: &[P]) -> bool {
    let n = outline.len();
    let turn = |i: usize| {
        let (a, b, c) = (outline[i], outline[(i + 1) % n], outline[(i + 2) % n]);
        let long = dist(a, b) * dist(b, c);
        if long < 1e-6 {
            return 0.0;
        }
        ((b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0)) / long
    };
    let turns: Vec<f64> = (0..n).map(turn).collect();
    !(turns.iter().any(|t| *t > 0.05) && turns.iter().any(|t| *t < -0.05))
}
