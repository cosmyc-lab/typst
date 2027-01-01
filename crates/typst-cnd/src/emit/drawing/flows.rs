//! Bands that run from one bar to another: how a quantity is shared out, as
//! in a Sankey diagram.

use super::chart::number;
use super::collect::{Drawing, Path};
use super::geom::B;

/// How far an end of a band may be from its bar.
const TOUCH: f64 = 1.5;
/// How far from its bar a name may be set.
const NEAR: f64 = 25.0;

/// A band: its path, and the bar and the thickness at each end.
struct Band {
    path: usize,
    from: usize,
    to: usize,
    start: f64,
    end: f64,
}

pub fn read(d: &mut Drawing) -> Option<String> {
    let (bands, down) = [false, true]
        .into_iter()
        .map(|down| (bands(d, down), down))
        .find(|(bands, _)| {
            // Boxes side by side are a grid; a band of a drawing bends.
            bands.len() >= 2 && bands.iter().any(|band| !d.paths[band.path].is_bar())
        })?;
    let mut bars: Vec<usize> = Vec::new();
    for bar in bands.iter().flat_map(|band| [band.from, band.to]) {
        if !bars.contains(&bar) {
            bars.push(bar);
        }
    }
    let mut texts: Vec<Vec<usize>> = vec![Vec::new(); bars.len()];
    for (l, label) in d.labels.iter().enumerate().filter(|(_, label)| !label.used) {
        let far = |bar: usize| apart(&d.paths[bar].bbox, &label.bbox);
        let near = (0..bars.len()).min_by(|&a, &b| far(bars[a]).total_cmp(&far(bars[b])));
        if let Some(near) = near.filter(|&near| far(bars[near]) < NEAR) {
            texts[near].push(l);
        }
    }
    let names: Vec<(String, Option<f64>)> = texts
        .iter()
        .map(|held| {
            let held: Vec<&str> =
                held.iter().map(|&l| d.labels[l].text.as_str()).collect();
            total(&held.join(" "))
        })
        .collect();
    if names.iter().any(|(name, _)| name.is_empty()) {
        return None;
    }
    let thick = |bar: usize| {
        let b = d.paths[bar].bbox;
        if down { b.w() } else { b.h() }
    };
    // What a side of a bar gives or takes is all of it, but for the bar's own
    // border; when much is left, the bar is the measure.
    let whole = |bar: usize, bands: f64| {
        if bands > 0.9 * thick(bar) { bands } else { thick(bar) }
    };
    let out = |bar: usize| {
        whole(bar, bands.iter().filter(|b| b.from == bar).map(|b| b.start).sum())
    };
    let into = |bar: usize| {
        whole(bar, bands.iter().filter(|b| b.to == bar).map(|b| b.end).sum())
    };
    let place = |bar: usize| bars.iter().position(|other| *other == bar).unwrap_or(0);
    let mut parts = Vec::new();
    for band in &bands {
        let (from, to) = (&names[place(band.from)], &names[place(band.to)]);
        // A band is as thick as what it carries.
        let carried = (from.1.map(|all| all * band.start / out(band.from)))
            .or_else(|| to.1.map(|all| all * band.end / into(band.to)))
            .map(|n| format!(" (≈ {})", rounded(n)))
            .unwrap_or_default();
        parts.push(format!("{} → {}{carried}", from.0, to.0));
    }
    let totals: Vec<String> = names
        .iter()
        .filter_map(|(name, all)| Some(format!("{name}: {}", rounded((*all)?))))
        .collect();
    let mut text = format!("Flows: {}", parts.join("; "));
    if !totals.is_empty() {
        text.push_str(&format!(". In all, {}", totals.join("; ")));
    }
    for l in texts.into_iter().flatten() {
        d.labels[l].used = true;
    }
    for i in bands.iter().map(|band| band.path).chain(bars) {
        d.paths[i].used = true;
    }
    Some(text)
}

/// The bands that leave a bar on its right for one further right, or below
/// it when they go `down`.
fn bands(d: &Drawing, down: bool) -> Vec<Band> {
    let filled = |path: &Path| path.closed && path.fill.is_some() && !path.used;
    // A bar's thickness is what it stands for: it is thin the other way.
    let bars: Vec<(usize, B)> = (d.paths.iter().enumerate())
        .filter(|(_, path)| filled(path) && path.is_bar())
        .map(|(i, path)| (i, turned(&path.bbox, down)))
        .collect();
    let mut found = Vec::new();
    for (i, path) in d.paths.iter().enumerate().filter(|(_, path)| filled(path)) {
        let b = turned(&path.bbox, down);
        let side = |x: f64| {
            let at = path.points.iter().map(|p| if down { (p.1, p.0) } else { *p });
            let on: Vec<f64> =
                at.filter(|p| (p.0 - x).abs() < 0.3).map(|p| p.1).collect();
            let low = on.iter().copied().fold(f64::INFINITY, f64::min);
            let high = on.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            (high - low > 0.3).then_some((low, high))
        };
        let (Some(start), Some(end)) = (side(b.x0), side(b.x1)) else { continue };
        let meets = |edge: fn(&B) -> f64, x: f64, (low, high): (f64, f64)| {
            bars.iter()
                .find(|(j, bar)| {
                    *j != i
                        && bar.w() < b.w()
                        && (edge(bar) - x).abs() < TOUCH
                        && bar.y0 < low + TOUCH
                        && bar.y1 > high - TOUCH
                })
                .map(|(j, _)| *j)
        };
        if let Some(from) = meets(|bar| bar.x1, b.x0, start)
            && let Some(to) = meets(|bar| bar.x0, b.x1, end)
        {
            let (start, end) = (start.1 - start.0, end.1 - end.0);
            found.push(Band { path: i, from, to, start, end });
        }
    }
    found
}

/// The box with its sides swapped, when `down`.
fn turned(b: &B, down: bool) -> B {
    if down { B { x0: b.y0, y0: b.x0, x1: b.y1, y1: b.x1 } } else { *b }
}

/// How far two boxes are from each other.
fn apart(a: &B, b: &B) -> f64 {
    let (x, y) = ((-a.overlap_x(b)).max(0.0), (-a.overlap_y(b)).max(0.0));
    libm::hypot(x, y)
}

/// A name and the quantity set after it.
fn total(text: &str) -> (String, Option<f64>) {
    match text.rsplit_once(' ') {
        Some((name, last)) if number(last).is_some() => {
            (name.trim_end_matches(':').into(), number(last))
        }
        _ => (text.into(), None),
    }
}

/// `n` to three digits, as the page cannot say more.
fn rounded(n: f64) -> String {
    if n == 0.0 {
        return "0".into();
    }
    let unit = libm::pow(10.0, libm::floor(libm::log10(n.abs())) - 2.0);
    let n = (n / unit).round() * unit;
    let text = format!("{n:.4}");
    text.trim_end_matches('0').trim_end_matches('.').into()
}
