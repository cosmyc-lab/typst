//! Things set along time: schedules and time lines.
//!
//! A **schedule** has a column of tasks, a row of periods above, and for each
//! task a bar under the periods it takes. A **time line** is one long stroke
//! with marks on it, each with its texts. A **timetable** has ruled columns,
//! each with its name above and boxes set at their hours.

use rustc_hash::FxHashSet;

use super::chart::{axis, number};
use super::collect::{Drawing, Label, Path};
use super::geom::{B, P, dist};

/// One period of the finest row: its extent and its name.
struct Period {
    x0: f64,
    x1: f64,
    name: String,
}

pub fn read(d: &mut Drawing) -> Option<String> {
    timetable(d).or_else(|| schedule(d)).or_else(|| dated(d))
}

/// A long stroke with a scale of dates, the events that branch off it and
/// the spans laid over it.
fn dated(d: &mut Drawing) -> Option<String> {
    let scale = axis(d, true)?;
    let (first, last) = (scale.ticks[0].0, scale.ticks[scale.ticks.len() - 1].0);
    let base = d
        .paths
        .iter()
        .filter(|p| !p.closed && p.visible() && p.points.len() == 2)
        .map(|p| p.bbox)
        .find(|b| {
            b.h() < 0.1
                && b.x0 < first + 1.0
                && b.x1 > last - 1.0
                && b.dist(scale.bbox.center()) < 25.0
        })?;
    let level = base.y0;

    // Everything else is a tick, a branch, a span or the head of the arrow.
    let mut events: Vec<(f64, f64, bool)> = Vec::new();
    let mut spans: Vec<B> = Vec::new();
    for path in d.paths.iter().filter(|p| p.visible()) {
        let b = path.bbox;
        let crosses = b.y0 < level + 1.0 && b.y1 > level - 1.0;
        if !crosses {
            return None;
        } else if path.closed {
            if b.w() > 10.0 {
                spans.push(b);
            }
        } else if b.w() < 0.1 && b.h() > 8.0 {
            let up = level - b.y0 > b.y1 - level;
            if (b.y1 - level).min(level - b.y0) < 1.0 {
                events.push((b.x0, if up { b.y0 } else { b.y1 }, up));
            }
        } else if b.w() > 0.1 && b != base {
            return None;
        }
    }

    let is_word = |l: &Label| number(&l.text).is_none();
    let mut said: Vec<(f64, usize, String)> = Vec::new();
    for (x, tip, up) in events {
        let named = (0..d.labels.len())
            .filter(|&i| {
                let l = &d.labels[i];
                let far = if up { tip - l.bbox.y1 } else { l.bbox.y0 - tip };
                is_word(l)
                    && (l.bbox.x0 - 8.0..l.bbox.x1 + 8.0).contains(&x)
                    && (-2.0..40.0).contains(&far)
            })
            .min_by(|&a, &b| {
                let far = |i: usize| {
                    let (b, slant) = (d.labels[i].bbox, d.labels[i].slant);
                    // One on a slope stands at the date it starts or ends at.
                    let ends = match slant {
                        ..-10.0 => [(b.x0, b.y1), (b.x1, b.y0)],
                        10.0.. => [(b.x0, b.y0), (b.x1, b.y1)],
                        _ => return b.dist((x, tip)),
                    };
                    dist(ends[0], (x, tip)).min(dist(ends[1], (x, tip)))
                };
                far(a).total_cmp(&far(b))
            })?;
        said.push((x, named, format!("{} at {}", d.labels[named].text, scale.read(x))));
    }
    for b in spans {
        let named = (0..d.labels.len())
            .filter(|&i| is_word(&d.labels[i]) && !said.iter().any(|s| s.1 == i))
            .min_by(|&i, &j| {
                let far = |i: usize| (d.labels[i].bbox.center().0 - b.center().0).abs();
                far(i).total_cmp(&far(j))
            })?;
        let (from, to) = (scale.read(b.x0), scale.read(b.x1));
        said.push((b.x0, named, format!("{}: {from} to {to}", d.labels[named].text)));
    }
    if said.len() < 2 {
        return None;
    }
    said.sort_by(|a, b| a.0.total_cmp(&b.0));
    for label in &mut d.labels {
        label.used |= number(&label.text).is_some();
    }
    for path in &mut d.paths {
        path.used = true;
    }
    let mut parts = Vec::new();
    for (_, label, text) in said {
        d.labels[label].used = true;
        parts.push(text);
    }
    Some(format!("Along the line: {}", parts.join("; ")))
}

/// Ruled columns, with boxes under the names above them. The rules part the
/// columns; they tie nothing.
fn timetable(d: &mut Drawing) -> Option<String> {
    // Only rules along the axes: a slanted stroke or an arrow is a diagram's.
    let straight = |p: &Path| p.points.len() == 2 && p.bbox.w().min(p.bbox.h()) < 0.1;
    if d.paths.iter().any(|p| p.visible() && !p.closed && !straight(p)) {
        return None;
    }
    let rules = || d.paths.iter().filter(|p| !p.closed && p.visible()).map(|p| p.bbox);
    let upright = || rules().filter(|b| b.h() > b.w());
    let top = upright().map(|b| b.y0).fold(f64::INFINITY, f64::min);
    let end = upright().map(|b| b.y1).fold(f64::NEG_INFINITY, f64::max);
    // The rules that run down most of it, in one piece or in several.
    let mut sides: Vec<f64> = upright()
        .map(|b| b.x0)
        .filter(|x| {
            let run: f64 =
                upright().filter(|b| (b.x0 - x).abs() < 1.0).map(|b| b.h()).sum();
            run > 0.6 * (end - top)
        })
        .collect();
    sides.sort_by(f64::total_cmp);
    sides.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    let column =
        |b: &B| sides.windows(2).position(|w| b.x0 > w[0] - 1.5 && b.x1 < w[1] + 1.5);

    // The boxes, by their column, and the texts in each.
    let mut boxes: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    for (i, label) in d.labels.iter().enumerate() {
        let Some(home) = d.home(&label.bbox) else { continue };
        let b = d.paths[home].bbox;
        let Some(at) = column(&b).filter(|_| b.h() < 0.9 * (end - top)) else {
            continue;
        };
        match boxes.iter_mut().find(|(_, path, _)| *path == home) {
            Some((_, _, texts)) => texts.push(i),
            None => boxes.push((at, home, vec![i])),
        }
    }
    // The names: the highest text of each column, on one line.
    let names: Vec<usize> = (0..sides.len().saturating_sub(1))
        .map(|at| {
            (0..d.labels.len())
                .filter(|&i| column(&d.labels[i].bbox) == Some(at))
                .min_by(|&a, &b| d.labels[a].bbox.y0.total_cmp(&d.labels[b].bbox.y0))
        })
        .collect::<Option<_>>()?;
    let level = |i: usize| d.labels[i].bbox.center().1;
    let first = *names.first()?;
    if names.len() < 3 || names.iter().any(|&i| (level(i) - level(first)).abs() > 2.0) {
        return None;
    }
    let under = d.labels[first].bbox.y1;
    boxes.retain(|(_, path, _)| d.paths[*path].bbox.y0 > under - 1.0);
    // The hours down the first column, or left of it.
    let hourly = boxes
        .iter()
        .filter(|b| b.0 == 0)
        .flat_map(|b| &b.2)
        .collect::<Vec<_>>();
    let ruled = !hourly.is_empty() && hourly.iter().all(|&&i| is_hour(&d.labels[i].text));
    let side = sides[usize::from(ruled)];
    boxes.retain(|b| !ruled || b.0 > 0);
    let ats: FxHashSet<usize> = boxes.iter().map(|b| b.0).collect();
    if ats.len() < 2 {
        return None;
    }
    boxes.sort_by(|a, b| {
        let y = |path: usize| d.paths[path].bbox.y0;
        a.0.cmp(&b.0).then(y(a.1).total_cmp(&y(b.1)))
    });

    let mut parts = Vec::new();
    for (at, &name) in names.iter().enumerate() {
        let held: Vec<String> = boxes
            .iter()
            .filter(|b| b.0 == at)
            .map(|(_, path, texts)| {
                let mut texts = texts.clone();
                texts.sort_by(|&a, &b| level(a).total_cmp(&level(b)));
                let words: Vec<&str> =
                    texts.iter().map(|&i| d.labels[i].text.as_str()).collect();
                let words = words.join(" ");
                if words.contains(|c: char| c.is_ascii_digit()) {
                    return words;
                }
                // The hours are read off the side when the box has none.
                match hours(d, side, &d.paths[*path].bbox) {
                    Some(hours) => format!("{words} ({hours})"),
                    None => words,
                }
            })
            .collect();
        if !held.is_empty() {
            parts.push(format!("{}: {}", d.labels[name].text, held.join(", ")));
        }
    }
    let said: Vec<usize> =
        names.into_iter().chain(boxes.into_iter().flat_map(|b| b.2)).collect();
    // The hours down the side, and the name above them.
    let scale: Vec<usize> = (0..d.labels.len())
        .filter(|&i| {
            let label = &d.labels[i];
            label.bbox.x1 < side + 1.5
                && ((level(i) - level(first)).abs() < 2.0 || is_hour(&label.text))
        })
        .collect();
    for i in said.into_iter().chain(scale) {
        d.labels[i].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    Some(format!("Timetable: {}", parts.join("; ")))
}

/// Whether `text` is an hour: "9", "9:30", "14h".
fn is_hour(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit())
        && text.chars().all(|c| c.is_ascii_digit() || ":.h ".contains(c))
}

/// The hours down the left of `side` that `b` starts and ends at.
fn hours(d: &Drawing, side: f64, b: &B) -> Option<String> {
    let scale: Vec<&Label> = d
        .labels
        .iter()
        .filter(|l| l.bbox.x1 < side + 1.5 && is_hour(&l.text))
        .collect();
    let at = |y: f64| scale.iter().find(|l| y > l.bbox.y0 - 4.0 && y < l.bbox.y1);
    Some(format!("{} to {}", at(b.y0)?.text, at(b.y1)?.text))
}

fn schedule(d: &mut Drawing) -> Option<String> {
    // Bars and grids are drawn along the page: slanted lines tie boxes.
    let slanted =
        |p: &Path| !p.closed && p.points.len() == 2 && p.bbox.w().min(p.bbox.h()) > 10.0;
    if d.paths.iter().any(|p| slanted(p)) {
        return None;
    }
    // The bars: filled, or strokes thick enough to be one.
    let bars: Vec<B> = d
        .paths
        .iter()
        .filter(|p| !p.used && p.visible())
        .filter(|p| {
            let b = p.bbox;
            (p.is_bar() && b.h() < 30.0 && b.w() > 3.0)
                || (!p.closed && p.points.len() == 2 && b.h() < 0.1 && b.w() > 3.0)
        })
        .map(|p| p.bbox)
        .collect();
    let starts = |b: &B| bars.iter().filter(|o| (o.x0 - b.x0).abs() < 1.0).count();
    if bars.len() < 2 || bars.iter().all(|b| starts(b) == bars.len()) {
        return None;
    }
    let (periods, mut said, head) = periods(d)?;
    let (left, right) = (periods[0].x0, periods[periods.len() - 1].x1);
    // Boxes of one text, no period, that a line ties, one under the
    // other: a graph.
    let homes: Vec<usize> = d.labels.iter().filter_map(|l| d.home(&l.bbox)).collect();
    let named: Vec<usize> =
        said.iter().filter_map(|&i| d.home(&d.labels[i].bbox)).collect();
    let is_box =
        |i: &usize| !named.contains(i) && homes.iter().filter(|&j| j == i).count() == 1;
    let boxes: Vec<usize> = homes.iter().copied().filter(is_box).collect();
    let is_tied = |home: usize| {
        let own = d.paths[home].bbox;
        let is_at = |b: &B, x: f64, y: f64| {
            b.x0 + 3.0 < x
                && x < b.x1 - 3.0
                && (b.y0 - y).abs().min((b.y1 - y).abs()) < 0.5
        };
        d.paths.iter().any(|p| {
            let (x, ends) = (p.bbox.x0, [p.bbox.y0, p.bbox.y1]);
            !p.closed
                && p.points.len() == 2
                && p.bbox.w() < 0.1
                && (0..2).any(|e| {
                    let mut others = boxes.iter().filter(|&&i| i != home);
                    is_at(&own, x, ends[e])
                        && others.any(|&i| is_at(&d.paths[i].bbox, x, ends[1 - e]))
                })
        })
    };

    // Boxes in a row like all others are labels side by side, not periods.
    let boxed = said
        .iter()
        .any(|&i| bars.iter().any(|b| b.holds(&d.labels[i].bbox, 1.5)));

    let mut tasks = Vec::new();
    let mut held = 0;
    for (i, label) in d.labels.iter().enumerate() {
        let (b, mid) = (label.bbox, label.bbox.center().1);
        if label.used || said.contains(&i) || b.y0 < head {
            continue;
        }
        if d.home(&b).is_some_and(|home| boxes.contains(&home) && is_tied(home)) {
            return None;
        }
        // A task may be named in its own bar.
        let own = bars.iter().find(|bar| bar.h() > 0.1 && bar.holds(&b, 1.5));
        if let Some(bar) = own.filter(|_| !boxed) {
            held += 1;
            let span = span(&periods, bar.x0, bar.x1);
            tasks.push((mid, i, format!("{}: {span}", label.text)));
            continue;
        }
        if b.x0 > left {
            continue;
        }
        // A line of the grid runs under every period or between two tasks.
        let own: Vec<&B> = bars
            .iter()
            .filter(|bar| {
                (bar.center().1 - mid).abs() < 0.45 * label.size + 0.2
                    && bar.x0 > left - 1.0
                    && bar.x1 < right + 1.0
                    && bar.x0 > b.x0
            })
            .collect();
        if own.is_empty() {
            tasks.push((mid, i, label.text.clone()));
            continue;
        }
        held += 1;
        let mut spans: Vec<(f64, f64)> = own.iter().map(|b| (b.x0, b.x1)).collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        spans.dedup();
        let spans: Vec<String> = spans.iter().map(|s| span(&periods, s.0, s.1)).collect();
        tasks.push((mid, i, format!("{}: {}", label.text, spans.join(", "))));
    }
    if held < 2 {
        return None;
    }
    tasks.sort_by(|a, b| a.0.total_cmp(&b.0));

    // A date marked across the tasks, with its text under or over them.
    for (i, label) in d.labels.iter().enumerate() {
        let c = label.bbox.center();
        if label.used || said.contains(&i) || tasks.iter().any(|t| t.1 == i) {
            continue;
        }
        let marked = d.paths.iter().any(|p| {
            !p.closed
                && p.bbox.w() < 0.1
                && p.bbox.h() > 30.0
                && (p.bbox.x0 - c.0).abs() < 2.0
        });
        if marked && c.0 > left && c.0 < right {
            tasks.push((c.1, i, format!("{}: {}", label.text, moment(&periods, c.0))));
        }
    }
    said.extend(tasks.iter().map(|t| t.1));
    for i in said {
        d.labels[i].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    let tasks: Vec<String> = tasks.into_iter().map(|t| t.2).collect();
    Some(format!("Schedule: {}", tasks.join("; ")))
}

/// The periods from `x0` to `x1`.
fn span(periods: &[Period], x0: f64, x1: f64) -> String {
    let slack = 0.12 * (periods[0].x1 - periods[0].x0);
    let first = periods.iter().find(|p| p.x1 > x0 + slack);
    let last = periods.iter().rev().find(|p| p.x0 < x1 - slack);
    match (first, last) {
        (Some(a), Some(b)) if a.x0 < b.x0 => format!("{} to {}", a.name, b.name),
        (Some(a), _) => a.name.clone(),
        _ => String::new(),
    }
}

/// The period `x` falls in, or the two it parts.
fn moment(periods: &[Period], x: f64) -> String {
    let slack = 0.08 * (periods[0].x1 - periods[0].x0);
    if let Some(w) = periods.windows(2).find(|w| (w[0].x1 - x).abs() < slack) {
        return format!("between {} and {}", w[0].name, w[1].name);
    }
    periods
        .iter()
        .find(|p| p.x0 <= x && x <= p.x1)
        .map(|p| p.name.clone())
        .unwrap_or_default()
}

/// The periods named above a schedule, the labels that name them and the
/// height they end at. A second row above them completes their names.
fn periods(d: &Drawing) -> Option<(Vec<Period>, Vec<usize>, f64)> {
    // The rows of labels at the top, each evenly set.
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut order: Vec<usize> =
        (0..d.labels.len()).filter(|&i| !d.labels[i].used).collect();
    order.sort_by(|&a, &b| {
        d.labels[a].bbox.center().1.total_cmp(&d.labels[b].bbox.center().1)
    });
    for i in order {
        let y = d.labels[i].bbox.center().1;
        match rows.last_mut() {
            Some(row) if (d.labels[row[0]].bbox.center().1 - y).abs() < 2.5 => {
                row.push(i);
            }
            _ => rows.push(vec![i]),
        }
        if rows.len() > 4 {
            break;
        }
    }
    let center = |i: usize| d.labels[i].bbox.center().0;
    for row in &mut rows {
        row.sort_by(|&a, &b| center(a).total_cmp(&center(b)));
    }
    let even = |row: &[usize]| {
        let gaps: Vec<f64> =
            row.windows(2).map(|w| center(w[1]) - center(w[0])).collect();
        let mean = gaps.iter().sum::<f64>() / gaps.len().max(1) as f64;
        (row.len() >= 3
            && mean > 6.0
            && gaps.iter().all(|g| (g - mean).abs() < 0.12 * mean))
        .then_some(mean)
    };
    let (at, wide) = rows
        .iter()
        .enumerate()
        .filter_map(|(r, row)| Some((r, even(row)?)))
        // Names of periods before their numbers, the finest row of those.
        .max_by_key(|(r, _)| {
            let words = rows[*r].iter().any(|&i| number(&d.labels[i].text).is_none());
            (words, rows[*r].len())
        })?;
    let row = &rows[at];
    let y = d.labels[row[0]].bbox.center().1;
    // Lines of the grid between the names: each names the space around it.
    // Lines under the names: each names the line, and the space after it.
    let grid = |x: f64| {
        d.paths.iter().any(|p| {
            (!p.closed || p.fill.is_none() || p.is_bar())
                && p.bbox.h() > 8.0
                && ((p.bbox.x0 - x).abs() < 0.06 * wide
                    || (p.bbox.x1 - x).abs() < 0.06 * wide)
        })
    };
    let hits = |shift: f64| row.iter().filter(|&&i| grid(center(i) + shift)).count();
    let shift = if hits(0.0) > hits(wide / 2.0) { 0.0 } else { -wide / 2.0 };

    let over = at.checked_sub(1).map(|r| &rows[r]).filter(|o| o.len() < row.len());
    let above = |x: f64| -> Option<usize> {
        let over = over?;
        let yy = d.labels[over[0]].bbox.center().1;
        let mut edges: Vec<f64> = d
            .paths
            .iter()
            .filter(|p| p.bbox.y0 < yy && p.bbox.y1 > yy)
            .flat_map(|p| [p.bbox.x0, p.bbox.x1])
            .collect();
        edges.sort_by(f64::total_cmp);
        let lo = edges
            .iter()
            .copied()
            .filter(|e| *e <= x)
            .fold(f64::NEG_INFINITY, f64::max);
        let hi = edges.iter().copied().find(|e| *e > x).unwrap_or(f64::INFINITY);
        over.iter()
            .copied()
            .find(|&o| center(o) > lo && center(o) < hi)
            .filter(|_| lo.is_finite() && hi.is_finite())
            .or_else(|| {
                over.iter().copied().min_by(|&a, &b| {
                    (center(a) - x).abs().total_cmp(&(center(b) - x).abs())
                })
            })
    };
    // The lines on each side of a name say where its period starts and ends;
    // months are not all as long.
    let cell = |x: f64| -> Option<(f64, f64)> {
        let sides = d
            .paths
            .iter()
            .filter(|p| p.bbox.y0 < y && p.bbox.y1 > y)
            .flat_map(|p| [p.bbox.x0, p.bbox.x1]);
        let lo = sides.clone().filter(|e| *e < x).fold(f64::NEG_INFINITY, f64::max);
        let hi = sides.filter(|e| *e > x).fold(f64::INFINITY, f64::min);
        ((0.6 * wide)..(1.6 * wide)).contains(&(hi - lo)).then_some((lo, hi))
    };
    let cells: Option<Vec<(f64, f64)>> = row.iter().map(|&i| cell(center(i))).collect();
    // The other names above the tasks (days under months) say no more.
    let mut said: Vec<usize> = rows[at..]
        .iter()
        .take_while(|r| {
            r.iter().all(|&i| number(&d.labels[i].text).is_some()) || r[0] == row[0]
        })
        .flatten()
        .copied()
        .collect();
    let y = said.iter().map(|&i| d.labels[i].bbox.center().1).fold(y, f64::max);
    let periods: Vec<Period> = row
        .iter()
        .enumerate()
        .map(|(n, &i)| {
            let even = (center(i) + shift, center(i) + shift + wide);
            let (x0, x1) = cells.as_ref().map_or(even, |cells| cells[n]);
            let name = match above(center(i)) {
                Some(o) => {
                    if !said.contains(&o) {
                        said.push(o);
                    }
                    format!("{} {}", d.labels[o].text, d.labels[i].text)
                }
                None => d.labels[i].text.clone(),
            };
            Period { x0, x1, name }
        })
        .collect();
    let parts = rows.get(at + 1).and_then(|parts| finer(d, &periods, parts));
    Some((parts.unwrap_or(periods), said, y + 2.0))
}

/// The parts of `periods` that a row of numbers under them counts anew in
/// each: weeks under months, days under weeks.
fn finer(d: &Drawing, periods: &[Period], row: &[usize]) -> Option<Vec<Period>> {
    let counts: Vec<(f64, f64)> = row
        .iter()
        .map(|&i| Some((d.labels[i].bbox.center().0, number(&d.labels[i].text)?)))
        .collect::<Option<_>>()?;
    let highest = counts.iter().map(|c| c.1).fold(0.0, f64::max);
    let wide = (counts.last()?.0 - counts.first()?.0) / (counts.len() - 1) as f64;
    let mut of = 0;
    let mut parts = Vec::new();
    for (n, &(x, count)) in counts.iter().enumerate() {
        if n > 0 {
            let (before, last) = counts[n - 1];
            if ((x - before) - wide).abs() > 0.2 * wide {
                return None;
            }
            of += usize::from(count <= last);
        }
        let name = &periods.get(of)?.name;
        parts.push(Period {
            x0: x - wide / 2.0,
            x1: x + wide / 2.0,
            // A low count is no day of the month: "May 2" would say one.
            name: match highest > 6.0 {
                true => format!("{name} {count}"),
                false => format!("{name} ({count})"),
            },
        });
    }
    (of > 0 && of + 1 == periods.len()).then_some(parts)
}

/// A long stroke with marks across it, and the texts at each.
pub fn line(d: &mut Drawing) -> Option<String> {
    let (axis, flat) = d
        .paths
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.used && !p.closed && p.visible() && p.points.len() == 2)
        .filter(|(_, p)| p.bbox.w().min(p.bbox.h()) < 0.1 && p.bbox.diag() > 80.0)
        .max_by(|(_, a), (_, b)| a.bbox.diag().total_cmp(&b.bbox.diag()))
        .map(|(i, p)| (i, p.bbox.w() > p.bbox.h()))?;
    let line = d.paths[axis].bbox;
    let along = |b: &B| if flat { b.center().0 } else { b.center().1 };
    let across = |b: &B| if flat { (b.y0, b.y1) } else { (b.x0, b.x1) };
    let level = across(&line).0;
    let ends = if flat { [line.x0, line.x1] } else { [line.y0, line.y1] };
    // A line from one box with a text to another ties the two. It can stop
    // where the head of its arrow starts.
    let boxed = |end: &P| {
        d.labels.iter().filter_map(|label| d.home(&label.bbox)).any(|home| {
            let b = &d.paths[home].bbox;
            b.dist(*end) < 8.0 && !b.holds(&line, 1.0)
        })
    };
    if d.paths[axis].points.iter().all(boxed) {
        return None;
    }
    let mut marks: Vec<f64> = d
        .paths
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            let (lo, hi) = across(&p.bbox);
            *i != axis
                && !p.used
                && p.visible()
                && p.bbox.diag() < 30.0
                // A stroke on one side only is a branch, a dot is a mark.
                && ((lo + hi - 2.0 * level).abs() < 0.3 * (hi - lo)
                    || (p.closed
                        && p.points.len() > 8
                        && p.bbox.diag() < 12.0
                        && (lo - level).abs().min((hi - level).abs()) < 1.0))
                // Not the arrowhead of the line itself.
                && ends.iter().all(|e| (along(&p.bbox) - e).abs() > 6.0 || !p.closed)
        })
        .map(|(_, p)| along(&p.bbox))
        .filter(|m| ends.iter().all(|e| (m - e).abs() > 0.1) || !flat)
        .collect();
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|a, b| (*a - *b).abs() < 3.0);
    if marks.len() < 2 {
        return None;
    }
    let mut texts: Vec<Vec<usize>> = vec![Vec::new(); marks.len()];
    // The stroke that leads away from a mark, for the text turned along it.
    let stem = |mark: f64| {
        d.paths.iter().map(|p| p.bbox).find(|b| {
            let (lo, hi) = across(b);
            flat && b.w() < 0.1
                && (b.x0 - mark).abs() < 1.0
                && b.h() > 15.0
                && (lo - level).abs().min((hi - level).abs()) < 6.0
        })
    };
    for (i, label) in d.labels.iter().enumerate() {
        let own = &label.bbox;
        let is_beside = |m: &usize| {
            stem(marks[*m]).is_some_and(|stem| {
                stem.overlap_y(own) > 0.5 * own.h()
                    && (stem.x0 - own.x1).max(own.x0 - stem.x0) < own.w() + 2.0
            })
        };
        let is_turned = own.h() > 1.5 * own.w() && label.text.chars().count() > 2;
        let beside = (0..marks.len()).filter(|_| is_turned && !label.used);
        let beside = beside.filter(is_beside).min_by(|&a, &b| {
            let far = |m: usize| (marks[m] - own.center().0).abs();
            far(a).total_cmp(&far(b))
        });
        if let Some(near) = beside {
            texts[near].push(i);
            continue;
        }
        let (lo, hi) = across(&label.bbox);
        let far = (lo - level).max(level - hi);
        if label.used || far > if flat { 60.0 } else { 40.0 } {
            continue;
        }
        let at = along(&label.bbox);
        let near = (0..marks.len())
            .min_by(|&a, &b| (marks[a] - at).abs().total_cmp(&(marks[b] - at).abs()))?;
        let room = [near.checked_sub(1), Some(near + 1)]
            .into_iter()
            .flatten()
            .filter_map(|o| marks.get(o))
            .map(|o| (o - marks[near]).abs())
            .fold(f64::INFINITY, f64::min);
        if (marks[near] - at).abs() <= 0.35 * room {
            texts[near].push(i);
        }
    }
    // Numbers alone are a ruler, which says nothing.
    let words = texts
        .iter()
        .filter(|own| own.iter().any(|&i| number(&d.labels[i].text).is_none()))
        .count();
    if texts.iter().any(Vec::is_empty) || 2 * words < marks.len() {
        return None;
    }
    let mut parts = Vec::new();
    for mut own in texts {
        // The date first, then from top to bottom.
        own.sort_by(|&a, &b| {
            let key = |i: usize| {
                let l = &d.labels[i];
                (!l.text.starts_with(|c: char| c.is_ascii_digit()), l.bbox.y0)
            };
            let (a, b) = (key(a), key(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        let words: Vec<&str> = own.iter().map(|&i| d.labels[i].text.as_str()).collect();
        parts.push(match words[..] {
            [only] => only.to_string(),
            [first, ref rest @ ..] => format!("{first}: {}", rest.join(", ")),
            [] => String::new(),
        });
        for i in own {
            d.labels[i].used = true;
        }
    }
    Some(format!("Along the line: {}", parts.join("; ")))
}
