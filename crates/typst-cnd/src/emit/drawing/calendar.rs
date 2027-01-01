//! Schedules on a scale of dates: a bar for each task, from the day it
//! starts to the day it ends.

use super::collect::Drawing;
use super::geom::B;

pub fn read(d: &mut Drawing) -> Option<String> {
    let scale = Scale::of(d)?;
    let bars: Vec<(usize, B)> = d
        .paths
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.used && p.visible() && p.is_bar() && p.bbox.h() > 4.0)
        .map(|(i, p)| (i, p.bbox))
        .collect();
    // What holds a bar is the ground of a section.
    let grounds: Vec<B> = bars
        .iter()
        .map(|(_, b)| *b)
        .filter(|b| {
            let holds = |o: &B| b.holds(o, 0.5) && b.area() > 1.5 * o.area();
            bars.iter().any(|(_, o)| holds(o))
        })
        .collect();
    let mut tasks: Vec<(B, usize)> = Vec::new();
    for (_, bar) in &bars {
        // The outline of a bar is drawn apart from its fill.
        if grounds.contains(bar)
            || tasks.iter().any(|(b, _)| b.holds(bar, 1.0) || bar.holds(b, 1.0))
        {
            continue;
        }
        // A name too long for its bar is set after it.
        let named = (0..d.labels.len())
            .filter(|&l| {
                let b = d.labels[l].bbox;
                !d.labels[l].used
                    && !scale.ticks.contains(&l)
                    && b.overlap_y(bar) > 0.6 * b.h()
                    && b.x1 > bar.x0
            })
            .min_by(|&a, &b| {
                let far = |l: usize| (d.labels[l].bbox.x0 - bar.x1).max(0.0);
                far(a).total_cmp(&far(b))
            })
            .filter(|&l| d.labels[l].bbox.x0 - bar.x1 < 12.0)?;
        tasks.push((*bar, named));
    }
    if tasks.len() < 2 {
        return None;
    }
    tasks.sort_by(|a, b| a.0.y0.total_cmp(&b.0.y0).then(a.0.x0.total_cmp(&b.0.x0)));

    // The names of the sections stand before every task.
    let left = tasks.iter().map(|(bar, _)| bar.x0).fold(f64::INFINITY, f64::min);
    let (top, bottom) = (tasks[0].0.y0, tasks[tasks.len() - 1].0.y1);
    let sections: Vec<usize> = (0..d.labels.len())
        .filter(|&l| {
            let label = &d.labels[l];
            let y = label.bbox.center().1;
            !label.used
                && !scale.ticks.contains(&l)
                && label.bbox.x1 < left + 1.0
                && (top..bottom).contains(&y)
        })
        .collect();
    let section = |bar: &B| {
        let height = |l: usize| d.labels[l].bbox.center().1;
        let y = bar.center().1;
        let on = |b: &B, y: f64| b.y0 < y && y < b.y1;
        let same = |l: &usize| {
            grounds.iter().any(|b| on(b, y) && on(b, height(*l)))
                || !grounds.iter().any(|b| on(b, y) || on(b, height(*l)))
        };
        let nearest = |a: &usize, b: &usize| {
            (height(*a) - y).abs().total_cmp(&(height(*b) - y).abs())
        };
        let held = sections.iter().copied().filter(same);
        // Each task may have its own ground, with the name on one of them.
        held.min_by(nearest)
            .or_else(|| sections.iter().copied().min_by(nearest))
    };
    let mut parts: Vec<String> = Vec::new();
    let mut last = None;
    for (bar, name) in &tasks {
        let own = section(bar);
        let lead = match own {
            Some(l) if own != last => format!("{}: ", d.labels[l].text),
            _ => String::new(),
        };
        last = own;
        let (from, to) = (scale.read(bar.x0), scale.read(bar.x1));
        parts.push(format!("{lead}{} ({from} to {to})", d.labels[*name].text));
    }
    let said = tasks.iter().map(|task| task.1).chain(sections).chain(scale.ticks);
    for l in said {
        d.labels[l].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    Some(format!("Schedule: {}", parts.join("; ")))
}

/// A row of dates, evenly set.
struct Scale {
    /// Days for a point, and the day at 0.
    pace: f64,
    origin: f64,
    ticks: Vec<usize>,
}

impl Scale {
    fn of(d: &Drawing) -> Option<Self> {
        let dates: Vec<(usize, f64)> = d
            .labels
            .iter()
            .enumerate()
            .filter(|(_, label)| !label.used)
            .filter_map(|(l, label)| Some((l, day(&label.text)? as f64)))
            .collect();
        let at = |l: usize| d.labels[l].bbox.center();
        let (&(first, from), &(last, to)) = (dates.first()?, dates.last()?);
        let wide = at(last).0 - at(first).0;
        if dates.len() < 3 || wide < 30.0 {
            return None;
        }
        let pace = (to - from) / wide;
        let origin = from - pace * at(first).0;
        let is_on = |&(l, day): &(usize, f64)| {
            let (x, y) = at(l);
            (y - at(first).1).abs() < 1.0 && (pace * x + origin - day).abs() < 2.0 * pace
        };
        (pace > 0.0 && dates.iter().all(is_on)).then(|| Self {
            pace,
            origin,
            ticks: dates.into_iter().map(|(l, _)| l).collect(),
        })
    }

    /// The day at `x`, said to be close when a point is most of a day.
    fn read(&self, x: f64) -> String {
        let (year, month, day) = date((self.pace * x + self.origin).round() as i64);
        let near = if self.pace > 0.7 { "≈ " } else { "" };
        format!("{near}{year:04}-{month:02}-{day:02}")
    }
}

/// The number of the day that a text as "2025-01-31" names.
pub fn day(text: &str) -> Option<i64> {
    let mut parts = text.trim().split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    let lengths = (year.len(), month.len(), day.len());
    if parts.next().is_some() || lengths != (4, 2, 2) {
        return None;
    }
    let (year, month, day): (i64, i64, i64) =
        (year.parse().ok()?, month.parse().ok()?, day.parse().ok()?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Years that start in March have their odd day last.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let leaps = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    Some(365 * year + leaps + (153 * month + 2) / 5 + day - 1)
}

/// The year, the month and the day of a number that [`day`] gives.
pub fn date(number: i64) -> (i64, i64, i64) {
    let era = number.div_euclid(146_097);
    let rest = number.rem_euclid(146_097);
    let of_era = (rest - rest / 1_460 + rest / 36_524 - rest / 146_096) / 365;
    let of_year = rest - (365 * of_era + of_era / 4 - of_era / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let year = of_era + 400 * era;
    if month < 10 { (year, month + 3, day) } else { (year + 1, month - 9, day) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_counted_across_months_and_leap_years() {
        for text in ["2024-02-29", "2024-03-01", "2025-12-31", "2000-01-01"] {
            let (year, month, of_month) = date(day(text).unwrap());
            assert_eq!(format!("{year:04}-{month:02}-{of_month:02}"), text);
        }
        assert_eq!(day("2024-03-01").unwrap() - day("2024-02-01").unwrap(), 29);
        assert_eq!(day("12-01-2024"), None);
    }
}
