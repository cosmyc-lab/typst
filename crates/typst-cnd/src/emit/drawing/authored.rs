//! What an author says of a drawing with `cnd.graph` and `cnd.chart`: the
//! keys `graph` and `chart` of the `cnd.metadata` state, set before the
//! drawing and removed after it (cnd-sdk spec §6.13, §6.14).
//!
//! It says more than the strokes, and more than what a package tells: the
//! author knows what the drawing means. It belongs to the first figure laid
//! out between the two updates, else to the figure around them, else to the
//! first image between them. With none of these, what is laid out between
//! the updates is a drawing of its own (see [`super::loose`]).

use rustc_hash::{FxHashMap, FxHashSet};
use typst_library::engine::Engine;
use typst_library::foundations::{Dict, NativeElement, Value};
use typst_library::introspection::{Location, Tag};
use typst_library::layout::{Frame, FrameItem};
use typst_library::model::FigureElem;
use typst_library::visualize::ImageElem;

use crate::emit::parts::Parts;
use crate::model::{
    ChartAxis, ChartBody, ChartSeries, Direction, GraphBody, GraphEdge, GraphVertex,
};
use crate::rich_text::RichText;

use super::data::moment;
use super::declared::{array, dict, is_true, said_as, said_in, text, word};
use super::floats::Floats;
use super::structure::{Body, DECLARED, Told, key};

/// The state key of each node an author can write.
pub const KEYS: [&str; 2] = ["graph", "chart"];

/// One thing said, and where.
#[derive(Debug)]
struct Said {
    told: Told,
    /// The update that takes it back.
    end: Option<Location>,
    /// The first figure laid out in it.
    within: Option<Location>,
    /// The innermost figure around it.
    around: Option<Location>,
    /// The first image laid out in it.
    image: Option<Location>,
}

/// What the author said of the drawings of a document.
#[derive(Debug, Default)]
pub struct Authored {
    said: Vec<Said>,
    /// What each update starts to say, by its place in `said`.
    starts: FxHashMap<Location, Vec<usize>>,
}

impl Authored {
    pub fn of(paged: &typst_layout::PagedDocument, engine: &mut Engine) -> Self {
        let mut authored = Self::default();
        let mut before: [Option<Dict>; 2] = Default::default();
        let mut open: [Option<usize>; 2] = Default::default();
        for (location, metadata) in
            crate::metadata::updates(engine, paged.introspector().as_ref())
        {
            for (at, name) in KEYS.into_iter().enumerate() {
                let now = metadata.get(name).ok().and_then(dict).cloned();
                if now == before[at] {
                    continue;
                }
                if let Some(said) = open[at].take() {
                    authored.said[said].end = Some(location);
                }
                before[at].clone_from(&now);
                let read = if at == 0 { graph } else { chart };
                let Some(told) = now.and_then(|now| super::guarded(|| read(&now))?)
                else {
                    continue;
                };
                open[at] = Some(authored.said.len());
                let starts = authored.starts.entry(location).or_default();
                starts.push(authored.said.len());
                authored.said.push(Said {
                    told,
                    end: None,
                    within: None,
                    around: None,
                    image: None,
                });
            }
        }
        if !authored.said.is_empty() {
            let mut walker = Walker {
                authored: &mut authored,
                floats: &Floats::of(paged),
                figures: Vec::new(),
                parts: Parts::default(),
                open: Vec::new(),
            };
            for page in paged.pages() {
                walker.walk(&page.frame);
            }
        }
        authored
    }

    /// What is said of each figure and each image, by its location.
    pub fn owned(&self) -> FxHashMap<Location, Vec<Told>> {
        let mut owned: FxHashMap<Location, Vec<Told>> = FxHashMap::default();
        for said in &self.said {
            if let Some(owner) = said.within.or(said.around).or(said.image) {
                owned.entry(owner).or_default().push(said.told.clone());
            }
        }
        owned
    }

    /// What the update at `location` starts to say of a drawing that is in
    /// no figure of a common kind and is no image, and where it ends.
    pub fn starts_at(&self, location: Location) -> Option<(Vec<Told>, Location)> {
        let said = self.starts.get(&location)?.iter().map(|&at| &self.said[at]);
        let said: Vec<&Said> = said
            .filter(|said| said.within.is_none() && said.image.is_none())
            .collect();
        let end = said.iter().find_map(|said| said.end)?;
        Some((said.iter().map(|said| said.told.clone()).collect(), end))
    }
}

/// Finds the figures and the images each thing is said of.
struct Walker<'a> {
    authored: &'a mut Authored,
    floats: &'a Floats,
    /// The figures the walk is in.
    figures: Vec<Location>,
    parts: Parts<Vec<Location>>,
    /// What is said where the walk is, by its place in `authored.said`.
    open: Vec<usize>,
}

impl Walker<'_> {
    fn walk(&mut self, frame: &Frame) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(group) => {
                    let Some(written) = self.floats.written(group) else {
                        let around = self.parts.enter(group, &mut self.figures);
                        self.walk(&group.frame);
                        self.parts.leave(group, &mut self.figures, around);
                        continue;
                    };
                    let figures =
                        std::mem::replace(&mut self.figures, written.figures.clone());
                    // What is said around the place a float is drawn at is
                    // not said of it.
                    let open = std::mem::take(&mut self.open);
                    self.walk(&group.frame);
                    self.figures = figures;
                    self.open = open;
                }
                FrameItem::Tag(tag @ Tag::Start(inner, _)) => {
                    self.parts.follow(tag, &self.figures);
                    let Some(location) = inner.location() else { continue };
                    let said = &mut self.authored.said;
                    self.open.retain(|&at| said[at].end != Some(location));
                    if let Some(starts) = self.authored.starts.get(&location) {
                        for &at in starts {
                            said[at].around = self.figures.last().copied();
                        }
                        self.open.extend(starts);
                    } else if inner.elem() == FigureElem::ELEM {
                        for &at in &self.open {
                            said[at].within.get_or_insert(location);
                        }
                        self.figures.push(location);
                    } else if inner.elem() == ImageElem::ELEM {
                        for &at in &self.open {
                            said[at].image.get_or_insert(location);
                        }
                    }
                }
                FrameItem::Tag(Tag::End(location, ..)) => {
                    self.figures.retain(|open| open != location);
                }
                _ => {}
            }
        }
    }
}

fn rich(text: String) -> Option<RichText> {
    (!text.is_empty()).then(|| RichText::plain(text))
}

/// The graph an author wrote, in the dictionary form of `cnd.graph`.
fn graph(said: &Dict) -> Option<Told> {
    let mut body = GraphBody::from_origin(DECLARED);
    body.kind = word(said, "kind");
    body.ordered = said.get("ordered").is_ok_and(is_true);
    for vertex in array(said, "vertices").iter().filter_map(dict) {
        let Ok(id) = vertex.get("key") else { continue };
        let id = key(id);
        if body.vertices.iter().any(|vertex| vertex.key == id) {
            continue;
        }
        body.vertices.push(GraphVertex {
            key: id,
            text: rich(text(vertex)),
            kind: word(vertex, "kind"),
            parent: vertex.get("parent").ok().filter(|it| **it != Value::None).map(key),
        });
    }
    for edge in array(said, "edges").iter().filter_map(dict) {
        let (Ok(source), Ok(target)) = (edge.get("source"), edge.get("target")) else {
            continue;
        };
        body.edges.push(GraphEdge {
            source: key(source),
            target: key(target),
            source_port: word(edge, "source_port"),
            target_port: word(edge, "target_port"),
            direction: match word(edge, "direction").as_deref() {
                Some("both") => Direction::Both,
                Some("none") => Direction::None,
                _ => Direction::Forward,
            },
            text: rich(text(edge)),
            kind: word(edge, "kind"),
        });
    }
    // Every name leads to a vertex, and no vertex is in itself.
    let ends = body.edges.iter().flat_map(|edge| [&edge.source, &edge.target]);
    let parents = body.vertices.iter().filter_map(|vertex| vertex.parent.as_ref());
    let named: Vec<String> = ends.chain(parents).cloned().collect();
    for name in named {
        body.vertex(&name, &name);
    }
    for at in 0..body.vertices.len() {
        let mut met = FxHashSet::default();
        let mut inner = Some(&body.vertices[at]);
        while let Some(vertex) = inner
            && met.insert(vertex.key.as_str())
        {
            let parent = vertex.parent.as_ref();
            inner = parent
                .and_then(|parent| body.vertices.iter().find(|it| it.key == *parent));
        }
        if inner.is_some() {
            body.vertices[at].parent = None;
        }
    }
    let text = graph_words(&body);
    let body = body.done()?;
    Some(Told { text, body: Some(body), beside: Vec::new() })
}

fn graph_words(body: &GraphBody) -> String {
    let name = |id: &str| {
        let vertex = body.vertices.iter().find(|vertex| vertex.key == id);
        let text = vertex.and_then(|vertex| vertex.text.as_ref());
        text.map_or(id, |text| text.value.as_str()).to_string()
    };
    let mut parts: Vec<String> = body
        .edges
        .iter()
        .map(|edge| {
            let link = match edge.direction {
                Direction::Forward => "→",
                Direction::Both => "↔",
                Direction::None => "—",
            };
            let label = edge.text.as_ref();
            let label = label.map(|text| format!(" ({})", text.value));
            let label = label.unwrap_or_default();
            format!("{} {link} {}{label}", name(&edge.source), name(&edge.target))
        })
        .collect();
    for vertex in &body.vertices {
        let held = body.vertices.iter();
        let held = held.filter(|inner| inner.parent.as_ref() == Some(&vertex.key));
        let held: Vec<String> = held.map(|inner| name(&inner.key)).collect();
        if !held.is_empty() {
            parts.push(format!("{} contains {}", name(&vertex.key), held.join(", ")));
        } else if vertex.parent.is_none()
            && !body
                .edges
                .iter()
                .any(|edge| edge.source == vertex.key || edge.target == vertex.key)
        {
            parts.push(name(&vertex.key));
        }
    }
    parts.join("; ")
}

/// The chart an author wrote, in the dictionary form of `cnd.chart`.
fn chart(said: &Dict) -> Option<Told> {
    let mut axes: Vec<ChartAxis> = Vec::new();
    for (at, axis) in array(said, "axes").iter().filter_map(dict).enumerate() {
        let own = axis.get("key").ok().map(key);
        let own = own.filter(|own| axes.iter().all(|axis| axis.key != *own));
        axes.push(ChartAxis {
            key: own.unwrap_or_else(|| format!("axis {at}")),
            text: rich(text(axis)),
            unit: Some(said_in(axis, "unit")).filter(|unit| !unit.is_empty()),
            scale: word(axis, "scale"),
        });
    }
    let mut series: Vec<ChartSeries> = Vec::new();
    for one in array(said, "series").iter().filter_map(dict) {
        let points = array(one, "points");
        let points = points.iter().filter_map(|point| match point {
            Value::Array(point) => Some(point.iter().map(value).collect()),
            _ => None,
        });
        series.push(ChartSeries {
            text: rich(text(one)),
            kind: word(one, "kind"),
            points: points.collect(),
        });
    }
    // One value per axis, in every point.
    let points = || series.iter().flat_map(|one| &one.points);
    for at in axes.len()..points().map(Vec::len).max().unwrap_or(0) {
        let key = format!("axis {at}");
        axes.push(ChartAxis { key, ..Default::default() });
    }
    for point in series.iter_mut().flat_map(|one| &mut one.points) {
        point.resize(axes.len(), serde_json::Value::Null);
    }
    // An axis of numbers takes no word.
    for (at, axis) in axes.iter_mut().enumerate() {
        let mut points = series.iter().flat_map(|one| &one.points);
        if matches!(axis.scale.as_deref(), Some("linear" | "log"))
            && points.any(|point| point[at].is_string())
        {
            axis.scale = None;
        }
    }
    let title = rich(said_in(said, "title"));
    if axes.is_empty() && series.is_empty() && title.is_none() {
        return None;
    }
    let body = ChartBody { title, origin: Some(DECLARED.into()), axes, series };
    let text = chart_words(&body);
    Some(Told {
        text,
        body: Some(Body::Chart(body)),
        beside: Vec::new(),
    })
}

fn chart_words(body: &ChartBody) -> String {
    let plain = |text: &Option<RichText>| {
        text.as_ref().map(|text| text.value.clone()).unwrap_or_default()
    };
    let axes = body.axes.iter().filter_map(|axis| {
        let unit = axis.unit.as_ref().map(|unit| format!(" ({unit})"));
        let named = format!("{}{}", plain(&axis.text), unit.unwrap_or_default());
        (!named.is_empty()).then(|| format!("Axis: {}", named.trim()))
    });
    let series = body.series.iter().map(|one| {
        let points = one.points.iter().map(|point| {
            let values = point.iter().map(|value| match value {
                serde_json::Value::String(word) => word.clone(),
                serde_json::Value::Null => "none".into(),
                value => value.to_string(),
            });
            format!("({})", values.collect::<Vec<_>>().join(", "))
        });
        let points = points.collect::<Vec<_>>().join(", ");
        let name = plain(&one.text);
        if name.is_empty() { points } else { format!("{name}: {points}") }
    });
    let title = Some(plain(&body.title)).filter(|title| !title.is_empty());
    let parts: Vec<String> = title.into_iter().chain(axes).chain(series).collect();
    parts.join(". ")
}

/// A value of a point, as the author gave it.
fn value(said: &Value) -> serde_json::Value {
    match said {
        Value::None => serde_json::Value::Null,
        Value::Int(number) => (*number).into(),
        Value::Float(number) => number_of(*number),
        Value::Decimal(number) => {
            number.to_string().parse().map_or(serde_json::Value::Null, number_of)
        }
        Value::Datetime(date) => moment(date).into(),
        other => {
            let words = said_as(other);
            if words.is_empty() { key(other).into() } else { words.trim().into() }
        }
    }
}

/// A whole number is written without its `.0`.
fn number_of(number: f64) -> serde_json::Value {
    if number.fract() == 0.0 && number.abs() < 1e15 {
        return (number as i64).into();
    }
    serde_json::Number::from_f64(number).map_or(serde_json::Value::Null, Into::into)
}
