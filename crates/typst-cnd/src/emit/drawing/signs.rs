//! Tables of signs and variations, as mathematics is taught in France: the
//! values of a variable along the top, and under them the sign of an
//! expression between two values, or arrows for a function that goes up or
//! down.

use super::collect::{Drawing, Label};
use super::geom::B;
use super::graph::{ends_in_head, is_mark};

/// How far a text may stand from the value it is set under.
const UNDER: f64 = 5.0;
/// How far from the end of an arrow its value may be.
const NEAR: f64 = 16.0;

/// A value of the variable, by its label and where it stands.
type Value = (f64, usize);

pub fn read(d: &mut Drawing) -> Option<String> {
    let (area, rule) = frame(d)?;
    let mut borders: Vec<f64> = d
        .paths
        .iter()
        .filter(|path| !path.closed && path.points.len() == 2 && path.bbox.h() < 0.1)
        .map(|path| path.bbox)
        .filter(|b| (b.x1 - area.x1).abs() < 1.0 && b.x0 < rule)
        .map(|b| b.y0)
        .chain([area.y0, area.y1])
        .collect();
    borders.sort_by(f64::total_cmp);
    let mut rows = borders.windows(2).filter(|y| y[1] - y[0] > 8.0).map(|y| {
        let held = |x0: f64, x1: f64| {
            let row = B { x0, y0: y[0], x1, y1: y[1] };
            let mut held: Vec<usize> = (0..d.labels.len())
                .filter(|&l| !d.labels[l].used && row.holds(&d.labels[l].bbox, 2.0))
                .collect();
            held.sort_by(|&a, &b| d.labels[a].bbox.x0.total_cmp(&d.labels[b].bbox.x0));
            held
        };
        let row = B { x0: rule, y0: y[0], x1: area.x1, y1: y[1] };
        (row, held(f64::NEG_INFINITY, rule), held(rule - 2.0, f64::INFINITY))
    });

    let text = |l: usize| d.labels[l].text.as_str();
    let named =
        |name: &[usize]| name.iter().map(|&l| text(l)).collect::<Vec<_>>().join(" ");
    let (_, variable, tops) = rows.next()?;
    let values: Vec<Value> =
        tops.iter().map(|&l| (d.labels[l].bbox.center().0, l)).collect();
    if variable.is_empty() || values.len() < 2 {
        return None;
    }
    let mut said = [variable.clone(), tops].concat();
    let along: Vec<&str> = values.iter().map(|(_, l)| text(*l)).collect();
    let mut parts = vec![format!("{}: {}", named(&variable), along.join(", "))];
    let mut signed = false;
    for (row, name, texts) in rows {
        if name.is_empty() {
            return None;
        }
        let is_sign =
            |l: &usize| matches!(text(*l), "+" | "−" | "-" | "–" | "0" | "‖" | "||");
        let bends = |l: &usize| bend(text(*l)).is_some();
        let mut told = if !texts.is_empty() && texts.iter().all(bends) {
            texts
                .iter()
                .map(|&l| {
                    let way = bend(text(l)).unwrap_or_default();
                    format!("{way} {}", place(d, &values, d.labels[l].bbox))
                })
                .collect()
        } else if !texts.is_empty() && texts.iter().all(is_sign) {
            texts
                .iter()
                .map(|&l| {
                    let over = matches!(text(l), "+" | "−" | "-" | "–")
                        .then(|| across(d, &row, &values, &texts, l))
                        .flatten();
                    let place = || place(d, &values, d.labels[l].bbox);
                    format!("{} {}", text(l), over.unwrap_or_else(place))
                })
                .collect()
        } else {
            variations(d, &row, &values, &texts)
                .or_else(|| texts.is_empty().then(Vec::new))?
        };
        told.extend(undefined(d, &row, &values));
        if told.is_empty() {
            return None;
        }
        signed = true;
        parts.push(format!("{}: {}", named(&name), told.join(", ")));
        said.extend(name);
        said.extend(texts);
    }
    if !signed {
        return None;
    }
    let text = parts.join("; ");
    for l in said {
        d.labels[l].used = true;
    }
    for path in &mut d.paths {
        path.used |= area.holds(&path.bbox, 2.0);
    }
    Some(text)
}

/// The box of the table, and the place of the rule after its first column.
fn frame(d: &Drawing) -> Option<(B, f64)> {
    let strokes = || d.paths.iter().filter(|path| !path.closed && path.points.len() == 2);
    let rule = strokes()
        .map(|path| path.bbox)
        .filter(|b| b.w() < 0.1 && b.h() > 30.0)
        .max_by(|a, b| a.h().total_cmp(&b.h()).then(b.x0.total_cmp(&a.x0)))?;
    let across = strokes()
        .map(|path| path.bbox)
        .filter(|b| {
            b.h() < 0.1
                && b.x0 < rule.x0 - 5.0
                && b.x1 > rule.x0 + 30.0
                && b.y0 > rule.y0 + 5.0
                && b.y0 < rule.y1 - 5.0
        })
        .max_by(|a, b| a.w().total_cmp(&b.w()))?;
    let area = B {
        x0: across.x0,
        y0: rule.y0,
        x1: across.x1,
        y1: rule.y1,
    };
    Some((area, rule.x0))
}

/// What the shape of a curve says, where a row tells its convexity.
fn bend(text: &str) -> Option<&'static str> {
    match text {
        "∪" | "⌣" | "◡" => Some("convex"),
        "∩" | "⌢" | "◠" => Some("concave"),
        _ => None,
    }
}

/// Where a text stands: at a value, or between two.
fn place(d: &Drawing, values: &[Value], bbox: B) -> String {
    let x = bbox.center().0;
    let text = |value: &Value| d.labels[value.1].text.as_str();
    if let Some(value) = values.iter().find(|value| (value.0 - x).abs() < UNDER) {
        return format!("at {}", text(value));
    }
    let before = values.iter().rev().find(|value| value.0 < x);
    let after = values.iter().find(|value| value.0 > x);
    match (before, after) {
        (Some(a), Some(b)) => format!("between {} and {}", text(a), text(b)),
        (Some(a), None) => format!("after {}", text(a)),
        (None, Some(b)) => format!("before {}", text(b)),
        (None, None) => String::new(),
    }
}

/// The values a sign holds between, where it is set under another: it goes on
/// to where the row has a bar or a zero.
fn across(
    d: &Drawing,
    row: &B,
    values: &[Value],
    texts: &[usize],
    sign: usize,
) -> Option<String> {
    let x = d.labels[sign].bbox.center().0;
    let under = values.iter().position(|value| (value.0 - x).abs() < UNDER)?;
    let stops = |value: &&Value| {
        let near = |x: f64| (x - value.0).abs() < UNDER;
        texts.iter().any(|&l| l != sign && near(d.labels[l].bbox.center().0))
            || d.paths.iter().any(|path| {
                let b = path.bbox;
                !path.closed
                    && b.w() < 0.1
                    && b.overlap_y(row) > 0.7 * row.h()
                    && near(b.x0)
            })
    };
    let before = &values[..under];
    let after = &values[under + 1..];
    let from = before.iter().rev().find(stops).or(before.first())?;
    let to = after.iter().find(stops).or(after.last())?;
    let text = |value: &Value| d.labels[value.1].text.as_str();
    Some(format!("between {} and {}", text(from), text(to)))
}

/// How a function goes from value to value, by the arrows of its row.
fn variations(
    d: &Drawing,
    row: &B,
    values: &[Value],
    texts: &[usize],
) -> Option<Vec<String>> {
    let mut arrows: Vec<[(f64, f64); 2]> = d
        .paths
        .iter()
        .enumerate()
        .filter(|(i, path)| {
            !path.closed
                && path.bbox.w() > 8.0
                && row.holds(&path.bbox, 1.0)
                && !is_mark(d, *i)
                && (ends_in_head(d, *i, 0) || ends_in_head(d, *i, 1))
        })
        .map(|(_, path)| {
            let mut ends = [path.points[0], path.points[path.points.len() - 1]];
            ends.sort_by(|a, b| a.0.total_cmp(&b.0));
            ends
        })
        .collect();
    if arrows.is_empty() {
        return None;
    }
    arrows.sort_by(|a, b| a[0].0.total_cmp(&b[0].0));
    // What the function is worth where an arrow starts or ends. An arrow goes
    // from a value on its left to one on its right, even where it stops short
    // of a double bar and stands nearer to the other.
    let worth = |end: (f64, f64), middle: f64, starts: bool| {
        let value = values
            .iter()
            .filter(|value| (value.0 < middle) == starts)
            .min_by(|a, b| (a.0 - end.0).abs().total_cmp(&(b.0 - end.0).abs()));
        let at = value.map_or("", |value| d.labels[value.1].text.as_str());
        let side = match value {
            Some(value) if !is_double(d, row, value.0) => "at",
            _ if starts => "just after",
            _ => "just before",
        };
        let label: Option<&Label> = texts
            .iter()
            .map(|&l| &d.labels[l])
            .filter(|label| label.bbox.dist(end) < NEAR)
            .min_by(|a, b| a.bbox.dist(end).total_cmp(&b.bbox.dist(end)));
        match label {
            Some(label) => format!("{} {side} {at}", label.text),
            None => format!("its value {side} {at}"),
        }
    };
    let told = arrows.iter().map(|&[start, end]| {
        let way = match end.1 - start.1 {
            rise if rise < -2.0 => "increases",
            rise if rise > 2.0 => "decreases",
            _ => "is constant",
        };
        let middle = (start.0 + end.0) / 2.0;
        format!(
            "{way} from {} to {}",
            worth(start, middle, true),
            worth(end, middle, false)
        )
    });
    let told: Vec<String> = told.collect();
    // Level arrows alone are the axes of a plane.
    told.iter().any(|way| !way.starts_with("is constant")).then_some(told)
}

/// The values under which a row has a double bar.
fn undefined(d: &Drawing, row: &B, values: &[Value]) -> Vec<String> {
    values
        .iter()
        .filter(|value| is_double(d, row, value.0))
        .map(|value| format!("not defined at {}", d.labels[value.1].text))
        .collect()
}

/// Whether a row has a double bar at a place.
fn is_double(d: &Drawing, row: &B, x: f64) -> bool {
    let near: Vec<f64> = d
        .paths
        .iter()
        .filter(|path| {
            let b = path.bbox;
            !path.closed && b.w() < 0.1 && b.overlap_y(row) > 0.7 * row.h()
        })
        .map(|path| path.bbox.x0)
        .filter(|bar| (bar - x).abs() < UNDER)
        .collect();
    near.iter().any(|a| near.iter().any(|b| b - a > 0.8))
}
