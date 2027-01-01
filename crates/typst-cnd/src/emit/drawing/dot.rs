//! A graph written in DOT, read from its source. The words are those the
//! readers of a drawing use. What this does not know gives nothing: the
//! drawing is then read as any other.

use rustc_hash::FxHashMap;
use typst_library::foundations::{Dict, Value};

use super::declared::{array, said_as, word};
use super::structure::{Body, PARSED, Told};
use crate::model::{Direction, GraphBody};

/// What the graph `said` holds says: its source, and the labels the document
/// gives beside it.
pub fn read(said: &Dict) -> Option<Told> {
    let source = word(said, "dot")?;
    let mut graph = Reader::new(&source)?.graph()?;
    let given = |field: &str| -> Vec<Vec<String>> {
        let all = array(said, field);
        let all = all.iter().filter_map(|item| match item {
            Value::Array(parts) => Some(parts.iter().map(flat).collect()),
            _ => None,
        });
        all.collect()
    };
    for part in given("nodes") {
        if let [name, label] = part.as_slice()
            && let Some(node) = graph.nodes.iter_mut().find(|node| node.id == *name)
        {
            node.given = Some(label.clone());
        }
    }
    for part in given("groups") {
        if let [name, label] = part.as_slice()
            && let Some(group) = graph.groups.iter_mut().find(|group| group.id == *name)
        {
            group.label.clone_from(label);
        }
    }
    let mut taken = vec![false; graph.edges.len()];
    for part in given("edges") {
        let [from, to, label] = part.as_slice() else { continue };
        let edges = graph.edges.iter_mut().zip(&mut taken);
        let edge = edges
            .into_iter()
            .find(|(edge, taken)| !**taken && edge.from.id == *from && edge.to.id == *to);
        if let Some((edge, taken)) = edge {
            *taken = true;
            if !label.is_empty() {
                edge.label.clone_from(label);
            }
        }
    }
    let body = graph.body();
    let title: Vec<String> = Some(graph.title.clone())
        .filter(|t| !t.is_empty())
        .into_iter()
        .collect();
    let text = graph.told()?;
    Some(if body.is_some() { Told { text, body, beside: title } } else { text.into() })
}

fn flat(value: &Value) -> String {
    said_as(value).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One word or sign of the source.
#[derive(Debug, Clone, PartialEq)]
enum Token {
    /// A name or a value, and whether it is written in HTML.
    Word(String, bool),
    Sign(char),
    /// `->` or `--`.
    Arrow(bool),
}

#[derive(Debug, Clone, Default)]
struct End {
    id: String,
    port: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct Node {
    id: String,
    label: String,
    /// The label the document gives in place of the source's.
    given: Option<String>,
    /// The parts of a record, with their ports.
    fields: Vec<(Option<String>, String)>,
    is_double: bool,
    is_hidden: bool,
    is_point: bool,
}

struct Edge {
    from: End,
    to: End,
    label: String,
    /// What stands at its two ends.
    ends: [String; 2],
    marks: [Tip; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tip {
    None,
    Head,
    Bar,
}

#[derive(Debug, Default)]
struct Group {
    id: String,
    label: String,
    /// The nodes in it, then the groups in it.
    nodes: Vec<String>,
    groups: Vec<usize>,
}

type Attrs = FxHashMap<String, (String, bool)>;

/// What a part of the graph hands down to what it holds.
#[derive(Clone, Default)]
struct Style {
    node: Attrs,
    edge: Attrs,
}

#[derive(Default)]
struct Graph {
    title: String,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    groups: Vec<Group>,
}

struct Reader {
    tokens: Vec<Token>,
    at: usize,
    is_directed: bool,
    is_strict: bool,
    /// The groups the reading is in.
    open: Vec<usize>,
    graph: Graph,
}

impl Reader {
    fn new(source: &str) -> Option<Self> {
        Some(Self {
            tokens: tokens(source)?,
            at: 0,
            is_directed: false,
            is_strict: false,
            open: Vec::new(),
            graph: Graph::default(),
        })
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn eat(&mut self, sign: char) -> bool {
        let is_it = self.peek() == Some(&Token::Sign(sign));
        self.at += usize::from(is_it);
        is_it
    }

    fn is_next(&self, sign: char) -> bool {
        self.tokens.get(self.at + 1) == Some(&Token::Sign(sign))
    }

    /// The keyword that comes next, in lowercase.
    fn keyword(&self) -> Option<String> {
        match self.peek()? {
            Token::Word(word, false) => Some(word.to_lowercase()),
            _ => None,
        }
    }

    fn word(&mut self) -> Option<(String, bool)> {
        let Token::Word(word, is_html) = self.peek()?.clone() else { return None };
        self.at += 1;
        Some((word, is_html))
    }

    fn graph(mut self) -> Option<Graph> {
        if self.keyword()? == "strict" {
            self.is_strict = true;
            self.at += 1;
        }
        self.is_directed = match self.word()?.0.to_lowercase().as_str() {
            "digraph" => true,
            "graph" => false,
            _ => return None,
        };
        if !self.eat('{') {
            self.word()?;
            if !self.eat('{') {
                return None;
            }
        }
        let mut own = Attrs::default();
        self.body(&mut Style::default(), &mut own)?;
        if let Some((label, is_html)) = own.get("label") {
            self.graph.title = clean(label, "", *is_html);
        }
        Some(self.graph)
    }

    /// The statements up to the closing brace; the nodes they name.
    fn body(&mut self, style: &mut Style, own: &mut Attrs) -> Option<Vec<End>> {
        let mut met = Vec::new();
        while !self.eat('}') {
            if self.eat(';') || self.eat(',') {
                continue;
            }
            let keyword = self.keyword();
            match keyword.as_deref() {
                Some(kind @ ("graph" | "node" | "edge")) if self.is_next('[') => {
                    self.at += 1;
                    let given = self.attrs()?;
                    match kind {
                        "graph" => own.extend(given),
                        "node" => style.node.extend(given),
                        _ => style.edge.extend(given),
                    }
                }
                Some(_) if self.is_next('=') && self.keyword()? != "subgraph" => {
                    let (key, _) = self.word()?;
                    self.at += 1;
                    own.insert(key.to_lowercase(), self.word()?);
                }
                _ => met.extend(self.statement(style)?),
            }
        }
        Some(met)
    }

    fn attrs(&mut self) -> Option<Attrs> {
        let mut attrs = Attrs::default();
        while self.eat('[') {
            while !self.eat(']') {
                if self.eat(';') || self.eat(',') {
                    continue;
                }
                let (key, _) = self.word()?;
                let value =
                    if self.eat('=') { self.word()? } else { ("true".into(), false) };
                attrs.insert(key.to_lowercase(), value);
            }
        }
        Some(attrs)
    }

    /// Nodes, or links from one to the next.
    fn statement(&mut self, style: &Style) -> Option<Vec<End>> {
        let mut chain = vec![self.ends(style)?];
        while let Some(Token::Arrow(is_directed)) = self.peek() {
            if *is_directed != self.is_directed {
                return None;
            }
            self.at += 1;
            chain.push(self.ends(style)?);
        }
        let given = self.attrs()?;
        if let [ends] = chain.as_slice() {
            // Attributes after a subgraph are not a node's.
            if let [end] = ends.as_slice()
                && !given.is_empty()
                && let Some(node) =
                    self.graph.nodes.iter_mut().find(|node| node.id == end.id)
            {
                node.set(&given);
            }
            return chain.pop();
        }
        let mut attrs = style.edge.clone();
        attrs.extend(given);
        for pair in chain.windows(2) {
            for (from, to) in
                pair[0].iter().flat_map(|a| pair[1].iter().map(move |b| (a, b)))
            {
                self.link(from, to, &attrs);
            }
        }
        Some(chain.into_iter().flatten().collect())
    }

    /// A node, or those of a subgraph.
    fn ends(&mut self, style: &Style) -> Option<Vec<End>> {
        let is_subgraph = self.keyword().as_deref() == Some("subgraph");
        if is_subgraph || self.peek() == Some(&Token::Sign('{')) {
            let mut id = String::new();
            if is_subgraph {
                self.at += 1;
                if !self.eat('{') {
                    id = self.word()?.0;
                    if !self.eat('{') {
                        return None;
                    }
                }
            } else {
                self.at += 1;
            }
            let index = id.starts_with("cluster").then(|| {
                self.graph.groups.push(Group { id, ..Group::default() });
                let index = self.graph.groups.len() - 1;
                if let Some(&outer) = self.open.last() {
                    self.graph.groups[outer].groups.push(index);
                }
                self.open.push(index);
                index
            });
            let mut own = Attrs::default();
            let mut met = self.body(&mut style.clone(), &mut own)?;
            if let Some(index) = index {
                self.open.pop();
                if let Some((label, is_html)) = own.get("label") {
                    self.graph.groups[index].label = clean(label, "", *is_html);
                }
            }
            let mut seen = Vec::new();
            met.retain(|end| {
                let is_new = !seen.contains(&end.id);
                seen.push(end.id.clone());
                is_new
            });
            return Some(met);
        }
        let (id, _) = self.word()?;
        let mut port = None;
        while self.eat(':') {
            let (name, _) = self.word()?;
            let is_side = matches!(
                name.as_str(),
                "n" | "ne" | "e" | "se" | "s" | "sw" | "w" | "nw" | "c" | "_"
            );
            if !is_side {
                port = port.or(Some(name));
            }
        }
        if !self.graph.nodes.iter().any(|node| node.id == id) {
            let mut node = Node {
                id: id.clone(),
                label: id.clone(),
                ..Node::default()
            };
            node.set(&style.node);
            self.graph.nodes.push(node);
        }
        if let Some(&group) = self.open.last()
            && !self.graph.groups.iter().any(|group| group.nodes.contains(&id))
        {
            self.graph.groups[group].nodes.push(id.clone());
        }
        Some(vec![End { id, port }])
    }

    fn link(&mut self, from: &End, to: &End, attrs: &Attrs) {
        let get = |key: &str| attrs.get(key).map(|(value, _)| value.as_str());
        if get("style").is_some_and(|style| style.contains("invis")) {
            return;
        }
        let said = |key: &str| {
            let label = attrs.get(key);
            label.map(|(label, html)| clean(label, "", *html)).unwrap_or_default()
        };
        let dir = get("dir").unwrap_or(if self.is_directed { "forward" } else { "none" });
        let tip = |key: &str, is_on: bool| match get(key) {
            _ if !is_on => Tip::None,
            Some("none") => Tip::None,
            Some("tee") => Tip::Bar,
            _ => Tip::Head,
        };
        let marks = [
            tip("arrowtail", matches!(dir, "back" | "both")),
            tip("arrowhead", matches!(dir, "forward" | "both")),
        ];
        if self.is_strict {
            let is_same = |edge: &Edge| {
                (edge.from.id == from.id && edge.to.id == to.id)
                    || (!self.is_directed
                        && edge.from.id == to.id
                        && edge.to.id == from.id)
            };
            if self.graph.edges.iter().any(is_same) {
                return;
            }
        }
        let labels = [said("label"), said("xlabel")];
        let labels: Vec<String> =
            labels.into_iter().filter(|label| !label.is_empty()).collect();
        self.graph.edges.push(Edge {
            from: from.clone(),
            to: to.clone(),
            label: labels.join(", "),
            ends: [said("taillabel"), said("headlabel")],
            marks,
        });
    }
}

impl Node {
    fn set(&mut self, attrs: &Attrs) {
        let get = |key: &str| attrs.get(key).map(|(value, _)| value.as_str());
        if let Some(shape) = get("shape") {
            self.is_double = shape.starts_with("double");
            self.is_point = shape == "point";
            if !matches!(shape.to_lowercase().as_str(), "record" | "mrecord") {
                self.fields.clear();
            } else if self.fields.is_empty() {
                self.fields = fields(&self.label.clone(), &self.id);
            }
        }
        if let Some(count) = get("peripheries") {
            self.is_double = count == "2";
        }
        if let Some(style) = get("style") {
            self.is_hidden = style.contains("invis");
        }
        if let Some((label, is_html)) = attrs.get("label") {
            self.label = clean(label, &self.id, *is_html);
            if !self.fields.is_empty() {
                self.fields = fields(label, &self.id);
            }
        }
    }

    fn name(&self) -> String {
        if let Some(given) = &self.given {
            return given.clone();
        }
        let mut fields = self.fields.iter().map(|(_, text)| text);
        if let Some(first) = fields.find(|text| !text.is_empty()) {
            return first.clone();
        }
        self.label.clone()
    }
}

impl Graph {
    /// The graph as data, under the names of the source.
    fn body(&self) -> Option<Body> {
        let mut body = GraphBody::from_origin(PARSED);
        for node in &self.nodes {
            let is_bare = node.is_hidden || node.is_point || node.name().is_empty();
            let is_met = self.edges.iter().any(|edge| edge.to.id == node.id);
            let name = if is_bare { String::new() } else { node.name() };
            let vertex = body.vertex(&node.id, &name);
            vertex.kind = match (is_bare, is_met) {
                (true, false) => Some("start".into()),
                (true, true) => Some("junction".into()),
                (false, _) => node.is_double.then(|| "double outline".into()),
            };
            // The parts of a record are in it.
            if node.given.is_none() {
                let parts = node.fields.iter().filter(|(_, text)| !text.is_empty());
                for (i, (_, text)) in parts.enumerate().skip(1) {
                    let key = format!("{}:{i}", node.id);
                    body.vertex(&key, text).parent = Some(node.id.clone());
                }
            }
        }
        for edge in &self.edges {
            let port = |end: &End| {
                let node = self.nodes.iter().find(|node| node.id == end.id)?;
                let mut fields = node.fields.iter();
                let field =
                    fields.find(|(port, _)| *port == end.port && port.is_some())?;
                (!field.1.is_empty() && field.1 != node.name()).then(|| field.1.clone())
            };
            let (from, to) = (&edge.from, &edge.to);
            let (from, to, is_turned) = match edge.marks {
                [Tip::Head, Tip::None | Tip::Bar] | [Tip::Bar, Tip::None] => {
                    (to, from, true)
                }
                _ => (from, to, false),
            };
            // How many there are at each end is said with the link.
            let [tail, head] = &edge.ends;
            let [tail, head] = if is_turned { [head, tail] } else { [tail, head] };
            let counts = match (tail.is_empty(), head.is_empty()) {
                (true, true) => String::new(),
                (false, false) => format!("{tail} to {head}"),
                (false, true) => format!("{tail} at the source"),
                (true, false) => format!("{head} at the target"),
            };
            let words = [edge.label.as_str(), counts.as_str()];
            let words: Vec<&str> = words.into_iter().filter(|w| !w.is_empty()).collect();
            let link = body.edge(&from.id, &to.id, &words.join(", "));
            link.source_port = port(from);
            link.target_port = port(to);
            match edge.marks {
                [Tip::Head, Tip::Head] => link.direction = Direction::Both,
                [Tip::None, Tip::None] => link.direction = Direction::None,
                [_, Tip::Bar] | [Tip::Bar, Tip::None] => {
                    link.kind = Some("inhibits".into())
                }
                _ => {}
            }
        }
        let title = |i: usize| format!("group {i}");
        for (i, group) in self.groups.iter().enumerate() {
            if group.label.is_empty() {
                continue;
            }
            body.vertex(&title(i), &group.label);
            for id in &group.nodes {
                body.vertex(id, "").parent = Some(title(i));
            }
        }
        for (i, group) in self.groups.iter().enumerate() {
            for &inner in group.groups.iter().filter(|_| !group.label.is_empty()) {
                if !self.groups[inner].label.is_empty() {
                    body.vertex(&title(inner), "").parent = Some(title(i));
                }
            }
        }
        body.done()
    }

    fn told(self) -> Option<String> {
        // What is drawn without a word: where it all starts, or a place
        // that links meet at.
        let bare =
            |node: &Node| node.is_hidden || node.is_point || node.name().is_empty();
        let starts: Vec<&str> = self
            .nodes
            .iter()
            .filter(|node| bare(node))
            .filter(|node| !self.edges.iter().any(|edge| edge.to.id == node.id))
            .map(|node| node.id.as_str())
            .collect();
        let read: Vec<String> = self
            .nodes
            .iter()
            .map(|node| {
                if starts.contains(&node.id.as_str()) {
                    "start".into()
                } else if bare(node) {
                    node.id.clone()
                } else {
                    node.name()
                }
            })
            .collect();
        let mut names = FxHashMap::default();
        for (i, (node, name)) in self.nodes.iter().zip(&read).enumerate() {
            let is_start = starts.contains(&node.id.as_str());
            let same = |other: &&String| *other == name;
            let name = if is_start || read.iter().filter(same).count() < 2 {
                name.clone()
            } else {
                format!("{name} [{}]", read[..=i].iter().filter(same).count())
            };
            names.insert(node.id.as_str(), name);
        }
        let mut told = Vec::new();
        for node in &self.nodes {
            let parts = node.fields.iter().map(|(_, text)| text.as_str());
            let parts: Vec<&str> =
                parts.filter(|text| !text.is_empty()).skip(1).collect();
            if !parts.is_empty() && node.given.is_none() {
                told.push(format!("{}: {}", names[node.id.as_str()], parts.join(", ")));
            }
        }
        let mut tied: Vec<&str> = Vec::new();
        for edge in &self.edges {
            let end = |end: &End| {
                let name = names.get(end.id.as_str())?;
                let node = self.nodes.iter().find(|node| node.id == end.id)?;
                let field = node
                    .fields
                    .iter()
                    .find(|(port, _)| *port == end.port && port.is_some());
                Some(match field {
                    Some((_, text)) if !text.is_empty() && text != name => {
                        format!("{name} ({text})")
                    }
                    _ => name.clone(),
                })
            };
            let (from, to) = (end(&edge.from)?, end(&edge.to)?);
            let link = match edge.marks {
                [Tip::Head, Tip::Head] => format!("{from} ↔ {to}"),
                [_, Tip::Head] => format!("{from} → {to}"),
                [Tip::Head, _] => format!("{to} → {from}"),
                [_, Tip::Bar] => format!("{from} ⊣ {to}"),
                [Tip::Bar, _] => format!("{to} ⊣ {from}"),
                _ => format!("{from} — {to}"),
            };
            let label = if edge.label.is_empty() {
                String::new()
            } else {
                format!(" ({})", edge.label)
            };
            let ends = match &edge.ends {
                [tail, head] if !tail.is_empty() && !head.is_empty() => {
                    format!(", {tail} to {head}")
                }
                [tail, _] if !tail.is_empty() => format!(", {tail} at {from}"),
                [_, head] if !head.is_empty() => format!(", {head} at {to}"),
                _ => String::new(),
            };
            told.push(format!("{link}{label}{ends}"));
            tied.extend([edge.from.id.as_str(), edge.to.id.as_str()]);
        }
        let shown = || self.nodes.iter().filter(|node| !bare(node));
        told.extend(
            shown()
                .filter(|node| !tied.contains(&node.id.as_str()))
                .filter(|node| node.fields.len() < 2)
                .map(|node| names[node.id.as_str()].clone()),
        );
        let double = shown().filter(|node| node.is_double);
        let double: Vec<&str> =
            double.map(|node| names[node.id.as_str()].as_str()).collect();
        if !double.is_empty() {
            told.push(format!("Double outline: {}", double.join(", ")));
        }
        for group in &self.groups {
            let nodes = group.nodes.iter().map(|id| names[id.as_str()].clone());
            let inner = group.groups.iter().map(|&i| self.groups[i].label.clone());
            let held: Vec<String> =
                nodes.chain(inner).filter(|name| !name.is_empty()).collect();
            if !group.label.is_empty() && !held.is_empty() {
                told.push(format!("{} contains {}", group.label, held.join(", ")));
            }
        }
        if told.is_empty() {
            return None;
        }
        let told = told.join("; ");
        Some(if self.title.is_empty() { told } else { format!("{}: {told}", self.title) })
    }
}

/// The parts of the label of a record, `a|<port> b|{c|d}`.
fn fields(label: &str, id: &str) -> Vec<(Option<String>, String)> {
    let mut fields = Vec::new();
    let (mut port, mut text) = (None, String::new());
    let mut signs = label.chars();
    let mut end = |port: &mut Option<String>, text: &mut String| {
        let said = clean(&std::mem::take(text), id, false);
        let port = port.take();
        if !said.is_empty() || port.is_some() {
            fields.push((port, said));
        }
    };
    while let Some(sign) = signs.next() {
        match sign {
            '\\' => {
                text.push(sign);
                text.extend(signs.next());
            }
            '|' | '{' | '}' => end(&mut port, &mut text),
            '<' => {
                let name: String = signs.by_ref().take_while(|&c| c != '>').collect();
                port = Some(name.trim().into());
            }
            _ => text.push(sign),
        }
    }
    end(&mut port, &mut text);
    fields
}

/// A label in one line. `id` is the name of what it is on.
fn clean(label: &str, id: &str, is_html: bool) -> String {
    let mut said = String::new();
    let mut signs = label.chars();
    while let Some(sign) = signs.next() {
        match sign {
            '\\' if !is_html => match signs.next() {
                // Lines set to a side are a list: the members of a class.
                Some('l' | 'r') => said.push_str(", "),
                Some('n') => said.push(' '),
                Some('N') => said.push_str(id),
                Some('G' | 'E' | 'T' | 'H' | 'L') | None => {}
                Some(other) => said.push(other),
            },
            '<' if is_html => {
                let tag: String = signs.by_ref().take_while(|&c| c != '>').collect();
                let tag = tag.to_lowercase();
                let is_cell = tag == "/td" || tag == "/th";
                said.push_str(if is_cell { ", " } else { " " });
            }
            _ => said.push(sign),
        }
    }
    let marks =
        [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&nbsp;", " "), ("&amp;", "&")];
    let said = marks.iter().fold(said, |said, (mark, sign)| said.replace(mark, sign));
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    let said = said.replace(" ,", ",");
    said.trim_matches([',', ' ']).to_string()
}

fn tokens(source: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut rest = source;
    let mut is_line_start = true;
    while let Some(sign) = rest.chars().next() {
        if sign.is_whitespace() || sign == '\u{feff}' {
            is_line_start |= sign == '\n';
            rest = &rest[sign.len_utf8()..];
            continue;
        }
        if rest.starts_with("//") || (is_line_start && sign == '#') {
            rest = rest.find('\n').map_or("", |end| &rest[end..]);
            continue;
        }
        if rest.starts_with("/*") {
            rest = &rest[rest.find("*/")? + 2..];
            continue;
        }
        is_line_start = false;
        if let Some(after) = rest.strip_prefix("->") {
            tokens.push(Token::Arrow(true));
            rest = after;
        } else if let Some(after) = rest.strip_prefix("--") {
            tokens.push(Token::Arrow(false));
            rest = after;
        } else if "{}[];,=:+".contains(sign) {
            tokens.push(Token::Sign(sign));
            rest = &rest[1..];
        } else if sign == '"' {
            let mut text = String::new();
            let mut signs = rest[1..].char_indices();
            let end = loop {
                match signs.next()? {
                    (at, '"') => break at,
                    (_, '\\') => match signs.next()?.1 {
                        '"' => text.push('"'),
                        // A line that goes on.
                        '\n' => {}
                        other => text.extend(['\\', other]),
                    },
                    (_, other) => text.push(other),
                }
            };
            rest = &rest[end + 2..];
            // `"a" + "b"` is one text.
            match tokens.as_slice() {
                [.., Token::Word(_, false), Token::Sign('+')] => {
                    tokens.pop();
                    let Some(Token::Word(before, _)) = tokens.last_mut() else {
                        return None;
                    };
                    before.push_str(&text);
                }
                _ => tokens.push(Token::Word(text, false)),
            }
        } else if sign == '<' {
            let mut depth = 0;
            let end = rest.char_indices().find_map(|(at, sign)| {
                depth += match sign {
                    '<' => 1,
                    '>' => -1,
                    _ => 0,
                };
                (depth == 0).then_some(at)
            })?;
            tokens.push(Token::Word(rest[1..end].into(), true));
            rest = &rest[end + 1..];
        } else {
            let is_word =
                |c: char| c.is_alphanumeric() || c == '_' || c == '.' || !c.is_ascii();
            let from = usize::from(sign == '-');
            let end =
                rest[from..].find(|c: char| !is_word(c)).unwrap_or(rest.len() - from);
            if end == 0 {
                return None;
            }
            tokens.push(Token::Word(rest[..from + end].into(), false));
            rest = &rest[from + end..];
        }
    }
    Some(tokens)
}
