//! What a drawing says of itself: the value of a `metadata` element labelled
//! `<cnd-graph>`, set beside it by the authoring package or by an adapter of
//! the package that drew it (see `typst_eval::adapt`).

use rustc_hash::FxHashMap;
use typst_library::foundations::{Array, Content, Dict, SequenceElem, StyledElem, Value};
use typst_library::introspection::{MetadataElem, Tag};
use typst_library::math::EquationElem;
use typst_library::text::SpaceElem;

use crate::emit::extract::extract_text;
use crate::emit::linear::math_linear;
use crate::model::{Direction, GraphBody};

use super::structure::{DECLARED, Told, key};

/// The label of the element.
const LABEL: &str = "cnd-graph";

/// The source of the image that follows, in words, if `content` declares it:
/// a drawing written in a language of its own, which the package turns into
/// one image.
pub fn image(content: &Content) -> Option<Told> {
    let said = declared(content)?;
    super::guarded(|| match word(said, "mermaid") {
        Some(source) => super::mermaid::read(&source).map(Told::from),
        None => super::dot::read(said),
    })?
}

/// What `content` declares, if it is such an element.
fn declared(content: &Content) -> Option<&Dict> {
    let value = &content.to_packed::<MetadataElem>()?.value;
    let Value::Dict(said) = value else { return None };
    (content.label()?.resolve().as_str() == LABEL).then_some(said)
}

/// The label of a mark that opens or closes a part of the page: "quiet" when
/// what was declared says all of it, "read" for what is read in such a part
/// after all, "end" to close either.
const SCOPE: &str = "cnd-scope";

/// Whether what the page shows was already said (see [`SCOPE`]).
#[derive(Debug, Default)]
pub struct Quiet(Vec<bool>);

impl Quiet {
    /// Follow a tag of the frames.
    pub fn follow(&mut self, tag: &Tag) {
        let Tag::Start(content, _) = tag else { return };
        let Some(mark) = content.to_packed::<MetadataElem>() else { return };
        if content.label().is_none_or(|label| label.resolve().as_str() != SCOPE) {
            return;
        }
        match &mark.value {
            Value::Str(mark) if mark.as_str() == "end" => {
                self.0.pop();
            }
            Value::Str(mark) => self.0.push(mark.as_str() == "quiet"),
            _ => {}
        }
    }

    pub fn is_on(&self) -> bool {
        self.0.last().is_some_and(|is_quiet| *is_quiet)
    }
}

/// The graph or the chart `content` declares, in words, if it is such an
/// element.
pub fn graph(content: &Content) -> Option<Told> {
    let said = declared(content)?;
    super::guarded(|| tell(said))?
}

fn tell(said: &Dict) -> Option<Told> {
    if let Ok(Value::Dict(chart)) = said.get("chart") {
        return Some(super::data::read(chart));
    }
    let vertices = array(said, "vertices");
    let vertices: Vec<(&Dict, String)> = named(vertices.iter().filter_map(dict));
    let named = |key: &Value| {
        let mut vertices = vertices.iter();
        let found = vertices.find(|(vertex, _)| vertex.get("key").ok() == Some(key));
        found.map(|(_, name)| name.clone())
    };
    let end = |edge: &Dict, field: &str| edge.get(field).ok().and_then(named);
    let mut told = Vec::new();
    let mut tied = Vec::new();
    let mut body = GraphBody::from_origin(DECLARED);
    // A vertex without a name is there for the strokes only.
    let known =
        |value: &Value| named(value).filter(|name| !name.is_empty()).map(|_| key(value));
    for (vertex, name) in &vertices {
        if let (Ok(id), false) = (vertex.get("key"), name.is_empty()) {
            body.vertex(&key(id), &text(vertex));
        }
    }
    for edge in array(said, "edges").iter().filter_map(dict) {
        let label = text(edge);
        let id = |field: &str| edge.get(field).ok().and_then(known);
        let mut ids = [id("from"), id("to")];
        for id in &mut ids {
            if id.is_none() {
                let free = format!("free {}", told.len());
                body.vertex(&free, &label);
                *id = Some(free);
            }
        }
        let is_free = ids.iter().flatten().any(|id| id.starts_with("free "));
        let words = if is_free { String::new() } else { label.clone() };
        let (from, to, label) = match (end(edge, "from"), end(edge, "to")) {
            (Some(from), Some(to)) => (from, to, label),
            // An arrow from nowhere says where it all starts.
            (None, Some(to)) if !label.is_empty() => (label, to, String::new()),
            (Some(from), None) if !label.is_empty() => (from, label, String::new()),
            // Tied to a mere point, or to a shape without a name: only the
            // strokes tell what it leads to.
            _ => return None,
        };
        if from.is_empty() || to.is_empty() || edge.get("branch").is_ok_and(is_true) {
            return None;
        }
        let marks = array(edge, "marks");
        let (start, stop) = (Mark::at(&marks, 0.0), Mark::at(&marks, 1.0));
        let link = match (start.kind.as_str(), stop.kind.as_str()) {
            ("head", "head") => format!("{from} ↔ {to}"),
            ("bar", "head") => format!("{from} ↦ {to}"),
            (_, "head") => format!("{from} → {to}"),
            ("head", _) => format!("{to} → {from}"),
            (_, "bar") => format!("{from} ⊣ {to}"),
            ("bar", _) => format!("{to} ⊣ {from}"),
            _ => format!("{from} — {to}"),
        };
        let counts = (start.count.is_some() || stop.count.is_some()).then(|| {
            let [start, stop] =
                [&start, &stop].map(|m| m.count.as_deref().unwrap_or("1"));
            format!(", {start} to {stop}")
        });
        let label = if label.is_empty() { label } else { format!(" ({label})") };
        let counts = counts.unwrap_or_default();
        let words = format!("{words}{counts}");
        let [Some(source), Some(target)] = &ids else { continue };
        let is_turned = matches!(
            (start.kind.as_str(), stop.kind.as_str()),
            ("head", kind) if kind != "head"
        ) || (start.kind == "bar"
            && !matches!(stop.kind.as_str(), "head" | "bar"));
        let (source, target) =
            if is_turned { (target, source) } else { (source, target) };
        let tie = body.edge(source, target, words.trim_start_matches(", "));
        match (start.kind.as_str(), stop.kind.as_str()) {
            ("head", "head") => tie.direction = Direction::Both,
            (_, "head") | ("head", _) => {}
            (_, "bar") | ("bar", _) => tie.kind = Some("inhibits".into()),
            _ => tie.direction = Direction::None,
        }
        told.push(format!("{link}{label}{counts}"));
        tied.extend([from, to]);
    }
    let mut circuit = GraphBody::from_origin(DECLARED);
    circuit.kind = Some("circuit".into());
    told.extend(components(said, &mut circuit));
    let says: Vec<String> = array(said, "says").iter().filter_map(sentence).collect();
    told.extend(says.clone());
    let is_circuit = matches!(said.get("nets"), Ok(Value::Array(_)));
    let vertices = || vertices.iter().filter(|_| !is_circuit);
    told.extend(
        vertices()
            .map(|(_, name)| name.clone())
            .filter(|name| !name.is_empty() && !tied.contains(name)),
    );
    let double: Vec<String> = vertices()
        .filter(|(vertex, _)| vertex.get("double").is_ok_and(is_true))
        .map(|(_, name)| name.clone())
        .collect();
    for (vertex, _) in
        vertices().filter(|(vertex, _)| vertex.get("double").is_ok_and(is_true))
    {
        if let Some(id) = vertex.get("key").ok().and_then(known) {
            body.vertex(&id, "").kind = Some("double outline".into());
        }
    }
    if !double.is_empty() {
        told.push(format!("Double outline: {}", double.join(", ")));
    }
    for (i, group) in array(said, "groups").iter().filter_map(dict).enumerate() {
        let held: Vec<String> = array(group, "holds").iter().filter_map(named).collect();
        let name = text(group);
        if !name.is_empty() && !held.is_empty() {
            told.push(format!("{name} contains {}", held.join(", ")));
            let group_id = format!("group {i}");
            let whole = if is_circuit { &mut circuit } else { &mut body };
            whole.vertex(&group_id, &name);
            for id in array(group, "holds").iter().filter_map(known) {
                whole.vertex(&id, "").parent = Some(group_id.clone());
            }
        }
    }
    let text = (!told.is_empty()).then(|| told.join("; "))?;
    let body = if is_circuit { circuit.done() } else { body.done() };
    Some(match body {
        Some(body) => Told { text, body: Some(body), beside: says },
        None => text.into(),
    })
}

/// The vertices with their names, told apart by a number when two read the
/// same.
fn named<'a>(vertices: impl Iterator<Item = &'a Dict>) -> Vec<(&'a Dict, String)> {
    let read: Vec<(&Dict, String)> =
        vertices.map(|vertex| (vertex, text(vertex))).collect();
    let name = |(i, (vertex, text)): (usize, &(&'a Dict, String))| {
        let same = |other: &&(&Dict, String)| other.1 == *text;
        if text.is_empty() || read.iter().filter(same).count() < 2 {
            return (*vertex, text.clone());
        }
        let rank = read[..=i].iter().filter(same).count();
        (*vertex, format!("{text} [{rank}]"))
    };
    read.iter().enumerate().map(name).collect()
}

/// A sentence, given as its pieces: words of the adapter, content of the
/// document.
fn sentence(pieces: &Value) -> Option<String> {
    let Value::Array(pieces) = pieces else { return None };
    let said: String = pieces.iter().map(said_as).collect();
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    (!said.is_empty()).then_some(said)
}

/// A circuit: its components, then what each connection joins.
fn components(said: &Dict, body: &mut GraphBody) -> Vec<String> {
    let vertices = array(said, "vertices");
    let mut told = Vec::new();
    let mut lone = Vec::new();
    let mut names = FxHashMap::default();
    for (vertex, name) in named(vertices.iter().filter_map(dict)) {
        let (key, Some(kind)) = (word(vertex, "key"), word(vertex, "kind")) else {
            continue;
        };
        let note = said_in(vertex, "note");
        let what = component(&word(vertex, "form").unwrap_or_else(|| kind.clone()));
        let words = if note == name { String::new() } else { note.clone() };
        let words = format!("{} {words}", text(vertex));
        if let Some(key) = &key {
            let part = body.vertex(key, words.trim());
            part.kind = Some(what.clone()).filter(|what| !what.is_empty());
        }
        let note = if note.is_empty() || note == name {
            String::new()
        } else {
            format!(" {note}")
        };
        let name = if name.is_empty() {
            what
        } else if what.is_empty() || what.eq_ignore_ascii_case(&name) {
            // A box says no more than its name.
            lone.push(name.clone());
            name
        } else {
            told.push(format!("{name}: {what}{note}"));
            name
        };
        names.insert(key, (name, kind));
    }
    for net in &array(said, "nets") {
        let (net, about) = match net {
            Value::Array(net) => (net.clone(), None),
            Value::Dict(about) => (array(about, "ends"), Some(about)),
            _ => continue,
        };
        // Those the connection leaves from, then those it leads to.
        let mut sides: [Vec<String>; 2] = Default::default();
        let mut ends: [Vec<(String, Option<String>)>; 2] = Default::default();
        let is_directed =
            about.is_some_and(|about| about.get("directed").is_ok_and(is_true));
        for end in net.iter().filter_map(dict) {
            let id = word(end, "vertex");
            let Some((name, kind)) = names.get(&id) else { continue };
            lone.retain(|other| other != name);
            let is_to = is_directed && word(end, "side").as_deref() == Some("to");
            let port = word(end, "port").and_then(|port| terminal(kind, &port));
            let end = match &port {
                Some(port) => format!("{name} ({port})"),
                None => name.clone(),
            };
            // A symbol met by the side is met by the terminal there.
            let known =
                |other: &String| *other == end || other.starts_with(&format!("{end} ("));
            if !sides.iter().flatten().any(known) {
                sides[usize::from(is_to)].push(end);
                ends[usize::from(is_to)].extend(id.map(|id| (id, port)));
            }
        }
        let label = about.map(text).unwrap_or_default();
        let note = if label.is_empty() { String::new() } else { format!(" ({label})") };
        join(body, &ends, &label);
        let [from, to] = &sides;
        match (from.as_slice(), to.as_slice()) {
            ([], []) => {}
            // It leaves the drawing, under its name.
            ([end], []) | ([], [end]) => {
                if !label.is_empty() {
                    told.push(format!("{end} — {label}"));
                }
            }
            ([a, b], []) | ([], [a, b]) => told.push(format!("{a} — {b}{note}")),
            (all, []) | ([], all) => {
                told.push(format!("Joined: {}{note}", all.join(", ")));
            }
            (from, to) => {
                told.push(format!("{} → {}{note}", from.join(", "), to.join(", ")));
            }
        }
    }
    told.extend(lone);
    told
}

/// Tie the ends of one connection: two by an edge, more by a junction.
fn join(body: &mut GraphBody, ends: &[Vec<(String, Option<String>)>; 2], label: &str) {
    let is_directed = ends.iter().all(|side| !side.is_empty());
    let direction = if is_directed { Direction::Forward } else { Direction::None };
    let all: Vec<_> = ends.iter().flatten().collect();
    match all.as_slice() {
        [] => {}
        // It leaves the drawing, under its name.
        [(id, port)] => {
            if !label.is_empty() {
                let out = format!("net {}", body.edges.len());
                body.vertex(&out, label);
                let tie = body.edge(id, &out, "");
                tie.source_port.clone_from(port);
                tie.direction = Direction::None;
            }
        }
        [a, b] => {
            let tie = body.edge(&a.0, &b.0, label);
            tie.source_port.clone_from(&a.1);
            tie.target_port.clone_from(&b.1);
            tie.direction = direction;
        }
        _ => {
            let hub = format!("net {}", body.edges.len());
            body.vertex(&hub, label).kind = Some("junction".into());
            for (i, side) in ends.iter().enumerate() {
                for (id, port) in side {
                    let is_out = is_directed && i == 1;
                    let (from, to) = if is_out { (&hub, id) } else { (id, &hub) };
                    let tie = body.edge(from, to, "");
                    let end =
                        if is_out { &mut tie.target_port } else { &mut tie.source_port };
                    end.clone_from(port);
                    tie.direction = direction;
                }
            }
        }
    }
}

/// The name of a terminal, where it tells something: the two ends of a
/// resistor are the same.
fn terminal(kind: &str, port: &str) -> Option<String> {
    let name = match (kind, port) {
        ("diode", "in") => "anode",
        ("diode", "out") => "cathode",
        ("bjt", "b" | "base") => "base",
        ("bjt", "c") => "collector",
        ("bjt", "e") => "emitter",
        ("mosfet" | "jfet", "g") => "gate",
        ("mosfet" | "jfet", "d") => "drain",
        ("mosfet" | "jfet", "s") => "source",
        ("opamp" | "logic" | "mcu" | "converter" | "flipflop" | "block", port) => port,
        (_, "in" | "out" | "") => return None,
        (_, port) => port,
    };
    (!name.is_empty()).then(|| name.into())
}

/// The name of a kind of component, from the one its package gives it.
fn component(kind: &str) -> String {
    match kind {
        "block" => "",
        "alu" => "ALU",
        "extender" => "bit extender",
        "gate-and" | "iec-gate-and" => "AND gate",
        "gate-nand" | "iec-gate-nand" => "NAND gate",
        "gate-or" | "iec-gate-or" => "OR gate",
        "gate-nor" | "iec-gate-nor" => "NOR gate",
        "gate-xor" | "iec-gate-xor" => "XOR gate",
        "gate-xnor" | "iec-gate-xnor" => "XNOR gate",
        "gate-buf" | "iec-gate-buf" => "buffer",
        "gate-not" | "iec-gate-not" => "NOT gate",
        "led" => "LED",
        "npn" => "NPN transistor",
        "pnp" => "PNP transistor",
        "nmos" | "nmosd" => "NMOS transistor",
        "pmos" | "pmosd" => "PMOS transistor",
        "njfet" => "N-channel JFET transistor",
        "pjfet" => "P-channel JFET transistor",
        "zener" => "Zener diode",
        "schottky" => "Schottky diode",
        "tunnel" => "tunnel diode",
        "acvsource" => "AC voltage source",
        "dvsource" => "dependent voltage source",
        "disource" => "dependent current source",
        "acmotor" => "AC motor",
        "dcmotor" => "DC motor",
        "afuse" => "fuse",
        "pcapacitor" => "polarized capacitor",
        "land" => "AND gate",
        "lnand" => "NAND gate",
        "lor" => "OR gate",
        "lnor" => "NOR gate",
        "lxor" => "XOR gate",
        "lxnor" => "XNOR gate",
        "lnot" => "NOT gate",
        "vsource" => "voltage source",
        "isource" => "current source",
        "bjt" => "bipolar transistor",
        "mosfet" => "MOSFET transistor",
        "jfet" => "JFET transistor",
        "opamp" => "operational amplifier",
        "rground" | "earth" | "ground" => "ground",
        "logic" => "logic gate",
        "mcu" => "integrated circuit",
        "vcc" => "positive supply",
        "vee" => "negative supply",
        kind => return kind.replace('-', " "),
    }
    .into()
}

/// What an edge ends with: nothing, a head, a bar across that holds back what
/// it points to, or how many there may be.
#[derive(Default)]
struct Mark {
    kind: String,
    count: Option<String>,
}

impl Mark {
    fn at(marks: &Array, at: f64) -> Self {
        let here = marks.iter().filter_map(dict).find(|mark| match mark.get("pos") {
            Ok(Value::Float(pos)) => (pos - at).abs() < 0.01,
            Ok(Value::Int(pos)) => (*pos as f64 - at).abs() < 0.01,
            _ => false,
        });
        let said = |field: &str| word(here?, field);
        Self {
            kind: said("kind").unwrap_or_default(),
            count: said("count"),
        }
    }
}

pub fn dict(value: &Value) -> Option<&Dict> {
    match value {
        Value::Dict(dict) => Some(dict),
        _ => None,
    }
}

pub fn array(of: &Dict, field: &str) -> Array {
    match of.get(field) {
        Ok(Value::Array(array)) => array.clone(),
        _ => Array::new(),
    }
}

pub fn is_true(value: &Value) -> bool {
    matches!(value, Value::Bool(true))
}

pub fn word(of: &Dict, field: &str) -> Option<String> {
    match of.get(field) {
        Ok(Value::Str(word)) => Some(word.to_string()),
        _ => None,
    }
}

pub fn text(of: &Dict) -> String {
    said_in(of, "text")
}

pub fn said_in(of: &Dict, field: &str) -> String {
    let said = of.get(field).map(said_as).unwrap_or_default();
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn said_as(value: &Value) -> String {
    match value {
        Value::Content(content) => words(content),
        Value::Str(text) => text.to_string(),
        _ => String::new(),
    }
}

/// The words of a label, its formulas in a line.
fn words(content: &Content) -> String {
    if let Some(equation) = content.to_packed::<EquationElem>() {
        // An index stands beside its letter, as where a drawing is read.
        math_linear(&equation.body).replace('_', "")
    } else if let Some(sequence) = content.to_packed::<SequenceElem>() {
        sequence.children.iter().map(words).collect()
    } else if let Some(styled) = content.to_packed::<StyledElem>() {
        words(&styled.child)
    } else if content.is::<SpaceElem>() {
        " ".into()
    } else {
        extract_text(content).into()
    }
}
