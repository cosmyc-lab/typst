//! Networks: lines that run through stops, as on the map of a metro.
//!
//! A **stop** is a small circle with its name beside it. A **line** is a
//! stroke through the middle of its stops, and the key says which it is.

use super::collect::{Drawing, Path, Rgba};
use super::geom::{B, P, dist, dist_segment};

/// The largest circle of a stop.
const STOP: f64 = 24.0;

pub fn read(d: &mut Drawing) -> Option<String> {
    let rounds = rounds(d);
    // Each stroke with the stops it runs through, in their order.
    let mut lines: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut key: Vec<(usize, usize)> = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        if path.closed || path.used || !path.visible() {
            continue;
        }
        let stops = along(&path.points, &rounds);
        if stops.len() > 1 {
            lines.push((i, stops));
        } else if let Some(label) = sample(d, path) {
            key.push((i, label));
        } else {
            return None;
        }
    }
    let is_met = |stop: usize| lines.iter().any(|(_, stops)| stops.contains(&stop));
    if rounds.len() < 4
        || lines.len() < 2
        || !lines.iter().any(|(_, stops)| stops.len() > 2)
        || !(0..rounds.len()).all(is_met)
    {
        return None;
    }
    let names = named(d, &rounds, &key)?;

    let style = |i: usize| (d.paths[i].stroke, d.paths[i].dashed);
    let word = |label: usize| d.labels[label].text.as_str();
    let of_key = |test: &dyn Fn((Option<Rgba>, bool)) -> bool| {
        key.iter()
            .find(|(i, _)| test(style(*i)))
            .map(|(_, label)| word(*label))
    };
    let mut parts: Vec<String> = Vec::new();
    for (i, own) in &lines {
        let (color, dashed) = style(*i);
        // A dashed sample in a color of its own is of the lines of all colors.
        let name = of_key(&|of| of == (color, dashed)).map(String::from).or_else(|| {
            let line = of_key(&|of| of.0 == color)?;
            let way = of_key(&|of| {
                of.1 == dashed && !lines.iter().any(|(j, _)| style(*j).0 == of.0)
            });
            Some(way.map_or(line.into(), |way| format!("{line}, {way}")))
        });
        let name = name.map(|name| format!("{name}: ")).unwrap_or_default();
        let own: Vec<&str> = own.iter().map(|&stop| word(names[stop])).collect();
        parts.push(format!("{name}{}", own.join(" — ")));
    }
    let said: Vec<usize> =
        names.iter().copied().chain(key.iter().map(|key| key.1)).collect();
    for label in said {
        d.labels[label].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    Some(format!("Lines: {}", parts.join("; ")))
}

/// The small circles, each once.
fn rounds(d: &Drawing) -> Vec<B> {
    let mut found: Vec<B> = Vec::new();
    for path in d.paths.iter().filter(|p| p.closed && !p.used && p.visible()) {
        let (b, c) = (path.bbox, path.bbox.center());
        let half = b.w() / 2.0;
        let is_round = (3.0..STOP).contains(&b.w())
            && path.points.len() > 8
            && path.points.iter().all(|p| (dist(*p, c) - half).abs() < 0.05 * half);
        if is_round && !found.iter().any(|o| dist(o.center(), c) < 1.0) {
            found.push(b);
        }
    }
    found
}

/// The circles whose middle `points` run through, from its start on.
fn along(points: &[P], rounds: &[B]) -> Vec<usize> {
    let mut found: Vec<(f64, usize)> = Vec::new();
    for (r, round) in rounds.iter().enumerate() {
        let (c, mut run) = (round.center(), 0.0);
        for w in points.windows(2) {
            if dist_segment(c, w[0], w[1]) < 1.0 {
                found.push((run + dist(w[0], c), r));
                break;
            }
            run += dist(w[0], w[1]);
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, round)| round).collect()
}

/// The text after a short level line: what such lines are.
fn sample(d: &Drawing, path: &Path) -> Option<usize> {
    let (b, (_, y)) = (path.bbox, path.bbox.center());
    let is_level = b.h() < 0.1 && (8.0..70.0).contains(&b.w());
    let after = |l: &B| (-1.0..16.0).contains(&(l.x0 - b.x1)) && l.y0 < y && y < l.y1;
    let label = d.labels.iter().position(|l| !l.used && after(&l.bbox));
    label.filter(|_| is_level)
}

/// The stops with their names: the text closest to each, one of its own.
fn named(d: &Drawing, rounds: &[B], key: &[(usize, usize)]) -> Option<Vec<usize>> {
    let far = |stop: &B, label: &B| {
        let (dx, dy) = (
            (label.x0 - stop.x1).max(stop.x0 - label.x1).max(0.0),
            (label.y0 - stop.y1).max(stop.y0 - label.y1).max(0.0),
        );
        libm::hypot(dx, dy)
    };
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (l, label) in d.labels.iter().enumerate() {
        let is_name = !label.used
            && label.text.contains(char::is_alphabetic)
            && !key.iter().any(|key| key.1 == l);
        for (r, round) in rounds.iter().enumerate().filter(|_| is_name) {
            pairs.push((far(round, &label.bbox), r, l));
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut names: Vec<Option<usize>> = vec![None; rounds.len()];
    for (far, round, label) in pairs {
        if far < 14.0 && names[round].is_none() && !names.contains(&Some(label)) {
            names[round] = Some(label);
        }
    }
    names.into_iter().collect()
}
