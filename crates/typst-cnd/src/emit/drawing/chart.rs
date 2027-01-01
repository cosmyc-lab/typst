//! Bars, curves and points, read against their axes.
//!
//! - An **axis** is a row or a column of numbers whose places follow their
//!   values, evenly or on a logarithmic scale. A row of words is an axis of
//!   categories.
//! - A **bar** takes the number printed on it; without one, its length read
//!   on the axis.
//! - A **curve** and a cloud of **points** are read on both axes, a long
//!   curve at the ticks of its horizontal axis.
//! - A **legend** is a small mark next to a text; it names the series of its
//!   color.
//!
//! A value read on an axis is preceded by `≈`; a printed one is not.

use std::f64::consts::PI;

use rustc_hash::{FxHashMap, FxHashSet};

use super::collect::{Drawing, Label, Path, Rgba, is_marked};
use super::geom::{B, P, area, dist};
use super::graph::ends_in_head;
use super::structure::{MEASURED, Told};
use crate::model::ChartBody;

/// The most points of a series that are said one by one.
const MANY: usize = 24;

/// The most filled shapes among which the slices of a pie are looked for.
const SLICES: usize = 100;

/// The fewest arrows of a field, less are notes on the plot.
const FIELD: usize = 5;

/// The fewest gaps between the strokes of a hatched area.
const HATCHES: usize = 6;

/// A scale: the place of each value along one direction of the page.
pub struct Axis {
    /// `value = a * place + b`, or its logarithm.
    a: f64,
    b: f64,
    log: bool,
    /// Whether the values are multiples of π, as in "π/2".
    in_pi: bool,
    /// What its ticks print, where they are not plain numbers.
    names: Vec<(f64, String)>,
    pub ticks: Vec<(f64, usize)>,
    /// Where it crosses the other axis at zero, if that is what tells its
    /// scale: too few numbers do.
    origin: Option<f64>,
    pub bbox: B,
}

impl Axis {
    fn value(&self, place: f64) -> f64 {
        let v = self.a * place + self.b;
        if self.log { libm::pow(10.0, v) } else { v }
    }

    /// The value at `place`, rounded to what the eye can tell.
    pub fn read(&self, place: f64) -> String {
        if let Some((_, name)) = self.names.iter().find(|n| (n.0 - place).abs() < 1.0) {
            return name.clone();
        }
        let value = self.value(place);
        let step = if self.log {
            value.abs() / 50.0
        } else {
            let (lo, hi) = self.range();
            (hi - lo).abs() / 200.0
        };
        let said = rounded(value, step);
        if self.in_pi && said != "0" { said + "π" } else { said }
    }

    /// The places whose value is known.
    fn places(&self) -> impl Iterator<Item = f64> + Clone + '_ {
        self.ticks.iter().map(|tick| tick.0).chain(self.origin)
    }

    fn range(&self) -> (f64, f64) {
        let places = self.places();
        let lo = places.clone().fold(f64::INFINITY, f64::min);
        let hi = places.fold(f64::NEG_INFINITY, f64::max);
        let (a, b) = (self.value(lo), self.value(hi));
        (a.min(b), a.max(b))
    }
}

/// `value` written with no more digits than `step` calls for.
fn rounded(value: f64, step: f64) -> String {
    if step <= 0.0 || !step.is_finite() {
        return format!("{value}");
    }
    let digits = (-libm::log10(step)).round().clamp(0.0, 9.0) as usize;
    let text = format!("{value:.digits$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    };
    if text == "-0" { "0".into() } else { text }
}

/// A value under its name; one read on an axis brings its own `≈`.
fn equals(name: &str, value: &str) -> String {
    let sign = if value.starts_with('≈') { "" } else { "= " };
    format!("{name} {sign}{value}")
}

/// The number a label prints, its unit and its thousands separators aside.
/// `None` for a text that is more than a number.
pub fn number(text: &str) -> Option<f64> {
    if let Some((base, power)) = text.split_once('^') {
        // A power, alone or after a factor: 10^3, 2×10^3.
        let (factor, base) = base.rsplit_once(['×', '·', '⋅']).unwrap_or(("1", base));
        return Some(number(factor)? * libm::pow(number(base)?, number(power)?));
    }
    let text = text.trim().replace(['−', '–'], "-");
    let text = text.trim_start_matches(['€', '$', '£', '~', '≈', '+', ' ']);
    let end = text
        .char_indices()
        .find(|(i, c)| {
            !(c.is_ascii_digit()
                || matches!(c, '.' | ',' | '\'' | '\u{a0}' | '\u{202f}' | ' ')
                || (*c == '-' && *i == 0))
        })
        .map_or(text.len(), |(i, _)| i);
    let (digits, unit) = text.split_at(end);
    if unit.chars().count() > 4 || unit.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let mut digits: String =
        digits.chars().filter(|c| !c.is_whitespace() && *c != '\'').collect();
    // A comma before exactly three digits parts thousands, else decimals.
    if let Some((_, tail)) = digits.rsplit_once(',') {
        let thousands = tail.len() == 3 || digits.contains('.');
        digits = digits.replace(',', if thousands { "" } else { "." });
    }
    digits.parse().ok()
}

/// The multiple of π a label prints: 1/2 for "π/2", 3/2 for "3/2 π".
fn times_pi(text: &str) -> Option<f64> {
    let text: String = text.replace(['−', '–'], "-").split_whitespace().collect();
    let (before, after) = text.split_once('π')?;
    // Under the bar of its fraction it is no factor.
    if before.contains("/(") {
        return None;
    }
    let factor = format!("{before}{after}").replace(['(', ')', '·', '⋅', '×'], "");
    let (sign, factor) = match factor.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, factor.as_str()),
    };
    let plain = |text: &str| -> Option<f64> {
        text.chars()
            .all(|c| c.is_ascii_digit() || c == '.')
            .then(|| text.parse().ok())?
    };
    let (over, under) = factor.split_once('/').unwrap_or((factor, "1"));
    let over = if over.is_empty() { 1.0 } else { plain(over)? };
    Some(sign * over / plain(under).filter(|under| *under > 0.0)?)
}

/// Whether a number names a year, and so may name a series.
fn is_year(text: &str) -> bool {
    text.len() == 4 && text.parse().is_ok_and(|year: u32| (1800..2200).contains(&year))
}

pub fn read(d: &mut Drawing) -> Option<Told> {
    let (mut x, mut y) = (axis(d, true), axis(d, false));
    // Two ticks are an axis beside another.
    if x.is_none() && y.is_some() {
        x = axis_of(d, true, 2);
    } else if y.is_none() && x.is_some() {
        y = axis_of(d, false, 2);
    }
    if x.is_none() || y.is_none() {
        crossed(d, &mut x, &mut y);
    }
    // Axes that do not meet belong to two plots set next to each other: what
    // is drawn on one says nothing on the other.
    let apart = |x: &Axis, y: &Axis| {
        x.bbox.y0 - y.bbox.y1 > 60.0
            && !d.paths.iter().any(|p| {
                p.visible() && p.bbox.y0 < y.bbox.y1 && x.bbox.y0 - p.bbox.y1 < 20.0
            })
    };
    if let (Some(x), Some(y)) = (&x, &y)
        && apart(x, y)
    {
        return frame(d, Some(x), Some(y)).map(Told::from);
    }
    if x.is_some() && y.is_some() {
        hatching(d);
    }
    let mut parts = Vec::new();
    let mut body = ChartBody::from_origin(MEASURED);
    let mut beside = Vec::new();
    if let Some(pie) = pie(d, &mut body) {
        parts.push(pie);
    }
    // Bars and curves drawn together share the names under them.
    let words = names_across(d, x.as_ref(), y.as_ref());
    beside.extend(boxes(d, x.as_ref(), y.as_ref(), &words));
    parts.extend(beside.clone());
    if let (Some(x), Some(y)) = (&x, &y) {
        let rules = rules(d, x, y);
        beside.extend(rules.clone());
        parts.extend(rules);
    }
    if let Some(bars) = bars(d, x.as_ref(), y.as_ref(), &mut body) {
        parts.push(bars);
    }
    parts.extend(series(d, x.as_ref(), y.as_ref(), &words, &mut body, &mut beside));
    if parts.is_empty() {
        return frame(d, x.as_ref(), y.as_ref()).map(Told::from);
    }
    // The axes are said by their title; their ticks are in the values.
    for (axis, other, name) in [(&x, &y, "Horizontal axis"), (&y, &x, "Vertical axis")] {
        let Some(axis) = axis else { continue };
        for &(_, tick) in &axis.ticks {
            d.labels[tick].used = true;
        }
        if let Some(title) = axis_title(d, axis, other.as_ref(), name.starts_with('H')) {
            d.labels[title].used = true;
            let title = &d.labels[title].text;
            parts.insert(0, format!("{name}: {title}"));
            body.name(usize::from(name.starts_with('V')), title);
        }
    }
    if let (Some(x), Some(y)) = (&x, &y)
        && (passes(x, y, true) || passes(y, x, false))
    {
        // The zero both axes share stands beside their crossing.
        let origin = (y.bbox.x1, x.bbox.y0);
        for label in &mut d.labels {
            label.used |= label.text == "0" && label.bbox.dist(origin) < 12.0;
        }
    }
    let text = parts.join(". ");
    Some(match body.done() {
        Some(body) => Told { text, body: Some(body), beside },
        None => text.into(),
    })
}

/// A plot of a kind that is not read: its axes, and how far they go.
fn frame(d: &mut Drawing, x: Option<&Axis>, y: Option<&Axis>) -> Option<String> {
    let mut parts = Vec::new();
    // Straight lines from a number to a word, some of them slanted, are those
    // of a graph: neither ticks nor a grid have them.
    let beside = |at: (f64, f64)| d.labels.iter().position(|l| l.bbox.dist(at) < 9.0);
    let ties = |axis: &Axis| {
        let tick = |i: usize| axis.ticks.iter().any(|t| t.1 == i);
        let tied = d.paths.iter().filter(|p| !p.closed && p.points.len() == 2);
        tied.filter_map(|p| Some((beside(p.points[0])?, beside(p.points[1])?, p)))
            .map(|(a, b, p)| ((a, b), p.bbox.w() > 1.0 && p.bbox.h() > 1.0))
            .filter(|&((a, b), _)| a != b && (tick(a) || tick(b)))
            .map(|(_, slanted)| slanted)
            .collect::<Vec<_>>()
    };
    let is_graph = |axis: &Axis| {
        let ties = ties(axis);
        ties.len() > 1 && ties.contains(&true)
    };
    if [x, y].into_iter().flatten().any(is_graph) {
        return None;
    }
    for (axis, other, name) in [(y, x, "Vertical axis"), (x, y, "Horizontal axis")] {
        let Some(axis) = axis else { continue };
        // Numbers in cells are not ticks, nor are ones without a stroke.
        let ruled = |i: usize| {
            let b = d.labels[i].bbox;
            d.home(&b).is_none_or(|h| d.paths[h].bbox.area() > 30.0 * b.area())
                && d.paths
                    .iter()
                    .any(|p| !p.closed && b.dist_path_within(&p.points, 14.0) < 14.0)
        };
        if !axis.ticks.iter().all(|t| ruled(t.1)) {
            continue;
        }
        for &(_, tick) in &axis.ticks {
            d.labels[tick].used = true;
        }
        let title = axis_title(d, axis, other, name.starts_with('H'));
        let mut ends = [axis.ticks[0], axis.ticks[axis.ticks.len() - 1]]
            .map(|(place, tick)| (axis.value(place), d.labels[tick].text.as_str()));
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        let range = format!("from {} to {}", ends[0].1, ends[1].1);
        parts.push(match title {
            Some(title) => {
                d.labels[title].used = true;
                format!("{name}: {}, {range}", d.labels[title].text)
            }
            None => format!("{name}: {range}"),
        });
    }
    (!parts.is_empty()).then(|| parts.join(". "))
}

/// The scale printed in a row (`flat`) or a column of numbers.
pub fn axis(d: &Drawing, flat: bool) -> Option<Axis> {
    axis_of(d, flat, 3)
}

/// The scale of at least so many numbers. Two are one only where each stands
/// at a tick.
fn axis_of(d: &Drawing, flat: bool, least: usize) -> Option<Axis> {
    let along =
        |i: usize| if flat { d.labels[i].bbox.center().0 } else { d.labels[i].mid.1 };
    // The stroke a number stands at says its place better than its digits.
    let stroke_at = |i: usize| -> Option<f64> {
        let (at, b) = (along(i), d.labels[i].bbox);
        d.paths
            .iter()
            .filter(|p| !p.closed && p.points.len() == 2 && p.visible())
            .filter(|p| {
                let o = p.bbox;
                if flat {
                    o.w() < 0.1 && o.y1 < b.center().1 && b.y0 - o.y1 < 12.0
                } else {
                    // On its left for the scale down the right side.
                    let (left, right) = (b.x0 - o.x1, o.x0 - b.x1);
                    let is_left = (-0.1..12.0).contains(&left);
                    o.h() < 0.1 && (is_left || o.x1 > b.center().0 && right < 12.0)
                }
            })
            .map(|p| if flat { p.bbox.x0 } else { p.bbox.y0 })
            .filter(|q| (q - at).abs() < 2.0)
            .min_by(|p, q| (p - at).abs().total_cmp(&(q - at).abs()))
    };
    // Numbers in a column share an edge or their middle.
    let across = |b: &B| {
        if flat { [b.y0, b.center().1, b.y1] } else { [b.x0, b.center().0, b.x1] }
    };
    let numbers: Vec<(usize, f64, B)> = d
        .labels
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.used)
        .filter_map(|(i, l)| {
            let value = times_pi(&l.text).or_else(|| number(&l.text))?;
            Some((i, value, l.bbox))
        })
        .collect();
    let mut best: Option<Axis> = None;
    // A number in line with one already tried gives the same row again: the
    // cells of a heat map are thousands.
    let mut tried = FxHashSet::default();
    for (_, _, seed) in &numbers {
        for k in 0..3 {
            if !tried.insert((k, across(seed)[k].to_bits())) {
                continue;
            }
            let mut row: Vec<(usize, f64, B)> = numbers
                .iter()
                .filter(|(_, _, b)| (across(b)[k] - across(seed)[k]).abs() < 1.0)
                .copied()
                .collect();
            row.sort_by(|a, b| along(a.0).total_cmp(&along(b.0)));
            // The zero of axes that cross can be set aside of its tick.
            let is_longer = |row: &[(usize, f64, B)]| {
                row.len() >= least
                    && best.as_ref().is_none_or(|b| b.ticks.len() < row.len())
            };
            if !is_longer(&row) {
                continue;
            }
            let mut found = scale(d, &row, along, stroke_at);
            if found.is_none() {
                row.retain(|r| r.1 != 0.0);
                found =
                    is_longer(&row).then(|| scale(d, &row, along, stroke_at)).flatten();
            }
            best = found.or(best);
        }
    }
    best
}

/// The strokes that fill an area: many of one color, alike and evenly apart.
/// They are no curves.
fn hatching(d: &mut Drawing) {
    // Of each slanted stroke, its angle and how far from the corner it is.
    let mut strokes: Vec<(Rgba, f64, f64, usize)> = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        let Some(color) = path.stroke else { continue };
        let is_slanted = path.bbox.w().min(path.bbox.h()) > 0.5;
        if path.used || path.closed || path.points.len() != 2 || !is_slanted {
            continue;
        }
        let (a, b) = (path.points[0], path.points[1]);
        let (a, b) = if a.0 < b.0 { (a, b) } else { (b, a) };
        let angle = libm::atan2(b.1 - a.1, b.0 - a.0);
        let far = a.1 * libm::cos(angle) - a.0 * libm::sin(angle);
        strokes.push((color, angle, far, i));
    }
    for at in 0..strokes.len() {
        let (color, angle, ..) = strokes[at];
        let mut row: Vec<(f64, usize)> = strokes
            .iter()
            .filter(|s| s.0 == color && (s.1 - angle).abs() < 0.01 && !d.paths[s.3].used)
            .map(|s| (s.2, s.3))
            .collect();
        row.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut gaps: Vec<f64> = row.windows(2).map(|w| w[1].0 - w[0].0).collect();
        if gaps.len() < HATCHES {
            continue;
        }
        gaps.sort_by(f64::total_cmp);
        let gap = gaps[gaps.len() / 2];
        let even = gaps.iter().filter(|g| (*g - gap).abs() < 0.1 * gap).count();
        if gap < 12.0 && 10 * even >= 8 * gaps.len() {
            for (_, i) in row {
                d.paths[i].used = true;
            }
        }
    }
}

/// Axes that cross at zero, with a number or two on each: the crossing is
/// one more place whose value is known.
fn crossed(d: &Drawing, x: &mut Option<Axis>, y: &mut Option<Axis>) {
    let longest = |flat: bool| {
        d.paths
            .iter()
            .filter(|p| !p.closed && p.visible() && p.points.len() == 2)
            .map(|p| p.bbox)
            .filter(|b| if flat { b.h() < 0.1 } else { b.w() < 0.1 })
            .filter(|b| b.diag() > 60.0)
            .max_by(|a, b| a.diag().total_cmp(&b.diag()))
    };
    let (Some(level), Some(upright)) = (longest(true), longest(false)) else { return };
    let origin = (upright.x0, level.y0);
    if level.dist(origin) > 1.0 || upright.dist(origin) > 1.0 {
        return;
    }
    let is_zero = |axis: &Axis, at: f64| {
        let (lo, hi) = axis.range();
        axis.value(at).abs() < 0.02 * (hi - lo)
    };
    let found = [
        x.is_none().then(|| from_origin(d, true, origin, level)),
        y.is_none().then(|| from_origin(d, false, origin, upright)),
    ];
    let [over, beside] = found.map(Option::flatten);
    let fits = x.as_ref().or(over.as_ref()).is_some_and(|x| is_zero(x, origin.0))
        && y.as_ref().or(beside.as_ref()).is_some_and(|y| is_zero(y, origin.1));
    if fits {
        *x = x.take().or(over);
        *y = y.take().or(beside);
    }
}

/// The scale of the axis through `origin` by the numbers at its ticks.
fn from_origin(d: &Drawing, flat: bool, origin: P, stroke: B) -> Option<Axis> {
    let along = |p: P| if flat { p.0 } else { -p.1 };
    let across = |p: P| if flat { p.1 } else { p.0 };
    let ticks: Vec<(f64, usize, f64)> = d
        .labels
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.used && l.bbox.dist(origin) > 3.0)
        .filter(|(_, l)| {
            let b = l.bbox;
            let (lo, hi) = if flat { (b.y0, b.y1) } else { (b.x0, b.x1) };
            (lo - across(origin)).abs().min((hi - across(origin)).abs()) < 12.0
        })
        .filter_map(|(i, l)| Some((i, number(&l.text).filter(|v| *v != 0.0)?)))
        .filter_map(|(i, value)| {
            let at =
                along(if flat { d.labels[i].bbox.center() } else { d.labels[i].mid });
            // The tick itself, a short stroke across the axis.
            d.paths
                .iter()
                .filter(|p| !p.closed && p.visible() && p.points.len() == 2)
                .map(|p| p.bbox)
                .filter(|b| {
                    let (wide, long) = if flat { (b.w(), b.h()) } else { (b.h(), b.w()) };
                    wide < 0.1
                        && (1.0..12.0).contains(&long)
                        && (across(b.center()) - across(origin)).abs() < 6.0
                })
                .map(|b| along(b.center()))
                .find(|place| (place - at).abs() < 2.0)
                .map(|place| (place, i, value))
        })
        .collect();
    let zero = along(origin);
    let unit = ticks.first().map(|(place, _, value)| (place - zero) / value)?;
    let is_even = ticks
        .iter()
        .all(|(place, _, value)| (zero + unit * value - place).abs() < 1.5);
    if unit < 5e-3 || !is_even {
        return None;
    }
    let sign = if flat { 1.0 } else { -1.0 };
    // As far as its stroke goes, beside its numbers.
    let boxes = ticks.iter().map(|tick| d.labels[tick.1].bbox);
    let mut bbox = boxes.reduce(|a, b| a.union(b))?;
    if flat {
        (bbox.x0, bbox.x1) = (stroke.x0.min(bbox.x0), stroke.x1.max(bbox.x1));
    } else {
        (bbox.y0, bbox.y1) = (stroke.y0.min(bbox.y0), stroke.y1.max(bbox.y1));
    }
    Some(Axis {
        a: sign / unit,
        b: -zero / unit,
        log: false,
        in_pi: false,
        names: Vec::new(),
        ticks: ticks.iter().map(|(place, i, _)| (sign * place, *i)).collect(),
        origin: Some(sign * zero),
        bbox,
    })
}

/// The scale a row of numbers makes, if their places follow their values.
fn scale(
    d: &Drawing,
    row: &[(usize, f64, B)],
    along: impl Fn(usize) -> f64,
    stroke_at: impl Fn(usize) -> Option<f64>,
) -> Option<Axis> {
    // Digits may sit a little off their stroke, all by as much.
    let mut places: Vec<f64> = row.iter().map(|r| along(r.0)).collect();
    let strokes: Vec<Option<f64>> = row.iter().map(|r| stroke_at(r.0)).collect();
    if row.len() < 3 && strokes.contains(&None) {
        return None;
    }
    let off: Vec<f64> = strokes
        .iter()
        .zip(&places)
        .filter_map(|(stroke, at)| Some((*stroke)? - at))
        .collect();
    if off.iter().all(|o| (o - off[0]).abs() < 0.5) && !off.is_empty() {
        let mean = off.iter().sum::<f64>() / off.len() as f64;
        for (place, stroke) in places.iter_mut().zip(strokes) {
            *place = stroke.unwrap_or(*place + mean);
        }
    }
    // Beside other numbers than zero, a multiple of π is a value too.
    let is_pi = |r: &(usize, f64, B)| d.labels[r.0].text.contains('π');
    let has_pi = row.iter().any(is_pi);
    let in_pi = has_pi && row.iter().all(|r| is_pi(r) || r.1 == 0.0);
    let values: Vec<f64> = row
        .iter()
        .map(|r| if is_pi(r) && !in_pi { r.1 * PI } else { r.1 })
        .collect();
    let logs: Vec<f64> = values.iter().map(|v| libm::log10(*v)).collect();
    let fit = line(&places, &values)
        .map(|f| (f, false))
        .or_else(|| line(&places, &logs).map(|f| (f, true)));
    let Some(((a, b), log)) = fit else { return None };
    let named = places.iter().zip(row).filter(|_| has_pi);
    Some(Axis {
        a,
        b,
        log,
        in_pi,
        names: named.map(|(p, r)| (*p, d.labels[r.0].text.clone())).collect(),
        ticks: places.iter().zip(row).map(|(p, r)| (*p, r.0)).collect(),
        origin: None,
        bbox: row.iter().skip(1).fold(row[0].2, |b, r| b.union(r.2)),
    })
}

/// The line through the points, if they are on one.
fn line(xs: &[f64], ys: &[f64]) -> Option<(f64, f64)> {
    if ys.iter().any(|y| !y.is_finite()) {
        return None;
    }
    let (x0, x1) = (xs[0], xs[xs.len() - 1]);
    let (y0, y1) = (ys[0], ys[ys.len() - 1]);
    if (x1 - x0).abs() < 1.0 || (y1 - y0).abs() < 1e-12 {
        return None;
    }
    let a = (y1 - y0) / (x1 - x0);
    let b = y0 - a * x0;
    // Labels are centered on their tick to within a fraction of a digit.
    let slack = (y1 - y0).abs() * (1.5 / (x1 - x0).abs()).max(0.01);
    xs.iter()
        .zip(ys)
        .all(|(x, y)| (a * x + b - y).abs() <= slack)
        .then_some((a, b))
}

/// The text that names an axis: beyond its ticks, centered on it, or at its
/// end where it crosses the other.
fn axis_title(
    d: &Drawing,
    axis: &Axis,
    other: Option<&Axis>,
    flat: bool,
) -> Option<usize> {
    let b = axis.bbox;
    if axis.origin.is_some() || other.is_some_and(|other| passes(axis, other, flat)) {
        let end = |l: &Label| {
            if flat {
                l.bbox.x0 > b.x1 - 6.0 && (l.bbox.center().1 - b.center().1).abs() < 15.0
            } else {
                l.bbox.y1 < b.y0 + 6.0 && (l.bbox.center().0 - b.center().0).abs() < 25.0
            }
        };
        let far = |l: &Label| if flat { l.bbox.x0 - b.x1 } else { b.y0 - l.bbox.y1 };
        return (0..d.labels.len())
            .filter(|&i| {
                let l = &d.labels[i];
                !l.used && end(l) && far(l) < 40.0 && number(&l.text).is_none()
            })
            .min_by(|&i, &j| far(&d.labels[i]).total_cmp(&far(&d.labels[j])));
    }
    d.labels
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            let c = l.bbox.center();
            if flat {
                l.bbox.y0 > b.y0 && l.bbox.y0 - b.y1 < 25.0 && c.0 > b.x0 && c.0 < b.x1
            } else {
                l.bbox.x1 < b.x1 && b.x0 - l.bbox.x1 < 45.0 && c.1 > b.y0 && c.1 < b.y1
            }
        })
        .filter(|(_, l)| !l.used && number(&l.text).is_none())
        .min_by(|(_, p), (_, q)| {
            p.bbox.dist(b.center()).total_cmp(&q.bbox.dist(b.center()))
        })
        .map(|(i, _)| i)
}

/// The text next to a small mark of `color`.
fn legend(d: &Drawing, color: Rgba) -> Option<usize> {
    let marks = d.paths.iter().filter(|p| {
        p.visible()
            && (p.fill == Some(color) || p.stroke == Some(color))
            && p.bbox.h() <= 15.0
            && p.bbox.w() <= 40.0
            // The tick of an axis.
            && !(p.points.len() == 2 && p.bbox.diag() < 6.0)
    });
    marks
        .filter_map(|mark| {
            d.labels
                .iter()
                .enumerate()
                .filter(|(_, l)| {
                    let gap = l.bbox.x0 - mark.bbox.x1;
                    let c = mark.bbox.center().1;
                    (number(&l.text).is_none() || is_year(&l.text))
                        && (-1.0..16.0).contains(&gap)
                        && c > l.bbox.y0 - 1.0
                        && c < l.bbox.y1 + 1.0
                })
                .map(|(i, l)| (i, l.bbox.x0 - mark.bbox.x1))
                .min_by(|a, b| a.1.total_cmp(&b.1))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// A hue a person would name a color by, for a series without a legend.
pub fn color_name([r, g, b, _]: Rgba) -> &'static str {
    let (r, g, b) = (r as f64, g as f64, b as f64);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    if max - min < 24.0 {
        return if max < 80.0 { "black" } else { "grey" };
    }
    let hue = if max == r {
        (60.0 * (g - b) / (max - min)).rem_euclid(360.0)
    } else if max == g {
        60.0 * (b - r) / (max - min) + 120.0
    } else {
        60.0 * (r - g) / (max - min) + 240.0
    };
    match hue {
        h if h < 18.0 => "red",
        h if h < 45.0 => "orange",
        h if h < 70.0 => "yellow",
        h if h < 165.0 => "green",
        h if h < 200.0 => "teal",
        h if h < 260.0 => "blue",
        h if h < 300.0 => "purple",
        h if h < 340.0 => "pink",
        _ => "red",
    }
}

/// Whether two colors are shades of one: a curve and the darker text that
/// names it. Black and grey are no one's.
fn akin(one: Rgba, other: Rgba) -> bool {
    let hue = |[r, g, b, _]: Rgba| {
        let (r, g, b) = (r as f64, g as f64, b as f64);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        // Two parts of the circle of hues, which has no ends.
        (max - min >= 40.0).then(|| {
            let (x, y) = (r - (g + b) / 2.0, (g - b) * 0.75f64.sqrt());
            let far = (x * x + y * y).sqrt();
            (x / far, y / far)
        })
    };
    match (hue(one), hue(other)) {
        // Less than 12° apart.
        (Some(a), Some(b)) => a.0 * b.0 + a.1 * b.1 > 0.978,
        _ => false,
    }
}

/// The second scale of a plot: the numbers down its right side, unless they
/// are those of the left side again.
fn right_axis(
    d: &mut Drawing,
    x: Option<&Axis>,
    y: &Axis,
    words: &[(f64, usize)],
) -> Option<Axis> {
    let last = words.iter().map(|word| word.0).max_by(f64::total_cmp);
    let side = x.map(|x| x.bbox.center().0.max(x.bbox.x1 - 10.0)).or(last)?;
    let given: Vec<bool> = d.labels.iter().map(|label| label.used).collect();
    for label in &mut d.labels {
        label.used |= label.bbox.x0 < side;
    }
    let found = axis(d, false);
    for (label, used) in d.labels.iter_mut().zip(given) {
        label.used = used;
    }
    let found = found?;
    let spans = found.bbox.h() > 0.5 * y.bbox.h();
    let middle = y.bbox.center().1;
    let ends = [y.bbox.y0, middle, y.bbox.y1];
    let is_same = ends.iter().all(|&at| found.read(at) == y.read(at));
    (spans && !is_same).then_some(found)
}

/// What is written along the second scale of a plot.
fn right_title(d: &Drawing, axis: &Axis) -> Option<usize> {
    let b = axis.bbox;
    let is_beside = |l: &Label| {
        let at = l.bbox.center().1;
        l.bbox.x0 > b.x0 && l.bbox.x0 - b.x1 < 45.0 && at > b.y0 && at < b.y1
    };
    (0..d.labels.len())
        .filter(|&i| {
            let l = &d.labels[i];
            number(&l.text).is_none() && l.bbox.h() > l.bbox.w() && is_beside(l)
        })
        .min_by(|&i, &j| {
            let far = |i: usize| d.labels[i].bbox.dist(b.center());
            far(i).total_cmp(&far(j))
        })
}

/// A series' name, by its legend or its color. The legend is used up.
fn series_name(d: &mut Drawing, color: Option<Rgba>) -> String {
    let Some(color) = color else { return String::new() };
    match legend(d, color) {
        Some(label) => {
            d.labels[label].used = true;
            d.labels[label].text.clone()
        }
        None => color_name(color).to_string(),
    }
}

/// One bar, its page box turned so that it stands on its base.
struct Bar {
    path: usize,
    /// Its extent along the row of bars.
    lo: f64,
    hi: f64,
    color: Option<Rgba>,
}

fn bars(
    d: &mut Drawing,
    x: Option<&Axis>,
    y: Option<&Axis>,
    body: &mut ChartBody,
) -> Option<String> {
    let upright = bar_row(d, true);
    let lying = bar_row(d, false);
    let (row, up) =
        if upright.len() >= lying.len() { (upright, true) } else { (lying, false) };
    if row.len() < 2 {
        return None;
    }
    let scale = if up { y } else { x };
    let extent = |b: &B| if up { (b.y0, b.y1) } else { (b.x0, b.x1) };

    // The number printed on each bar, inside it or at its end.
    let mut printed: Vec<Option<usize>> = Vec::with_capacity(row.len());
    for bar in &row {
        let b = d.paths[bar.path].bbox;
        let found = d
            .labels
            .iter()
            .enumerate()
            .filter(|(i, l)| {
                let c = l.bbox.center();
                let on =
                    if up { c.0 > b.x0 && c.0 < b.x1 } else { c.1 > b.y0 && c.1 < b.y1 };
                let (lo, hi) = extent(&b);
                let at = if up { c.1 } else { c.0 };
                let reach = if up { 1.4 * l.size } else { 0.6 * l.bbox.w() + l.size };
                let near = if up {
                    at > lo - reach && at < hi
                } else {
                    at < hi + reach && at > lo
                };
                on && near
                    && !l.used
                    && !printed.contains(&Some(*i))
                    && number(&l.text).is_some()
                    && !scale.is_some_and(|s| s.ticks.iter().any(|t| t.1 == *i))
            })
            .min_by(|(_, p), (_, q)| {
                p.bbox.dist(b.center()).total_cmp(&q.bbox.dist(b.center()))
            })
            .map(|(i, _)| i);
        printed.push(found);
    }
    // Without a scale, bars that do not all print a number are only shapes.
    if scale.is_none() && printed.iter().any(Option::is_none) {
        return None;
    }

    // The category each bar stands over: the closest text past the base.
    let whole = row
        .iter()
        .skip(1)
        .fold(d.paths[row[0].path].bbox, |b, bar| b.union(d.paths[bar.path].bbox));
    let base = if up { whole.y1 } else { whole.x0 };
    let taken: Vec<usize> = printed.iter().flatten().copied().collect();
    let other = if up { x } else { y };
    // Ticks name bars set right at them; between ticks, a bar is a range.
    let between = other.filter(|axis| {
        row.iter().any(|bar| {
            let mid = (bar.lo + bar.hi) / 2.0;
            axis.ticks.iter().all(|t| (t.0 - mid).abs() > 2.0)
        })
    });
    let mut names: Vec<(usize, f64)> = d
        .labels
        .iter()
        .enumerate()
        .filter(|(i, l)| {
            let past = if up { l.bbox.y0 - base } else { base - l.bbox.x1 };
            between.is_none()
                && !l.used
                && !taken.contains(i)
                && (-2.0..22.0).contains(&past)
        })
        .map(|(i, l)| {
            let c = l.bbox.center();
            (i, if up { c.0 } else { c.1 })
        })
        .collect();
    // One line of names: the closest to the base.
    if let Some(edge) = names
        .iter()
        .map(|(i, _)| if up { d.labels[*i].bbox.y0 } else { -d.labels[*i].bbox.x1 })
        .min_by(f64::total_cmp)
        && up
    {
        names.retain(|(i, _)| d.labels[*i].bbox.y0 - edge < d.labels[*i].size);
    }
    let category = |bar: &Bar| {
        let mid = (bar.lo + bar.hi) / 2.0;
        names
            .iter()
            .min_by(|a, b| (a.1 - mid).abs().total_cmp(&(b.1 - mid).abs()))
            .map(|(i, _)| *i)
    };

    type Values = (Option<Rgba>, Vec<String>, Vec<[String; 2]>);
    let mut series: Vec<Values> = Vec::new();
    let mut said = Vec::new();
    let touching = row.windows(2).all(|w| (w[1].lo - w[0].hi).abs() < 0.6);
    // Bars of a color of their own under one name each are one series.
    let single = {
        let cats: Vec<_> = row.iter().map(&category).collect();
        cats.iter()
            .enumerate()
            .all(|(i, c)| c.is_none() || !cats[..i].contains(c))
    };
    for (bar, printed) in row.iter().zip(&printed) {
        let b = d.paths[bar.path].bbox;
        let value = match printed {
            Some(label) => {
                said.push(*label);
                d.labels[*label].text.clone()
            }
            None => {
                let scale = scale?;
                let (lo, hi) = extent(&b);
                let long = (scale.value(lo) - scale.value(hi)).abs();
                let (min, max) = scale.range();
                format!("≈ {}", rounded(long, (max - min) / 200.0))
            }
        };
        let place = match category(bar) {
            Some(name) => {
                said.push(name);
                Some(d.labels[name].text.clone())
            }
            None => other.map(|axis| {
                if touching {
                    format!("{} to {}", axis.read(bar.lo), axis.read(bar.hi))
                } else {
                    axis.read((bar.lo + bar.hi) / 2.0)
                }
            }),
        };
        let text = place.as_ref().map_or_else(|| value.clone(), |at| equals(at, &value));
        let place = place.unwrap_or_default();
        let point = if up { [place, value] } else { [value, place] };
        let color =
            if single || (between.is_some() && touching) { None } else { bar.color };
        match series.iter_mut().find(|(c, ..)| *c == color) {
            Some((_, values, points)) => {
                values.push(text);
                points.push(point);
            }
            None => series.push((color, vec![text], vec![point])),
        }
        d.paths[bar.path].used = true;
    }
    for label in said {
        d.labels[label].used = true;
    }
    let one = series.len() == 1;
    let parts: Vec<String> = series
        .into_iter()
        .map(|(color, values, points)| {
            let color = color.or_else(|| {
                one.then(|| row[0].color)
                    .flatten()
                    .filter(|c| legend(d, *c).is_some())
            });
            let name = series_name(d, color);
            body.series(&name, "bar", points);
            if name.is_empty() {
                format!("Bars: {}", values.join("; "))
            } else {
                format!("Bars, {name}: {}", values.join("; "))
            }
        })
        .collect();
    Some(parts.join(". "))
}

/// The largest set of filled rectangles of one width that stand on one line,
/// piled ones included, left to right.
fn bar_row(d: &Drawing, up: bool) -> Vec<Bar> {
    let side = |b: &B| if up { (b.x0, b.x1) } else { (b.y0, b.y1) };
    let base = |b: &B| if up { b.y1 } else { b.x0 };
    let top = |b: &B| if up { b.y0 } else { b.x1 };
    let all: Vec<usize> = (0..d.paths.len())
        .filter(|&i| {
            let path = &d.paths[i];
            !path.used
                && path.is_bar()
                && d.labels
                    .iter()
                    .all(|l| !path.bbox.holds(&l.bbox, 0.0) || number(&l.text).is_some())
        })
        .collect();
    // The bars by where they stand, in squares wider than what counts as one
    // place: those of a heat map are thousands, and pile up on each other.
    let square = |place: f64, at: f64| (place.floor() as i64, at.floor() as i64);
    let mut standing: FxHashMap<(i64, i64), Vec<usize>> = FxHashMap::default();
    for &i in &all {
        let o = &d.paths[i].bbox;
        standing.entry(square(side(o).0, base(o))).or_default().push(i);
    }
    let mut best: Vec<usize> = Vec::new();
    // Two bars of one width on one line give the same row.
    let mut tried = FxHashSet::default();
    for &seed in &all {
        let b = d.paths[seed].bbox;
        let width = side(&b).1 - side(&b).0;
        if !tried.insert((width.to_bits(), base(&b).to_bits())) {
            continue;
        }
        let mut row: Vec<usize> = all
            .iter()
            .copied()
            .filter(|&i| {
                let o = &d.paths[i].bbox;
                (side(o).1 - side(o).0 - width).abs() < 0.6
                    && (base(o) - base(&b)).abs() < 0.6
            })
            .collect();
        // Bars piled on a bar of the row belong to it.
        let mut held: FxHashSet<usize> = row.iter().copied().collect();
        let mut i = 0;
        while i < row.len() {
            let below = d.paths[row[i]].bbox;
            let (x, y) = square(side(&below).0, top(&below));
            let mut piled: Vec<usize> = (-1..=1)
                .flat_map(|dx| (-1..=1).map(move |dy| (dx, dy)))
                .filter_map(|(dx, dy)| {
                    standing.get(&(x.saturating_add(dx), y.saturating_add(dy)))
                })
                .flatten()
                .copied()
                .filter(|&j| {
                    let o = &d.paths[j].bbox;
                    (side(o).0 - side(&below).0).abs() < 0.6
                        && (side(o).1 - side(&below).1).abs() < 0.6
                        && (base(o) - top(&below)).abs() < 0.9
                        && !held.contains(&j)
                })
                .collect();
            // In the order they are drawn.
            piled.sort_unstable();
            piled.dedup();
            held.extend(&piled);
            row.extend(piled);
            i += 1;
        }
        if row.len() > best.len() {
            best = row;
        }
    }
    let long = |i: usize| {
        let b = &d.paths[i].bbox;
        (base(b) - top(b)).abs()
    };
    // Boxes of one size are a row of boxes, not a chart.
    if best.iter().all(|&i| (long(i) - long(best[0])).abs() < 0.3) {
        return Vec::new();
    }
    let mut row: Vec<Bar> = best
        .into_iter()
        .map(|i| {
            let (lo, hi) = side(&d.paths[i].bbox);
            Bar { path: i, lo, hi, color: d.paths[i].color() }
        })
        .collect();
    row.sort_by(|a, b| a.lo.total_cmp(&b.lo));
    row
}

/// The center of a ring cut into `slices`, and how far its hole goes.
fn ring(d: &Drawing, slices: &[usize]) -> Option<(P, f64)> {
    let reach = |i: usize, c: P| {
        let far = d.paths[i].points.iter().map(|p| dist(*p, c));
        far.fold((f64::INFINITY, 0.0_f64), |(lo, hi), r| (lo.min(r), hi.max(r)))
    };
    // Where the points that follow each other on a rim are as far.
    let center = |w: &[P]| {
        let ((ax, ay), (bx, by), (cx, cy)) = (w[0], w[1], w[2]);
        let twice = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
        let [a, b, c] = [w[0], w[1], w[2]].map(|p| p.0 * p.0 + p.1 * p.1);
        let x = (a * (by - cy) + b * (cy - ay) + c * (ay - by)) / twice;
        let y = (a * (cx - bx) + b * (ax - cx) + c * (bx - ax)) / twice;
        (x.is_finite() && y.is_finite()).then_some((x, y))
    };
    let first = *slices.first()?;
    d.paths[first].points.windows(3).filter_map(center).find_map(|c| {
        let (lo, hi) = reach(first, c);
        let is_ring = lo > 0.2 * hi
            && slices.iter().all(|&i| {
                let (low, high) = reach(i, c);
                (low - lo).abs() < 0.03 * hi && (high - hi).abs() < 0.03 * hi
            });
        is_ring.then_some((c, lo))
    })
}

/// The points of some shapes, by the square of the page they are in: an
/// outline has thousands, and each is compared with those next to it alone.
struct Corners(FxHashMap<(i64, i64), Vec<Own>>);

/// The points of one shape, by its index, that are in one square.
type Own = (usize, Vec<P>);

impl Corners {
    /// How close two points are one corner.
    const CLOSE: f64 = 3.0;

    /// The side of a square: what is close is in the same or the next.
    fn square((x, y): P) -> (i64, i64) {
        let side = Self::CLOSE + 0.1;
        ((x / side).floor() as i64, (y / side).floor() as i64)
    }

    fn of(d: &Drawing, shapes: &[usize]) -> Self {
        let mut squares: FxHashMap<_, Vec<Own>> = FxHashMap::default();
        for &i in shapes {
            for &p in &d.paths[i].points {
                let square = squares.entry(Self::square(p)).or_default();
                match square.last_mut() {
                    Some((shape, points)) if *shape == i => points.push(p),
                    _ => square.push((i, vec![p])),
                }
            }
        }
        Self(squares)
    }

    /// The shapes with a point close to `c`, in the order they are drawn.
    fn around(&self, c: P) -> Vec<usize> {
        let (x, y) = Self::square(c);
        let mut found: Vec<usize> = Vec::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                let square = (x.saturating_add(dx), y.saturating_add(dy));
                for (i, points) in self.0.get(&square).into_iter().flatten() {
                    if !found.contains(i)
                        && points.iter().any(|p| dist(*p, c) < Self::CLOSE)
                    {
                        found.push(*i);
                    }
                }
            }
        }
        found.sort_unstable();
        found
    }
}

/// The slices of a pie: filled shapes around one point, by their area.
fn pie(d: &mut Drawing, body: &mut ChartBody) -> Option<String> {
    let filled: Vec<usize> = (0..d.paths.len())
        .filter(|&i| {
            let p = &d.paths[i];
            !p.used && p.closed && p.visible() && p.fill.is_some() && p.points.len() > 8
        })
        .collect();
    if filled.len() > SLICES {
        return None;
    }
    let mut slices: Vec<usize> = Vec::new();
    let mut hub = (0.0, 0.0);
    let corners = Corners::of(d, &filled);
    for &i in &filled {
        for &c in &d.paths[i].points {
            let around = corners.around(c);
            if around.len() > slices.len() {
                slices = around;
                hub = c;
            }
        }
    }
    let mut hole = 0.0;
    if filled.len() > 1
        && let Some((center, inside)) = ring(d, &filled)
    {
        (slices, hub, hole) = (filled, center, inside);
    }
    let radius =
        |i: usize| d.paths[i].points.iter().map(|p| dist(*p, hub)).fold(0.0, f64::max);
    if slices.len() < 2 {
        return None;
    }
    // One circle: every slice reaches the same distance.
    let r = radius(slices[0]);
    if slices.iter().any(|&i| (radius(i) - r).abs() > 0.07 * r) {
        return None;
    }
    let areas: Vec<f64> = slices.iter().map(|&i| area(&d.paths[i].points)).collect();
    let total: f64 = areas.iter().sum();
    if total < 0.85 * std::f64::consts::PI * (r * r - hole * hole) {
        return None;
    }
    // Slices of one color with fewer texts than slices are a mark filled in
    // several strokes.
    let fill = d.paths[slices[0]].fill;
    let near = |l: &&Label| !l.used && dist(l.bbox.center(), hub) < 1.6 * r;
    if slices.iter().all(|&i| d.paths[i].fill == fill)
        && d.labels.iter().filter(near).count() < slices.len()
    {
        return None;
    }
    let mut parts = Vec::new();
    let mut said = Vec::new();
    let mut named: Vec<String> = Vec::new();
    let mut points: Vec<[String; 2]> = Vec::new();
    // Next to a legend, a text around the pie is its title or a note.
    let has_legend = slices
        .iter()
        .all(|&i| d.paths[i].color().is_some_and(|color| legend(d, color).is_some()));
    for (&i, own) in slices.iter().zip(&areas) {
        let share = format!("≈ {:.0} %", 100.0 * own / total);
        // The middle of the slice's arc, as seen from the hub.
        let rim: Vec<P> = d.paths[i]
            .points
            .iter()
            .copied()
            .filter(|p| dist(*p, hub) > 0.9 * r)
            .collect();
        let mid = rim.get(rim.len() / 2).copied().unwrap_or(hub);
        let angle = |p: P| libm::atan2(p.1 - hub.1, p.0 - hub.0);
        let half = std::f64::consts::PI * own / total;
        let own_labels: Vec<usize> = d
            .labels
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                let is_note = has_legend && number(&l.text).is_none();
                if is_note || is_marked(&d.paths, l) {
                    return false;
                }
                let c = l.bbox.center();
                // What is written in the hole is of the whole.
                if dist(c, hub) < hole {
                    return false;
                }
                let mut turn = (angle(c) - angle(mid)).abs();
                if turn > std::f64::consts::PI {
                    turn = 2.0 * std::f64::consts::PI - turn;
                }
                !l.used && dist(c, hub) < 1.6 * r && turn < half
            })
            .map(|(l, _)| l)
            .collect();
        let mut texts: Vec<String> =
            own_labels.iter().map(|&l| d.labels[l].text.clone()).collect();
        said.extend(own_labels);
        if texts.iter().all(|t| number(t).is_some())
            && let Some(color) = d.paths[i].color()
        {
            let name = series_name(d, Some(color));
            texts.insert(0, name);
        }
        // The name, then the number printed for it; one that is already in
        // the name is not said twice.
        let (values, names): (Vec<String>, Vec<String>) =
            texts.into_iter().partition(|t| number(t).is_some());
        let name = names.join(" ");
        named.push(name.clone());
        let printed = values.join(" ");
        points.push([
            name.clone(),
            if printed.is_empty() { share.clone() } else { printed },
        ]);
        let text = match values.join(" ") {
            _ if name.contains('%') => name,
            value if value.is_empty() => format!("{name} {share}"),
            value => equals(&name, &value),
        };
        parts.push(text);
        d.paths[i].used = true;
    }
    for l in said {
        d.labels[l].used = true;
    }
    // A legend that repeats the names next to the slices.
    for label in &mut d.labels {
        label.used |= named.contains(&label.text);
    }
    body.series("", "pie", points);
    Some(format!("Shares: {}", parts.join("; ")))
}

/// The words under the plot, which stand for a horizontal axis.
fn names_across(d: &Drawing, x: Option<&Axis>, y: Option<&Axis>) -> Vec<(f64, usize)> {
    let (None, Some(y)) = (x, y) else { return Vec::new() };
    let low = y.bbox.y1 - 6.0;
    d.labels
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            !l.used && l.bbox.y0 > low && l.bbox.y0 < low + 25.0 && l.bbox.x0 > y.bbox.x1
        })
        .map(|(i, l)| (l.bbox.center().0, i))
        .collect()
}

/// What stands at `px` across: a value of the axis, or the nearest name.
fn across(d: &Drawing, x: Option<&Axis>, words: &[(f64, usize)], px: f64) -> String {
    match x {
        Some(axis) => axis.read(px),
        None => words
            .iter()
            .min_by(|a, b| (a.0 - px).abs().total_cmp(&(b.0 - px).abs()))
            .map(|(_, i)| d.labels[*i].text.clone())
            .unwrap_or_default(),
    }
}

/// Where the values are drawn. The first and the last tick are not the ends
/// of an axis: a value may lie almost one tick further.
fn plot_area(x: Option<&Axis>, y: &Axis) -> B {
    let step = |axis: &Axis| {
        let mut places: Vec<f64> = axis.places().collect();
        places.sort_by(f64::total_cmp);
        places.windows(2).map(|w| w[1] - w[0]).fold(8.0, f64::max)
    };
    let mut plot = B {
        x0: y.bbox.x1,
        y0: y.bbox.y0 - step(y),
        x1: f64::INFINITY,
        y1: x.map_or(y.bbox.y1 + 8.0, |x| x.bbox.y0),
    };
    // Axes that cross at zero have values on both sides.
    if let Some(x) = x {
        if passes(x, y, true) {
            plot.x0 = x.bbox.x0 - step(x);
        }
        if passes(y, x, false) {
            plot.y1 = y.bbox.y1 + step(y);
        }
    }
    plot
}

/// Whether an axis starts before the other it crosses: to its left for a
/// level one (`flat`), under it else.
fn passes(axis: &Axis, other: &Axis, flat: bool) -> bool {
    if flat {
        axis.bbox.x0 < other.bbox.x0 - 8.0
    } else {
        axis.bbox.y1 > other.bbox.y1 + 8.0
    }
}

/// Box plots: a box cut by its median, with a whisker on at least one side
/// (one that ends on the box has no length), and the values beyond them.
fn boxes(
    d: &mut Drawing,
    x: Option<&Axis>,
    y: Option<&Axis>,
    words: &[(f64, usize)],
) -> Option<String> {
    let y = y?;
    if x.is_none() && words.is_empty() {
        return None;
    }
    let plot = plot_area(x, y);
    let mut found: Vec<(f64, String)> = Vec::new();
    for i in 0..d.paths.len() {
        let b = d.paths[i].bbox;
        let is_box = d.paths[i].closed
            && d.paths[i].visible()
            && !d.paths[i].used
            && b.w() > 3.0
            && b.h() > 1.0
            && plot.holds(&b, 2.0);
        if !is_box {
            continue;
        }
        // The frame of the plot holds the boxes.
        let holds_box = d.paths.iter().any(|p| {
            p.closed
                && p.bbox.w() > 12.0
                && p.bbox.w() < 0.9 * b.w()
                && b.holds(&p.bbox, 0.0)
        });
        if holds_box {
            continue;
        }
        let strokes = |test: &dyn Fn(&B) -> bool| {
            d.paths.iter().position(|p| {
                !p.closed && !p.used && p.points.len() == 2 && test(&p.bbox)
            })
        };
        let upright = |l: &B| l.w() < 0.1 && (l.center().0 - b.center().0).abs() < 1.0;
        let over = strokes(&|l| upright(l) && l.h() > 0.5 && (l.y1 - b.y0).abs() < 1.0);
        let under = strokes(&|l| upright(l) && l.h() > 0.5 && (l.y0 - b.y1).abs() < 1.0);
        let median = strokes(&|l| {
            l.h() < 0.1
                && l.y0 > b.y0 - 0.1
                && l.y0 < b.y1 + 0.1
                && (l.w() - b.w()).abs() < 0.2 * b.w()
                && (l.center().0 - b.center().0).abs() < 1.0
        });
        let Some(median) = median else { continue };
        if over.is_none() && under.is_none() {
            continue;
        }
        let top = over.map_or(b.y0, |i| d.paths[i].bbox.y0);
        let bottom = under.map_or(b.y1, |i| d.paths[i].bbox.y1);
        let mut beyond: Vec<usize> = (0..d.paths.len())
            .filter(|&j| {
                let mark = &d.paths[j];
                let (cx, cy) = mark.bbox.center();
                mark.visible()
                    && !mark.used
                    && (0.8..12.0).contains(&mark.bbox.diag())
                    && (mark.bbox.w() - mark.bbox.h()).abs() < 1.5
                    && (cx - b.center().0).abs() < 1.0
                    && (cy < top - 1.0 || cy > bottom + 1.0)
                    && plot.holds(&mark.bbox, 2.0)
            })
            .collect();
        let [low, first, middle, third, high] =
            [bottom, b.y1, d.paths[median].bbox.y0, b.y0, top].map(|at| y.read(at));
        // A mark filled then outlined is there twice.
        beyond.sort_by(|&i, &j| {
            d.paths[i].bbox.center().1.total_cmp(&d.paths[j].bbox.center().1)
        });
        let all = beyond.clone();
        beyond.dedup_by(|i, j| {
            dist(d.paths[*i].bbox.center(), d.paths[*j].bbox.center()) < 0.3
        });
        let name = across(d, x, words, b.center().0);
        let mut said = format!(
            "{name}: median ≈ {middle}, quartiles ≈ {first} and {third}, \
             whiskers ≈ {low} to {high}"
        );
        if !beyond.is_empty() {
            let values: Vec<String> =
                beyond.iter().map(|&j| y.read(d.paths[j].bbox.center().1)).collect();
            said.push_str(&format!(", outliers ≈ {}", values.join(" and ")));
        }
        for used in [Some(i), over, under, Some(median)].into_iter().flatten() {
            d.paths[used].used = true;
        }
        for used in all {
            d.paths[used].used = true;
        }
        found.push((b.center().0, said));
    }
    if found.is_empty() {
        return None;
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    for &(_, word) in words {
        d.labels[word].used = true;
    }
    let said: Vec<String> = found.into_iter().map(|(_, said)| said).collect();
    Some(format!("Box plot: {}", said.join("; ")))
}

/// The lines set across a plot at one value, a threshold or a date, with their
/// name. The lines of its grid, its frame and its axes are none.
fn rules(d: &mut Drawing, x: &Axis, y: &Axis) -> Vec<String> {
    let mut said = Vec::new();
    for (axis, other, flat) in [(y, x, true), (x, y, false)] {
        let long = |b: &B| if flat { b.w() } else { b.h() };
        let thin = |b: &B| if flat { b.h() } else { b.w() };
        let place = |b: &B| if flat { b.center().1 } else { b.center().0 };
        let ends = |axis: &Axis| {
            let places = axis.places();
            let lo = places.clone().fold(f64::INFINITY, f64::min);
            (lo, places.fold(f64::NEG_INFINITY, f64::max))
        };
        let reach = ends(other);
        let across: Vec<usize> = (0..d.paths.len())
            .filter(|&i| {
                let (path, b) = (&d.paths[i], &d.paths[i].bbox);
                let (from, to) = if flat { (b.x0, b.x1) } else { (b.y0, b.y1) };
                path.points.len() == 2
                    && path.stroke.is_some()
                    && !path.used
                    && thin(b) < 0.1
                    && long(b) > 0.9 * (reach.1 - reach.0)
                    && from < reach.0 + 0.2 * (reach.1 - reach.0)
                    && to > reach.1 - 0.2 * (reach.1 - reach.0)
            })
            .collect();
        let places = across.iter().map(|&i| place(&d.paths[i].bbox));
        let lo = places.clone().fold(f64::INFINITY, f64::min);
        let hi = places.fold(f64::NEG_INFINITY, f64::max);
        let alike = |p: &Path, q: &Path| p.stroke == q.stroke && p.dashed == q.dashed;
        for &i in &across {
            let (path, at) = (&d.paths[i], place(&d.paths[i].bbox));
            // Three of a kind are a grid.
            let same = across.iter().filter(|&&j| {
                let inside = (lo + 1.0..hi - 1.0).contains(&place(&d.paths[j].bbox));
                alike(&d.paths[j], path) && (inside || path.dashed)
            });
            let ends = ends(axis);
            // The two sides of a frame are alike.
            let faces = |other: f64| {
                across.iter().any(|&j| {
                    j != i
                        && alike(&d.paths[j], path)
                        && (place(&d.paths[j].bbox) - other).abs() < 1.0
                })
            };
            let is_frame = !path.dashed
                && (at < lo + 1.0 && faces(hi) || at > hi - 1.0 && faces(lo));
            let is_axis = if flat {
                other.bbox.y0 > at - 2.0 && other.bbox.y0 - at < 12.0
            } else {
                other.bbox.x1 < at + 2.0 && at - other.bbox.x1 < 12.0
            };
            if same.count() > 2
                || is_frame
                || is_axis
                || at < ends.0 - 0.5 * (ends.1 - ends.0)
                || at > ends.1 + 0.5 * (ends.1 - ends.0)
            {
                continue;
            }
            let titles =
                [axis_title(d, x, Some(y), true), axis_title(d, y, Some(x), false)];
            let ticks = || x.ticks.iter().chain(&y.ticks);
            let line = d.paths[i].bbox;
            let name = (0..d.labels.len())
                .filter(|&l| {
                    let label = &d.labels[l];
                    let c = label.bbox.center();
                    let along = if flat { c.0 } else { c.1 };
                    !label.used
                        && !titles.contains(&Some(l))
                        && along > if flat { line.x0 } else { line.y0 } - 12.0
                        && label.bbox.dist_path_within(&d.paths[i].points, 8.0) < 8.0
                        && ticks().all(|tick| tick.1 != l)
                        && number(&label.text).is_none()
                        // It stands closer to no curve.
                        && d.paths.iter().enumerate().all(|(j, other)| {
                            j == i
                                || across.contains(&j)
                                || other.points.len() < 3
                                || label.bbox.dist_path(&other.points)
                                    > label.bbox.dist_path(&d.paths[i].points)
                        })
                })
                .min_by(|&a, &b| {
                    let far = |l: usize| d.labels[l].bbox.dist_path(&d.paths[i].points);
                    far(a).total_cmp(&far(b))
                });
            let on_tick = axis.places().any(|place| (place - at).abs() < 0.7);
            let color = path.stroke.map_or("", color_name);
            let stands_out = path.dashed || !matches!(color, "" | "black" | "grey");
            if name.is_none() && on_tick && !stands_out {
                continue;
            }
            let name = name.map(|l| {
                d.labels[l].used = true;
                format!(", {}", d.labels[l].text)
            });
            d.paths[i].used = true;
            let kind = if flat { "Horizontal" } else { "Vertical" };
            said.push(format!(
                "{kind} line{} at ≈ {}",
                name.unwrap_or_default(),
                axis.read(at)
            ));
        }
    }
    said
}

/// The curves and the clouds of points, on both axes.
fn series(
    d: &mut Drawing,
    x: Option<&Axis>,
    y: Option<&Axis>,
    words: &[(f64, usize)],
    body: &mut ChartBody,
    beside: &mut Vec<String>,
) -> Vec<String> {
    let Some(y) = y else { return Vec::new() };
    if x.is_none() && words.len() < 2 {
        return Vec::new();
    }
    let at = |d: &Drawing, px: f64| across(d, x, words, px);
    let plot = plot_area(x, y);

    let mut parts = arrows(d, x, y, words);
    beside.extend(parts.clone());
    let mut found: Vec<(Option<Rgba>, Vec<P>, bool)> = Vec::new();
    let mut colors: Vec<Rgba> = Vec::new();
    for color in d.paths.iter().filter_map(|path| path.stroke) {
        if !colors.contains(&color) {
            colors.push(color);
        }
    }
    // The color of an axis is not one of a curve.
    let is_ink = |color: Rgba| {
        d.paths.iter().any(|path| {
            path.stroke == Some(color)
                && path.bbox.w() < 0.1
                && path.bbox.h() > 0.8 * y.bbox.h()
        })
    };
    let named: Vec<Rgba> = colors
        .into_iter()
        .filter(|color| !is_ink(*color) && legend(d, *color).is_some())
        .collect();
    for path in &mut d.paths {
        if path.used || path.closed || !plot.holds(&path.bbox, 2.0) || !path.visible() {
            continue;
        }
        let bends = path.points.len() > 2
            && path.bbox.h() > 0.5
            && path.bbox.w() > 0.15 * (y.bbox.h())
            && path.points.windows(2).all(|w| w[1].0 >= w[0].0 - 0.5)
            && !is_frame(&path.points);
        // A straight curve is slanted: an axis, a grid line are not.
        let slants =
            path.points.len() == 2 && path.bbox.h() > 1.0 && path.bbox.w() > 12.0;
        // A level one is a curve where a legend names it.
        let is_level = path.points.len() >= 2
            && path.bbox.h() <= 1.0
            && path.bbox.w() > 0.5 * x.map_or(f64::INFINITY, |x| x.bbox.w())
            && path.stroke.is_some_and(|color| named.contains(&color));
        if bends || slants || is_level {
            let mut points = path.points.clone();
            points.sort_by(|a, b| a.0.total_cmp(&b.0));
            found.push((path.stroke, points, true));
            path.used = true;
        }
    }
    join_pieces(&mut found);
    // The marks of one color and one size are a cloud of points.
    type Marks = (Option<Rgba>, B, Vec<P>, Vec<usize>);
    let mut marks: Vec<Marks> = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        let b = path.bbox;
        // A tick of an axis, or the mark of a legend.
        let tick = path.points.len() == 2 && b.w().min(b.h()) < 0.1;
        if tick {
            continue;
        }
        if path.used || !path.visible() || b.diag() > 12.0 || b.diag() < 0.8 {
            continue;
        }
        if !plot.holds(&b, 2.0) || (b.w() - b.h()).abs() > 1.5 {
            continue;
        }
        let entry = d.labels.iter().any(|l| {
            let y = b.center().1;
            (-1.0..30.0).contains(&(l.bbox.x0 - b.x1))
                && y > l.bbox.y0
                && y < l.bbox.y1
                && (number(&l.text).is_none() || is_year(&l.text))
                && !words.iter().any(|(_, w)| std::ptr::eq(&d.labels[*w], l))
        });
        let c = b.center();
        let on_curve =
            found.iter().any(|(_, line, _)| super::geom::dist_path(c, line) < 1.5);
        if entry && !on_curve {
            continue;
        }
        match marks.iter_mut().find(|(color, o, ..)| {
            *color == path.color()
                && (o.w() - b.w()).abs() < 0.3
                && (o.h() - b.h()).abs() < 0.3
        }) {
            Some((_, _, points, own)) => {
                points.push(c);
                own.push(i);
            }
            None => marks.push((path.color(), b, vec![c], vec![i])),
        }
    }
    for (color, _, mut points, own) in marks {
        // One or two are points of the plot where they have a name.
        let is_named = |p: &P| point_name(d, *p, x, y).is_some();
        // The head of an axis is no point either.
        let ends_axis = |b: &B| {
            d.paths.iter().any(|p| {
                let (w, h) = (p.bbox.w(), p.bbox.h());
                p.points.len() == 2
                    && w.min(h) < 0.1
                    && w.max(h) > 50.0
                    && p.points.iter().any(|end| b.dist(*end) < 1.0)
            })
        };
        let is_round = |i: &usize| {
            let path = &d.paths[*i];
            path.closed && path.points.len() > 7 && !ends_axis(&path.bbox)
        };
        let all_named = points.iter().all(is_named);
        if points.len() < 3 && !(all_named && own.iter().all(is_round)) {
            continue;
        }
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        points.dedup_by(|a, b| dist(*a, *b) < 0.3);
        for i in own {
            d.paths[i].used = true;
        }
        // The marks of a curve are its points, and more exact than it.
        let curve = found.iter_mut().find(|(_, line, is_line)| {
            *is_line && points.iter().all(|p| super::geom::dist_path(*p, line) < 1.5)
        });
        match curve {
            Some((_, line, _)) if !all_named => {
                // A curve can go on past its marks, to what is foreseen.
                let ends = [line[0], line[line.len() - 1]];
                let (first, last) = (points[0].0, points[points.len() - 1].0);
                if ends[0].0 < first - 3.0 && line.len() <= MANY {
                    points.insert(0, ends[0]);
                }
                if ends[1].0 > last + 3.0 && line.len() <= MANY {
                    points.push(ends[1]);
                }
                *line = points;
            }
            _ => found.push((color, points, false)),
        }
    }

    let right = right_axis(d, x, y, words);
    let right_name = right.as_ref().and_then(|axis| right_title(d, axis));
    let on_right = |d: &Drawing, color: Option<Rgba>, name: &str| {
        let axis = right.as_ref()?;
        let title = right_name.map(|title| &d.labels[title]);
        let of = |axis: &Axis, title: Option<&Label>| {
            let ticks = axis.ticks.iter().map(|tick| &d.labels[tick.1]);
            let mut texts = ticks.chain(title);
            texts.any(|l| l.color.zip(color).is_some_and(|(a, b)| akin(a, b)))
        };
        let is_named = |title: Option<&Label>| {
            title.is_some_and(|title| !name.is_empty() && title.text.contains(name))
        };
        let own = axis_title(d, y, x, false).map(|title| &d.labels[title]);
        let rights = of(axis, title) || is_named(title);
        let lefts = of(y, own) || is_named(own);
        (rights != lefts).then_some(rights)
    };
    let many = found.len();
    let lines: Vec<Vec<P>> =
        found.iter().filter(|one| one.2).map(|one| one.1.clone()).collect();
    let clouds: Vec<P> = found
        .iter()
        .filter(|one| !one.2)
        .flat_map(|one| one.1.clone())
        .collect();
    let marked = |i: usize| {
        let near = |p: &P| d.labels[i].bbox.dist(*p) < 9.0;
        found.iter().any(|one| {
            !one.2 && one.1.iter().any(near) || one.2 && note_at(d, i, &one.1).is_some()
        })
    };
    // A text that names an axis or a point names no curve.
    let taken: Vec<usize> = x
        .and_then(|axis| axis_title(d, axis, Some(y), true))
        .into_iter()
        .chain(axis_title(d, y, x, false))
        .chain(right_name)
        .chain((0..d.labels.len()).filter(|&i| marked(i)))
        .collect();
    for (color, points, is_line) in found {
        let all_named = !is_line
            && points.len() <= MANY
            && points.iter().all(|p| point_name(d, *p, x, y).is_some());
        let in_legend = color.and_then(|c| legend(d, c)).is_some();
        let labelled = if is_line && !in_legend {
            line_name(d, &points, color, &lines, &taken, x, y)
        } else {
            None
        };
        let name = match labelled {
            _ if all_named => String::new(),
            Some(label) => {
                d.labels[label].used = true;
                format!(", {}", d.labels[label].text)
            }
            None if many == 1 && !in_legend => String::new(),
            None => format!(", {}", series_name(d, color)),
        };
        let kind = if is_line { "Curve" } else { "Points" };
        let title = name.trim_start_matches(", ").to_string();
        // The scale it is read on, and what is said where that is not told.
        let side = on_right(d, color, &title);
        let (y, name) = match &right {
            Some(axis) if side == Some(true) => (axis, format!("{name} (second axis)")),
            Some(_) if side.is_none() => {
                (y, format!("{name} (read on the left axis, one of two)"))
            }
            _ => (y, name),
        };
        let mut picked: Vec<P> = points.clone();
        picked.dedup_by(|a, b| dist(*a, *b) < 0.3);
        if picked.len() > MANY {
            if !is_line {
                let ys: Vec<f64> = picked.iter().map(|p| p.1).collect();
                let lo = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let hi = ys.iter().copied().fold(f64::INFINITY, f64::min);
                parts.push(format!(
                    "{kind}{name}: {} points, from {} to {} across, from ≈ {} to ≈ {} up",
                    picked.len(),
                    at(d, picked[0].0),
                    at(d, picked[picked.len() - 1].0),
                    y.read(lo),
                    y.read(hi),
                ));
                beside.extend(parts.last().cloned());
                continue;
            }
            picked = sampled(&points, x, words);
        }
        let points: Vec<[String; 2]> =
            picked.iter().map(|p| [at(d, p.0), y.read(p.1)]).collect();
        let mut values: Vec<String> =
            points.iter().map(|[at, value]| format!("{at} ≈ {value}")).collect();
        if is_line && picked.len() == points.len() {
            for label in 0..d.labels.len() {
                let is_tick = |axis: &Axis| axis.ticks.iter().any(|tick| tick.1 == label);
                if d.labels[label].used || x.is_some_and(is_tick) || is_tick(y) {
                    continue;
                }
                // The name of a point set on the curve is that point's.
                let is_point = |p: &P| d.labels[label].bbox.dist(*p) < 9.0;
                if clouds.iter().any(is_point) {
                    continue;
                }
                if let Some(i) = note_at(d, label, &picked) {
                    d.labels[label].used = true;
                    values[i] = format!("{} ({})", values[i], d.labels[label].text);
                }
            }
        }
        if !is_line {
            let mut named = Vec::new();
            for (i, p) in picked.iter().enumerate() {
                if let Some(label) = point_name(d, *p, x, y) {
                    d.labels[label].used = true;
                    let [at, value] = &points[i];
                    values[i] = format!("{} ≈ ({at}, {value})", d.labels[label].text);
                    named.push(values[i].clone());
                }
            }
            if !named.is_empty() {
                beside.push(named.join("; "));
            }
        }
        parts.push(format!("{kind}{name}: {}", values.join("; ")));
        if right.is_some() && side != Some(false) {
            beside.extend(parts.last().cloned());
        } else {
            body.series(&title, if is_line { "line" } else { "scatter" }, points);
        }
    }
    if let Some(axis) = right
        && !parts.is_empty()
    {
        for tick in &axis.ticks {
            d.labels[tick.1].used = true;
        }
        if let Some(title) = right_name {
            d.labels[title].used = true;
            let said = format!("Second vertical axis: {}", d.labels[title].text);
            beside.push(said.clone());
            parts.insert(0, said);
        }
    }
    if !parts.is_empty() {
        for &(_, i) in words {
            d.labels[i].used = true;
        }
    }
    parts
}

/// The point of a curve drawn through a few that a label is about: it stands
/// right over a peak or right under a hollow.
fn note_at(d: &Drawing, label: usize, points: &[P]) -> Option<usize> {
    let label = &d.labels[label];
    if points.len() > MANY {
        return None;
    }
    let found = (1..points.len().saturating_sub(1)).find(|&i| {
        let (before, p, after) = (points[i - 1], points[i], points[i + 1]);
        let over = before.1 > p.1 && after.1 > p.1 && label.bbox.y1 <= p.1;
        let under = before.1 < p.1 && after.1 < p.1 && label.bbox.y0 >= p.1;
        (over || under)
            && (label.bbox.center().0 - p.0).abs() < 3.0
            && label.bbox.dist(p) < 15.0
    });
    found.filter(|_| number(&label.text).is_none())
}

/// The name written along a curve, closer to it than to any other.
fn line_name(
    d: &Drawing,
    line: &[P],
    color: Option<Rgba>,
    lines: &[Vec<P>],
    taken: &[usize],
    x: Option<&Axis>,
    y: &Axis,
) -> Option<usize> {
    let ticks = || x.into_iter().chain([y]).flat_map(|axis| &axis.ticks);
    let is_name = |i: &usize| {
        let (i, l) = (*i, &d.labels[*i]);
        !l.used
            && l.text.chars().count() <= 24
            && !taken.contains(&i)
            && ticks().all(|tick| tick.1 != i)
            && number(&l.text).is_none()
    };
    // The one text in the color of the curve, and not too far from it.
    if let Some(color) = color {
        let is_own = |i: &usize| {
            let label = &d.labels[*i];
            label.color.is_some_and(|own| akin(own, color))
                && label.bbox.dist_path_within(line, 40.0) < 40.0
                && is_name(i)
        };
        let mut own = (0..d.labels.len()).filter(is_own);
        if let (Some(i), None) = (own.next(), own.next()) {
            return Some(i);
        }
    }
    (0..d.labels.len())
        .map(|i| (i, d.labels[i].bbox.dist_path_within(line, 8.0)))
        .filter(|&(i, far)| {
            let label = &d.labels[i].bbox;
            far < 8.0
                && is_name(&i)
                && lines
                    .iter()
                    .filter(|other| other.as_slice() != line)
                    .all(|other| label.dist_path_within(other, far + 1.5) > far + 1.5)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The name set next to a point, such as the "A" of a figure in geometry.
fn point_name(d: &Drawing, p: P, x: Option<&Axis>, y: &Axis) -> Option<usize> {
    let ticks = || x.into_iter().chain([y]).flat_map(|axis| &axis.ticks);
    (0..d.labels.len())
        .map(|i| (i, d.labels[i].bbox.dist(p)))
        .filter(|&(i, far)| {
            let l = &d.labels[i];
            far < 9.0
                && !l.used
                && l.text.chars().count() <= 24
                // The equation of a curve is its name.
                && !l.text.contains('=')
                && number(&l.text).is_none()
                && ticks().all(|tick| tick.1 != i)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Join the pieces of a curve that was drawn in several: one starts where
/// another of its color ends.
fn join_pieces(found: &mut Vec<(Option<Rgba>, Vec<P>, bool)>) {
    let mut i = 0;
    while i < found.len() {
        let end = found[i].1[found[i].1.len() - 1];
        let mut next = (0..found.len()).filter(|&j| {
            j != i && found[j].0 == found[i].0 && dist(found[j].1[0], end) < 0.5
        });
        match (next.next(), next.next()) {
            (Some(j), None) => {
                let (_, points, _) = found.remove(j);
                let i_now = if j < i { i - 1 } else { i };
                found[i_now].1.extend(points);
                i = i_now;
            }
            _ => i += 1,
        }
    }
}

/// Whether a line is the corner of two axes drawn at once.
fn is_frame(points: &[P]) -> bool {
    let straight =
        |w: &[P]| (w[0].0 - w[1].0).abs() < 0.1 || (w[0].1 - w[1].1).abs() < 0.1;
    // A step up or down goes along first.
    let along = points.len() == 4 && (points[0].1 - points[1].1).abs() < 0.1;
    points.len() <= 4 && !along && points.windows(2).all(straight)
}

/// A field of arrows: where each starts and where it points.
fn arrows(
    d: &mut Drawing,
    x: Option<&Axis>,
    y: &Axis,
    words: &[(f64, usize)],
) -> Vec<String> {
    let plot = plot_area(x, y);
    let mut found: Vec<(P, P, usize)> = Vec::new();
    for i in 0..d.paths.len() {
        let path = &d.paths[i];
        // A tick can be next to the head of an arrow.
        let tick = path.bbox.w().min(path.bbox.h()) < 0.1 && path.bbox.diag() < 4.0;
        let lone = path.points.len() == 2 && !path.closed && !path.used && !tick;
        if !lone || !path.visible() || !plot.holds(&path.bbox, 2.0) {
            continue;
        }
        // An axis, not an arrow on the plot.
        let of_axis = |axis: Option<&Axis>, flat: bool| {
            axis.is_some_and(|axis| {
                let (b, all) = (path.bbox, axis.bbox);
                if flat {
                    b.h() < 0.1 && b.w() > 0.8 * all.w()
                } else {
                    b.w() < 0.1 && b.h() > 0.8 * all.h()
                }
            })
        };
        if of_axis(x, true) || of_axis(Some(y), false) {
            continue;
        }
        let (a, b) = (path.points[0], path.points[1]);
        match (ends_in_head(d, i, 0), ends_in_head(d, i, 1)) {
            (false, true) => found.push((a, b, i)),
            (true, false) => found.push((b, a, i)),
            _ => {}
        }
    }
    if found.len() < FIELD {
        return Vec::new();
    }
    for (start, end, i) in &mut found {
        d.paths[*i].used = true;
        // The head goes on past the stroke, up to its tip.
        let mut tip = *end;
        for path in &mut d.paths {
            let head = path.bbox.diag() < 12.0
                && path.points.iter().any(|p| dist(*p, *end) < 0.5);
            if head && !path.used {
                path.used = true;
                let far = path
                    .points
                    .iter()
                    .max_by(|a, b| dist(**a, *start).total_cmp(&dist(**b, *start)));
                tip = far.copied().unwrap_or(tip);
            }
        }
        *end = tip;
    }
    if found.len() > 2 * MANY {
        return vec![format!("Field of {} arrows", found.len())];
    }
    found.sort_by(|a, b| a.0.0.total_cmp(&b.0.0).then(b.0.1.total_cmp(&a.0.1)));
    let at = |p: P| format!("({}, {})", across(d, x, words, p.0), y.read(p.1));
    let said: Vec<String> = found
        .iter()
        .map(|&(a, b, _)| format!("{} → {}", at(a), at(b)))
        .collect();
    vec![format!("Arrows: {}", said.join("; "))]
}

/// A long curve at its ends, at the ticks and at its highest and lowest.
fn sampled(points: &[P], x: Option<&Axis>, words: &[(f64, usize)]) -> Vec<P> {
    let ticks: Vec<f64> = match x.map(|axis| (axis, axis.origin)) {
        // With a number or two on the axis, at each step of as much.
        Some((axis, Some(origin))) => {
            let step = axis.ticks.iter().map(|t| (t.0 - origin).abs());
            let step = step.fold(f64::INFINITY, f64::min).max(8.0);
            let reach = (points[0].0 - origin, points[points.len() - 1].0 - origin);
            let (from, to) = ((reach.0 / step).ceil(), (reach.1 / step).floor());
            (from as i64..=to as i64).map(|k| origin + k as f64 * step).collect()
        }
        // Zero is often left without its number where the axes cross.
        Some((axis, None)) => {
            let zero = (!axis.log).then(|| -axis.b / axis.a);
            let (first, last) = (axis.bbox.x0, axis.bbox.x1);
            let zero = zero.filter(|at| (first..last).contains(at));
            axis.ticks.iter().map(|t| t.0).chain(zero).collect()
        }
        None => words.iter().map(|w| w.0).collect(),
    };
    let (first, last) = (points[0], points[points.len() - 1]);
    let mut picked = vec![first, last];
    for tick in ticks {
        if tick <= first.0 || tick >= last.0 {
            continue;
        }
        if let Some(w) = points.windows(2).find(|w| w[0].0 <= tick && tick <= w[1].0) {
            let t = (tick - w[0].0) / (w[1].0 - w[0].0).max(1e-9);
            picked.push((tick, w[0].1 + t * (w[1].1 - w[0].1)));
        }
    }
    let ends = [
        points.iter().copied().min_by(|a, b| a.1.total_cmp(&b.1)),
        points.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1)),
    ];
    for end in ends.into_iter().flatten() {
        // At a tick to the eye, it is said there.
        if !picked.iter().any(|p| dist(*p, end) < 3.0) {
            picked.push(end);
        }
    }
    picked.sort_by(|a, b| a.0.total_cmp(&b.0));
    picked.dedup_by(|a, b| (a.0 - b.0).abs() < 2.0);
    picked
}
