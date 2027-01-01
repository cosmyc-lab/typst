//! A chart, told from the data its package was given.
//!
//! The values are those of the source, not those of the page: `=` stands
//! before one that is said in full, `≈` before one that was rounded. A long
//! series is said at some of its points, its highest and lowest ones among
//! them, after how many it has.

use typst_library::foundations::{Datetime, Dict, Repr, StyleChain, StyledElem, Value};
use typst_library::text::TextElem;
use typst_library::visualize::Paint;

use super::chart::color_name;
use super::declared::{dict, is_true, said_as, said_in, text, word};
use super::structure::{DECLARED, Told};
use crate::model::ChartBody;

/// The most points of a series that are said one by one.
const MANY: usize = 24;

/// The most points of a series a node holds one by one.
const POINTS: usize = 500;

/// The most values of a grid that are all said.
const CELLS: usize = 64;

/// The chart `said` holds, in words.
pub fn read(said: &Dict) -> Told {
    let axis = |name: &str| said.get(name).ok().and_then(dict).map(Axis::new);
    let (x, y) = (axis("x").unwrap_or_default(), axis("y").unwrap_or_default());
    let series = array(said, "series");
    let series = named_at_ends(series.iter().filter_map(dict).cloned().collect());
    let series: Vec<&Dict> = series.iter().collect();
    if said.get("scale").is_ok_and(is_true) {
        let axis = if y.lim.is_some() { &y } else { &x };
        let name =
            if axis.name.is_empty() { String::new() } else { format!(", {}", axis.name) };
        return format!("Color scale{name}{}", axis.range()).into();
    }
    let mut parts = Vec::new();
    let mut body = ChartBody::from_origin(DECLARED);
    let title = said_in(said, "title");
    if !title.is_empty() {
        body.title(&title);
        parts.push(title);
    }
    for (at, axis) in [&x, &y].into_iter().enumerate() {
        body.name(at, &axis.name);
        body.axes[at].scale = match axis.is_time {
            true => Some("time".into()),
            false => axis.scale.clone(),
        };
    }
    let mut beside = Vec::new();
    for (axis, name) in [(&y, "Vertical"), (&x, "Horizontal")] {
        let range = if series.is_empty() { axis.range() } else { String::new() };
        let scale = axis.scale.as_ref();
        let scale = scale.map(|name| format!(" ({name} scale)")).unwrap_or_default();
        if !axis.name.is_empty() || !range.is_empty() || !scale.is_empty() {
            let said = format!("{}{range}{scale}", axis.name);
            parts.push(format!("{name} axis: {}", said.trim_start_matches([',', ' '])));
        }
    }
    for other in array(said, "axes").iter().filter_map(dict) {
        let name = text(other);
        if !name.is_empty() {
            let way = if word(other, "kind").as_deref() == Some("x") {
                "horizontal"
            } else {
                "vertical"
            };
            parts.push(format!("Second {way} axis: {name}"));
            beside.extend(parts.last().cloned());
        }
    }
    let one = One {
        x,
        y,
        kinds: series.iter().filter_map(|one| word(one, "kind")).collect(),
        tops: series.iter().filter_map(|one| tops(one)).flatten().collect(),
    };
    for series in series {
        let Some(said) = one.read(series) else { continue };
        match one.values(series) {
            Some((name, kind, points)) => body.series(&name, kind, points),
            None => beside.push(said.clone()),
        }
        for said in one.names_passed(series) {
            if !beside.contains(&said) {
                beside.push(said);
            }
        }
        parts.push(said);
    }
    let text = if parts.is_empty() { "Empty chart".into() } else { parts.join(". ") };
    match body.done() {
        Some(body) => Told { text, body: Some(body), beside },
        None => text.into(),
    }
}

/// How close to a name a point of a curve is at it, as a part of the way to
/// the next name.
const ON_NAME: f64 = 0.02;

#[derive(Default)]
struct Axis {
    name: String,
    /// Its scale, unless it is an even one.
    scale: Option<String>,
    /// Whether its values are dates.
    is_time: bool,
    lim: Option<(Value, Value)>,
    /// The names written under some of its values.
    ticks: Vec<(f64, String)>,
}

impl Axis {
    fn new(said: &Dict) -> Self {
        let lim = array(said, "lim");
        let lim = match lim.as_slice() {
            [low, high] if is_place(low) && is_place(high) => {
                Some((low.clone(), high.clone()))
            }
            _ => None,
        };
        let ticks = array(said, "ticks");
        let ticks = ticks.iter().filter_map(|tick| {
            let Value::Array(tick) = tick else { return None };
            let [at, name] = tick.as_slice() else { return None };
            let name = said_as(name).split_whitespace().collect::<Vec<_>>().join(" ");
            (!name.is_empty()).then_some((float(at)?, name))
        });
        let scale = word(said, "scale")
            .filter(|scale| !matches!(scale.as_str(), "linear" | "datetime"));
        let is_time = word(said, "scale").as_deref() == Some("datetime");
        Self {
            name: text(said),
            scale: scale.map(|scale| scale.replace("symlog", "symmetric log")),
            is_time,
            lim,
            ticks: ticks.collect(),
        }
    }

    fn range(&self) -> String {
        let Some((low, high)) = &self.lim else { return String::new() };
        format!(", from {} to {}", plain(low), plain(high))
    }

    /// The name written nearest to `value`, where the ticks have names.
    fn named(&self, value: &Value) -> Option<String> {
        self.name_by(float(value)?, 0.5)
    }

    /// Whether each of `places` is at a name of its own.
    fn names_all(&self, places: &[Value]) -> bool {
        let mut names: Vec<_> = places
            .iter()
            .map(|place| self.name_by(float(place)?, ON_NAME))
            .collect();
        let count = names.len();
        names.sort();
        names.dedup();
        names.len() == count && names.iter().all(Option::is_some)
    }

    /// The name written at `at`, no further than a part of the way to the
    /// next one.
    fn name_by(&self, at: f64, part: f64) -> Option<String> {
        let mut places: Vec<f64> = self.ticks.iter().map(|tick| tick.0).collect();
        places.sort_by(f64::total_cmp);
        let step = places.windows(2).map(|w| w[1] - w[0]).fold(f64::INFINITY, f64::min);
        let near = part * if step.is_finite() { step } else { 1.0 };
        let far = |tick: &(f64, String)| (tick.0 - at).abs();
        let tick = self.ticks.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
        (far(tick) < near - 1e-9).then(|| tick.1.clone())
    }
}

/// The reader of one series, with its axes and the kinds of all the series.
struct One {
    x: Axis,
    y: Axis,
    kinds: Vec<String>,
    /// Where the bars of all the series end: the place of each, and its value.
    tops: Vec<(f64, f64)>,
}

/// The place and the end of each bar of a series.
fn tops(said: &Dict) -> Option<Vec<(f64, f64)>> {
    let kind = word(said, "kind")?;
    let (at, up) = match kind.as_str() {
        "bar" => ("x", "y"),
        "hbar" => ("y", "x"),
        _ => return None,
    };
    let (at, up) = (array(said, at), array(said, up));
    let tops = at.iter().zip(&up);
    Some(tops.filter_map(|(at, up)| Some((float(at)?, float(up)?))).collect())
}

/// What the bars of a histogram stand on: they touch, and it is their sides
/// that are at round numbers.
fn ranges(at: &[Value], said: &Dict) -> Option<Vec<String>> {
    let widths = array_or_one(said, "width");
    let wide = float(widths.first()?)?;
    if widths.iter().any(|other| float(other) != Some(wide)) {
        return None;
    }
    let at: Vec<f64> = at.iter().map(float).collect::<Option<_>>()?;
    let touch = |w: &[f64]| (w[1] - w[0] - wide).abs() < 1e-6 * wide;
    let long = |value: f64| digits(value, wide).0.len();
    let is_rounder =
        |&x: &f64| long(x - wide / 2.0) < long(x) && long(x + wide / 2.0) < long(x);
    let sides = |&x: &f64| {
        let [low, high] = [x - wide / 2.0, x + wide / 2.0].map(|x| digits(x, wide).0);
        format!("{low}–{high}")
    };
    (at.len() > 2 && at.windows(2).all(touch) && at.iter().all(is_rounder))
        .then(|| at.iter().map(sides).collect())
}

/// The color a note is written in, as `#rrggbb`.
fn ink(body: &Value) -> Option<String> {
    let Value::Content(body) = body else { return None };
    let styled = body.to_packed::<StyledElem>()?;
    let styles = StyleChain::new(&styled.styles);
    match styles.get_ref(TextElem::fill) {
        Paint::Solid(color) => Some(color.to_hex().into()),
        _ => None,
    }
}

/// The series, with the names written where their curves end, for a chart
/// that has these in place of a legend: as many notes past the end of the
/// curves as there are curves, each closest to one of its own.
fn named_at_ends(mut series: Vec<Dict>) -> Vec<Dict> {
    let kind = |one: &Dict| word(one, "kind").unwrap_or_default();
    let curves: Vec<(usize, f64, f64)> = series
        .iter()
        .enumerate()
        .filter(|(_, one)| kind(one) == "plot" && text(one).is_empty())
        .filter_map(|(i, one)| {
            let (x, y) = (array(one, "x"), array(one, "y"));
            Some((i, float(x.last()?)?, float(y.last()?)?))
        })
        .collect();
    let notes: Vec<(usize, f64, f64, Value)> = series
        .iter()
        .enumerate()
        .filter(|(_, one)| kind(one) == "place")
        .filter_map(|(i, one)| {
            let given = array(one, "given");
            let [x, y, body] = given.as_slice() else { return None };
            let is_name = said_as(body).chars().any(char::is_alphabetic);
            is_name.then(|| Some((i, float(x)?, float(y)?, body.clone())))?
        })
        .collect();
    // A note in the color of one curve alone, for each of the curves.
    let own = |curve: &(usize, f64, f64)| {
        let color = word(&series[curve.0], "color")?;
        let is_same = |i: usize| word(&series[i], "color").as_deref() == Some(&color);
        let mut same = notes.iter().filter(|note| ink(&note.3).as_ref() == Some(&color));
        let note = same.next()?;
        let is_only = same.next().is_none()
            && curves.iter().filter(|other| is_same(other.0)).count() == 1;
        is_only.then(|| (curve.0, note.0, note.3.clone()))
    };
    let own: Option<Vec<_>> = curves.iter().map(own).collect();
    if let Some(own) = own.filter(|own| own.len() > 1) {
        for (curve, _, name) in &own {
            series[*curve].insert("text".into(), name.clone());
        }
        let is_said = |i: usize| own.iter().any(|(_, note, _)| *note == i);
        let kept = series.into_iter().enumerate().filter(|(i, _)| !is_said(*i));
        return kept.map(|(_, one)| one).collect();
    }
    let end = curves.iter().map(|curve| curve.1).fold(f64::NEG_INFINITY, f64::max);
    if curves.len() < 2
        || curves.len() != notes.len()
        || notes.iter().any(|note| note.1 < end)
    {
        return series;
    }
    // From the lowest to the highest, on both sides.
    let (mut curves, mut notes) = (curves, notes);
    curves.sort_by(|a, b| a.2.total_cmp(&b.2));
    notes.sort_by(|a, b| a.2.total_cmp(&b.2));
    let is_own = |i: usize| {
        let far = |j: usize| (curves[j].2 - notes[i].2).abs();
        (0..curves.len()).all(|j| far(i) <= far(j))
    };
    if !(0..curves.len()).all(is_own) {
        return series;
    }
    for (curve, note) in curves.iter().zip(&notes) {
        series[curve.0].insert("text".into(), note.3.clone());
    }
    let is_said = |i: usize| notes.iter().any(|note| note.0 == i);
    let kept = series.into_iter().enumerate().filter(|(i, _)| !is_said(*i));
    kept.map(|(_, one)| one).collect()
}

impl One {
    /// Whether a bar at `place` ends at `value`.
    fn ends_at(&self, place: f64, value: f64) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs());
        self.tops.iter().any(|&(at, top)| near(at, place) && near(top, value))
    }

    /// The name, the kind and the points of a series that holds one value at
    /// each place and nothing more.
    fn values(&self, said: &Dict) -> Option<(String, &'static str, Vec<[String; 2]>)> {
        let kind = match word(said, "kind")?.as_str() {
            "plot" if said.get("points").is_ok_and(is_true) => "scatter",
            "plot" => "line",
            "scatter" => "scatter",
            "bar" | "hbar" => "bar",
            "stem" | "hstem" => "stem",
            _ => return None,
        };
        let more = ["xerr", "yerr", "on"].iter().any(|field| {
            said.get(field).is_ok_and(|given| !matches!(given, Value::None))
        });
        let sized = ["by-size", "by-color"].iter().any(|by| !array(said, by).is_empty());
        let stands =
            array_or_one(said, "base").iter().any(|base| float(base) != Some(0.0));
        let (x, y) = (array(said, "x"), array(said, "y"));
        if more || sized || (kind == "bar" && stands) || y.len() > POINTS {
            return None;
        }
        let is_line = kind == "line";
        let (across, up) = (self.x.names_all(&x), self.y.names_all(&y));
        let one = |axis: &Axis, by_name: bool, of: &[Value], i: usize| {
            let value = of.get(i)?;
            if let Value::Datetime(date) = value {
                return Some(moment(date));
            }
            // Between two names of its axis, a curve goes on.
            if is_line && let Some(at) = float(value) {
                let name = by_name.then(|| axis.name_by(at, ON_NAME)).flatten();
                return name.or_else(|| Some(Spread::of(of.iter()).round(at).0));
            }
            axis.named(value)
                .or_else(|| said_value(axis, value, &Spread::of(of.iter())).map(|s| s.1))
        };
        let points = (0..x.len().min(y.len())).filter_map(|i| {
            Some([one(&self.x, across, &x, i)?, one(&self.y, up, &y, i)?])
        });
        Some((text(said), kind, points.collect()))
    }

    /// The names of an axis a curve goes past without stopping at each: its
    /// points are numbers, so the names are said beside, with their places.
    fn names_passed(&self, said: &Dict) -> Vec<String> {
        let is_curve = word(said, "kind").as_deref() == Some("plot")
            && !said.get("points").is_ok_and(is_true);
        if !is_curve {
            return vec![];
        }
        let axes = [
            (&self.x, "x", "On the horizontal axis"),
            (&self.y, "y", "On the vertical axis"),
        ];
        let passed =
            axes.iter().filter(|(axis, of, _)| !axis.names_all(&array(said, of)));
        let told = passed.filter_map(|(axis, _, on)| {
            // A name that is the number of its own place says nothing more.
            let is_place = |at: f64, name: &str| {
                let plain = name.replace([',', ' '], "").replace('−', "-");
                plain.parse::<f64>().is_ok_and(|said| (said - at).abs() < 1e-9)
            };
            let names = axis.ticks.iter().filter(|(at, name)| !is_place(*at, name));
            let names =
                names.map(|(at, name)| format!("{} = {name}", digits(*at, 0.0).0));
            let names = names.collect::<Vec<_>>().join("; ");
            (!names.is_empty()).then(|| format!("{on}: {names}"))
        });
        told.collect()
    }

    fn read(&self, said: &Dict) -> Option<String> {
        let kind = word(said, "kind")?;
        let across = matches!(kind.as_str(), "hbar" | "hstem" | "hboxplot" | "hviolin");
        let (keys, values) = if across { (&self.y, &self.x) } else { (&self.x, &self.y) };
        let name = |what: &str| {
            let label = text(said);
            let same = self.kinds.iter().filter(|other| **other == kind).count();
            let color =
                word(said, "color").filter(|_| same > 1).and_then(|hex| hue(&hex));
            let on = said.get("on").ok().and_then(dict).map(text).unwrap_or_default();
            let on = if on.is_empty() { on } else { format!(" (axis: {on})") };
            match color {
                _ if !label.is_empty() => format!("{what}, {label}{on}"),
                Some(color) => format!("{what}, {color}{on}"),
                None => format!("{what}{on}"),
            }
        };
        match kind.as_str() {
            "plot" | "scatter" => {
                let loose = said.get("points").is_ok_and(is_true);
                self.points(said, &name(if loose { "Points" } else { "Curve" }), !loose)
            }
            "bar" | "hbar" | "stem" | "hstem" => {
                let what = if kind.ends_with("bar") { "Bars" } else { "Stems" };
                let (x, y) = (array(said, "x"), array(said, "y"));
                let (at, up) = if across { (y, x) } else { (x, y) };
                let base = array_or_one(said, "base");
                let spread = Spread::of(up.iter());
                let ranges = ranges(&at, said);
                let one = |i: usize| {
                    let value = said_value(values, up.get(i)?, &spread)?;
                    let at_place = float(at.get(i)?);
                    let range = ranges.as_ref().map(|ranges| ranges[i].clone());
                    let at = range
                        .or_else(|| keys.named(at.get(i)?))
                        .unwrap_or_else(|| plain_at(&at, i));
                    let base = base
                        .get(i)
                        .or(base.first())
                        .filter(|base| float(base) != Some(0.0));
                    let under = base.and_then(float).zip(at_place);
                    let height = under
                        .filter(|&(base, place)| self.ends_at(place, base))
                        .and_then(|(base, _)| Some(float(up.get(i)?)? - base));
                    Some(match (base, height) {
                        // A bar on top of another is as long as its value.
                        (Some(base), Some(height)) => {
                            let (height, is_full) = spread.round(height);
                            let sign = if is_full { "=" } else { "≈" };
                            let base = plain(base);
                            format!("{at} {sign} {height} (from {base} to {})", value.1)
                        }
                        (Some(base), None) => {
                            format!("{at} from {} to {}", plain(base), value.1)
                        }
                        (None, _) => format!("{at} {value}", value = value.0),
                    })
                };
                list(&name(what), &up, one, true)
            }
            "fill-between" => {
                let (x, low, high) =
                    (array(said, "x"), array(said, "y"), array(said, "y2"));
                let spread = Spread::of(low.iter().chain(high.iter()));
                let what = if high.is_empty() { "Area" } else { "Band" };
                let one = |i: usize| {
                    let at = keys.named(x.get(i)?).unwrap_or_else(|| plain_at(&x, i));
                    let low = said_value(values, low.get(i)?, &spread)?;
                    Some(match high.get(i) {
                        Some(high) => format!(
                            "{at} from {} to {}",
                            low.1,
                            said_value(values, high, &spread)?.1
                        ),
                        None => format!("{at} {}", low.0),
                    })
                };
                list(&name(what), &low, one, true)
            }
            "boxplot" | "hboxplot" => self.boxes(said, &name("Box plot"), keys, false),
            "violin" | "hviolin" => self.boxes(said, &name("Violin plot"), keys, true),
            "colormesh" => self.grid(said, &name("Color map")),
            "contour" => {
                let levels = array(said, "levels");
                let levels: Vec<String> = levels.iter().map(plain).collect();
                let what = name("Contour lines");
                self.grid(said, &format!("{what} at {}", levels.join(", ")))
            }
            "quiver" => self.field(said, &name("Arrows")),
            "hlines" | "vlines" => {
                let (axis, what) = if kind == "hlines" {
                    (&self.y, "Horizontal line")
                } else {
                    (&self.x, "Vertical line")
                };
                let at = array(said, "x");
                let at: Vec<String> = at
                    .iter()
                    .map(|at| axis.named(at).unwrap_or_else(|| plain(at)))
                    .collect();
                let end = |field: &str| said.get(field).ok().filter(|end| is_place(end));
                let from = end("min").map(|end| format!(", from {}", plain(end)));
                let to = end("max").map(|end| format!(", up to {}", plain(end)));
                let [from, to] = [from, to].map(Option::unwrap_or_default);
                Some(format!("{} at {}{from}{to}", name(what), at.join(", ")))
            }
            _ => self.shape(said, &kind, &name),
        }
    }

    /// A curve or a cloud of points.
    fn points(&self, said: &Dict, name: &str, is_curve: bool) -> Option<String> {
        let (x, y) = (array(said, "x"), array(said, "y"));
        let spread = Spread::of(y.iter());
        let errors = |field: &str| {
            let given = said.get(field).ok().and_then(dict);
            given.map(|given| (array(given, "m"), array(given, "p")))
        };
        let (across, up) = (errors("xerr"), errors("yerr"));
        let margin = |errors: &Option<(Vec<Value>, Vec<Value>)>, i: usize| {
            let (low, high) = errors.as_ref()?;
            let (low, high) = (plain(low.get(i)?), plain(high.get(i)?));
            Some(if low == high {
                format!(" ± {low}")
            } else {
                format!(" (−{low}, +{high})")
            })
        };
        let sizes = ["size", "color"].map(|by| (by, array(said, &format!("by-{by}"))));
        let one = |i: usize| {
            // Between two names of its axis, a curve goes on.
            let part = if is_curve { 0.02 } else { 0.5 };
            let at = float(x.get(i)?)
                .and_then(|at| self.x.name_by(at, part))
                .unwrap_or_else(|| plain_at(&x, i));
            let value = said_value(&self.y, y.get(i)?, &spread)?;
            let mut said = format!(
                "{at}{} {}{}",
                margin(&across, i).unwrap_or_default(),
                value.0,
                margin(&up, i).unwrap_or_default()
            );
            for (by, sizes) in &sizes {
                if let Some(size) = sizes.get(i) {
                    said.push_str(&format!(" ({by} {})", plain(size)));
                }
            }
            Some(said)
        };
        if !is_curve && y.len() > MANY {
            let ends = |of: &[Value]| {
                let spread = Spread::of(of.iter());
                let round = |value: f64| spread.round(value).0;
                Some(format!("from {} to {}", round(spread.low?), round(spread.high?)))
            };
            let (across, up) = (ends(&x)?, ends(&y)?);
            return Some(format!("{name}: {} points, {across} across, {up} up", y.len()));
        }
        if is_curve
            && y.len() > MANY
            && across.is_none()
            && up.is_none()
            && sizes.iter().all(|(_, sizes)| sizes.is_empty())
            && let Some(said) = self.along(&x, &y, &spread)
        {
            return Some(format!("{name}: {} values, at some places {said}", y.len()));
        }
        list(name, &y, one, is_curve)
    }

    /// A curve of many points, at the places its axis names or else the round
    /// ones a reader looks for, and where it turns. Between two points it is the line drawn there.
    fn along(&self, x: &[Value], y: &[Value], spread: &Spread) -> Option<String> {
        if !self.y.ticks.is_empty() {
            return None;
        }
        let mut x: Vec<f64> = x.iter().map(float).collect::<Option<_>>()?;
        let mut y: Vec<f64> = y.iter().map(float).collect::<Option<_>>()?;
        if x.first() > x.last() {
            x.reverse();
            y.reverse();
        }
        let is_whole = x.iter().chain(&y).all(|value| value.is_finite());
        if !is_whole || x.len() != y.len() || x.windows(2).any(|w| w[0] >= w[1]) {
            return None;
        }
        let (low, high) = (*x.first()?, *x.last()?);
        let is_log = self.x.scale.as_deref() == Some("log") && low > 0.0;
        let mut places = round_places(low, high, is_log);
        if !self.x.ticks.is_empty() {
            let ticks = self.x.ticks.iter().map(|tick| tick.0);
            places = ticks.filter(|at| (low..=high).contains(at)).collect();
        }
        let turns = turns(&y);
        // A place next to a turn says the same thing twice.
        let near = |a: f64, b: f64| {
            if is_log {
                libm::log(a / b).abs() < 0.05
            } else {
                (a - b).abs() < (high - low) / 100.0
            }
        };
        let kept: Vec<f64> = turns.iter().map(|&i| x[i]).chain([low, high]).collect();
        if self.x.ticks.is_empty() {
            places.retain(|&place| !kept.iter().any(|&other| near(place, other)));
            places.extend(kept);
        } else {
            let far = |&other: &f64| !places.iter().any(|&place| near(place, other));
            let kept: Vec<f64> = kept.into_iter().filter(far).collect();
            places.extend(kept);
        }
        places.sort_by(f64::total_cmp);
        places.dedup();
        let said = places.into_iter().map(|place| {
            let after = x.partition_point(|&other| other < place);
            let (value, is_given) = if after < x.len() && x[after] == place {
                (y[after], true)
            } else {
                let after = after.clamp(1, x.len() - 1);
                let part = (place - x[after - 1]) / (x[after] - x[after - 1]);
                (y[after - 1] + part * (y[after] - y[after - 1]), false)
            };
            let (value, is_full) = spread.round(value);
            let sign = if is_full && is_given { "=" } else { "≈" };
            let name = self.x.name_by(place, 0.02);
            let at = name.unwrap_or_else(|| digits(place, high - low).0);
            format!("{at} {sign} {value}")
        });
        Some(said.collect::<Vec<_>>().join("; "))
    }

    /// Box plots or violins: what sums up each set of values.
    fn boxes(
        &self,
        said: &Dict,
        name: &str,
        keys: &Axis,
        violin: bool,
    ) -> Option<String> {
        let at = array_or_one(said, "x");
        let boxes = array(said, "boxes");
        let one = |(i, set): (usize, &Dict)| {
            let value = |field: &str| set.get(field).ok().and_then(float);
            let known = ["whisker-low", "whisker-high", "min", "max"];
            let known: Vec<Value> =
                known.iter().filter_map(|f| set.get(f).ok().cloned()).collect();
            let spread = Spread::of(known.iter());
            let round = |field: &str| value(field).map(|value| spread.round(value).0);
            let place = at.get(i).cloned().unwrap_or(Value::Int(i as i64 + 1));
            let place = keys.named(&place).unwrap_or_else(|| plain(&place));
            let mut parts = vec![
                format!("median ≈ {}", round("median")?),
                format!("quartiles ≈ {} and {}", round("q1")?, round("q3")?),
            ];
            if violin {
                parts.push(format!("from ≈ {} to {}", round("min")?, round("max")?));
            } else {
                let (low, high) = (round("whisker-low")?, round("whisker-high")?);
                parts.push(format!("whiskers ≈ {low} to {high}"));
                let beyond = array(set, "outliers");
                let beyond: Vec<String> = beyond.iter().map(plain).collect();
                if beyond.len() > MANY {
                    parts.push(format!("{} outliers", beyond.len()));
                } else if !beyond.is_empty() {
                    parts.push(format!("outliers ≈ {}", beyond.join(" and ")));
                }
            }
            Some(format!("{place}: {}", parts.join(", ")))
        };
        let sets = boxes.iter().filter_map(dict).enumerate();
        let sets: Vec<String> = sets.filter_map(one).collect();
        (!sets.is_empty()).then(|| format!("{name}: {}", sets.join("; ")))
    }

    /// A value for each place of a grid.
    fn grid(&self, said: &Dict, name: &str) -> Option<String> {
        let (x, y, rows) = (array(said, "x"), array(said, "y"), array(said, "z"));
        let rows: Vec<Vec<Value>> = rows.iter().filter_map(row).collect();
        let Some(columns) = rows.first().map(Vec::len) else {
            return Some(format!("{name}: an image"));
        };
        let spread = Spread::of(rows.iter().flat_map(|row| row.iter()));
        let here = |i: usize, j: usize| {
            let x = self.x.named(x.get(i)?).unwrap_or_else(|| plain_at(&x, i));
            let y = self.y.named(y.get(j)?).unwrap_or_else(|| plain_at(&y, j));
            Some(format!("({x}, {y})"))
        };
        let end = |value: Option<f64>| {
            let value = value?;
            let is_it = |other: &Value| float(other) == Some(value);
            let (j, i) = rows
                .iter()
                .enumerate()
                .find_map(|(j, row)| Some((j, row.iter().position(is_it)?)))?;
            Some(format!("{} at {}", spread.round(value).0, here(i, j)?))
        };
        let range = match (end(spread.low), end(spread.high)) {
            (Some(low), Some(high)) => format!(", from {low} to {high}"),
            _ => String::new(),
        };
        let all = columns * rows.len();
        let some = |count: usize| {
            let most = if all <= CELLS { count } else { 6 };
            picks(count, most, &[])
        };
        let (across, up) = (some(columns), some(rows.len()));
        let head: Vec<String> = across
            .iter()
            .filter_map(|&i| self.x.named(x.get(i)?).or_else(|| Some(plain_at(&x, i))))
            .collect();
        let lines: Vec<String> = up
            .iter()
            .filter_map(|&j| {
                let place = self.y.named(y.get(j)?).unwrap_or_else(|| plain_at(&y, j));
                let values: Vec<String> = across
                    .iter()
                    .filter_map(|&i| float(rows[j].get(i)?))
                    .map(|value| spread.round(value).0)
                    .collect();
                Some(format!("{place}: {}", values.join(", ")))
            })
            .collect();
        let part = if all <= CELLS { "" } else { "some of them, " };
        Some(format!(
            "{name}: {columns} × {} values{range}; {part}across {}; {}",
            rows.len(),
            head.join(", "),
            lines.join("; "),
        ))
    }

    /// A field of arrows.
    fn field(&self, said: &Dict, name: &str) -> Option<String> {
        let (x, y, rows) = (array(said, "x"), array(said, "y"), array(said, "z"));
        let rows: Vec<Vec<Value>> = rows.iter().filter_map(row).collect();
        let columns = rows.first()?.len();
        let all = columns * rows.len();
        let some = |count: usize| {
            let most = if all <= MANY { count } else { 5 };
            picks(count, most, &[])
        };
        let mut arrows = Vec::new();
        for j in some(rows.len()) {
            for i in some(columns) {
                let Some(way) = rows[j].get(i).and_then(row) else { continue };
                let [dx, dy] = way.as_slice() else { continue };
                let place = format!("({}, {})", plain(x.get(i)?), plain(y.get(j)?));
                arrows.push(format!("at {place} along ({}, {})", plain(dx), plain(dy)));
            }
        }
        let count = if arrows.len() == all {
            String::new()
        } else {
            format!("{all}, some of them ")
        };
        Some(format!("{name}: {count}{}", arrows.join("; ")))
    }

    /// What is drawn on the chart: a rectangle, a line, a note.
    fn shape(
        &self,
        said: &Dict,
        kind: &str,
        name: &dyn Fn(&str) -> String,
    ) -> Option<String> {
        let given = array(said, "given");
        let sized = said.get("named").ok().and_then(dict);
        let place = |x: &Value, y: &Value| {
            let at = |axis: &Axis, value: &Value| {
                axis.named(value).unwrap_or_else(|| plain(value))
            };
            format!("({}, {})", at(&self.x, x), at(&self.y, y))
        };
        let words = |body: &Value| {
            let words = said_as(body);
            words.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        match (kind, given.as_slice()) {
            ("place", [x, y, body]) => {
                let words = words(body);
                // A number over a bar is its value.
                let is_note = words.chars().any(char::is_alphabetic);
                is_note.then(|| format!("Note at {}: {words}", place(x, y)))
            }
            ("line", [start, end]) => {
                let (start, end) = (row(start)?, row(end)?);
                let ([a, b], [c, d]) = (start.as_slice(), end.as_slice()) else {
                    return None;
                };
                Some(format!("{} from {} to {}", name("Line"), place(a, b), place(c, d)))
            }
            ("rect" | "ellipse", [x, y, rest @ ..]) => {
                let what = name(if kind == "rect" { "Rectangle" } else { "Ellipse" });
                let size = |field: &str| float(sized?.get(field).ok()?);
                let is_plain = sized.is_none_or(|sized| sized.get("align").is_err());
                let far = match (float(x), float(y), size("width"), size("height")) {
                    (Some(x), Some(y), Some(w), Some(h)) if is_plain => {
                        let far = place(&Value::Float(x + w), &Value::Float(y + h));
                        format!(
                            " from {} to {far}",
                            place(&Value::Float(x), &Value::Float(y))
                        )
                    }
                    _ => format!(" at {}", place(x, y)),
                };
                let body = rest.first().map(words).unwrap_or_default();
                let body = if body.is_empty() { body } else { format!(": {body}") };
                Some(format!("{what}{far}{body}"))
            }
            ("path", points) => {
                Some(format!("{} of {} points", name("Shape"), points.len()))
            }
            _ => None,
        }
    }
}

/// `name` and what `one` says at each place of `values`, or at some of them
/// when they are many.
fn list(
    name: &str,
    values: &[Value],
    one: impl Fn(usize) -> Option<String>,
    may_pick: bool,
) -> Option<String> {
    let picked = if may_pick && values.len() > MANY {
        let known: Vec<(usize, f64)> = values
            .iter()
            .enumerate()
            .filter_map(|(i, value)| Some((i, float(value).filter(|v| !v.is_nan())?)))
            .collect();
        let heights: Vec<f64> = known.iter().map(|known| known.1).collect();
        let keep: Vec<usize> = turns(&heights).into_iter().map(|i| known[i].0).collect();
        picks(values.len(), 9, &keep)
    } else {
        (0..values.len()).collect()
    };
    let count = if picked.len() < values.len() {
        format!("{} values, some of them ", values.len())
    } else {
        String::new()
    };
    let said: Vec<String> = picked.into_iter().filter_map(one).collect();
    (!said.is_empty()).then(|| format!("{name}: {count}{}", said.join("; ")))
}

/// Where the values turn, unless they do so all the time, and where they are
/// the lowest and the highest.
fn turns(values: &[f64]) -> Vec<usize> {
    let turns = values.windows(3).enumerate();
    let turns = turns.filter(|(_, w)| (w[1] - w[0]) * (w[2] - w[1]) < 0.0);
    let mut keep: Vec<usize> = turns.map(|(i, _)| i + 1).collect();
    if keep.len() > 8 {
        keep.clear();
    }
    let places = || values.iter().enumerate();
    keep.extend(places().min_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i));
    keep.extend(places().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i));
    keep
}

/// The round numbers from `low` to `high`, about eight of them.
fn round_places(low: f64, high: f64, is_log: bool) -> Vec<f64> {
    if is_log {
        let powers =
            libm::floor(libm::log10(low)) as i32..=libm::ceil(libm::log10(high)) as i32;
        let parts: &[f64] =
            if powers.clone().count() > 4 { &[1.0] } else { &[1.0, 2.0, 5.0] };
        let places = powers.flat_map(|power| {
            parts.iter().map(move |part| part * libm::pow(10.0, power as f64))
        });
        return places.filter(|place| (low..=high).contains(place)).collect();
    }
    let rough = (high - low) / 8.0;
    if !rough.is_normal() {
        return Vec::new();
    }
    let order = libm::pow(10.0, libm::floor(libm::log10(rough)));
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .find(|step| step * order >= rough * 0.999);
    let step = step.unwrap_or(10.0) * order;
    let first = libm::ceil(low / step - 1e-9) as i64;
    let last = libm::floor(high / step + 1e-9) as i64;
    (first..=last).map(|i| i as f64 * step).collect()
}

/// Up to `most` places out of `count`, evenly apart, and those of `keep`.
fn picks(count: usize, most: usize, keep: &[usize]) -> Vec<usize> {
    if count <= most {
        return (0..count).collect();
    }
    let mut picked: Vec<usize> =
        (0..most).map(|i| i * (count - 1) / (most - 1)).collect();
    picked.extend(keep);
    picked.sort_unstable();
    picked.dedup();
    picked
}

/// How far the values of a series go, which tells how fine to say them.
struct Spread {
    low: Option<f64>,
    high: Option<f64>,
}

impl Spread {
    fn of<'a>(values: impl Iterator<Item = &'a Value>) -> Self {
        let values: Vec<f64> =
            values.filter_map(float).filter(|value| value.is_finite()).collect();
        Self {
            low: values.iter().copied().min_by(f64::total_cmp),
            high: values.iter().copied().max_by(f64::total_cmp),
        }
    }

    /// `value` in digits, and whether it is said in full.
    fn round(&self, value: f64) -> (String, bool) {
        let span = self.high.unwrap_or(0.0) - self.low.unwrap_or(0.0);
        digits(value, span)
    }
}

/// `value` to four digits, or as many as set apart the values of a series
/// that goes over `span`, and whether that is all of it.
fn digits(value: f64, span: f64) -> (String, bool) {
    if value == 0.0 {
        return ("0".into(), true);
    }
    if !value.is_finite() {
        return (if value.is_nan() { "missing".into() } else { "∞".into() }, true);
    }
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return (format!("{value}"), true);
    }
    let order = |of: f64| libm::floor(libm::log10(of.abs()));
    if order(value) < -4.0 && (span == 0.0 || order(span) < -3.0) {
        let text = format!("{value:.3e}");
        let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
        let digits = digits.trim_end_matches('0').trim_end_matches('.');
        return (format!("{digits}×10^{power}"), false);
    }
    let fine = if span > 0.0 { 3.0 - order(span) } else { 0.0 };
    let places = fine.max(3.0 - order(value)).clamp(0.0, 9.0).min(fine.max(6.0)) as usize;
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    };
    let text = if text == "-0" { "0".to_string() } else { text };
    let is_full = text
        .parse::<f64>()
        .is_ok_and(|said| (said - value).abs() <= 1e-9 * value.abs());
    (text, is_full)
}

/// A value under its place, with the sign that says how exact it is, and
/// alone. `None` for one that is missing.
fn said_value(axis: &Axis, value: &Value, spread: &Spread) -> Option<(String, String)> {
    if let Some(name) = axis.named(value) {
        return Some((format!("= {name}"), name));
    }
    let Some(number) = float(value) else {
        let said = plain(value);
        return Some((format!("= {said}"), said));
    };
    if number.is_nan() {
        return None;
    }
    let (said, is_full) = spread.round(number);
    let sign = if is_full { "=" } else { "≈" };
    Some((format!("{sign} {said}"), said))
}

/// The place `i` of `places`, as fine as the others call for.
fn plain_at(places: &[Value], i: usize) -> String {
    match places.get(i) {
        Some(place) => match float(place) {
            Some(value) => Spread::of(places.iter()).round(value).0,
            None => plain(place),
        },
        None => String::new(),
    }
}

/// A number, a date or a part of the plot.
fn plain(value: &Value) -> String {
    match value {
        Value::Datetime(date) => said_date(date, " "),
        Value::Ratio(ratio) => format!("{} %", digits(ratio.get() * 100.0, 0.0).0),
        value => match float(value) {
            Some(value) => digits(value, 0.0).0,
            None => value.repr().to_string(),
        },
    }
}

fn is_place(value: &Value) -> bool {
    matches!(
        value,
        Value::Int(_) | Value::Float(_) | Value::Datetime(_) | Value::Ratio(_)
    )
}

fn float(value: &Value) -> Option<f64> {
    match value {
        Value::Int(value) => Some(*value as f64),
        Value::Float(value) => Some(*value),
        _ => None,
    }
}

fn row(value: &Value) -> Option<Vec<Value>> {
    match value {
        Value::Array(row) => Some(row.iter().cloned().collect()),
        _ => None,
    }
}

fn array(of: &Dict, field: &str) -> Vec<Value> {
    of.get(field).ok().and_then(row).unwrap_or_default()
}

/// A list of values, or one that stands for all.
fn array_or_one(of: &Dict, field: &str) -> Vec<Value> {
    match of.get(field) {
        Ok(Value::Array(values)) => values.iter().cloned().collect(),
        Ok(Value::None) | Err(_) => Vec::new(),
        Ok(value) => vec![value.clone()],
    }
}

/// The hue of a color written `#rrggbb`.
fn hue(hex: &str) -> Option<&'static str> {
    let part = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    Some(color_name([part(1)?, part(3)?, part(5)?, 255]))
}

/// A date and its time, as ISO 8601 writes them.
pub fn moment(date: &Datetime) -> String {
    said_date(date, "T")
}

fn said_date(date: &Datetime, between: &str) -> String {
    let day = date
        .year()
        .zip(date.month())
        .zip(date.day())
        .map(|((year, month), day)| format!("{year}-{month:02}-{day:02}"));
    let time = date
        .hour()
        .zip(date.minute())
        .map(|(hour, minute)| format!("{hour:02}:{minute:02}"));
    day.into_iter().chain(time).collect::<Vec<_>>().join(between)
}
