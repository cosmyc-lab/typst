//! Intervals on a number line: stretches of it drawn over, each end with a
//! bracket or a dot that says whether its number is part of it.

use super::chart::{Axis, axis, number};
use super::collect::{Drawing, Path};
use super::geom::B;

/// How far an end may be from its mark.
const NEAR: f64 = 3.0;

/// What stands at the end of a stretch.
enum End {
    /// Its number, and whether it is part of the interval.
    At(String, bool),
    /// The line goes on.
    Open,
}

pub fn read(d: &mut Drawing) -> Option<String> {
    let level = |p: &Path| {
        !p.used && !p.closed && p.visible() && p.points.len() == 2 && p.bbox.h() < 0.1
    };
    let line = d
        .paths
        .iter()
        .filter(|p| level(p) && p.bbox.w() > 60.0)
        .map(|p| p.bbox)
        .max_by(|a, b| a.w().total_cmp(&b.w()))?;
    // Another stroke as long is the axis of a plot or the line of a frame.
    let is_long = |b: &B| b.h() > 0.3 * line.w() || b.h() > 40.0;
    if d.paths.iter().any(|p| p.visible() && is_long(&p.bbox)) {
        return None;
    }
    let y = line.y0;
    let scale = axis(d, true);
    let mut stretches: Vec<B> = d
        .paths
        .iter()
        .filter(|p| level(p) && p.bbox.w() > 4.0 && (p.bbox.y0 - y).abs() < 1.0)
        .map(|p| p.bbox)
        .filter(|b| b.w() < line.w() - 1.0)
        .collect();
    stretches.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    stretches.dedup_by(|a, b| (a.x0 - b.x0).abs() < 0.5 && (a.x1 - b.x1).abs() < 0.5);

    let mut said: Vec<String> = Vec::new();
    let mut taken: Vec<usize> = Vec::new();
    for b in &stretches {
        let start = end(d, scale.as_ref(), &line, (b.x0, y), 1.0, &mut taken);
        let stop = end(d, scale.as_ref(), &line, (b.x1, y), -1.0, &mut taken);
        let part = |included: bool| if included { "included" } else { "excluded" };
        said.push(match (start?, stop?) {
            (End::At(from, first), End::At(to, last)) => {
                format!("{from} ({}) to {to} ({})", part(first), part(last))
            }
            (End::At(from, first), End::Open) => {
                format!("{from} ({}) and beyond", part(first))
            }
            (End::Open, End::At(to, last)) => format!("up to {to} ({})", part(last)),
            (End::Open, End::Open) => continue,
        });
    }
    if said.is_empty() {
        return None;
    }
    for (_, tick) in scale.iter().flat_map(|scale| &scale.ticks) {
        d.labels[*tick].used = true;
    }
    for label in taken {
        d.labels[label].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    Some(format!("On the number line: {}", said.join("; ")))
}

/// How a stretch ends at `at`, its inside to the right (`side` 1) or to the
/// left (-1) of it. `None` when nothing says it.
fn end(
    d: &Drawing,
    scale: Option<&Axis>,
    line: &B,
    at: (f64, f64),
    side: f64,
    taken: &mut Vec<usize>,
) -> Option<End> {
    let marks: Vec<&Path> = d
        .paths
        .iter()
        .filter(|p| p.visible() && (3.0..24.0).contains(&p.bbox.h()))
        .filter(|p| p.bbox.w() < 14.0 && (p.bbox.center().1 - at.1).abs() < 2.0)
        .filter(|p| p.bbox.x0 - NEAR < at.0 && at.0 < p.bbox.x1 + NEAR)
        .collect();
    let dot = marks
        .iter()
        .find(|p| p.closed && (p.bbox.w() - p.bbox.h()).abs() < 1.0);
    let included = match dot {
        Some(dot) => Some(dot.is_filled()),
        // A bracket has its arms on one side of its back.
        None => {
            let back = marks.iter().find_map(|p| {
                let upright = |w: &&[(f64, f64)]| {
                    (w[0].0 - w[1].0).abs() < 0.1 && (w[0].1 - w[1].1).abs() > 3.0
                };
                p.points.windows(2).find(upright).map(|w| w[0].0)
            });
            let arms = marks
                .iter()
                .flat_map(|p| p.points.iter().map(|q| q.0))
                .chain(marks.is_empty().then_some(at.0));
            back.and_then(|back| {
                let far = arms
                    .map(|x| x - back)
                    .max_by(|a, b| a.abs().total_cmp(&b.abs()))
                    .filter(|far| far.abs() > 1.0)?;
                Some(far * side > 0.0)
            })
        }
    };
    let Some(included) = included else {
        let is_edge = (at.0 - line.x0).abs() < 8.0 || (at.0 - line.x1).abs() < 8.0;
        return is_edge.then_some(End::Open);
    };
    let named = (0..d.labels.len())
        .filter(|&i| {
            let b = d.labels[i].bbox;
            let far = (b.y0 - at.1).max(at.1 - b.y1);
            (b.center().0 - at.0).abs() < 4.0 && far < 24.0
        })
        .min_by(|&i, &j| {
            // A number before a name.
            let key = |i: usize| {
                let l = &d.labels[i];
                (number(&l.text).is_none(), l.bbox.dist(at))
            };
            let (a, b) = (key(i), key(j));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
    let name = match (named, scale) {
        (Some(label), _) => {
            taken.push(label);
            d.labels[label].text.clone()
        }
        (None, Some(scale)) => scale.read(at.0),
        (None, None) => return None,
    };
    Some(End::At(name, included))
}
