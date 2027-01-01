//! Levels of energy: short level lines, each with its value on one side and
//! its name on the other, and arrows through them for what fills them.

use super::chart::number;
use super::collect::Drawing;
use super::geom::{B, P};
use super::graph::ends_in_head;

/// How far a text may stand from the line it is set at.
const BESIDE: f64 = 14.0;
/// How far apart the lines of one level are.
const APART: f64 = 7.0;

struct Level {
    /// Its lines, more than one when several states share the energy.
    bbox: B,
    lines: usize,
}

/// A level whose value and name are both printed.
struct Known {
    bbox: B,
    value: f64,
    /// Its value, then its name.
    labels: [usize; 2],
    text: String,
}

pub fn read(d: &mut Drawing) -> Option<String> {
    let mut flat: Vec<B> = d
        .paths
        .iter()
        .filter(|p| !p.used && !p.closed && p.visible() && p.points.len() == 2)
        .map(|p| p.bbox)
        .filter(|b| b.h() < 0.1 && (10.0..200.0).contains(&b.w()))
        .collect();
    flat.sort_by(|a, b| a.x0.total_cmp(&b.x0).then(a.y0.total_cmp(&b.y0)));
    let mut levels: Vec<Level> = Vec::new();
    for b in flat {
        match levels.last_mut() {
            Some(last)
                if (last.bbox.x0 - b.x0).abs() < 0.5
                    && (last.bbox.x1 - b.x1).abs() < 0.5
                    && b.y0 - last.bbox.y1 < APART =>
            {
                last.lines += 1;
                last.bbox.y1 = b.y1;
            }
            _ => levels.push(Level { bbox: b, lines: 1 }),
        }
    }
    // "1s" is a name, though it starts as a number with its unit does.
    let is_value =
        |text: &str| number(text).is_some() && !text.contains(char::is_alphabetic);
    let values: Vec<bool> = d.labels.iter().map(|l| is_value(&l.text)).collect();
    let beside = |level: &Level, is_number: bool| {
        let y = level.bbox.center().1;
        d.labels
            .iter()
            .enumerate()
            .filter(|(i, l)| !l.used && values[*i] == is_number)
            .filter(|(_, l)| (l.bbox.center().1 - y).abs() < 0.6 * l.size)
            .map(|(i, l)| (i, (l.bbox.x0 - level.bbox.x1).max(level.bbox.x0 - l.bbox.x1)))
            .filter(|(_, gap)| (-1.0..BESIDE).contains(gap))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    };
    let mut known: Vec<Known> = Vec::new();
    for level in &levels {
        let (Some(value), Some(name)) = (beside(level, true), beside(level, false))
        else {
            continue;
        };
        let mut notes = Vec::new();
        if level.lines > 1 {
            notes.push(format!("{} lines", level.lines));
        }
        let arrows = arrows(d, &level.bbox);
        if !arrows.is_empty() {
            notes.push(arrows);
        }
        let mut text = format!("{} = {}", d.labels[name].text, d.labels[value].text);
        if !notes.is_empty() {
            text.push_str(&format!(" ({})", notes.join(", ")));
        }
        known.push(Known {
            bbox: level.bbox,
            value: number(&d.labels[value].text)?,
            labels: [value, name],
            text,
        });
    }
    // The higher the line, the greater the value.
    let height = |level: &Known| level.bbox.center().1;
    let climbs = known
        .iter()
        .all(|a| known.iter().all(|b| height(a) > height(b) - 1.0 || a.value > b.value));
    if known.len() < 2 || !climbs || known.iter().all(|k| k.value == known[0].value) {
        return None;
    }

    // Each column is an atom or a molecule, with its name above.
    let mut said: Vec<usize> = known.iter().flat_map(|level| level.labels).collect();
    let mut heads: Vec<Option<usize>> = Vec::new();
    let mut parts: Vec<String> = Vec::new();
    for (i, level) in known.iter().enumerate() {
        if i > 0 && (known[i - 1].bbox.x0 - level.bbox.x0).abs() < 0.5 {
            heads.push(heads[i - 1]);
            parts.push(level.text.clone());
            continue;
        }
        let head = (0..d.labels.len())
            .filter(|l| {
                let label = &d.labels[*l];
                !label.used
                    && !said.contains(l)
                    && label.bbox.y1 < level.bbox.y0
                    && (label.bbox.center().0 - level.bbox.center().0).abs() < 4.0
            })
            .max_by(|&a, &b| d.labels[a].bbox.y1.total_cmp(&d.labels[b].bbox.y1));
        said.extend(head);
        heads.push(head);
        parts.push(match head {
            Some(l) => format!("{}: {}", d.labels[l].text, level.text),
            None => level.text.clone(),
        });
    }
    let mut text = format!("Levels: {}", parts.join("; "));

    // The lines from a level to those it makes.
    let named = |i: usize| {
        let name = &d.labels[known[i].labels[1]].text;
        match heads[i] {
            Some(l) => format!("{name} of {}", d.labels[l].text),
            None => name.clone(),
        }
    };
    let at = |p: P| {
        known.iter().position(|level| {
            let b = level.bbox;
            b.dist(p) < 3.0 && (p.0 - b.x0).abs().min((p.0 - b.x1).abs()) < 3.0
        })
    };
    let mut ties: Vec<String> = Vec::new();
    for path in d.paths.iter().filter(|p| !p.closed && p.visible()) {
        let ends = [path.points[0], path.points[path.points.len() - 1]].map(at);
        if let [Some(a), Some(b)] = ends
            && (known[a].bbox.x0 - known[b].bbox.x0).abs() > 0.5
        {
            let tie = format!("{} — {}", named(a.min(b)), named(a.max(b)));
            if !ties.contains(&tie) {
                ties.push(tie);
            }
        }
    }
    if !ties.is_empty() {
        text.push_str(&format!(". {}", ties.join("; ")));
    }
    for l in said {
        d.labels[l].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    Some(text)
}

/// The arrows drawn through a level, from left to right.
fn arrows(d: &Drawing, level: &B) -> String {
    let mut found: Vec<(f64, &str)> = d
        .paths
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.closed && p.points.len() == 2 && p.bbox.w() < 0.1)
        .filter(|(_, p)| {
            let (x, b) = (p.bbox.x0, p.bbox);
            level.x0 < x && x < level.x1 && b.y0 < level.y0 && b.y1 > level.y1
        })
        .filter_map(|(i, p)| {
            let falls = p.points[1].1 > p.points[0].1;
            let arrow = match [0, 1].map(|e| ends_in_head(d, i, e)) {
                [false, true] => {
                    if falls {
                        "↓"
                    } else {
                        "↑"
                    }
                }
                [true, false] => {
                    if falls {
                        "↑"
                    } else {
                        "↓"
                    }
                }
                _ => return None,
            };
            Some((p.bbox.x0, arrow))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, arrow)| arrow).collect()
}
