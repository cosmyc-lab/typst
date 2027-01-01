//! What a drawing holds, as data: the body of a `graph` or a `chart` node
//! (cnd-sdk proposal 0014), next to the words that say the same.
//!
//! The readers that know the vertices, the links or the values of a drawing
//! give both. The others give words only, and the node of the figure then
//! says them in its `description`, as it always did.

use typst_library::foundations::Value;

use crate::model::{
    ChartAxis, ChartBody, ChartSeries, GraphBody, GraphEdge, GraphVertex,
};
use crate::rich_text::RichText;

/// How far to trust a structure.
pub const DECLARED: &str = "declared";
pub const PARSED: &str = "parsed";
pub const MEASURED: &str = "measured";

#[derive(Debug, Clone)]
pub enum Body {
    Graph(GraphBody),
    Chart(ChartBody),
}

/// What one reader says: its words, the structure behind them where it knows
/// it, and the words that the structure does not hold.
#[derive(Debug, Clone, Default)]
pub struct Told {
    pub text: String,
    pub body: Option<Body>,
    pub beside: Vec<String>,
}

impl From<String> for Told {
    fn from(text: String) -> Self {
        Self { beside: vec![text.clone()], text, body: None }
    }
}

/// A drawing as its nodes, and what is left to say in words.
#[derive(Debug, Clone, Default)]
pub struct Structured {
    pub bodies: Vec<Body>,
    pub beside: Vec<String>,
}

impl Structured {
    pub fn add(&mut self, body: Option<Body>, beside: Vec<String>) {
        self.bodies.extend(body);
        self.beside.extend(beside);
    }

    /// The words left, in one line.
    pub fn words(&self) -> Option<String> {
        (!self.beside.is_empty()).then(|| self.beside.join(". "))
    }
}

fn plain(text: &str) -> Option<RichText> {
    (!text.is_empty()).then(|| RichText::plain(text))
}

impl GraphBody {
    pub fn from_origin(origin: &str) -> Self {
        Self { origin: Some(origin.into()), ..Self::default() }
    }

    /// Add a vertex, once by key.
    pub fn vertex(&mut self, key: &str, text: &str) -> &mut GraphVertex {
        let found = self.vertices.iter().position(|vertex| vertex.key == key);
        let at = found.unwrap_or_else(|| {
            let text = plain(text);
            self.vertices.push(GraphVertex {
                key: key.into(),
                text,
                ..Default::default()
            });
            self.vertices.len() - 1
        });
        &mut self.vertices[at]
    }

    pub fn edge(&mut self, source: &str, target: &str, text: &str) -> &mut GraphEdge {
        self.edges.push(GraphEdge {
            source: source.into(),
            target: target.into(),
            text: plain(text),
            ..Default::default()
        });
        self.edges.last_mut().expect("just pushed")
    }

    /// The body, unless it ties and holds nothing.
    pub fn done(self) -> Option<Body> {
        (!self.vertices.is_empty()).then_some(Body::Graph(self))
    }
}

impl ChartBody {
    pub fn from_origin(origin: &str) -> Self {
        let axis = |key: &str| ChartAxis { key: key.into(), ..Default::default() };
        Self {
            origin: Some(origin.into()),
            axes: vec![axis("x"), axis("y")],
            ..Self::default()
        }
    }

    pub fn title(&mut self, text: &str) {
        self.title = plain(text);
    }

    pub fn name(&mut self, axis: usize, text: &str) {
        self.axes[axis].text = plain(text);
    }

    pub fn series(&mut self, name: &str, kind: &str, points: Vec<[String; 2]>) {
        let points = points
            .into_iter()
            .map(|point| point.map(|said| value(&said)).to_vec());
        self.series.push(ChartSeries {
            text: plain(name),
            kind: Some(kind.into()),
            points: points.collect(),
        });
    }

    pub fn done(mut self) -> Option<Body> {
        for at in 0..self.axes.len() {
            self.lift_unit(at);
        }
        (!self.series.is_empty()).then_some(Body::Chart(self))
    }

    /// Values that all end with one unit (`62 %`) are numbers on an axis
    /// that has this unit.
    fn lift_unit(&mut self, at: usize) {
        let points = || self.series.iter().flat_map(|series| &series.points);
        let split = |point: &Vec<serde_json::Value>| {
            let said = point[at].as_str()?;
            let end = said.find(|c: char| !(c.is_ascii_digit() || ".-−".contains(c)))?;
            let (number, unit) = (value(&said[..end]), said[end..].trim());
            let is_unit = ["%", "‰", "°", "°C", "°F", "€", "$", "£"].contains(&unit);
            (number.is_number() && is_unit).then(|| (number, unit.to_string()))
        };
        let Some(split) = points().map(split).collect::<Option<Vec<_>>>() else { return };
        let Some((_, unit)) = split.first().cloned() else { return };
        if self.axes[at].unit.is_some() || split.iter().any(|(_, other)| *other != unit) {
            return;
        }
        self.axes[at].unit = Some(unit);
        let points = self.series.iter_mut().flat_map(|series| &mut series.points);
        for (point, (number, _)) in points.zip(split) {
            point[at] = number;
        }
    }
}

/// A value as said: a number where it is one, else its words.
fn value(said: &str) -> serde_json::Value {
    let said = said.trim_start_matches(['≈', '=', ' ']);
    if let Ok(whole) = said.parse::<i64>() {
        return whole.into();
    }
    let number = said.replace('−', "-").parse::<f64>().ok();
    match number.and_then(serde_json::Number::from_f64) {
        Some(number) => number.into(),
        None => said.into(),
    }
}

/// The text of a key, whatever the package counts its nodes with.
pub fn key(value: &Value) -> String {
    match value {
        Value::Str(key) => key.to_string(),
        other => {
            use typst_library::foundations::Repr;
            other.repr().to_string()
        }
    }
}
