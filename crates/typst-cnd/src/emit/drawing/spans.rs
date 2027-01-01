//! Boxes on a scale of numbers, in rows that are named on their left: who
//! runs when, what lives how long.

use super::chart::axis;
use super::collect::Drawing;
use super::geom::B;

struct Row {
    y: f64,
    name: usize,
    spans: Vec<Span>,
}

struct Span {
    from: f64,
    to: f64,
    fill: Option<super::collect::Rgba>,
    label: Option<usize>,
}

pub fn read(d: &mut Drawing) -> Option<String> {
    let scale = axis(d, true)?;
    let mut boxes: Vec<(B, Option<super::collect::Rgba>)> = Vec::new();
    for path in &d.paths {
        let b = path.bbox;
        let is_box = path.points.iter().all(|p| {
            (p.0 - b.x0).min(b.x1 - p.0) < 0.1 || (p.1 - b.y0).min(b.y1 - p.1) < 0.1
        });
        if path.used || !path.closed || !path.visible() || !is_box || b.h() < 4.0 {
            continue;
        }
        // The outline of a box may be drawn apart from its fill.
        let fill = path.fill.filter(|_| path.is_filled());
        match boxes.iter_mut().find(|(o, _)| o.holds(&b, 0.5) && b.holds(o, 0.5)) {
            Some(known) => known.1 = known.1.or(fill),
            None => boxes.push((b, fill)),
        }
    }
    // What holds others is the ground they are on.
    let all: Vec<B> = boxes.iter().map(|(b, _)| *b).collect();
    boxes.retain(|(b, _)| {
        !all.iter().any(|o| b.holds(o, 0.5) && b.area() > 1.05 * o.area())
    });
    let high = boxes.first()?.0.h();
    if boxes.iter().any(|(b, _)| (b.h() - high).abs() > 0.05 * high) {
        return None;
    }
    let left = boxes.iter().map(|(b, _)| b.x0).fold(f64::INFINITY, f64::min);
    boxes.sort_by(|(a, _), (b, _)| a.x0.total_cmp(&b.x0));
    let mut rows: Vec<Row> = Vec::new();
    for (b, fill) in boxes {
        let y = b.center().1;
        let at = match rows.iter().position(|row| (row.y - y).abs() < 1.0) {
            Some(at) => at,
            None => {
                let (name, _) = d
                    .labels
                    .iter()
                    .enumerate()
                    .filter(|(i, l)| {
                        !l.used
                            && l.bbox.x1 < left + 1.0
                            && b.y0 < l.bbox.center().1
                            && l.bbox.center().1 < b.y1
                            && scale.ticks.iter().all(|tick| tick.1 != *i)
                    })
                    .max_by(|(_, a), (_, b)| a.bbox.x1.total_cmp(&b.bbox.x1))?;
                rows.push(Row { y, name, spans: Vec::new() });
                rows.len() - 1
            }
        };
        let label = (0..d.labels.len()).find(|&l| b.holds(&d.labels[l].bbox, 1.5));
        let spans = &mut rows[at].spans;
        match spans.last_mut() {
            // Boxes that follow on, all alike, are one span.
            Some(last)
                if (b.x0 - last.to).abs() < 0.5
                    && last.fill == fill
                    && last.label.is_none()
                    && label.is_none() =>
            {
                last.to = b.x1;
            }
            _ => spans.push(Span { from: b.x0, to: b.x1, fill, label }),
        }
    }
    // Bars that all stand on one line, piled up without a gap, say how much,
    // not when.
    let is_piled = |row: &Row| {
        row.spans[0].from - left < 0.5
            && row.spans.windows(2).all(|w| w[1].from - w[0].to < 0.5)
    };
    if rows.len() < 2 || rows.iter().all(is_piled) {
        return None;
    }
    rows.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut said: Vec<usize> = scale.ticks.iter().map(|tick| tick.1).collect();
    let mut parts: Vec<String> = Vec::new();
    for row in &rows {
        said.push(row.name);
        let spans: Vec<String> = row
            .spans
            .iter()
            .map(|span| {
                let lead = match span.label {
                    Some(l) => format!("{} ", d.labels[l].text),
                    None => String::new(),
                };
                said.extend(span.label);
                format!("{lead}{} to {}", scale.read(span.from), scale.read(span.to))
            })
            .collect();
        parts.push(format!("{}: {}", d.labels[row.name].text, spans.join(", ")));
    }
    for l in said {
        d.labels[l].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    Some(format!("On a scale: {}", parts.join("; ")))
}
