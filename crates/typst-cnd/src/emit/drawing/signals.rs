//! Timing diagrams: one signal on each line, its name on the left, high, low
//! or carrying a value over time.

use super::chart::number;
use super::collect::{Drawing, Label};
use super::geom::B;

/// How far apart two pieces of a signal may be and still go on.
const GAP: f64 = 0.9;

/// What a signal does for a while.
struct Span {
    /// High, low, or both lines at once: a bus.
    level: Level,
    from: f64,
    to: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Level {
    High,
    Low,
    Bus,
}

pub fn read(d: &mut Drawing) -> Option<String> {
    // The names end on one line, left of everything drawn in their rows.
    let mut names: Vec<usize> = Vec::new();
    for (i, label) in d.labels.iter().enumerate() {
        let mut row = rows_of(d, label).peekable();
        if !label.used && row.peek().is_some() && row.all(|b| b.x0 >= label.bbox.x1 - 0.5)
        {
            names.push(i);
        }
    }
    let edge = names.iter().map(|&i| d.labels[i].bbox.x1).fold(0.0, f64::max);
    names.retain(|&i| edge - d.labels[i].bbox.x1 < 1.0);
    names.sort_by(|&a, &b| d.labels[a].bbox.y0.total_cmp(&d.labels[b].bbox.y0));
    // Numbers down the left are an axis.
    let is_axis = names.iter().any(|&i| number(&d.labels[i].text).is_some());
    if names.len() < 2 || is_axis {
        return None;
    }
    let rows: Vec<Vec<Span>> =
        names.iter().map(|&i| spans(d, &d.labels[i])).collect::<Option<_>>()?;
    // They start together, and one of them changes.
    let start = rows[0][0].from;
    let end = rows[0].last()?.to;
    let together = |row: &Vec<Span>| {
        (row[0].from - start).abs() < 3.0
            && row.last().is_some_and(|span| (span.to - end).abs() < 3.0)
    };
    let changes = |row: &Vec<Span>| row.iter().any(|span| span.level != row[0].level);
    if !rows.iter().all(together) || !rows.iter().any(changes) {
        return None;
    }

    let scale = scale(d, &names, start);
    let time = |x: f64| {
        let (origin, step, first) = scale?;
        let at = ((x - origin) / step * 2.0).round() / 2.0 + first;
        Some(at)
    };
    let mut said = Vec::new();
    let mut used = names.clone();
    for (&name, row) in names.iter().zip(&rows) {
        let bbox = d.labels[name].bbox;
        let edges: Vec<f64> =
            row.windows(2).map(|pair| (pair[0].to + pair[1].from) / 2.0).collect();
        let mut parts = Vec::new();
        if let Some(turns) = clock(row) {
            parts.push(format!("clock, {turns} periods"));
        } else {
            for (i, span) in row.iter().enumerate() {
                let from = if i == 0 { span.from } else { edges[i - 1] };
                let to = edges.get(i).copied().unwrap_or(span.to);
                let what = match span.level {
                    Level::High => "high".to_string(),
                    Level::Low => "low".to_string(),
                    Level::Bus => {
                        let held: Vec<usize> = (0..d.labels.len())
                            .filter(|&l| {
                                let c = d.labels[l].bbox.center();
                                l != name
                                    && from < c.0
                                    && c.0 < to
                                    && (bbox.y0 - 4.0..bbox.y1 + 4.0).contains(&c.1)
                            })
                            .collect();
                        let texts: Vec<&str> =
                            held.iter().map(|&l| d.labels[l].text.as_str()).collect();
                        used.extend(&held);
                        if texts.is_empty() {
                            continue;
                        }
                        texts.join(" ")
                    }
                };
                parts.push(match (time(from), time(to)) {
                    (Some(from), Some(to)) => format!("{what} from {from} to {to}"),
                    _ => what,
                });
            }
        }
        // Boxes without a word in them are tasks on a scale.
        if parts.is_empty() {
            return None;
        }
        said.push(format!("{}: {}", d.labels[name].text, parts.join(", ")));
    }
    // The numbers of the scale.
    let top = d.labels[names[0]].bbox.y0;
    let ticks = (0..d.labels.len()).filter(|&l| {
        scale.is_some()
            && d.labels[l].bbox.y1 < top
            && number(&d.labels[l].text).is_some()
    });
    used.extend(ticks);
    for l in used {
        d.labels[l].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    Some(format!("Signals over time: {}", said.join("; ")))
}

/// The boxes of the shapes drawn on the line of `label`, no higher than a
/// line of a diagram.
fn rows_of<'a>(d: &'a Drawing, label: &'a Label) -> impl Iterator<Item = &'a B> {
    let y = label.bbox.center().1;
    d.paths
        .iter()
        .filter(move |path| {
            path.visible() && !path.used && path.bbox.h() < 4.0 * label.size
        })
        .map(|path| &path.bbox)
        .filter(move |b| b.y0 - 0.5 * label.size < y && y < b.y1 + 0.5 * label.size)
}

/// What the signal named by `label` does, from left to right. `None` when its
/// line is not made of level strokes on two heights, from end to end.
fn spans(d: &Drawing, label: &Label) -> Option<Vec<Span>> {
    let y = label.bbox.center().1;
    let mut flat: Vec<(f64, f64, f64)> = Vec::new();
    for path in d.paths.iter().filter(|p| !p.closed && p.visible() && !p.used) {
        if path.bbox.x0 < label.bbox.x1 - 0.5
            || path.bbox.h() > 4.0 * label.size
            || (path.bbox.center().1 - y).abs() > 1.2 * label.size
        {
            continue;
        }
        for w in path.points.windows(2) {
            if (w[0].1 - w[1].1).abs() < 0.2 && (w[0].0 - w[1].0).abs() > 1.0 {
                flat.push((w[0].1, w[0].0.min(w[1].0), w[0].0.max(w[1].0)));
            }
        }
    }
    let high = flat.iter().map(|f| f.0).fold(f64::INFINITY, f64::min);
    let low = flat.iter().map(|f| f.0).fold(f64::NEG_INFINITY, f64::max);
    // A signal that never changes has one height: over or under its name.
    let one = low - high < 0.5;
    if flat.is_empty()
        || (!one && !(5.0..4.0 * label.size).contains(&(low - high)))
        || flat.iter().any(|f| (f.0 - high).min(low - f.0).abs() > 0.5)
    {
        return None;
    }
    let runs = |height: f64| {
        let mut runs: Vec<(f64, f64)> = flat
            .iter()
            .filter(|f| (f.0 - height).abs() < 0.5)
            .map(|f| (f.1, f.2))
            .collect();
        runs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut joined: Vec<(f64, f64)> = Vec::new();
        for run in runs {
            match joined.last_mut() {
                Some(last) if run.0 - last.1 < GAP => last.1 = last.1.max(run.1),
                _ => joined.push(run),
            }
        }
        joined
    };
    if one {
        let level = if high < y { Level::High } else { Level::Low };
        let row = runs(high);
        return (row.len() == 1)
            .then(|| vec![Span { level, from: row[0].0, to: row[0].1 }]);
    }
    let (above, below) = (runs(high), runs(low));
    let mut cuts: Vec<f64> =
        above.iter().chain(&below).flat_map(|run| [run.0, run.1]).collect();
    cuts.sort_by(f64::total_cmp);
    let on = |runs: &[(f64, f64)], x: f64| runs.iter().any(|r| r.0 < x && x < r.1);
    let mut row: Vec<Span> = Vec::new();
    for pair in cuts.windows(2).filter(|pair| pair[1] - pair[0] > 0.6) {
        let x = (pair[0] + pair[1]) / 2.0;
        let level = match (on(&above, x), on(&below, x)) {
            (true, true) => Level::Bus,
            (true, false) => Level::High,
            (false, true) => Level::Low,
            (false, false) => continue,
        };
        match row.last_mut() {
            Some(last) if last.level == level && pair[0] - last.to < GAP => {
                last.to = pair[1];
            }
            _ => row.push(Span { level, from: pair[0], to: pair[1] }),
        }
    }
    // From one end to the other, but for the slants where it changes.
    let whole = row.last()?.to - row[0].from;
    let drawn: f64 = row.iter().map(|span| span.to - span.from).sum();
    (drawn > 0.6 * whole).then_some(row)
}

/// The number of periods of a signal that goes up and down evenly.
fn clock(row: &[Span]) -> Option<usize> {
    let long = |span: &Span| span.to - span.from;
    let inner = &row[..row.len() - 1];
    let even = row.len() >= 8
        && row.iter().all(|span| span.level != Level::Bus)
        && inner
            .iter()
            .all(|span| (long(span) - long(&row[0])).abs() < 0.1 * long(&row[0]));
    even.then(|| row.len().div_ceil(2))
}

/// The time scale: the place of its first line, the step to the next, and
/// the number of the first. Read off the lines drawn down all the signals.
fn scale(d: &Drawing, names: &[usize], start: f64) -> Option<(f64, f64, f64)> {
    let (first, last) =
        (&d.labels[names[0]].bbox, &d.labels[names[names.len() - 1]].bbox);
    let mut lines: Vec<f64> = d
        .paths
        .iter()
        .filter(|path| {
            let b = &path.bbox;
            !path.closed
                && b.w() < 0.1
                && b.y0 < first.center().1
                && b.y1 > last.center().1
        })
        .map(|path| path.bbox.x0)
        .collect();
    lines.sort_by(f64::total_cmp);
    lines.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    let step = lines.get(1)? - lines[0];
    let even = lines.windows(2).all(|pair| (pair[1] - pair[0] - step).abs() < 0.5);
    if !even || (lines[0] - start).abs() > 0.1 * step {
        return None;
    }
    let printed = d
        .labels
        .iter()
        .filter(|l| l.bbox.y1 < first.y0 && (l.bbox.center().0 - lines[0]).abs() < 2.0)
        .find_map(|l| number(&l.text));
    Some((lines[0], step, printed.unwrap_or(0.0)))
}
