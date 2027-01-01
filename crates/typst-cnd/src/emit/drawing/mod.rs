//! What a drawing says, read off its laid-out frame.
//!
//! A figure whose body is a drawing (see `Ancestry::is_drawing`) has no
//! nodes: its content is shapes and scattered texts. This module reads them
//! back the way a person does, whatever made them (`place`, a diagram
//! package, a plotting package): boxes with a text are nodes, strokes that
//! run from one to the other are links, bars and curves next to an axis are
//! values. The result is one line of text.
//!
//! - [`collect`]: the drawing's primitives, in page coordinates;
//! - [`authored`]: what its author says of it;
//! - [`declared`]: what the package that drew it says of it;
//! - [`dot`]: a graph, by its source in DOT;
//! - [`data`]: a chart, by the data its package was given;
//! - [`floats`]: which figure the body of a float belongs to;
//! - [`loose`]: the drawings outside any figure;
//! - [`sequence`]: messages between lifelines, in order;
//! - [`calendar`]: tasks on a scale of dates;
//! - [`schedule`]: tasks under their periods, dates along a line;
//! - [`signs`]: the signs and variations of a function;
//! - [`family`]: squares and circles, their unions and their children;
//! - [`flows`]: bands from bar to bar, as thick as what they carry;
//! - [`nest`]: the steps, loops and choices of a structogram;
//! - [`legend`]: the parts of a picture, named by lines to them;
//! - [`levels`]: levels of energy and what fills them;
//! - [`spans`]: boxes on a scale of numbers, in named rows;
//! - [`sets`]: circles that overlap;
//! - [`chart`]: bars, curves and points read against their axes;
//! - [`structure`]: the same as data, for a `graph` or a `chart` node;
//! - [`records`]: boxes side by side that are one node;
//! - [`graph`]: nodes, groups and links.
//!
//! The reading is geometric, so it never says more than the page shows. What
//! it does not understand, it lists as plain labels.

mod authored;
mod calendar;
mod cells;
mod chart;
mod collect;
mod data;
mod declared;
mod dot;
mod family;
mod fields;
mod floats;
mod flows;
mod geom;
mod graph;
mod intervals;
mod legend;
mod levels;
mod loose;
mod mermaid;
mod nest;
mod records;
mod schedule;
mod sequence;
mod sets;
mod signals;
mod signs;
mod spans;
mod stops;
mod strips;
mod structure;
mod turns;
mod vectors;

use ecow::EcoString;
use rustc_hash::{FxHashMap, FxHashSet};
use typst_library::foundations::Content;
use typst_library::introspection::Location;

pub use authored::{Authored, KEYS as AUTHORED_KEYS};
pub use collect::{Drawing, Extent};
pub use declared::Quiet;
pub use floats::Floats;
pub use loose::{Loose, read_loose};
pub use structure::{Body, Structured, Told};

/// Whether `content` gives the source of the image that follows, and it is
/// understood.
pub fn says_image(content: &Content) -> bool {
    declared::image(content).is_some()
}

/// What was read off a drawing.
#[derive(Debug, Clone)]
pub struct Reading {
    pub text: EcoString,
    /// Whether links or values were found, not only labels.
    pub understood: bool,
    /// Whether its texts are sentences with a word lit or framed.
    pub is_prose: bool,
    /// The part that says links or values, the groups and the lone labels
    /// left out; `None` when there is none.
    pub tied: Option<EcoString>,
    /// The same as nodes, and the words these leave out. Without a node, the
    /// words are the whole text.
    pub structured: Structured,
}

impl Reading {
    /// Whether it is a text with a stroke or two in it, a page to sign or a
    /// theorem with an arrow, rather than a drawing.
    pub fn is_mostly_text(&self) -> bool {
        let is_sentence = |text: &str| text.split_whitespace().count() >= 8;
        let Some(tied) = &self.tied else {
            // A frame around a sentence is no group of named things.
            return self.text.split("; ").any(|part| {
                part.split_once(" contains ").is_some_and(|(name, held)| {
                    is_sentence(name) || held.split(", ").any(is_sentence)
                })
            });
        };
        let rest = self.text.replacen(tied.as_str(), "", 1);
        rest.chars().count() > 3 * tied.chars().count() + 200
            || (!tied.contains("; ") && rest.split("; ").any(is_sentence))
    }

    /// Whether its boxes hold several lines each, as cards do: paragraphs
    /// keep their words in order, formulas among them, and say as much.
    pub fn is_of_cards(&self) -> bool {
        let Some(tied) = &self.tied else { return false };
        tied.matches(" / ").count() > 2 * (tied.matches("; ").count() + 1)
    }
}

/// The reading of each figure of `paged`, by its location, of what `extent`
/// gives for it, and that of each image outside these figures.
/// A drawing without any text says nothing and is left out.
pub fn read_all(
    paged: &typst_layout::PagedDocument,
    extent: impl Fn(Location) -> Option<Extent>,
    authored: &FxHashMap<Location, Vec<Told>>,
) -> [FxHashMap<Location, Reading>; 2] {
    collect::drawings(paged, extent, authored).map(|found| {
        found
            .into_iter()
            .filter_map(|(location, drawing)| Some((location, read(drawing)?)))
            .collect()
    })
}

/// Whether `text` is atoms, as at the corner of a molecule: "OH", "NH2",
/// "O^−".
fn is_atoms(text: &str) -> bool {
    let is_mark = |c: char| c.is_ascii_digit() || "^_+−-–⊕⊖•()".contains(c);
    text.starts_with(|c: char| c.is_ascii_uppercase())
        && text
            .trim_end_matches(is_mark)
            .split_inclusive(|c: char| c.is_ascii_uppercase())
            .skip(1)
            .all(|part| part.chars().filter(|&c| !is_mark(c)).count() <= 2)
}

/// What one drawing says. A fault in the reading of a figure never costs the
/// document: its texts are given as they are.
fn read(drawing: Drawing) -> Option<Reading> {
    let spare = drawing.clone();
    guarded(|| understand(drawing)).unwrap_or_else(|| {
        let text = spare.rest()?;
        let structured = Structured {
            beside: vec![text.clone()],
            ..Structured::default()
        };
        Some(Reading {
            text: text.into(),
            understood: false,
            is_prose: spare.is_prose,
            tied: None,
            structured,
        })
    })
}

/// What `reading` gives, `None` when it panics.
fn guarded<T>(reading: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(reading)).ok()
}

/// The reading of a drawing: what made it first, then its strokes.
fn understand(mut drawing: Drawing) -> Option<Reading> {
    // Its author knows better than what made it.
    let is_authored = !drawing.authored.is_empty();
    if is_authored {
        drawing.declared = std::mem::take(&mut drawing.authored);
    }
    // What made it knows better than its strokes.
    if !drawing.declared.is_empty() {
        // The parts of a whole speak too: the molecules of a reaction.
        let declared = std::mem::take(&mut drawing.declared);
        let is_part = |(i, part): (usize, &Told)| {
            declared.iter().enumerate().any(|(j, whole)| {
                j != i
                    && whole.text.contains(part.text.as_str())
                    && (whole.text != part.text || j < i)
            })
        };
        let whole: Vec<&Told> = declared
            .iter()
            .enumerate()
            .filter(|&(i, part)| !is_part((i, part)))
            .map(|(_, part)| part)
            .collect();
        let mut structured = Structured::default();
        for part in &whole {
            structured.add(part.body.clone(), part.beside.clone());
        }
        let is_chart = |body: &Body| matches!(body, Body::Chart(_));
        let has_chart = structured.bodies.iter().any(is_chart);
        let whole: Vec<&str> = whole.iter().map(|part| part.text.as_str()).collect();
        let mut text = whole.join(". ");
        let tied = Some(text.as_str().into());
        // A note written over the drawing is not the package's to say.
        fn words(text: &str) -> impl Iterator<Item = &str> {
            text.split(|c: char| !c.is_alphanumeric())
                .filter(|word| !word.is_empty())
        }
        let said: FxHashSet<&str> = words(&text).collect();
        let run: String = words(&text).collect();
        for label in &mut drawing.labels {
            let is_run = || {
                let label: String = words(&label.text).collect();
                label.chars().count() > 2 && run.contains(&label)
            };
            // The ports of a record are written out, and mean nothing there.
            let is_port = |word: &str| label.text.contains(&format!("<{word}>"));
            // The numbers along the axes of a chart its author wrote.
            let is_tick = || {
                is_authored
                    && has_chart
                    && !label.text.contains(|c: char| c.is_alphabetic())
            };
            label.used = words(&label.text)
                .all(|word| said.contains(word) || is_port(word))
                || is_run()
                || is_tick()
                || (text.contains("SMILES ") && is_atoms(&label.text));
        }
        if let Some(rest) = drawing.rest() {
            let rest = format!("Also written: {rest}");
            text.push_str(&format!(". {rest}"));
            structured.beside.push(rest);
        }
        let text = text.into();
        return Some(Reading {
            text,
            understood: true,
            is_prose: false,
            tied,
            structured,
        });
    }
    // The lines of a program or a proof are read in their order.
    if drawing.is_listing {
        let is_prose = drawing.is_prose;
        let text = drawing.lines()?.into();
        return Some(Reading {
            text,
            understood: false,
            is_prose,
            tied: None,
            structured: Structured::default(),
        });
    }
    strips::measure(&mut drawing);
    // The drawings of one kind first; what they are is plain when they are.
    let special = signs::read(&mut drawing)
        .or_else(|| intervals::read(&mut drawing))
        .or_else(|| turns::read(&mut drawing))
        .or_else(|| sequence::read(&mut drawing))
        .or_else(|| signals::read(&mut drawing))
        .or_else(|| fields::read(&mut drawing))
        .or_else(|| calendar::read(&mut drawing))
        .or_else(|| schedule::read(&mut drawing))
        .or_else(|| family::read(&mut drawing))
        .or_else(|| stops::read(&mut drawing))
        .or_else(|| strips::read(&mut drawing))
        .or_else(|| flows::read(&mut drawing))
        .or_else(|| sets::read(&mut drawing))
        .or_else(|| nest::read(&mut drawing))
        .or_else(|| cells::read(&mut drawing))
        .or_else(|| levels::read(&mut drawing))
        .or_else(|| spans::read(&mut drawing))
        .or_else(|| legend::read(&mut drawing));
    let chart = special.is_none().then(|| chart::read(&mut drawing)).flatten();
    let mut structured = Structured::default();
    structured.beside.extend(special.clone());
    let chart = chart.map(|told| {
        structured.add(told.body, told.beside);
        told.text
    });
    let line = (special.is_none() && chart.is_none())
        .then(|| vectors::read(&mut drawing).or_else(|| schedule::line(&mut drawing)))
        .flatten();
    let mut records = None;
    let graph = (special.is_none() && line.is_none())
        .then(|| {
            if chart.is_none() {
                records::join(&mut drawing);
                records = records::stacks(&mut drawing);
            }
            graph::read(&mut drawing, chart.is_some())
        })
        .flatten();
    let tied: Vec<&str> = [&special, &chart, &line, &records]
        .into_iter()
        .chain(graph.as_ref().map(|graph| &graph.links))
        .filter_map(Option::as_deref)
        .collect();
    let tied = (!tied.is_empty()).then(|| tied.join(". ").into());
    structured.beside.extend(line.clone());
    let graph = graph.map(|graph| {
        let beside = if graph.body.is_none() { vec![graph.text.clone()] } else { vec![] };
        structured.add(graph.body, beside);
        graph.text
    });
    structured.beside.extend(records.clone());
    let found: Vec<String> =
        [special, chart, line, graph, records].into_iter().flatten().collect();
    let understood = !found.is_empty();
    let rest = drawing.rest();
    structured.beside.extend(rest.clone());
    let parts: Vec<String> = found.into_iter().chain(rest).collect();
    (!parts.is_empty()).then(|| Reading {
        text: parts.join(". ").into(),
        understood,
        is_prose: drawing.is_prose,
        tied,
        structured,
    })
}
