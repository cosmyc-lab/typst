//! Vectors: arrows that bear a name, such as the forces on a block. Where one
//! points is what it says.

use super::collect::Drawing;
use super::geom::{P, dist, dist_path, inside};
use super::graph::has_own_head;

/// The arrow set over a letter that names a vector.
const OVER: char = '\u{20d7}';
/// How far from its arrow a name stands.
const NEAR: f64 = 14.0;

struct Arrow {
    path: usize,
    tail: P,
    tip: P,
    name: Option<usize>,
}

pub fn read(d: &mut Drawing) -> Option<String> {
    // An arrow drawn apart from its letter is over it.
    for i in 0..d.labels.len() {
        let over = d.labels[i].bbox;
        if d.labels[i].text.trim() != OVER.to_string() {
            continue;
        }
        let under = (0..d.labels.len()).find(|&j| {
            let label = &d.labels[j];
            j != i
                && label.text.chars().count() <= 2
                && (label.bbox.center().0 - over.center().0).abs() < 4.0
                && label.bbox.dist(over.center()) < 12.0
        });
        if let Some(j) = under {
            d.labels[j].text.push(OVER);
            d.labels[i].used = true;
        }
    }
    let mut arrows: Vec<Arrow> = (0..d.paths.len())
        .filter(|&i| {
            let path = &d.paths[i];
            !path.closed && path.points.len() == 2 && path.bbox.diag() > 12.0
        })
        .filter_map(|i| {
            let (a, b) = (d.paths[i].points[0], d.paths[i].points[1]);
            let (tail, tip) = match [0, 1].map(|end| has_own_head(d, i, end)) {
                [true, false] => (b, a),
                [false, true] => (a, b),
                _ => return None,
            };
            Some(Arrow { path: i, tail, tip, name: None })
        })
        .collect();
    // Each name goes to the closest arrow left, the surest first.
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (l, label) in d.labels.iter().enumerate() {
        if label.used || label.text.trim().chars().all(|c| c == OVER) {
            continue;
        }
        if !(label.is_vector || label.text.contains(OVER)) {
            continue;
        }
        for (a, arrow) in arrows.iter().enumerate() {
            let far = label.bbox.dist_path(&d.paths[arrow.path].points);
            if far < NEAR {
                pairs.push((far, l, a));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut named: Vec<usize> = Vec::new();
    for (_, l, a) in pairs {
        if arrows[a].name.is_none() && !named.contains(&l) {
            arrows[a].name = Some(l);
            named.push(l);
        }
    }
    let vectors = d
        .labels
        .iter()
        .filter(|label| !label.used && (label.is_vector || label.text.contains(OVER)))
        .count();
    if named.len() < 2 || named.len() < vectors {
        return None;
    }
    // An arrow from a name to another ties them, it is not what they name.
    let leaves_name = arrows.iter().any(|arrow| {
        arrow.name.is_some_and(|l| {
            let b = &d.labels[l].bbox;
            b.dist(arrow.tail) < 5.0 && b.dist(arrow.tip) > 20.0
        })
    });
    if leaves_name {
        return None;
    }
    arrows.retain(|arrow| arrow.name.is_some());

    let text = |l: usize| d.labels[l].text.clone();
    // What an arrow starts on: the innermost shape around its start that
    // holds a word.
    let on = |p: P| -> Option<usize> {
        d.paths
            .iter()
            .filter(|path| path.closed && path.visible() && path.points.len() > 2)
            .filter(|path| inside(p, &path.points) || dist_path(p, &path.points) < 2.0)
            .filter_map(|path| {
                let held = |l: &usize| {
                    let label = &d.labels[*l];
                    !named.contains(l)
                        && inside(label.bbox.center(), &path.points)
                        && path.bbox.holds(&label.bbox, 1.0)
                        // The angle in the corner of a slope names no thing.
                        && !is_angle(&label.text)
                };
                (0..d.labels.len()).find(held).map(|l| (path.bbox.area(), l))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, l)| l)
    };
    let mut said = Vec::new();
    let mut used = named.clone();
    for (i, arrow) in arrows.iter().enumerate() {
        let Some(name) = arrow.name else { continue };
        let mut line = format!("{} points {}", text(name), way(arrow.tail, arrow.tip));
        let others = || arrows.iter().enumerate().filter(|(j, _)| *j != i);
        let named = |arrow: &Arrow| arrow.name.map(text).unwrap_or_default();
        if let Some(thing) = on(arrow.tail) {
            used.push(thing);
            line.push_str(&format!(", from {}", text(thing)));
        } else if let Some((_, other)) =
            others().find(|(_, other)| dist(other.tip, arrow.tail) < 3.0)
        {
            line.push_str(&format!(", from the tip of {}", named(other)));
        }
        if let Some((_, other)) =
            others().find(|(_, other)| dist(other.tip, arrow.tip) < 3.0)
        {
            line.push_str(&format!(", to the tip of {}", named(other)));
        }
        said.push(line);
    }
    let paths: Vec<usize> = arrows.iter().map(|arrow| arrow.path).collect();
    for path in paths {
        d.paths[path].used = true;
    }
    for label in used {
        d.labels[label].used = true;
    }
    Some(format!("Vectors: {}", said.join("; ")))
}

/// Whether a label names or measures an angle.
fn is_angle(text: &str) -> bool {
    text.ends_with('°') || matches!(text, "α" | "β" | "γ" | "θ" | "φ" | "ϕ" | "ψ")
}

/// Where the arrow from `tail` to `tip` points, by its words and, unless it is
/// level or upright, its angle as they are counted: from the right, up first.
fn way(tail: P, tip: P) -> String {
    let turn = libm::atan2(tail.1 - tip.1, tip.0 - tail.0).to_degrees();
    let turn = if turn < 0.0 { turn + 360.0 } else { turn };
    let straight = [(0.0, "right"), (90.0, "up"), (180.0, "left"), (270.0, "down")];
    let near = |goal: f64| {
        let off = (turn - goal).abs();
        off.min(360.0 - off) < 1.5
    };
    if let Some((_, word)) = straight.iter().find(|(goal, _)| near(*goal)) {
        return (*word).into();
    }
    let words = ["up and right", "up and left", "down and left", "down and right"];
    format!("{} ({}°)", words[(turn / 90.0) as usize % 4], turn.round())
}
