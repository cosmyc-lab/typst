//! The parts of a picture, each named by a text set aside and a plain line
//! to it: a cell, a cross-section, a machine. What the lines alone would say
//! is which texts are there; the shapes say which part is in which.

use super::collect::Drawing;
use super::geom::{P, dist, dist_path, inside};

/// How far from its text a line may start.
const START: f64 = 9.0;
/// How far from an outline a line that points to it may stop.
const EDGE: f64 = 1.5;
/// The largest dot or head at the end of a line.
const DOT: f64 = 9.0;

pub fn read(d: &mut Drawing) -> Option<String> {
    let labels: Vec<usize> = (0..d.labels.len()).filter(|&l| !d.labels[l].used).collect();
    // A text in a shape names it: these are the nodes of a graph.
    // A sentence, or the "(a)" of a part of the figure, names none.
    if labels.len() < 3
        || labels
            .iter()
            .any(|&l| !is_name(&d.labels[l].text) || is_in_part(d, l, &labels))
    {
        return None;
    }
    let mut lines = Vec::new();
    let mut named: Vec<(usize, usize)> = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        if path.closed || path.used || !path.visible() {
            continue;
        }
        let ends = [path.points[0], *path.points.last()?];
        let near = ends.map(|end| {
            let mut near =
                labels.iter().copied().filter(|&l| d.labels[l].bbox.dist(end) < START);
            let first = near.next();
            // Between two texts, it is not known whose it is.
            if near.next().is_some() { Err(()) } else { Ok(first) }
        });
        let (label, end) = match near {
            [Ok(Some(label)), Ok(None)] => (label, ends[1]),
            [Ok(None), Ok(Some(label))] => (label, ends[0]),
            // A line of the picture itself.
            [Ok(None), Ok(None)] => continue,
            _ => return None,
        };
        let part = part_at(d, end)?;
        if path.points.len() > 3 || has_head(d, i, part, &ends) {
            return None;
        }
        lines.push(i);
        named.push((label, part));
    }
    // Each text has its line, and each part one name.
    let all_led = labels
        .iter()
        .all(|&l| named.iter().filter(|(label, _)| *label == l).count() == 1);
    let mut parts: Vec<usize> = named.iter().map(|(_, part)| *part).collect();
    parts.sort_unstable();
    parts.dedup();
    if !all_led || parts.len() != named.len() {
        return None;
    }
    // The smallest part around each.
    let area = |part: usize| d.paths[part].bbox.area();
    let outer = |part: usize| {
        parts
            .iter()
            .copied()
            .filter(|&other| area(other) > 1.05 * area(part) && holds(d, other, part))
            .min_by(|&a, &b| area(a).total_cmp(&area(b)))
    };
    let mut said = Vec::new();
    for (label, part) in &named {
        let held: Vec<&str> = named
            .iter()
            .filter(|(_, inner)| outer(*inner) == Some(*part))
            .map(|(inner, _)| d.labels[*inner].text.as_str())
            .collect();
        if !held.is_empty() {
            said.push(format!("{} contains {}", d.labels[*label].text, held.join(", ")));
        }
    }
    if said.is_empty() {
        return None;
    }
    let apart: Vec<&str> = named
        .iter()
        .filter(|(_, part)| {
            outer(*part).is_none() && !named.iter().any(|(_, p)| outer(*p) == Some(*part))
        })
        .map(|(label, _)| d.labels[*label].text.as_str())
        .collect();
    said.extend(apart.into_iter().map(String::from));
    for l in labels {
        d.labels[l].used = true;
    }
    for i in lines.into_iter().chain(parts) {
        d.paths[i].used = true;
    }
    Some(said.join("; "))
}

/// Whether `text` can be what a part is called.
fn is_name(text: &str) -> bool {
    text.chars().filter(|c| c.is_alphabetic()).count() > 1
        && text.split_whitespace().count() <= 6
        && !text.ends_with('.')
}

/// Whether the label `l` is in a shape other than a frame around them all.
fn is_in_part(d: &Drawing, l: usize, labels: &[usize]) -> bool {
    d.home(&d.labels[l].bbox).is_some_and(|home| {
        let frame = &d.paths[home].bbox;
        !labels.iter().all(|&l| frame.holds(&d.labels[l].bbox, 1.5))
    })
}

/// The part a line ends on: the outline it stops at, or else the smallest
/// shape around its end.
fn part_at(d: &Drawing, end: P) -> Option<usize> {
    let shapes = || {
        d.paths
            .iter()
            .enumerate()
            .filter(|(_, path)| path.closed && path.visible() && path.bbox.diag() > DOT)
    };
    let gap = |points: &[P]| dist_path(end, points).min(dist_ends(end, points));
    let on = shapes()
        .map(|(i, path)| (i, gap(&path.points)))
        .filter(|(_, gap)| *gap < EDGE)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let around = shapes()
        .filter(|(_, path)| inside(end, &path.points))
        .min_by(|a, b| a.1.bbox.area().total_cmp(&b.1.bbox.area()));
    on.map(|(i, _)| i).or(around.map(|(i, _)| i))
}

/// How far `p` is from the side that closes an outline.
fn dist_ends(p: P, outline: &[P]) -> f64 {
    let (Some(&first), Some(&last)) = (outline.first(), outline.last()) else {
        return f64::INFINITY;
    };
    super::geom::dist_segment(p, last, first)
}

/// Whether most of the outline of `inner` is in `outer`.
fn holds(d: &Drawing, outer: usize, inner: usize) -> bool {
    let points = &d.paths[inner].points;
    let held = points.iter().filter(|p| inside(**p, &d.paths[outer].points));
    held.count() * 10 >= points.len() * 9
}

/// Whether a line ends in a head. A dot is centered on its end.
fn has_head(d: &Drawing, line: usize, part: usize, ends: &[P]) -> bool {
    d.paths.iter().enumerate().any(|(j, path)| {
        let is_small = path.visible() && path.bbox.diag() <= DOT;
        is_small
            && j != line
            && j != part
            && ends.iter().any(|&end| {
                path.bbox.dist(end) < EDGE && dist(path.bbox.center(), end) > EDGE
            })
    })
}
