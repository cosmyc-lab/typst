//! Sequence diagrams: who tells whom what, in order.
//!
//! Lifelines are long vertical strokes side by side, each under a name. A
//! message is a stroke from one to another. Everything is said from top to
//! bottom, with the texts that stand between the messages (the condition of
//! a frame, a note) at their place.

use super::collect::{Drawing, Label};
use super::geom::{B, P};
use super::graph::{ends_in_head, is_mark};

/// How far a message may stop from a lifeline, for an activity drawn on it.
const REACH: f64 = 8.0;

struct Life {
    x: f64,
    y0: f64,
    y1: f64,
    name: usize,
}

pub fn read(d: &mut Drawing) -> Option<String> {
    if let Some(text) = downwards(d, false) {
        return Some(text);
    }
    // The lifelines may run from left to right, each after its name.
    let mut turned = d.clone();
    let turn = |b: &B| B { x0: b.y0, y0: b.x0, x1: b.y1, y1: b.x1 };
    for path in &mut turned.paths {
        path.bbox = turn(&path.bbox);
        path.points.iter_mut().for_each(|p| *p = (p.1, p.0));
    }
    for label in &mut turned.labels {
        label.bbox = turn(&label.bbox);
    }
    let text = downwards(&mut turned, true)?;
    for (path, turned) in d.paths.iter_mut().zip(turned.paths) {
        path.used = turned.used;
    }
    for (label, turned) in d.labels.iter_mut().zip(turned.labels) {
        label.used = turned.used;
    }
    Some(text)
}

/// The messages between lifelines that run down the page; in one `turned`
/// from a diagram that runs along it, they take time to arrive, and each has
/// its arrowhead: two wires tied by a line say nothing.
fn downwards(d: &mut Drawing, turned: bool) -> Option<String> {
    let lives = lives(d);
    if lives.len() < 2 {
        return None;
    }
    // A stroke may stop short of its arrowhead.
    let on = |p: P, head: bool| {
        let reach = if head { REACH + 7.0 } else { REACH };
        lives
            .iter()
            .position(|l| (l.x - p.0).abs() <= reach && p.1 > l.y0 && p.1 < l.y1 + 1.0)
    };

    // What happens, with the height it happens at.
    let mut events: Vec<(f64, String)> = Vec::new();
    let mut told: Vec<(f64, f64, f64, String)> = Vec::new();
    let mut turns: Vec<(usize, P, P, bool)> = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        if path.closed || path.used || !path.visible() || is_mark(d, i) {
            continue;
        }
        let (a, b) = (path.points[0], path.points[path.points.len() - 1]);
        if path.points.len() > 2 {
            // A message to oneself, drawn in one stroke.
            if let (Some(from), Some(to)) = (on(a, false), on(b, true))
                && from == to
                && path.bbox.w() > 1.5 * REACH
            {
                let name = &d.labels[lives[from].name].text;
                told.push((a.1, a.0, path.bbox.x1 + 80.0, format!("{name} → {name}")));
            }
            continue;
        }
        let slant = if turned { 4.0 } else { 0.3 };
        if (a.1 - b.1).abs() > slant * (a.0 - b.0).abs() {
            continue;
        }
        let heads = [ends_in_head(d, i, 0), ends_in_head(d, i, 1)];
        match (on(a, heads[0]), on(b, heads[1])) {
            (Some(from), Some(to)) if from != to => {
                if turned && heads[0] == heads[1] {
                    return None;
                }
                let names = [from, to].map(|l| d.labels[lives[l].name].text.as_str());
                let text = match heads {
                    [true, false] => format!("{} → {}", names[1], names[0]),
                    [true, true] => format!("{} ↔ {}", names[0], names[1]),
                    _ => format!("{} → {}", names[0], names[1]),
                };
                told.push((a.1.min(b.1), a.0.min(b.0), a.0.max(b.0), text));
            }
            (Some(life), None) => turns.push((life, a, b, heads[0])),
            (None, Some(life)) => turns.push((life, b, a, heads[1])),
            _ => {}
        }
    }
    // A message to oneself, drawn in three: out, down and back.
    for (out, back) in turns.iter().flat_map(|a| turns.iter().map(move |b| (a, b))) {
        if out.0 == back.0
            && !out.3
            && back.3
            && (out.2.0 - back.2.0).abs() < 1.0
            && (1.0..60.0).contains(&(back.1.1 - out.1.1))
        {
            let name = &d.labels[lives[out.0].name].text;
            let far = out.2.0.max(out.1.0) + 80.0;
            told.push((out.1.1, out.1.0, far, format!("{name} → {name}")));
        }
    }
    if told.is_empty() {
        return None;
    }

    told.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut said: Vec<usize> = lives.iter().map(|l| l.name).collect();
    // The names written again under the lifelines.
    for (i, label) in d.labels.iter().enumerate() {
        let c = label.bbox.center();
        if lives.iter().any(|l| {
            c.1 > l.y1 && (c.0 - l.x).abs() < REACH && d.labels[l.name].text == label.text
        }) {
            said.push(i);
        }
    }
    for (y, x0, x1, text) in &told {
        // Its text stands on it, or just under it.
        let label = d
            .labels
            .iter()
            .enumerate()
            .filter(|(i, l)| {
                let c = l.bbox.center();
                !l.used
                    && !said.contains(i)
                    && c.0 > *x0 - 2.0
                    && c.0 < *x1 + 2.0
                    && l.bbox.y1 > y - 9.0
                    && l.bbox.y0 < y + 6.0
            })
            .min_by(|(_, a), (_, b)| {
                let far = |l: &Label| {
                    let under = l.bbox.center().1 - y;
                    if under > 0.0 { under + 6.0 } else { -under }
                };
                far(a).total_cmp(&far(b))
            })
            .map(|(i, _)| i);
        let mut text = text.clone();
        if let Some(l) = label {
            said.push(l);
            text.push_str(&format!(" ({})", d.labels[l].text));
        }
        events.push((*y, text));
    }
    // The texts between the messages, where they stand.
    let (top, bottom) = lives
        .iter()
        .fold((f64::INFINITY, 0.0_f64), |(a, b), l| (a.min(l.y0), b.max(l.y1)));
    let mut frames: Vec<(B, usize)> = Vec::new();
    for (i, label) in d.labels.iter().enumerate() {
        let y = label.bbox.center().1;
        if label.used || said.contains(&i) || y < top || y > bottom {
            continue;
        }
        // Two texts on one line are read from left to right.
        // What happens at one of them.
        let off = |l: &Life| (label.bbox.x0 - l.x).max(l.x - label.bbox.x1);
        let own = lives
            .iter()
            .filter(|l| turned && off(l) < 3.0 * REACH)
            .min_by(|a, b| off(a).total_cmp(&off(b)));
        let text = match own {
            Some(life) => format!("{}: {}", d.labels[life.name].text, label.text),
            None => label.text.clone(),
        };
        events.push(((y / 5.0).round() * 5.0 + label.bbox.x0 / 1e3, text));
        said.push(i);
        // The first text of a frame, in its corner, names it.
        let frame = d
            .paths
            .iter()
            .filter(|p| p.closed && p.visible())
            .map(|p| p.bbox)
            .filter(|b| {
                b.holds(&label.bbox, 1.5)
                    && label.bbox.y0 - b.y0 < 8.0
                    && label.bbox.x0 - b.x0 < 12.0
                    && told.iter().any(|t| t.0 > b.y0 && t.0 < b.y1)
            })
            .max_by(|a, b| a.area().total_cmp(&b.area()));
        if let Some(frame) = frame {
            frames.push((frame, i));
        }
    }
    for (frame, i) in frames {
        events.push((frame.y1, format!("end of {}", d.labels[i].text)));
    }
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    for path in &mut d.paths {
        path.used = true;
    }
    for l in said {
        d.labels[l].used = true;
    }
    let events: Vec<String> = events.into_iter().map(|e| e.1).collect();
    Some(format!("In order: {}", events.join("; ")))
}

/// The lifelines, left to right.
fn lives(d: &Drawing) -> Vec<Life> {
    // The pieces of a stroke cut by the activities drawn on it are one.
    let mut lines: Vec<(f64, f64, f64)> = Vec::new();
    for path in &d.paths {
        let b = path.bbox;
        if path.closed || path.used || path.points.len() != 2 || b.w() > 0.1 {
            continue;
        }
        match lines.iter_mut().find(|l| (l.0 - b.x0).abs() < 0.5) {
            Some(line) => {
                line.1 = line.1.min(b.y0);
                line.2 = line.2.max(b.y1);
            }
            None => lines.push((b.x0, b.y0, b.y1)),
        }
    }
    let longest = lines.iter().map(|l| l.2 - l.1).fold(0.0, f64::max);
    if longest < 40.0 {
        return Vec::new();
    }
    lines.retain(|l| l.2 - l.1 > 0.6 * longest);
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let named: Vec<Life> = lines
        .iter()
        .filter_map(|&(x, y0, y1)| {
            let name = d
                .labels
                .iter()
                .enumerate()
                .filter(|(_, l)| {
                    let c = l.bbox.center();
                    !l.used
                        && super::chart::number(&l.text).is_none()
                        && (c.0 - x).abs() < REACH
                        && c.1 < y0 + 4.0
                        && y0 - c.1 < 60.0
                })
                .max_by(|(_, a), (_, b)| a.bbox.y1.total_cmp(&b.bbox.y1))
                .map(|(i, _)| i)?;
            Some(Life { x, y0, y1, name })
        })
        .collect();
    // Every line has its name: a grid's lines do not.
    if named.len() == lines.len() { named } else { Vec::new() }
}
