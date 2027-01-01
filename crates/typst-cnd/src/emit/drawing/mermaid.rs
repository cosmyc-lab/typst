//! A Mermaid diagram, read from its source. The words are those the readers
//! of a drawing use. A kind of diagram or a line this does not know gives
//! nothing: the drawing is then read as any other.

use rustc_hash::FxHashMap;

use super::calendar::{self, day};

/// What the diagram says.
pub fn read(source: &str) -> Option<String> {
    let mut lines: Vec<&str> = source.lines().map(str::trim_end).collect();
    // Front matter: a title and settings.
    let mut title = None;
    let first = lines.iter().position(|line| !line.trim().is_empty())?;
    if lines[first].trim() == "---" {
        let close = lines[first + 1..].iter().position(|line| line.trim() == "---")?;
        for line in &lines[first + 1..first + 1 + close] {
            title = title.or(line.trim().strip_prefix("title:").map(clean));
        }
        lines.drain(..first + close + 2);
    }
    let lines: Vec<&str> = lines
        .into_iter()
        .filter(|line| !line.trim().is_empty() && !line.trim().starts_with("%%"))
        .collect();
    let (head, body) = lines.split_first()?;
    let head = head.trim();
    let kind = head.split_whitespace().next()?;
    let said = match kind.trim_end_matches(';') {
        "graph" | "flowchart" => {
            // A diagram may follow its direction on one line.
            let rest = head.split_once(';').map(|(_, rest)| rest);
            let mut body = body.to_vec();
            body.splice(0..0, rest.filter(|rest| !rest.trim().is_empty()));
            flow(&body)
        }
        "sequenceDiagram" => sequence(body),
        "stateDiagram" | "stateDiagram-v2" => state(body),
        "classDiagram" => class(body),
        "erDiagram" => entities(body),
        "pie" => pie(head, body),
        "gantt" => gantt(body),
        "mindmap" => mindmap(body),
        "journey" => journey(body),
        "timeline" => timeline(body),
        "quadrantChart" => quadrants(body),
        "gitGraph" | "gitGraph:" => commits(body),
        _ => None,
    }?;
    let title: Option<String> = title.filter(|title| !title.is_empty());
    (!said.is_empty()).then(|| {
        let said = said.join("; ");
        title.map_or(said.clone(), |title| format!("{title}: {said}"))
    })
}

/// A label without its quotes, its line breaks and its Markdown.
fn clean(text: &str) -> String {
    let text = text.trim().trim_matches(['"', '`']).trim_matches('`');
    let mut said = String::new();
    let mut tag = false;
    let flat = ["<br/>", "<br />", "<br>", "\\n"]
        .iter()
        .fold(text.to_string(), |text, stop| text.replace(stop, " "));
    for c in flat
        .replace("#quot;", "\"")
        .replace("#amp;", "&")
        .replace("**", "")
        .chars()
    {
        match c {
            '<' => {
                tag = true;
                said.push(c);
            }
            '>' if tag => {
                let open = said.rfind('<').unwrap_or(0);
                let inner = &said[open + 1..];
                if inner
                    .trim_start_matches('/')
                    .chars()
                    .next()
                    .is_some_and(char::is_alphabetic)
                {
                    said.truncate(open);
                } else {
                    said.push(c);
                }
                tag = false;
            }
            c => said.push(c),
        }
    }
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn linked(from: &str, arrow: &str, to: &str, label: &str) -> String {
    if label.is_empty() {
        format!("{from} {arrow} {to}")
    } else {
        format!("{from} {arrow} {to} ({label})")
    }
}

/// The names of what is drawn, by the ids the source uses, in order.
#[derive(Default)]
struct Names {
    order: Vec<String>,
    names: FxHashMap<String, String>,
}

impl Names {
    fn meet(&mut self, id: &str, name: Option<String>) {
        if !self.names.contains_key(id) {
            self.order.push(id.into());
            self.names.insert(id.into(), name.unwrap_or_else(|| id.into()));
        } else if let Some(name) = name {
            self.names.insert(id.into(), name);
        }
    }

    fn of(&self, id: &str) -> String {
        self.names.get(id).cloned().unwrap_or_else(|| id.into())
    }

    /// Those no link names.
    fn alone(&self, tied: &[String]) -> impl Iterator<Item = String> {
        self.order
            .iter()
            .filter(|id| !tied.contains(id))
            .map(|id| self.of(id))
    }
}

/// Things that hold others: their names, and what is met in each.
#[derive(Default)]
struct Groups {
    all: Vec<(String, Vec<String>)>,
    open: Vec<usize>,
}

impl Groups {
    fn start(&mut self, id: &str) {
        self.hold(id);
        self.all.push((id.into(), Vec::new()));
        self.open.push(self.all.len() - 1);
    }

    fn hold(&mut self, id: &str) {
        if let Some(&open) = self.open.last()
            && !self.all.iter().any(|(_, held)| held.iter().any(|other| other == id))
            && self.all[open].0 != id
        {
            self.all[open].1.push(id.into());
        }
    }

    fn told(&self, names: &Names) -> Vec<String> {
        let told = self.all.iter().filter(|(_, held)| !held.is_empty());
        told.map(|(id, held)| {
            let held: Vec<String> = held.iter().map(|id| names.of(id)).collect();
            format!("{} contains {}", names.of(id), held.join(", "))
        })
        .collect()
    }
}

fn flow(body: &[&str]) -> Option<Vec<String>> {
    let mut names = Names::default();
    let mut groups = Groups::default();
    let mut links: Vec<(String, &str, String, String)> = Vec::new();
    for statement in body.iter().flat_map(|line| statements(line)) {
        let word = statement.split_whitespace().next().unwrap_or_default();
        match word {
            "style" | "classDef" | "class" | "click" | "linkStyle" | "direction"
            | "accTitle:" | "accDescr:" => continue,
            "subgraph" => {
                let rest = statement["subgraph".len()..].trim().replacen(" [", "[", 1);
                let mut read = Cursor(&rest);
                let (id, name) = match read.vertex() {
                    Some((id, name)) if read.0.trim().is_empty() => (id, name),
                    _ => (rest.clone(), Some(clean(&rest))),
                };
                groups.start(&id);
                names.meet(&id, name);
                continue;
            }
            "end" => {
                groups.open.pop()?;
                continue;
            }
            _ => {}
        }
        let mut read = Cursor(statement);
        let mut from = read.vertices(&mut names, &mut groups)?;
        while !read.0.trim().is_empty() {
            let (arrow, label) = read.arrow()?;
            let to = read.vertices(&mut names, &mut groups)?;
            for (a, b) in from.iter().flat_map(|a| to.iter().map(move |b| (a, b))) {
                if arrow != "~" {
                    links.push((a.clone(), arrow, b.clone(), label.clone()));
                }
            }
            from = to;
        }
    }
    let mut told: Vec<String> = links
        .iter()
        .map(|(a, arrow, b, label)| linked(&names.of(a), arrow, &names.of(b), label))
        .collect();
    let mut tied: Vec<String> =
        links.into_iter().flat_map(|(a, _, b, _)| [a, b]).collect();
    tied.extend(
        groups
            .all
            .iter()
            .flat_map(|(id, held)| held.iter().chain([id]).cloned()),
    );
    told.extend(names.alone(&tied));
    told.extend(groups.told(&names));
    Some(told)
}

/// The statements of a line: parted by semicolons out of any label.
fn statements(line: &str) -> Vec<&str> {
    let mut all = Vec::new();
    let (mut start, mut quoted, mut depth) = (0, false, 0);
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '[' | '(' | '{' if !quoted => depth += 1,
            ']' | ')' | '}' if !quoted => depth -= 1,
            ';' if !quoted && depth <= 0 => {
                all.push(line[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    all.push(line[start..].trim());
    all.retain(|statement| !statement.is_empty());
    all
}

/// What is left to read of a flowchart's statement.
struct Cursor<'a>(&'a str);

impl Cursor<'_> {
    /// `A & B["…"]`.
    fn vertices(
        &mut self,
        names: &mut Names,
        groups: &mut Groups,
    ) -> Option<Vec<String>> {
        let mut found = Vec::new();
        loop {
            let (id, name) = self.vertex()?;
            // A group is not one of its own things.
            if !groups.all.iter().any(|(group, _)| *group == id) {
                groups.hold(&id);
            }
            names.meet(&id, name);
            found.push(id);
            let rest = self.0.trim_start();
            let Some(rest) = rest.strip_prefix('&') else { return Some(found) };
            self.0 = rest;
        }
    }

    /// An id, the text in its shape, its class.
    fn vertex(&mut self) -> Option<(String, Option<String>)> {
        self.0 = self.0.trim_start();
        let is_id = |i: usize, c: char| {
            let next = self.0[i + c.len_utf8()..].chars().next();
            c.is_alphanumeric()
                || "_.*#".contains(c) && !(c == '.' && next == Some('-'))
                // A dash of the name, not of an arrow.
                || c == '-' && i > 0 && next.is_some_and(char::is_alphanumeric)
        };
        let end = self.0.char_indices().find(|(i, c)| !is_id(*i, *c));
        let end = end.map_or(self.0.len(), |(i, _)| i);
        if end == 0 {
            return None;
        }
        let id = self.0[..end].to_string();
        self.0 = &self.0[end..];
        let mut name = None;
        if let Some(rest) = self.0.strip_prefix("@{") {
            let close = rest.find('}')?;
            name = rest[..close]
                .split_once("label:")
                .map(|(_, label)| label.trim_start())
                .map(|label| match label.strip_prefix('"') {
                    Some(quoted) => quoted.split('"').next().unwrap_or_default(),
                    None => label.split(',').next().unwrap_or_default(),
                })
                .map(clean);
            self.0 = &rest[close + 1..];
        } else if self.0.starts_with(['[', '(', '{', '>']) {
            let open: usize = self.0.find(|c| !"[({>/\\".contains(c))?;
            let inside = &self.0[open..];
            let close = if let Some(quoted) = inside.trim_start().strip_prefix('"') {
                inside.len() - quoted.len() + quoted.find('"')? + 1
            } else {
                inside.find([']', ')', '}'])?
            };
            let text = inside[..close].trim_end_matches(['/', '\\']);
            name = Some(clean(text));
            let rest = inside[close..].trim_start_matches(['/', '\\', ']', ')', '}']);
            self.0 = rest;
        }
        if let Some(rest) = self.0.strip_prefix(":::") {
            let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'));
            self.0 = &rest[end.unwrap_or(rest.len())..];
        }
        Some((id, name))
    }

    /// An arrow with its text: `-->`, `-->|text|`, `-- text -->`, `-. text .->`.
    fn arrow(&mut self) -> Option<(&'static str, String)> {
        self.0 = self.0.trim_start();
        // An arrow's own id.
        if let Some((id, rest)) = self.0.split_once('@')
            && id.chars().all(|c| c.is_alphanumeric() || c == '_')
        {
            self.0 = rest;
        }
        let is_line = |c: char| "-=.~<>".contains(c);
        let take = |text: &str| {
            let start = usize::from(text.starts_with(['x', 'o']));
            let run = text[start..].find(|c| !is_line(c)).unwrap_or(text.len() - start);
            let mut end = start + run;
            // A cross or a circle ends it when a name does not go on from it.
            let mut after = text[end..].chars();
            if after.next().is_some_and(|c| c == 'x' || c == 'o')
                && after.next().is_none_or(|c| c == ' ' || c == '|')
            {
                end += 1;
            }
            end
        };
        let mut end = take(self.0);
        let mut head = &self.0[..end];
        if head.len() < 2 || !head.contains(['-', '=', '~', '.']) {
            return None;
        }
        let mut label = String::new();
        let rest = self.0[end..].trim_start();
        let start = head;
        if let Some(rest) = rest.strip_prefix('|') {
            let close = rest.find('|')?;
            label = clean(&rest[..close]);
            self.0 = &rest[close + 1..];
        } else if !head.ends_with(['>', 'x', 'o'])
            && matches!(head.trim_start_matches(['<', 'x', 'o']), "--" | "==" | "-.")
        {
            // The text stands in the arrow.
            let text = &self.0[end..];
            let stop =
                ["--", "==", ".-"].iter().filter_map(|stop| text.find(stop)).min()?;
            label = clean(&text[..stop]);
            self.0 = &text[stop..];
            end = take(self.0);
            head = &self.0[..end];
            self.0 = &self.0[end..];
        } else {
            self.0 = &self.0[end..];
        }
        let back = start.starts_with('<');
        let arrow = match (back, head.chars().next_back()?) {
            (_, '~') => "~",
            (true, '>') => "↔",
            (false, '>') => "→",
            (_, 'x') => "⊣",
            (true, _) => "←",
            _ => "—",
        };
        Some((arrow, label))
    }
}

fn sequence(body: &[&str]) -> Option<Vec<String>> {
    let mut names = Names::default();
    let mut told: Vec<String> = Vec::new();
    let mut open: Vec<&str> = Vec::new();
    let arrows =
        ["<<-->>", "<<->>", "-->>", "->>", "--x", "-x", "--)", "-)", "-->", "->"];
    for line in body.iter().map(|line| line.trim().trim_end_matches(';')) {
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match word {
            "participant" | "actor" | "create" => {
                let rest =
                    rest.trim_start_matches("participant ").trim_start_matches("actor ");
                let (id, name) = match rest.split_once(" as ") {
                    Some((id, name)) => (id, Some(clean(name))),
                    None => (rest, None),
                };
                names.meet(id.trim(), name);
            }
            "activate" | "deactivate" | "destroy" | "autonumber" | "link" | "links" => {}
            "box" | "rect" => open.push(""),
            "title" | "title:" => told.push(clean(rest)),
            "loop" | "alt" | "opt" | "par" | "critical" | "break" => {
                open.push(word);
                told.push(format!("{word} [{}]", clean(rest)));
            }
            "else" | "and" | "option" => told.push(format!("{word} [{}]", clean(rest))),
            "end" => {
                let closed = open.pop()?;
                if !closed.is_empty() {
                    told.push(format!("end of {closed}"));
                }
            }
            "Note" | "note" => {
                let (over, text) = rest.split_once(':')?;
                let over = over.trim();
                let over = ["over ", "left of ", "right of "]
                    .iter()
                    .find_map(|side| over.strip_prefix(side))?;
                let over: Vec<String> =
                    over.split(',').map(|id| names.of(id.trim())).collect();
                told.push(format!("note on {}: {}", over.join(", "), clean(text)));
            }
            _ => {
                let (ends, text) = line.split_once(':').unwrap_or((line, ""));
                let (at, arrow) = arrows
                    .iter()
                    .filter_map(|arrow| Some((ends.find(arrow)?, *arrow)))
                    .min_by_key(|(at, arrow)| (*at, std::cmp::Reverse(arrow.len())))?;
                let from = ends[..at].trim();
                let to =
                    ends[at + arrow.len()..].trim().trim_start_matches(['+', '-']).trim();
                if from.is_empty() || to.is_empty() {
                    return None;
                }
                names.meet(from, None);
                names.meet(to, None);
                let sign = if arrow.starts_with("<<") { "↔" } else { "→" };
                told.push(linked(&names.of(from), sign, &names.of(to), &clean(text)));
            }
        }
    }
    let first = told.first_mut()?;
    *first = format!("In order: {first}");
    Some(told)
}

fn state(body: &[&str]) -> Option<Vec<String>> {
    let mut names = Names::default();
    let mut groups = Groups::default();
    let mut links = Vec::new();
    let mut notes = Vec::new();
    let mut lines = body.iter().map(|line| line.trim().trim_end_matches(';'));
    while let Some(line) = lines.next() {
        let word = line.split_whitespace().next()?;
        if matches!(
            word,
            "direction" | "classDef" | "class" | "style" | "--" | "hide" | "scale"
        ) {
            continue;
        }
        if line == "}" {
            groups.open.pop()?;
        } else if word == "note" {
            let rest = line["note".len()..].trim();
            let rest = rest.strip_prefix("right of ").or(rest.strip_prefix("left of "))?;
            let (id, text) = match rest.split_once(':') {
                Some((id, text)) => (id.trim(), clean(text)),
                None => {
                    let text: Vec<&str> =
                        lines.by_ref().take_while(|line| *line != "end note").collect();
                    (rest.trim(), clean(&text.join(" ")))
                }
            };
            notes.push((id.to_string(), text));
        } else if let Some((from, to)) = line.split_once("-->") {
            let (to, label) = to.split_once(':').unwrap_or((to, ""));
            let end =
                |id: &str| id.trim().split(":::").next().unwrap_or_default().to_string();
            let (from, to) = (end(from), end(to));
            for id in [&from, &to] {
                if id != "[*]" {
                    groups.hold(id);
                    names.meet(id, None);
                }
            }
            let within = groups.open.last().map(|&open| groups.all[open].0.clone());
            links.push((from, to, clean(label), within));
        } else if let Some(rest) = line.strip_prefix("state ") {
            let (rest, opens) = match rest.strip_suffix('{') {
                Some(rest) => (rest.trim(), true),
                None => (rest.trim(), false),
            };
            // `state fork <<fork>>`: a bar the arrows go through.
            let rest = rest.split("<<").next()?.trim();
            let (id, name) = match rest.split_once(" as ") {
                Some((name, id)) => (id.trim(), Some(clean(name))),
                None => (rest.trim_matches('"'), None),
            };
            if opens {
                groups.start(id);
            } else {
                groups.hold(id);
            }
            names.meet(id, name);
        } else if let Some((id, text)) = line.split_once(':') {
            groups.hold(id.trim());
            names.meet(id.trim(), Some(clean(text)));
        } else if !line.contains(char::is_whitespace) {
            groups.hold(line);
            names.meet(line, None);
        } else {
            return None;
        }
    }
    let mut told: Vec<String> = links
        .iter()
        .map(|(from, to, label, within)| {
            // The start of a state's own states is not where it all starts.
            let end = |id: &str, point: &str| match within {
                _ if id != "[*]" => names.of(id),
                Some(within) => format!("{point} of {}", names.of(within)),
                None => point.into(),
            };
            linked(&end(from, "Start"), "→", &end(to, "End"), label)
        })
        .collect();
    let mut tied: Vec<String> = links.into_iter().flat_map(|(a, b, ..)| [a, b]).collect();
    tied.extend(
        groups
            .all
            .iter()
            .flat_map(|(id, held)| held.iter().chain([id]).cloned()),
    );
    told.extend(names.alone(&tied));
    told.extend(groups.told(&names));
    told.extend(
        notes
            .iter()
            .map(|(id, text)| format!("note on {}: {text}", names.of(id))),
    );
    Some(told)
}

fn class(body: &[&str]) -> Option<Vec<String>> {
    let mut names = Names::default();
    let mut members: FxHashMap<String, Vec<String>> = FxHashMap::default();
    let mut links = Vec::new();
    let mut notes = Vec::new();
    // The class whose members are listed, and the namespaces around.
    let mut open: Vec<Option<String>> = Vec::new();
    let generic = |id: &str| match id.trim().split_once('~') {
        Some((id, of)) => format!("{id}<{}>", of.trim_end_matches('~')),
        None => id.trim().trim_matches('`').to_string(),
    };
    for line in body.iter().map(|line| line.trim().trim_end_matches(';')) {
        let word = line.split_whitespace().next()?;
        if let Some(Some(of)) = open.last()
            && line != "}"
        {
            members.entry(of.clone()).or_default().push(member(line));
        } else if line == "}" {
            open.pop()?;
        } else if matches!(
            word,
            "direction"
                | "classDef"
                | "style"
                | "cssClass"
                | "click"
                | "callback"
                | "link"
        ) {
        } else if word == "namespace" {
            open.push(None);
        } else if word == "note" {
            notes.push(format!("note: {}", clean(line.split_once('"')?.1)));
        } else if let Some(rest) = line.strip_prefix("class ") {
            let (rest, opens) = match rest.split_once('{') {
                Some((rest, inside)) => {
                    let inside = inside.trim();
                    if !inside.is_empty() && !inside.ends_with('}') {
                        return None;
                    }
                    (rest, inside.is_empty())
                }
                None => (rest, false),
            };
            let rest = rest.split(":::").next()?.trim();
            let (id, name) = match rest.split_once("[\"") {
                Some((id, name)) => (id, Some(clean(name.trim_end_matches(']')))),
                None => (rest, None),
            };
            let id = generic(id);
            names.meet(&id, name);
            if opens {
                open.push(Some(id));
            }
        } else if let Some(rest) = line.strip_prefix("<<") {
            let (kind, id) = rest.split_once(">>")?;
            let id = generic(id);
            names.meet(&id, None);
            members.entry(id).or_default().insert(0, format!("{kind} class"));
        } else if let Some((from, sign, to, label)) = relation(line) {
            let (from, start) = counted(from);
            let (to, end) = counted(to);
            let (from, to) = (generic(from), generic(to));
            names.meet(&from, None);
            names.meet(&to, None);
            links.push((from, sign, to, clean(label), start, end));
        } else if let Some((id, text)) = line.split_once(':') {
            let id = generic(id);
            names.meet(&id, None);
            members.entry(id).or_default().push(member(text));
        } else {
            return None;
        }
    }
    let mut told = Vec::new();
    for (from, sign, to, label, start, end) in &links {
        let first = names.of(from);
        let (from, to) = (first.clone(), names.of(to));
        // A sign at the start is told from the other end.
        let (left, right) = (sign.chars().next()?, sign.chars().next_back()?);
        let dotted = sign.contains("..");
        let (a, arrow, b, means) = match (left, right) {
            ('<', _) if sign.starts_with("<|") => (to, "→", from, true),
            (_, '>') if sign.ends_with("|>") => (from, "→", to, true),
            ('*', _) => (from, "—", to, false),
            (_, '*') => (to, "—", from, false),
            ('o', _) => (from, "—", to, false),
            (_, 'o') => (to, "—", from, false),
            ('<', '>') => (from, "↔", to, false),
            ('<', _) => (to, "→", from, false),
            (_, '>') => (from, "→", to, false),
            _ => (from, "—", to, false),
        };
        let what = match () {
            () if means && dotted => "implements",
            () if means => "inherits",
            () if left == '*' || right == '*' => "is composed of",
            () if left == 'o' || right == 'o' => "aggregates",
            () if dotted && arrow == "→" => "depends on",
            () => "",
        };
        let label = [what, label]
            .iter()
            .filter(|part| !part.is_empty())
            .copied()
            .collect::<Vec<_>>();
        let mut said = linked(&a, arrow, &b, &label.join(", "));
        if let (Some(start), Some(end)) = (start, end) {
            let ends = if a == first { (start, end) } else { (end, start) };
            said.push_str(&format!(", {} to {}", ends.0, ends.1));
        }
        told.push(said);
    }
    let tied: Vec<String> = links.into_iter().flat_map(|(a, _, b, ..)| [a, b]).collect();
    for id in &names.order {
        match members.get(id) {
            Some(members) => {
                told.push(format!("{}: {}", names.of(id), members.join(", ")));
            }
            None if !tied.contains(id) => told.push(names.of(id)),
            None => {}
        }
    }
    told.extend(notes);
    Some(told)
}

fn member(line: &str) -> String {
    let line = line.trim();
    match line.strip_prefix("<<").and_then(|kind| kind.strip_suffix(">>")) {
        Some(kind) => format!("{kind} class"),
        None => clean(&line.replace('~', "")),
    }
}

/// `A "1" *-- "n" B : label`, in its parts.
fn relation(line: &str) -> Option<(&str, &str, &str, &str)> {
    let (ends, label) = match line.rsplit_once(" : ").or_else(|| line.split_once(':')) {
        Some((ends, label)) => (ends, label),
        None => (line, ""),
    };
    let line_at = ends.find("--").into_iter().chain(ends.find("..")).min()?;
    let left = ends[..line_at].trim_end_matches(['<', '|', '*']);
    // A circle is an `o` apart from the name.
    let left = left.strip_suffix(" o").unwrap_or(left);
    let right = ends[line_at + 2..].trim_start_matches(['>', '|', '*']);
    let right = right.strip_prefix("o ").unwrap_or(right);
    let sign = ends[left.len()..ends.len() - right.len()].trim();
    (!left.trim().is_empty() && !right.trim().is_empty()).then_some((
        left.trim(),
        sign,
        right.trim(),
        label,
    ))
}

/// A class with how many there are, which stands on the side of the line.
fn counted(end: &str) -> (&str, Option<String>) {
    let Some(start) = end.find('"') else { return (end, None) };
    let Some(close) = end[start + 1..].find('"') else { return (end, None) };
    let count = end[start + 1..start + 1 + close].trim().to_string();
    let id = if start == 0 { &end[close + 2..] } else { &end[..start] };
    (id.trim(), Some(count))
}

fn entities(body: &[&str]) -> Option<Vec<String>> {
    let mut names = Names::default();
    let mut fields: FxHashMap<String, Vec<String>> = FxHashMap::default();
    let mut links = Vec::new();
    let mut open: Option<String> = None;
    let entity = |text: &str| {
        let text = text.trim();
        match text.split_once('[') {
            Some((id, name)) => {
                (id.trim().to_string(), Some(clean(name.trim_end_matches(']'))))
            }
            None => (text.trim_matches('"').to_string(), None),
        }
    };
    for line in body.iter().map(|line| line.trim()) {
        if line == "}" {
            open.take()?;
            continue;
        }
        if let Some(of) = &open {
            fields.entry(of.clone()).or_default().push(clean(line));
            continue;
        }
        if matches!(
            line.split_whitespace().next()?,
            "direction" | "style" | "classDef" | "class"
        ) {
            continue;
        }
        if let Some(rest) = line.strip_suffix('{')
            && !line.contains("--")
            && !line.contains("..")
        {
            let (id, name) = entity(rest);
            names.meet(&id, name);
            open = Some(id);
            continue;
        }
        let (ends, label) = line.split_once(':').unwrap_or((line, ""));
        let Some(at) = ends.find("--").or_else(|| ends.find("..")) else {
            if ends.contains(char::is_whitespace) {
                return None;
            }
            let (id, name) = entity(ends);
            names.meet(&id, name);
            continue;
        };
        let (left, right) = (&ends[..at], &ends[at + 2..]);
        let split = left.len().checked_sub(2).filter(|at| left.is_char_boundary(*at))?;
        let (from, start) = left.split_at(split);
        let (end, to) = right.split_at_checked(2)?;
        let (from, name) = entity(from);
        names.meet(&from, name);
        let (to, name) = entity(to);
        names.meet(&to, name);
        links.push((from, to, clean(label), many(start)?, many(end)?));
    }
    let mut told: Vec<String> = links
        .iter()
        .map(|(from, to, label, start, end)| {
            let said = linked(&names.of(from), "—", &names.of(to), label);
            format!("{said}, {start} to {end}")
        })
        .collect();
    let tied: Vec<String> = links.into_iter().flat_map(|(a, b, ..)| [a, b]).collect();
    for id in &names.order {
        match fields.get(id) {
            Some(fields) => told.push(format!("{}: {}", names.of(id), fields.join(", "))),
            None if !tied.contains(id) => told.push(names.of(id)),
            None => {}
        }
    }
    Some(told)
}

/// How many a crow's foot stands for.
fn many(sign: &str) -> Option<&'static str> {
    Some(match sign {
        "||" => "1",
        "|o" | "o|" => "0..1",
        "}o" | "o{" => "0..n",
        "}|" | "|{" => "1..n",
        _ => return None,
    })
}

fn pie(head: &str, body: &[&str]) -> Option<Vec<String>> {
    let mut told = Vec::new();
    let mut title = head.split_once("title ").map(|(_, title)| clean(title));
    for line in body {
        let line = line.trim();
        if let Some(text) = line.strip_prefix("title ") {
            title = Some(clean(text));
        } else if line != "showData" {
            let (name, value) = line.rsplit_once(':')?;
            told.push(format!("{} = {}", clean(name), value.trim()));
        }
    }
    if let (Some(title), Some(first)) = (title, told.first_mut()) {
        *first = format!("{title}: {first}");
    }
    Some(told)
}

fn gantt(body: &[&str]) -> Option<Vec<String>> {
    // The tags that say something of a task.
    const TAGS: [(&str, &str); 5] = [
        ("done", ", done"),
        ("active", ", active"),
        ("crit", ", critical"),
        ("milestone", ", milestone"),
        ("vert", ""),
    ];
    let mut told: Vec<String> = Vec::new();
    // The tasks met, by id: their name and the day they end.
    let mut tasks: FxHashMap<&str, (String, Option<i64>)> = FxHashMap::default();
    let mut section = String::new();
    let mut last = None;
    // Days off are not counted in a length: a plan with some keeps its words.
    let counts = !body.iter().any(|line| line.trim().starts_with("excludes"));
    for line in body.iter().map(|line| line.trim()) {
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match word {
            "dateFormat" | "axisFormat" | "tickInterval" | "excludes" | "includes"
            | "todayMarker" | "weekday" | "weekend" | "inclusiveEndDates" | "topAxis" => {
            }
            "title" => told.push(clean(rest)),
            "section" => section = clean(rest),
            _ => {
                let (name, of) = line.split_once(':')?;
                let name = clean(name);
                let mut said = name.clone();
                let mut parts: Vec<&str> = of.split(',').map(str::trim).collect();
                while let Some(tag) = parts.first()
                    && let Some((_, means)) = TAGS.iter().find(|(name, _)| name == tag)
                {
                    said.push_str(means);
                    parts.remove(0);
                }
                let is_time = |part: &str| {
                    part.starts_with("after ")
                        || part.starts_with("until ")
                        || part.starts_with(|c: char| c.is_ascii_digit())
                };
                let id = parts.first().copied().filter(|part| !is_time(part));
                if id.is_some() {
                    parts.remove(0);
                }
                let after = |part: &str| {
                    let ids = part.strip_prefix("after ")?.split_whitespace();
                    ids.map(|id| tasks.get(id)?.1)
                        .try_fold(i64::MIN, |a, b| Some(a.max(b?)))
                };
                // Alone, a time is when it ends, from where the last one did.
                let (start, end) = match parts.as_slice() {
                    [end] => (last, Some(*end)),
                    [start, end] => (day(start).or_else(|| after(start)), Some(*end)),
                    _ => (None, None),
                };
                let end =
                    end.and_then(|end| day(end).or_else(|| Some(start? + length(end)?)));
                let words: Vec<String> = parts
                    .iter()
                    .map(|part| {
                        let (word, ids) = part.split_once(' ').unwrap_or((part, ""));
                        if !matches!(word, "after" | "until") {
                            return part.to_string();
                        }
                        let ids = ids.split_whitespace();
                        let ids = ids.map(|id| tasks.get(id).map_or(id, |task| &task.0));
                        format!("{word} {}", ids.collect::<Vec<_>>().join(" and "))
                    })
                    .collect();
                if let (true, Some(start), Some(end)) = (counts, start, end) {
                    said.push_str(&format!(": {}", date(start)));
                    if end != start {
                        said.push_str(&format!(" to {}", date(end)));
                    }
                    let tied = words.iter().filter(|word| word.contains(' '));
                    for word in tied {
                        said.push_str(&format!(", {word}"));
                    }
                } else if !words.is_empty() {
                    said.push_str(&format!(": {}", words.join(", ")));
                }
                last = end;
                if let Some(id) = id {
                    tasks.insert(id, (name, end));
                }
                if !section.is_empty() {
                    said = format!("[{section}] {said}");
                }
                told.push(said);
            }
        }
    }
    Some(told)
}

fn date(number: i64) -> String {
    let (year, month, day) = calendar::date(number);
    format!("{year:04}-{month:02}-{day:02}")
}

/// A length in days: `10d`, `2w`.
fn length(text: &str) -> Option<i64> {
    let days = |text: &str| text.trim().parse::<i64>().ok();
    let weeks = || Some(days(text.strip_suffix('w')?)? * 7);
    text.strip_suffix('d').and_then(days).or_else(weeks)
}

fn mindmap(body: &[&str]) -> Option<Vec<String>> {
    let mut path: Vec<(usize, String)> = Vec::new();
    let mut told = Vec::new();
    for line in body {
        let depth = line.len() - line.trim_start().len();
        let line = line.trim().split(":::").next()?;
        if line.starts_with("::icon") || line.is_empty() {
            continue;
        }
        // A shape around the text, after an id or not.
        let name = match line.find(['(', '[', '{', ')']) {
            Some(at) if line.ends_with([')', ']', '}', '(']) => {
                clean(line[at..].trim_matches(['(', ')', '[', ']', '{', '}']))
            }
            _ => clean(line),
        };
        path.retain(|(other, _)| *other < depth);
        if let Some((_, parent)) = path.last() {
            told.push(format!("{parent} — {name}"));
        } else {
            told.push(name.clone());
        }
        path.push((depth, name));
    }
    // The root is named by its links.
    if told.len() > 1 {
        told.remove(0);
    }
    Some(told)
}

/// The steps of a visit, with how each one felt and for whom.
fn journey(body: &[&str]) -> Option<Vec<String>> {
    let mut told = Vec::new();
    let mut section = String::new();
    for line in body.iter().map(|line| line.trim()) {
        if let Some(title) = line.strip_prefix("title ") {
            told.push(clean(title));
        } else if let Some(name) = line.strip_prefix("section ") {
            section = format!("[{}] ", clean(name));
        } else {
            let mut parts = line.split(':');
            let (step, score) = (clean(parts.next()?), parts.next()?.trim());
            let who = parts.next().map(clean).filter(|who| !who.is_empty());
            let who = who.map(|who| format!(" ({who})")).unwrap_or_default();
            told.push(format!("{section}{step} = {score} of 5{who}"));
        }
    }
    Some(told)
}

fn timeline(body: &[&str]) -> Option<Vec<String>> {
    let mut told: Vec<String> = Vec::new();
    let mut section = String::new();
    for line in body.iter().map(|line| line.trim()) {
        if let Some(title) = line.strip_prefix("title ") {
            told.push(clean(title));
        } else if let Some(name) = line.strip_prefix("section ") {
            section = format!("[{}] ", clean(name));
        } else {
            let (time, events) = line.split_once(':').unwrap_or((line, ""));
            let events: Vec<String> = events
                .split(" : ")
                .map(clean)
                .filter(|event| !event.is_empty())
                .collect();
            let events = events.join(", ");
            if time.trim().is_empty() {
                // One more event of the time above.
                told.last_mut()?.push_str(&format!(", {events}"));
            } else if events.is_empty() {
                told.push(format!("{section}{}", clean(time)));
            } else {
                told.push(format!("{section}{}: {events}", clean(time)));
            }
        }
    }
    Some(told)
}

fn quadrants(body: &[&str]) -> Option<Vec<String>> {
    let mut told = Vec::new();
    let mut names: [Option<String>; 4] = Default::default();
    let mut points = Vec::new();
    for line in body.iter().map(|line| line.trim()) {
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let axis = match word {
            "x-axis" => "Horizontal",
            "y-axis" => "Vertical",
            "title" => {
                told.push(clean(rest));
                continue;
            }
            "classDef" => continue,
            _ if word.starts_with("quadrant-") => {
                let number: usize = word["quadrant-".len()..].parse().ok()?;
                *names.get_mut(number.checked_sub(1)?)? = Some(clean(rest));
                continue;
            }
            _ => {
                let (name, at) = line.rsplit_once(": [")?;
                let (x, y) = at.split(']').next()?.split_once(',')?;
                let (x, y): (f64, f64) = (x.trim().parse().ok()?, y.trim().parse().ok()?);
                points.push((clean(name.split(":::").next()?), x, y));
                continue;
            }
        };
        let ends: Vec<String> = rest.split("-->").map(clean).collect();
        told.push(format!("{axis} axis: {}", ends.join(" to ")));
    }
    // Counted from the top right, against the clock.
    let of = |x: f64, y: f64| match (x >= 0.5, y >= 0.5) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    };
    for (i, side) in ["top right", "top left", "bottom left", "bottom right"]
        .iter()
        .enumerate()
    {
        let held: Vec<String> = points
            .iter()
            .filter(|(_, x, y)| of(*x, *y) == i)
            .map(|(name, x, y)| format!("{name} ({x}, {y})"))
            .collect();
        let held = if held.is_empty() { "nothing".into() } else { held.join(", ") };
        match &names[i] {
            Some(name) => told.push(format!("{name} ({side}): {held}")),
            None if held != "nothing" => told.push(format!("{side}: {held}")),
            None => {}
        }
    }
    Some(told)
}

/// A history of commits, branch by branch, as it goes.
fn commits(body: &[&str]) -> Option<Vec<String>> {
    let mut told: Vec<String> = Vec::new();
    let mut branch = "main".to_string();
    for line in body.iter().map(|line| line.trim()) {
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let option = |name: &str| {
            let (_, value) = rest.split_once(&format!("{name}:"))?;
            Some(value.split('"').nth(1)?.to_string())
        };
        let name = || {
            let first = rest.split_whitespace().next()?;
            Some(first.trim_matches('"').to_string())
        };
        let tag = option("tag").map(|tag| format!(", tag {tag}")).unwrap_or_default();
        match word {
            "commit" => {
                let id = option("id").or(option("msg")).unwrap_or("commit".into());
                told.push(format!("{branch}: {id}{tag}"));
            }
            "branch" => {
                let new = name()?;
                told.push(format!("{new} leaves {branch}"));
                branch = new;
            }
            "checkout" | "switch" => branch = name()?,
            "merge" => told.push(format!("{} merged into {branch}{tag}", name()?)),
            "cherry-pick" => {
                told.push(format!("{} picked into {branch}{tag}", option("id")?));
            }
            _ => return None,
        }
    }
    let first = told.first_mut()?;
    *first = format!("In order: {first}");
    Some(told)
}

#[cfg(test)]
mod tests {
    use super::read;

    fn assert_read(source: &str, said: &str) {
        assert_eq!(read(source).as_deref(), Some(said), "{source}");
    }

    #[test]
    fn a_flowchart_says_its_links_and_groups() {
        assert_read(
            "flowchart LR\n  A[Order] --> B{Paid?}\n  B -->|yes| C[Ship]\n  B -- no --> D([\"Remind (again)\"])\n  D -.-> B",
            "Order → Paid?; Paid? → Ship (yes); Paid? → Remind (again) (no); \
             Remind (again) → Paid?",
        );
        assert_read(
            "graph TD; A-->B & C; B---D; A<-->D; C --x D; E",
            "A → B; A → C; B — D; A ↔ D; C ⊣ D; E",
        );
        assert_read(
            "flowchart TB\n subgraph front [Front end]\n  W[Web] ==> G[(Gate-way)]\n end\n \
             G -. calls .-> S:::hot\n front --> S\n classDef hot fill:#f00",
            "Web → Gate-way; Gate-way → S (calls); Front end → S; Front end contains Web, Gate-way",
        );
    }

    #[test]
    fn a_sequence_says_its_messages_in_order() {
        assert_read(
            "sequenceDiagram\n participant A as Client\n A->>+B: GET /items\n alt found\n \
             B-->>-A: 200\n else\n B--xA: 404\n end\n Note over A,B: done",
            "In order: Client → B (GET /items); alt [found]; B → Client (200); else []; \
             B → Client (404); end of alt; note on Client, B: done",
        );
    }

    #[test]
    fn states_start_and_end() {
        assert_read(
            "stateDiagram-v2\n [*] --> Idle\n state \"In use\" as Run\n Idle --> Run : start\n \
             Run --> [*] : crash\n state Run {\n  [*] --> Warm\n  Warm --> Hot\n }",
            "Start → Idle; Idle → In use (start); In use → End (crash); \
             Start of In use → Warm; Warm → Hot; \
             In use contains Warm, Hot",
        );
    }

    #[test]
    fn classes_say_what_their_lines_mean() {
        assert_read(
            "classDiagram\n Animal <|-- Dog\n Animal : +int age\n class Dog {\n  +bark() void\n }\n \
             Owner \"1\" --> \"*\" Dog : walks\n Car *-- Wheel\n Shape <|.. Square",
            "Dog → Animal (inherits); Owner → Dog (walks), 1 to *; Car — Wheel (is composed of); \
             Square → Shape (implements); Animal: +int age; Dog: +bark() void",
        );
    }

    #[test]
    fn entities_say_how_many() {
        assert_read(
            "erDiagram\n CUSTOMER ||--o{ ORDER : places\n ORDER {\n  int id PK\n  date made\n }",
            "CUSTOMER — ORDER (places), 1 to 0..n; ORDER: int id PK, date made",
        );
    }

    #[test]
    fn values_dates_and_branches_are_kept() {
        assert_read(
            "pie title Pets\n \"Dogs\" : 60\n \"Cats\" : 40",
            "Pets: Dogs = 60; Cats = 40",
        );
        assert_read(
            "gantt\n dateFormat YYYY-MM-DD\n section Build\n Design :done, a1, 2026-01-01, 10d\n \
             Code :after a1, 20d",
            "[Build] Design, done: 2026-01-01 to 2026-01-11; \
             [Build] Code: 2026-01-11 to 2026-01-31, after Design",
        );
        assert_read(
            "gantt\n dateFormat HH:mm\n Boil :b, 17:49, 2m\n Rest :after b, 5m",
            "Boil: 17:49, 2m; Rest: after Boil, 5m",
        );
        assert_read(
            "gantt\n A :2024-02-28, 2d\n B :1w",
            "A: 2024-02-28 to 2024-03-01; B: 2024-03-01 to 2024-03-08",
        );
        assert_read(
            "mindmap\n  root((Water))\n    Sea\n      Salt\n    River",
            "Water — Sea; Sea — Salt; Water — River",
        );
    }

    #[test]
    fn steps_times_and_places_are_kept() {
        assert_read(
            "journey\n title Visit\n section There\n  Order: 2: Reader, Clerk",
            "Visit; [There] Order = 2 of 5 (Reader, Clerk)",
        );
        assert_read(
            "timeline\n 1957 : Pole : Vostok\n      : Mirny\n 2005 : Concordia",
            "1957: Pole, Vostok, Mirny; 2005: Concordia",
        );
        assert_read(
            "quadrantChart\n x-axis Rare --> Likely\n quadrant-1 Act\n quadrant-3 Skip\n \
             Flood: [0.7, 0.8]\n Dust: [0.6, 0.2]",
            "Horizontal axis: Rare to Likely; Act (top right): Flood (0.7, 0.8); \
             Skip (bottom left): nothing; bottom right: Dust (0.6, 0.2)",
        );
        assert_read(
            "gitGraph\n commit id: \"init\"\n branch dev\n commit\n checkout main\n \
             merge dev tag: \"v1\"",
            "In order: main: init; dev leaves main; dev: commit; dev merged into main, tag v1",
        );
    }

    #[test]
    fn what_is_not_known_is_not_guessed() {
        assert_eq!(read("sankey-beta\n A,B,10"), None);
        assert_eq!(read("flowchart LR\n A ?? B"), None);
        assert_eq!(read(""), None);
    }
}
