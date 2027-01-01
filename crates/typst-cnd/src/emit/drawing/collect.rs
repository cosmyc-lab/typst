//! The primitives of each drawing, in page coordinates.

use rustc_hash::FxHashMap;
use typst_library::foundations::{ContextElem, NativeElement};
use typst_library::introspection::{Location, Tag};
use typst_library::layout::{Abs, Frame, FrameItem, LayoutElem, Point, Size, Transform};
use typst_library::math::EquationElem;
use typst_library::model::{FigureCaption, FigureElem};
use typst_library::text::TextItem;
use typst_library::visualize::{
    CurveItem, FixedStroke, Geometry, Image, ImageElem, ImageKind, Paint, Shape,
};
use typst_syntax::{Span, VirtualRoot};
use unicode_normalization::UnicodeNormalization;

use super::declared::Quiet;
use super::floats::Floats;
use super::geom::{B, P, dist};
use crate::emit::parts::Parts;

/// A color, as red, green, blue and opacity.
pub type Rgba = [u8; 4];

/// The most shapes of a drawing that are looked at.
const MOST: usize = 3000;

/// The sizes a drawing's texts usually have, in points.
const USUAL: std::ops::Range<f64> = 6.0..13.0;

/// One outline or stroke.
#[derive(Debug, Clone)]
pub struct Path {
    pub points: Vec<P>,
    pub closed: bool,
    pub fill: Option<Rgba>,
    pub stroke: Option<Rgba>,
    pub bbox: B,
    /// A white shape without a stroke that is a box all the same: it is
    /// wider than the text it holds. One cut to its text only keeps a link
    /// from crossing it.
    boxed: bool,
    /// Whether its stroke is broken into dashes or dots.
    pub dashed: bool,
    /// Set once a reader has explained it.
    pub used: bool,
}

impl Path {
    /// Whether the shape shows on the page: a label's white background does
    /// not.
    pub fn visible(&self) -> bool {
        self.boxed || self.stroke.is_some() || self.is_filled()
    }

    /// Whether it is filled with more than the paper's color.
    pub fn is_filled(&self) -> bool {
        self.fill.is_some_and(|c| !is_paper(c))
    }

    /// The color a reader names the shape by.
    pub fn color(&self) -> Option<Rgba> {
        self.fill.filter(|c| !is_paper(*c)).or(self.stroke)
    }

    /// Whether the outline is a rectangle along the axes.
    pub fn is_bar(&self) -> bool {
        let b = &self.bbox;
        self.closed
            && self.is_filled()
            && b.w() > 0.5
            && b.h() > 0.1
            && self.points.iter().all(|p| {
                let x = (p.0 - b.x0).min(b.x1 - p.0);
                let y = (p.1 - b.y0).min(b.y1 - p.1);
                // A rounded corner strays from both sides, but little.
                x.min(y) < 0.05 || (x < 0.3 * b.w() && y < 0.3 * b.h())
            })
    }
}

/// White, or nearly see-through.
fn is_paper([r, g, b, a]: Rgba) -> bool {
    a < 10 || (r > 250 && g > 250 && b > 250)
}

/// Whether two closed shapes are the fill and
/// the stroke of one.
fn same_outline(a: &Path, b: &Path) -> bool {
    dist((a.bbox.x0, a.bbox.y0), (b.bbox.x0, b.bbox.y0)) < 0.5
        && dist((a.bbox.x1, a.bbox.y1), (b.bbox.x1, b.bbox.y1)) < 0.5
        && (a.fill.is_none() || b.fill.is_none() || a.fill == b.fill)
        && a.points.iter().all(|p| super::geom::dist_path(*p, &b.points) < 0.5)
}

/// One run of words that reads as a unit: a node's text, a tick, a title.
#[derive(Debug, Clone)]
pub struct Label {
    pub text: String,
    pub bbox: B,
    /// The middle of its first run's digits: where a tick points.
    pub mid: P,
    pub size: f64,
    /// How far it is turned from the level, in degrees.
    pub slant: f64,
    /// Whether it is a letter in bold in a formula, as vectors are written.
    pub is_vector: bool,
    /// The color it is written in, where that is one color.
    pub color: Option<Rgba>,
    /// Set once a reader has said it.
    pub used: bool,
}

/// The content of one drawing.
#[derive(Debug, Clone, Default)]
pub struct Drawing {
    pub paths: Vec<Path>,
    pub labels: Vec<Label>,
    /// Whether a word is lit or framed in a line of others: the texts are
    /// sentences, and that shape is no box of a diagram.
    pub is_prose: bool,
    /// Whether the texts are lines with their numbers down the left: a
    /// program, a proof. The strokes along them are margins.
    pub is_listing: bool,
    /// What it says of itself (see [`super::declared`]).
    pub declared: Vec<super::structure::Told>,
    /// What its author says of it, instead of all else (see
    /// [`super::authored`]).
    pub authored: Vec<super::structure::Told>,
    glyphs: Vec<Label>,
    /// The level strokes of its formulas: the bars of fractions and those
    /// over a letter.
    bars: Vec<B>,
}

impl Drawing {
    /// Whether nothing was drawn yet.
    pub fn is_blank(&self) -> bool {
        self.paths.is_empty() && self.labels.is_empty() && self.glyphs.is_empty()
    }

    /// The labels no reader has used, in the order they were drawn.
    pub fn rest(&self) -> Option<String> {
        let left: Vec<&str> = self
            .labels
            .iter()
            .filter(|label| !label.used)
            .map(|label| label.text.as_str())
            .collect();
        (!left.is_empty()).then(|| left.join("; "))
    }

    /// The words by the line they stand on.
    pub fn lines(&self) -> Option<String> {
        let mut said = String::new();
        let mut last: Option<&B> = None;
        for label in &self.labels {
            if let Some(last) = last {
                let same = last.overlap_y(&label.bbox)
                    > 0.6 * last.h().min(label.bbox.h())
                    && label.bbox.x0 >= last.x1 - 1.0;
                said.push_str(if same { " " } else { "; " });
            }
            said.push_str(&label.text);
            last = Some(&label.bbox);
        }
        (!said.is_empty()).then_some(said)
    }

    /// Bring a drawing that was enlarged or shrunk, an image most often, back
    /// to the size its texts are written in: what is close to what, and how
    /// large an arrowhead is, goes with it.
    fn rescale(&mut self) {
        let mut sizes: Vec<f64> = self.glyphs.iter().map(|run| run.size).collect();
        sizes.sort_by(f64::total_cmp);
        let Some(&middle) = sizes.get(sizes.len() / 2) else { return };
        if USUAL.contains(&middle) || middle <= 0.0 {
            return;
        }
        let by = 10.0 / middle;
        let scaled = |b: &B| B {
            x0: b.x0 * by,
            y0: b.y0 * by,
            x1: b.x1 * by,
            y1: b.y1 * by,
        };
        for path in &mut self.paths {
            for p in &mut path.points {
                *p = (p.0 * by, p.1 * by);
            }
            path.bbox = scaled(&path.bbox);
        }
        for bar in &mut self.bars {
            *bar = scaled(bar);
        }
        for run in &mut self.glyphs {
            run.bbox = scaled(&run.bbox);
            run.mid = (run.mid.0 * by, run.mid.1 * by);
            run.size *= by;
        }
    }

    /// Join the text runs into labels: the runs drawn one after the other,
    /// in the same shape, on the same line or on lines set close together.
    pub fn settle(&mut self) {
        // A map, a dense cloud: only its texts are read, whatever it takes
        // to compare its shapes with each other is not worth it.
        if self.paths.len() > MOST {
            self.paths.clear();
        }
        self.rescale();
        // A box drawn as a line that comes back to its start is a box.
        for path in &mut self.paths {
            path.closed |= is_box(&path.points);
        }
        // Typst paints a fill and a stroke of the same outline as two
        // shapes in some cases; they are one to the reader.
        let mut paths: Vec<Path> = Vec::with_capacity(self.paths.len());
        for path in self.paths.drain(..) {
            if path.closed
                && let Some(last) =
                    paths.iter_mut().rev().find(|p| p.closed && same_outline(p, &path))
            {
                last.fill = path.fill.or(last.fill);
                last.stroke = path.stroke.or(last.stroke);
                continue;
            }
            paths.push(path);
        }
        self.paths = paths;
        for i in 0..self.paths.len() {
            let path = &self.paths[i];
            if !path.closed || path.visible() || path.fill.is_none_or(|c| c[3] < 10) {
                continue;
            }
            let held = self
                .glyphs
                .iter()
                .filter(|run| path.bbox.holds(&run.bbox, 1.5))
                .map(|run| run.bbox)
                .reduce(B::union);
            self.paths[i].boxed = held.is_some_and(|text| {
                path.bbox.h() - text.h() > 8.0 && path.bbox.w() - text.w() > 8.0
            });
        }

        self.set_fractions();
        self.is_listing = self.numbers_lines();
        self.is_prose = self.paths.iter().any(|path| self.is_in_line(path));

        let mut last_home = None;
        for run in std::mem::take(&mut self.glyphs) {
            let home = self.home(&run.bbox);
            if let Some(last) = self.labels.last_mut()
                && last_home == Some(home)
                && let Some(gap) = joins(last, &run)
                && (gap != Gap::Line
                    || !(is_marked(&self.paths, &run)
                        || in_rows(&self.paths, last, &run)))
            {
                if gap == Gap::Power {
                    last.text.push('^');
                } else if (gap != Gap::None || is_after_fraction(last, &run))
                    && !last.text.ends_with(char::is_whitespace)
                {
                    last.text.push(' ');
                }
                last.text.push_str(&run.text);
                last.bbox = last.bbox.union(run.bbox);
                last.size = last.size.max(run.size);
                continue;
            }
            last_home = Some(home);
            self.labels.push(run);
        }
        for label in &mut self.labels {
            // Bold letters of formulas, upright and slanted.
            let is_bold = |c: char| matches!(c, '\u{1d400}'..='\u{1d433}' | '\u{1d468}'..='\u{1d49b}');
            label.is_vector =
                label.text.chars().count() <= 6 && label.text.contains(is_bold);
            label.text = plain_math(&label.text)
                .replace(['\u{ad}', '\u{200b}', '\u{2060}'], "")
                // The arrow over a slanted letter can be set apart from it.
                .replace(" \u{20d7}", "\u{20d7}")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
        }
        self.labels.retain(|label| !label.text.is_empty());
    }

    /// Write each fraction on one line, "π/2": its parts are set one above
    /// the other.
    fn set_fractions(&mut self) {
        let mut bars = std::mem::take(&mut self.bars);
        // A fraction in a fraction first.
        bars.sort_by(|a, b| a.w().total_cmp(&b.w()));
        for bar in bars {
            let Some((from, over, to)) = fraction(&self.glyphs, &bar) else {
                if let Some((from, to)) = overlined(&self.glyphs, &bar) {
                    // Not A is not A.
                    for run in &mut self.glyphs[from..to] {
                        let text = run.text.trim();
                        run.text = text.chars().flat_map(|c| [c, '\u{305}']).collect();
                    }
                }
                continue;
            };
            let runs = &self.glyphs[from..to];
            let whole = Label {
                text: format!(
                    "{}/{}",
                    part(&self.glyphs[from..over], false),
                    part(&self.glyphs[over..to], true)
                ),
                bbox: runs.iter().map(|run| run.bbox).fold(bar, B::union),
                mid: bar.center(),
                size: runs.iter().map(|run| run.size).fold(0.0, f64::max),
                slant: runs.first().map_or(0.0, |run| run.slant),
                is_vector: false,
                color: runs.first().and_then(|run| run.color),
                used: false,
            };
            self.glyphs.splice(from..to, [whole]);
        }
    }

    /// Whether numbers that follow each other down the page each start a
    /// line. The ticks of an axis go up.
    fn numbers_lines(&self) -> bool {
        // "1:" alone, or with the line it starts.
        let numbers: Vec<(u32, &B, bool)> = self
            .glyphs
            .iter()
            .filter_map(|run| {
                let text = run.text.trim();
                let (digits, line) = text.split_once([':', '.']).unwrap_or((text, ""));
                let line = line.trim();
                let starts = line.starts_with(char::is_alphabetic);
                (line.is_empty() || starts)
                    .then(|| Some((digits.parse().ok()?, &run.bbox, starts)))
                    .flatten()
            })
            .collect();
        let starts_line = |b: &B| {
            self.glyphs.iter().any(|run| {
                (0.0..40.0).contains(&(run.bbox.x0 - b.x1))
                    && run.bbox.overlap_y(b) > 0.6 * b.h()
                    && run.text.contains(char::is_alphabetic)
            })
        };
        numbers.iter().any(|&(first, seed, _)| {
            let mut column: Vec<(u32, &B, bool)> = numbers
                .iter()
                .filter(|(_, b, _)| {
                    (b.x1 - seed.x1).abs() < 1.0 || (b.x0 - seed.x0).abs() < 1.0
                })
                .copied()
                .collect();
            column.sort_by(|a, b| a.1.y0.total_cmp(&b.1.y0));
            first == 1
                && column.len() >= 3
                && column.windows(2).all(|w| {
                    // The next number can be read at the end of a line.
                    w[1].0 == w[0].0 + 1 || (w[0].2 && w[1].0 == w[0].0 + 2)
                })
                // A line of the program can be empty.
                && 4 * column.iter().filter(|(_, b, s)| *s || starts_line(b)).count()
                    >= 3 * column.len()
        })
    }

    /// Whether `path` is cut to the words it holds, in a line that goes on
    /// outside it.
    fn is_in_line(&self, path: &Path) -> bool {
        if !path.closed || !path.visible() {
            return false;
        }
        let (held, others): (Vec<&Label>, Vec<&Label>) =
            self.glyphs.iter().partition(|run| path.bbox.holds(&run.bbox, 3.0));
        let Some(text) = held.iter().map(|run| run.bbox).reduce(B::union) else {
            return false;
        };
        let size = held.iter().map(|run| run.size).fold(0.0, f64::max);
        path.bbox.h() < 2.2 * size
            && path.bbox.w() - text.w() < 1.5 * size
            && others.iter().any(|run| {
                let gap = (run.bbox.x0 - path.bbox.x1).max(path.bbox.x0 - run.bbox.x1);
                run.text.contains(char::is_alphabetic)
                    && (run.mid.1 - held[0].mid.1).abs() < 0.2 * size
                    && (-0.5 * size..0.5 * size).contains(&gap)
            })
    }

    /// The smallest closed shape around `bbox`, by its index; the last one
    /// drawn of two alike, as the first is the shadow of the other.
    pub fn home(&self, bbox: &B) -> Option<usize> {
        let area = |path: &Path| (path.bbox.area() * 10.0).round();
        self.paths
            .iter()
            .enumerate()
            .filter(|(_, path)| {
                path.closed && path.bbox.holds(bbox, 1.5) && path.visible()
            })
            .min_by(|(i, a), (j, b)| area(a).total_cmp(&area(b)).then(j.cmp(i)))
            .map(|(i, _)| i)
    }
}

/// The runs of the fraction that has `bar`: where its numerator starts, where
/// its denominator does, and where that ends. A bar is as wide as the wider of
/// the two, which are centered on it and drawn one after the other.
fn fraction(runs: &[Label], bar: &B) -> Option<(usize, usize, usize)> {
    let (middle, y) = bar.center();
    let within = |run: &Label| {
        let reach = 2.0 * run.size;
        run.bbox.x0 > bar.x0 - 0.5
            && run.bbox.x1 < bar.x1 + 0.5
            && run.bbox.y1 > y - reach
            && run.bbox.y0 < y + reach
    };
    let from = runs.iter().position(within)?;
    let to = from + runs[from..].iter().take_while(|run| within(run)).count();
    if runs[to..].iter().any(within) {
        return None;
    }
    let is_over = |run: &Label| run.bbox.center().1 < y;
    let over = from + runs[from..to].iter().take_while(|run| is_over(run)).count();
    if over == from || over == to || runs[over..to].iter().any(is_over) {
        return None;
    }
    let bounds = |runs: &[Label]| runs.iter().map(|run| run.bbox).reduce(B::union);
    let (top, bottom) = (bounds(&runs[from..over])?, bounds(&runs[over..to])?);
    let size = runs[from..to].iter().map(|run| run.size).fold(0.0, f64::max);
    let near = -0.35 * size..0.6 * size;
    let centered = |b: &B| (b.center().0 - middle).abs() < 0.15 * size;
    (near.contains(&(y - top.y1))
        && near.contains(&(bottom.y0 - y))
        && centered(&top)
        && centered(&bottom)
        && bar.w() - top.w().max(bottom.w()) < 0.45 * size)
        .then_some((from, over, to))
}

/// Whether `run` multiplies the fraction `label` ends with: "3/2 π" is not
/// "3/2π".
fn is_after_fraction(label: &Label, run: &Label) -> bool {
    let under = label.text.rsplit_once('/').map(|(_, under)| under);
    under.is_some_and(|under| under.chars().all(|c| c.is_ascii_digit()))
        && run.text.starts_with(char::is_alphabetic)
}

/// The runs right under `bar`, which is as wide as they are: the complement of
/// an event, a mean.
fn overlined(runs: &[Label], bar: &B) -> Option<(usize, usize)> {
    let under = |run: &Label| {
        run.bbox.x0 > bar.x0 - 1.0
            && run.bbox.x1 < bar.x1 + 1.0
            && (-0.3 * run.size..0.45 * run.size).contains(&(run.bbox.y0 - bar.y0))
    };
    let from = runs.iter().position(under)?;
    let to = from + runs[from..].iter().take_while(|run| under(run)).count();
    let held = runs[from..to].iter().map(|run| run.bbox).reduce(B::union)?;
    (bar.w() - held.w() < 0.4 * runs[from].size).then_some((from, to))
}

/// One part of a fraction, in brackets where the bar said how far it goes.
fn part(runs: &[Label], is_under: bool) -> String {
    let mut whole = runs[0].clone();
    for run in &runs[1..] {
        match joins(&whole, run) {
            // The smallest letters have exponents of their own size, and those
            // under a bar are set lower.
            _ if stands_up(&whole, run, 0.08) => whole.text.push('^'),
            Some(Gap::None) => {}
            _ => whole.text.push(' '),
        }
        whole.text.push_str(&run.text);
        whole.bbox = whole.bbox.union(run.bbox);
    }
    let text = whole.text.trim();
    let signed = |c| !is_under && "−-".contains(c);
    let is_sum = text.trim_start_matches(signed).contains([' ', '+', '−', '-', '/']);
    let is_product = text.split('^').any(|text| {
        text.chars().count() > 1 && !text.chars().all(|c| c.is_ascii_digit() || c == '.')
    });
    if is_sum || (is_under && is_product) { format!("({text})") } else { text.into() }
}

/// `text` with the slanted and bold letters of formulas as plain ones.
fn plain_math(text: &str) -> String {
    let math = |c: &char| matches!(c, '\u{1d400}'..='\u{1d7ff}' | 'ℎ');
    text.chars()
        .flat_map(|c| if math(&c) { c.nfkc().collect() } else { vec![c] })
        .collect()
}

/// What parts a run from the label it goes on with.
#[derive(PartialEq)]
enum Gap {
    None,
    Space,
    Line,
    /// It is set as an exponent.
    Power,
}

/// Whether a small mark is set right before `run`: an entry of a legend.
pub fn is_marked(paths: &[Path], run: &Label) -> bool {
    paths.iter().any(|path| {
        let (b, y) = (path.bbox, path.bbox.center().1);
        path.visible()
            && b.h() <= 15.0
            && (3.0..=40.0).contains(&b.w())
            && (0.0..16.0).contains(&(run.bbox.x0 - b.x1))
            && y > run.bbox.y0
            && y < run.bbox.y1
    })
}

/// Whether `label` ends on a line with a bar to its right, and `run` starts on
/// one with another: two tasks of a schedule.
fn in_rows(paths: &[Path], label: &Label, run: &Label) -> bool {
    let barred = |y: f64| {
        paths.iter().any(|path| {
            let b = path.bbox;
            path.visible()
                && b.w() > 3.0
                && b.h() < 1.5 * run.size
                && b.x0 > run.bbox.x1.max(label.bbox.x1)
                && (b.center().1 - y).abs() < 0.35 * run.size
        })
    };
    barred(run.bbox.center().1) && barred(label.bbox.y1 - run.bbox.h() / 2.0)
}

/// Whether four strokes, level and upright, come back to where they start.
fn is_box(points: &[P]) -> bool {
    let straight =
        |w: &[P]| (w[0].0 - w[1].0).abs() < 0.05 || (w[0].1 - w[1].1).abs() < 0.05;
    points.len() == 5
        && dist(points[0], points[4]) < 0.05
        && points.windows(2).all(straight)
        && B::of(points).w().min(B::of(points).h()) > 1.0
}

/// Whether two texts count on: "W1" and "W2".
fn counts_on(a: &str, b: &str) -> bool {
    let split = |text: &str| -> Option<(String, u32)> {
        let name = text.trim_end_matches(|c: char| c.is_ascii_digit());
        let count = text[name.len()..].parse().ok()?;
        name.contains(char::is_alphabetic).then(|| (name.into(), count))
    };
    let (Some(a), Some(b)) = (split(a.trim()), split(b.trim())) else { return false };
    a.0 == b.0 && b.1 == a.1 + 1
}

/// Whether `run` is the exponent of what `label` ends with.
fn raised(label: &Label, run: &Label) -> bool {
    run.size < 0.85 * label.size && stands_up(label, run, 0.2)
}

/// Whether `run` is set right after `label` and above its line, by that much
/// of its size.
fn stands_up(label: &Label, run: &Label, by: f64) -> bool {
    let gap = run.bbox.x0 - label.bbox.x1;
    (-0.2 * label.size..0.25 * label.size).contains(&gap)
        && run.mid.1 < label.mid.1 - by * label.size
        && run
            .text
            .starts_with(|c: char| c.is_alphanumeric() || "−-+".contains(c))
        && label.text.ends_with(|c: char| c.is_alphanumeric() || c == ')')
}

/// Whether `run` goes on with `label`, and how.
fn joins(label: &Label, run: &Label) -> Option<Gap> {
    let size = label.size.max(run.size);
    let (a, b) = (&label.bbox, &run.bbox);
    if (label.slant - run.slant).abs() > 5.0 {
        return None;
    }
    let turned = levelled(label, run);
    let (a, b) = turned.as_ref().map_or((a, b), |(a, b)| (a, b));
    if a.overlap_y(b) > 0.3 * a.h().min(b.h()) {
        // The same line, or a sub- or superscript.
        let gap = b.x0 - a.x1;
        // Two numbers side by side are two ticks of an axis.
        if gap > 0.25 * size && is_number(&label.text) && is_number(&run.text) {
            return None;
        }
        if counts_on(&label.text, &run.text) {
            return None;
        }
        if raised(label, run) {
            return Some(Gap::Power);
        }
        return (-0.5 * size..0.9 * size)
            .contains(&gap)
            .then_some(if gap > 0.12 * size { Gap::Space } else { Gap::None });
    }
    // The next line of the same text.
    let gap = b.y0 - a.y1;
    ((-0.2 * size..0.62 * size).contains(&gap)
        && a.overlap_x(b) > 0.0
        && run.size > 0.8 * label.size
        && run.size < 1.25 * label.size
        // Two numbers one above the other are two ticks of an axis.
        && !(is_number(&label.text) && is_number(&run.text)))
    .then_some(Gap::Line)
}

/// The boxes of two texts on a slope, with the page turned so that they are
/// level; `None` for texts along the page, whose boxes are right as they are.
fn levelled(label: &Label, run: &Label) -> Option<(B, B)> {
    let (sin, cos) = libm::sincos(label.slant.to_radians());
    if sin.abs() < 0.17 || cos.abs() < 0.17 {
        return None;
    }
    let level = |of: &Label| {
        let ((x, y), h) = (of.bbox.center(), 0.92 * of.size);
        let w = ((of.bbox.w() - h * sin.abs()) / cos.abs()).max(0.0);
        let (x, y) = (x * cos + y * sin, y * cos - x * sin);
        B {
            x0: x - w / 2.0,
            y0: y - h / 2.0,
            x1: x + w / 2.0,
            y1: y + h / 2.0,
        }
    };
    Some((level(label), level(run)))
}

fn is_number(text: &str) -> bool {
    super::chart::number(text).is_some()
}

/// What is read in a figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extent {
    /// Its shapes, its texts and its images: they make one drawing.
    All,
    /// Its images only: the words around them are paragraphs of the figure.
    Images,
}

/// The drawings of `paged`, by their figure, and the images outside any of
/// these figures, by their own location.
pub fn drawings(
    paged: &typst_layout::PagedDocument,
    extent: impl Fn(Location) -> Option<Extent>,
    authored: &FxHashMap<Location, Vec<super::structure::Told>>,
) -> [FxHashMap<Location, Drawing>; 2] {
    let mut walker = Walker {
        extent,
        floats: Floats::of(paged),
        formulas: Formulas::default(),
        quiet: Quiet::default(),
        open: Vec::new(),
        parts: Parts::default(),
        found: FxHashMap::default(),
        images: FxHashMap::default(),
        source: None,
    };
    for page in paged.pages() {
        walker.walk(&page.frame, Transform::identity());
    }
    let mut found = [walker.found, walker.images];
    for (location, drawing) in found.iter_mut().flatten() {
        drawing.settle();
        if let Some(said) = authored.get(location) {
            drawing.authored.clone_from(said);
        }
    }
    // An icon or a logo without a word shows nothing to tell.
    found[1].retain(|_, drawing| {
        !drawing.labels.is_empty()
            || !drawing.declared.is_empty()
            || !drawing.authored.is_empty()
    });
    found
}

/// Whether the walk is in the signs of a formula, whose bars and roots are no
/// strokes of a drawing. What a `context` draws in a formula, a commutative
/// diagram, is one again.
#[derive(Default)]
pub struct Formulas {
    open: Vec<(Location, bool)>,
}

impl Formulas {
    /// Follow a tag of the frames.
    pub fn follow(&mut self, tag: &Tag) {
        match tag {
            Tag::Start(inner, _) => {
                let elem = inner.elem();
                let is_formula = elem == EquationElem::ELEM;
                let is_scope = elem == ContextElem::ELEM || elem == LayoutElem::ELEM;
                if (is_formula || is_scope)
                    && let Some(location) = inner.location()
                {
                    self.open.push((location, is_formula));
                }
            }
            Tag::End(location, ..) => self.open.retain(|(open, _)| open != location),
        }
    }

    /// Whether a shape met now, made at `span`, is a formula's own. One laid
    /// out in a `context` around the formula is known by where it was made.
    pub fn own(&self, span: Span) -> bool {
        self.open.last().is_some_and(|(_, is_formula)| *is_formula)
            || (self.open.iter().any(|(_, is_formula)| *is_formula)
                && !span
                    .id()
                    .is_some_and(|id| matches!(id.root(), VirtualRoot::Package(_))))
    }
}

struct Walker<F> {
    extent: F,
    floats: Floats,
    formulas: Formulas,
    quiet: Quiet,
    /// The drawings and the captions the walk is in, with what is read in
    /// each: a caption's words are not drawn.
    open: Vec<(Location, Option<Extent>)>,
    parts: Parts<Vec<(Location, Option<Extent>)>>,
    found: FxHashMap<Location, Drawing>,
    /// The images met outside these drawings.
    images: FxHashMap<Location, Drawing>,
    /// What the source of the image about to come says.
    source: Option<super::structure::Told>,
}

impl<F: Fn(Location) -> Option<Extent>> Walker<F> {
    fn walk(&mut self, frame: &Frame, ts: Transform) {
        for (pos, item) in frame.items() {
            let ts = ts.pre_concat(Transform::translate(pos.x, pos.y));
            if let FrameItem::Tag(tag) = item {
                self.formulas.follow(tag);
                self.quiet.follow(tag);
                self.parts.follow(tag, &self.open);
            }
            match item {
                FrameItem::Group(group) => {
                    let inner = ts.pre_concat(group.transform);
                    let Some(written) = self.floats.written(group) else {
                        let around = self.parts.enter(group, &mut self.open);
                        self.walk(&group.frame, inner);
                        self.parts.leave(group, &mut self.open, around);
                        continue;
                    };
                    // A float is in the figure it is written in, not in what
                    // is open where it is drawn.
                    let around = written.figures.iter();
                    let around = around.filter_map(|&figure| {
                        Some((figure, Some((self.extent)(figure)?)))
                    });
                    let around: Vec<_> = around.collect();
                    for (figure, _) in &around {
                        self.found.entry(*figure).or_default();
                    }
                    let open = std::mem::replace(&mut self.open, around);
                    self.walk(&group.frame, inner);
                    self.open = open;
                }
                FrameItem::Text(_) | FrameItem::Shape(..) | FrameItem::Image(..)
                    if self.quiet.is_on() => {}
                FrameItem::Shape(shape, span) if self.formulas.own(*span) => {
                    if let Some((Extent::All, drawing)) = self.current() {
                        drawing.bar(shape, ts);
                    }
                }
                FrameItem::Tag(Tag::Start(inner, _)) => {
                    let Some(location) = inner.location() else { continue };
                    if let Some(said) = super::declared::image(inner) {
                        self.source = Some(said);
                    } else if let Some(said) = super::declared::graph(inner)
                        && let Some((Extent::All, drawing)) = self.current()
                    {
                        drawing.declared.push(said);
                    } else if inner.elem() == FigureCaption::ELEM
                        || (!self.open.is_empty()
                            && crate::emit::ancestry::is_margin(inner))
                    {
                        // A figure that ends the page goes on through its
                        // footer.
                        self.open.push((location, None));
                    } else if inner.elem() == FigureElem::ELEM
                        && let Some(extent) = (self.extent)(location)
                    {
                        self.open.push((location, Some(extent)));
                        self.found.entry(location).or_default();
                    } else if inner.elem() == ImageElem::ELEM && self.open.is_empty() {
                        self.open.push((location, Some(Extent::Images)));
                        self.images.entry(location).or_default();
                    }
                }
                FrameItem::Tag(Tag::End(location, ..)) => {
                    self.open.retain(|(open, _)| open != location);
                }
                FrameItem::Text(text) => {
                    self.source = None;
                    if let Some((Extent::All, drawing)) = self.current() {
                        drawing.text(text, ts);
                    }
                }
                FrameItem::Shape(shape, _) => {
                    if let Some((Extent::All, drawing)) = self.current() {
                        drawing.shape(shape, ts);
                    }
                }
                FrameItem::Image(image, size, _) => {
                    let source = self.source.take();
                    if let Some((_, drawing)) = self.current() {
                        match source {
                            Some(said) => drawing.declared.push(said),
                            None => drawing.image(image, *size, ts),
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn current(&mut self) -> Option<(Extent, &mut Drawing)> {
        let (location, extent) = self.open.last()?;
        let drawing = self
            .found
            .get_mut(location)
            .or_else(|| self.images.get_mut(location))?;
        Some(((*extent)?, drawing))
    }
}

impl Drawing {
    /// One run of words.
    pub fn text(&mut self, item: &TextItem, ts: Transform) {
        if item.text.trim().is_empty() {
            return;
        }
        let (w, size) = (item.width(), item.size);
        let corners = [
            Point::new(Abs::zero(), size * -0.72),
            Point::new(w, size * -0.72),
            Point::new(w, size * 0.2),
            Point::new(Abs::zero(), size * 0.2),
        ];
        let corners = corners.map(|p| point(p, ts));
        self.glyphs.push(Label {
            text: item.text.to_string(),
            bbox: B::of(&corners),
            mid: point(Point::new(w / 2.0, size * -0.33), ts),
            size: dist(corners[1], corners[2]) / 0.92,
            slant: libm::atan2(corners[1].1 - corners[0].1, corners[1].0 - corners[0].0)
                .to_degrees(),
            is_vector: false,
            color: Some(color(&item.fill)),
            used: false,
        });
    }

    /// A stroke of a formula, which may be the bar of a fraction.
    pub fn bar(&mut self, shape: &Shape, ts: Transform) {
        if let Geometry::Line(to) = shape.geometry {
            let bbox = B::of(&[Point::zero(), to].map(|p| point(p, ts)));
            if bbox.h() < 0.1 {
                self.bars.push(bbox);
            }
        }
    }

    /// The shapes and texts of an SVG image; any other image is a picture.
    pub fn image(&mut self, image: &Image, size: Size, ts: Transform) {
        let ImageKind::Svg(source) = image.kind() else { return };
        let (sx, sy) =
            (size.x.to_pt() / source.width(), size.y.to_pt() / source.height());
        let at = |x: f32, y: f32| {
            let p = Point::new(Abs::pt(x as f64 * sx), Abs::pt(y as f64 * sy));
            point(p, ts)
        };
        svg(self, source.tree().root(), usvg::Transform::identity(), &at);
    }

    /// The outlines of a shape, unless it shows nothing.
    pub fn shape(&mut self, shape: &Shape, ts: Transform) {
        let fill = shape.fill.as_ref().map(color);
        let stroke = shape
            .stroke
            .as_ref()
            .filter(|stroke| stroke.thickness > Abs::zero())
            .map(|stroke: &FixedStroke| color(&stroke.paint))
            .filter(|c| c[3] > 0);
        if fill.is_none() && stroke.is_none() {
            return;
        }
        let dashed = shape.stroke.as_ref().is_some_and(|stroke| stroke.dash.is_some());
        for (points, closed) in outlines(&shape.geometry) {
            let points: Vec<P> = points.into_iter().map(|p| point(p, ts)).collect();
            let bbox = B::of(&points);
            // A fill closes the outline it is given.
            let closed = closed || (fill.is_some() && points.len() > 2);
            self.paths.push(Path {
                points,
                closed,
                fill,
                stroke,
                bbox,
                boxed: false,
                dashed,
                used: false,
            });
        }
    }
}

/// The shapes and texts of an SVG group, each point put in place by `at`.
///
/// `ts` is what the groups around it add up to: the sum an element gives of
/// itself counts a `use` twice.
fn svg(
    drawing: &mut Drawing,
    group: &usvg::Group,
    ts: usvg::Transform,
    at: &impl Fn(f32, f32) -> P,
) {
    let ts = ts.pre_concat(group.transform());
    let at_local =
        |x: f32, y: f32| at(ts.sx * x + ts.kx * y + ts.tx, ts.ky * x + ts.sy * y + ts.ty);
    let boxed = |r: usvg::Rect| {
        let corners = [
            (r.left(), r.top()),
            (r.right(), r.top()),
            (r.right(), r.bottom()),
            (r.left(), r.bottom()),
        ];
        B::of(&corners.map(|(x, y)| at_local(x, y)))
    };
    for node in group.children() {
        match node {
            usvg::Node::Group(inner) => svg(drawing, inner, ts, at),
            usvg::Node::Path(path) if path.is_visible() => {
                let fill = path.fill().map(|f| svg_color(f.paint(), f.opacity().get()));
                let stroke =
                    path.stroke().map(|s| svg_color(s.paint(), s.opacity().get()));
                let stroke = stroke.filter(|c| c[3] > 0);
                if fill.is_none() && stroke.is_none() {
                    continue;
                }
                for (points, closed) in svg_outlines(path.data()) {
                    let points: Vec<P> =
                        points.into_iter().map(|(x, y)| at_local(x, y)).collect();
                    drawing.paths.push(Path {
                        bbox: B::of(&points),
                        closed: closed || (fill.is_some() && points.len() > 2),
                        points,
                        fill,
                        stroke,
                        boxed: false,
                        dashed: path.stroke().is_some_and(|s| s.dasharray().is_some()),
                        used: false,
                    });
                }
            }
            usvg::Node::Text(text) => {
                let words: Vec<&str> =
                    text.chunks().iter().map(|chunk| chunk.text().trim()).collect();
                let words = words.join(" ");
                if words.trim().is_empty() {
                    continue;
                }
                let bbox = boxed(text.bounding_box());
                let spans = text.chunks().iter().flat_map(|chunk| chunk.spans());
                let size = spans.map(|s| s.font_size().get()).fold(0.0, f32::max);
                let size = dist(at_local(0.0, 0.0), at_local(0.0, size));
                drawing.glyphs.push(Label {
                    text: words,
                    bbox,
                    mid: bbox.center(),
                    size,
                    slant: 0.0,
                    is_vector: false,
                    color: None,
                    used: false,
                });
            }
            _ => {}
        }
    }
}

fn svg_color(paint: &usvg::Paint, opacity: f32) -> Rgba {
    match paint {
        usvg::Paint::Color(c) => [c.red, c.green, c.blue, (opacity * 255.0) as u8],
        _ => [128, 128, 128, 255],
    }
}

/// The outlines of an SVG path, curves cut into short lines, with whether
/// each is closed.
fn svg_outlines(path: &usvg::tiny_skia_path::Path) -> Vec<(Vec<(f32, f32)>, bool)> {
    use usvg::tiny_skia_path::PathSegment;
    let mut all: Vec<(Vec<(f32, f32)>, bool)> = Vec::new();
    for segment in path.segments() {
        if let PathSegment::MoveTo(p) = segment {
            all.push((vec![(p.x, p.y)], false));
            continue;
        }
        let Some((now, closed)) = all.last_mut() else { continue };
        let from = now[now.len() - 1];
        let mut bend = |c1: (f32, f32), c2: (f32, f32), p: (f32, f32)| {
            for i in 1..=8 {
                let t = i as f32 / 8.0;
                let u = 1.0 - t;
                let mix = |from: f32, c1: f32, c2: f32, to: f32| {
                    u * u * u * from
                        + 3.0 * u * u * t * c1
                        + 3.0 * u * t * t * c2
                        + t * t * t * to
                };
                now.push((mix(from.0, c1.0, c2.0, p.0), mix(from.1, c1.1, c2.1, p.1)));
            }
        };
        match segment {
            PathSegment::MoveTo(_) => {}
            PathSegment::LineTo(p) => now.push((p.x, p.y)),
            PathSegment::QuadTo(c, p) => {
                // The cubic curve that is the same.
                let to = |q: (f32, f32)| {
                    (q.0 + (c.x - q.0) * 2.0 / 3.0, q.1 + (c.y - q.1) * 2.0 / 3.0)
                };
                bend(to(from), to((p.x, p.y)), (p.x, p.y));
            }
            PathSegment::CubicTo(c, d, p) => bend((c.x, c.y), (d.x, d.y), (p.x, p.y)),
            PathSegment::Close => {
                let first = now[0];
                now.push(first);
                *closed = true;
            }
        }
    }
    all.retain(|(points, _)| points.len() > 1);
    all
}

fn point(p: Point, ts: Transform) -> P {
    let p = p.transform(ts);
    (p.x.to_pt(), p.y.to_pt())
}

fn color(paint: &Paint) -> Rgba {
    match paint {
        Paint::Solid(color) => color.to_vec4_u8(),
        // Any color but paper: the shape shows.
        _ => [128, 128, 128, 255],
    }
}

/// The outlines of a geometry, curves cut into short lines, with whether
/// each is closed.
fn outlines(geometry: &Geometry) -> Vec<(Vec<Point>, bool)> {
    let origin = Point::zero();
    match geometry {
        Geometry::Line(to) => vec![(vec![origin, *to], false)],
        Geometry::Rect(size) => vec![(
            vec![
                origin,
                Point::with_x(size.x),
                size.to_point(),
                Point::with_y(size.y),
                origin,
            ],
            true,
        )],
        Geometry::Curve(curve) => {
            let mut all: Vec<(Vec<Point>, bool)> = Vec::new();
            let mut now: Vec<Point> = Vec::new();
            for item in &curve.0 {
                match *item {
                    CurveItem::Move(p) => {
                        all.push((std::mem::replace(&mut now, vec![p]), false));
                    }
                    CurveItem::Line(p) => {
                        if now.is_empty() {
                            now.push(origin);
                        }
                        now.push(p);
                    }
                    CurveItem::Cubic(c1, c2, p) => {
                        let from = now.last().copied().unwrap_or(origin);
                        if now.is_empty() {
                            now.push(from);
                        }
                        for i in 1..=8 {
                            let t = i as f64 / 8.0;
                            let u = 1.0 - t;
                            now.push(
                                from * (u * u * u)
                                    + c1 * (3.0 * u * u * t)
                                    + c2 * (3.0 * u * t * t)
                                    + p * (t * t * t),
                            );
                        }
                    }
                    CurveItem::Close => {
                        if let Some(first) = now.first().copied() {
                            now.push(first);
                            all.push((std::mem::replace(&mut now, vec![first]), true));
                        }
                    }
                }
            }
            all.push((now, false));
            all.retain(|(points, _)| points.len() > 1);
            for (points, closed) in &mut all {
                let (a, b) = (points[0], points[points.len() - 1]);
                *closed |= points.len() > 3
                    && (a.x - b.x).abs().to_pt() < 0.01
                    && (a.y - b.y).abs().to_pt() < 0.01;
            }
            all
        }
    }
}
