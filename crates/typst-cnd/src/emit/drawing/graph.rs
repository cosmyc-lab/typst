//! Nodes, groups and links.
//!
//! - A **node** is a visible closed shape with a text in it, or a text on
//!   its own that a stroke runs to.
//! - A **group** is a shape around nodes, named by its own text.
//! - A **link** is a stroke from one node to another. Strokes that meet away
//!   from any node are one link: a trunk and its branches. A stroke that
//!   ends on the lifeline of a sequence diagram ends at its participant.
//! - An **arrowhead** is a small mark at the end of a stroke.
//! - The text closest to a link is its label.

use rustc_hash::{FxHashMap, FxHashSet};

use super::collect::{Drawing, Label, Path, Rgba};
use super::geom::{B, P, area, dist, dist_path, may_reach};
use super::structure::{Body, MEASURED};
use crate::model::{Direction, GraphBody};

/// How far from a node a stroke may stop and still reach it.
const REACH: f64 = 9.0;
/// The same, for a text without a shape, set further from its strokes.
const BARE: f64 = 16.0;
/// The largest arrowhead.
const HEAD: f64 = 20.0;
/// The end of an arrow that comes from no node, or goes to none.
const NOWHERE: usize = usize::MAX;
/// How far from a link its label may be set.
const NEAR: f64 = 13.0;

struct Node {
    text: String,
    bbox: B,
    /// The outline, for a shape.
    path: Option<usize>,
    labels: Vec<usize>,
}

struct Group {
    path: usize,
    title: Option<usize>,
    nodes: Vec<usize>,
}

/// One end of a stroke.
#[derive(Clone, Copy, Default)]
struct End {
    node: Option<usize>,
    head: bool,
}

struct Stroke {
    path: usize,
    ends: [End; 2],
    at: [P; 2],
}

struct Link {
    from: usize,
    to: usize,
    back: bool,
    forth: bool,
    /// The strokes that belong to this link alone, or to its trunk.
    paths: Vec<usize>,
    labels: Vec<usize>,
}

/// What one kind of line stands for, as the key beside the drawing says: how
/// it is drawn, and the text next to its sample.
struct Kind {
    style: Style,
    label: usize,
}

/// A line's color, and whether it is dashed.
type Style = (Option<Rgba>, bool);

/// What the nodes, the groups and the links say.
pub struct Graph {
    pub text: String,
    /// What the links alone say; `None` without one, only shapes around texts.
    pub links: Option<String>,
    /// The same as data; `None` for shapes that nothing ties.
    pub body: Option<Body>,
}

/// The links and groups of `d`. In a `plot` only shapes are nodes: its texts
/// stand along the axes, not at the ends of their strokes.
pub fn read(d: &mut Drawing, plot: bool) -> Option<Graph> {
    if !plot {
        thin_ribbons(d);
        axes(d);
    }
    let (mut nodes, mut groups) = shapes(d);
    if !plot {
        circles(d, &mut nodes);
        junctions(d, &mut nodes);
    }
    let kinds = if plot { vec![] } else { line_kinds(d, &nodes) };
    let sides = if plot { vec![] } else { polygons(d, &mut nodes) };
    let mut links = glyph_links(d, &nodes);
    links.extend(sides);
    links.extend(shape_links(d, &nodes));
    frames(d, &mut nodes, &mut groups);
    let strokes = stroke_links(d, &mut nodes);
    // A head whose short line was found is no link of its own.
    links.retain(|link| {
        let twin = |o: &Link| (o.from, o.to) == (link.from, link.to) && o.forth;
        let is_lone = link.paths.iter().any(|&p| lone_head(d, p).is_some());
        !(is_lone && strokes.iter().any(twin))
    });
    links.extend(strokes);
    label_links(d, &nodes, &groups, &mut links);
    title_groups(d, &nodes, &links, &mut groups);
    // An arrow from nowhere to a shape means something when a text says what
    // (a start); two numbers tied by a line are a ruler.
    links.retain(|link| {
        let bare = |n: usize| {
            nodes[n].path.is_none() && super::chart::number(&nodes[n].text).is_some()
        };
        let bare_end = |n: usize| n != NOWHERE && nodes[n].path.is_none();
        // A line after "Name:" is there to be written on.
        let field = |n: usize| bare_end(n) && nodes[n].text.ends_with([':', '：']);
        if !link.back && !link.forth && (field(link.from) || field(link.to)) {
            return false;
        }
        if plot && (bare_end(link.from) || bare_end(link.to)) {
            false
        } else if link.from == NOWHERE || link.to == NOWHERE {
            !link.labels.is_empty()
        } else {
            link.back || link.forth || !(bare(link.from) && bare(link.to))
        }
    });
    // A line without an arrow is said from its higher end, then the left one;
    // the other way round in a tree that grows sideways.
    let across = grows_sideways(&nodes, &links);
    for link in &mut links {
        if link.back || link.forth {
            continue;
        }
        let (a, b) = (nodes[link.from].bbox, nodes[link.to].bbox);
        let (higher, before) = (b.y1 < a.y0, b.x1 < a.x0);
        let level = if across { b.overlap_x(&a) } else { b.overlap_y(&a) } > 0.0;
        let (first, second) = if across { (before, higher) } else { (higher, before) };
        if first || (level && second) {
            std::mem::swap(&mut link.from, &mut link.to);
        }
    }
    words_below(d, &mut nodes, &mut links);
    // A kind of line that ties nothing here is still written on the page.
    for kind in &kinds {
        let label = d.labels[kind.label].text.clone();
        if !links
            .iter()
            .any(|link| kind_of(d, link, &kinds) == Some(label.as_str()))
        {
            d.labels[kind.label].used = false;
        }
    }
    if links.is_empty() && groups.is_empty() {
        let text = pile(&nodes)?;
        for &l in nodes.iter().flat_map(|node| &node.labels) {
            d.labels[l].used = true;
        }
        return Some(Graph { text, links: None, body: None });
    }

    let body = body(d, &nodes, &groups, &links, &kinds);
    let names = names(&nodes);
    let mut said = vec![false; nodes.len()];
    let mut parts = Vec::new();
    for link in &links {
        for end in [link.from, link.to].into_iter().filter(|&end| end != NOWHERE) {
            said[end] = true;
        }
        if link.from == NOWHERE || link.to == NOWHERE {
            let texts: Vec<&str> =
                link.labels.iter().map(|&i| d.labels[i].text.as_str()).collect();
            let text = texts.join(" ");
            parts.push(if link.to == NOWHERE {
                format!("{} → {text}", names[link.from])
            } else {
                format!("{text} → {}", names[link.to])
            });
            continue;
        }
        let arrow = match (link.back, link.forth) {
            (false, true) => "→",
            (true, false) => "←",
            (true, true) => "↔",
            (false, false) => "—",
        };
        let (from, to, arrow) = if arrow == "←" {
            (link.to, link.from, "→")
        } else {
            (link.from, link.to, arrow)
        };
        let mut part = format!("{} {arrow} {}", names[from], names[to]);
        let texts: Vec<&str> =
            link.labels.iter().map(|&i| d.labels[i].text.as_str()).collect();
        let texts = texts.join(" ");
        let kind = kind_of(d, link, &kinds).unwrap_or_default();
        let told = [texts.as_str(), kind].into_iter().filter(|said| !said.is_empty());
        let told: Vec<&str> = told.collect();
        if !told.is_empty() {
            part.push_str(&format!(" ({})", told.join(", ")));
        }
        // The lines of a grid say the same thing over and over.
        if arrow != "—" || !parts.contains(&part) {
            parts.push(part);
        }
    }
    let linked = (!links.is_empty()).then(|| parts.join("; "));
    for group in &groups {
        // What a named group inside this one holds is said with that one.
        let bbox = d.paths[group.path].bbox;
        let inner: Vec<&Group> = groups
            .iter()
            .filter(|g| g.title.is_some() && around(&bbox, &d.paths[g.path].bbox))
            .collect();
        let held = |b: &B| inner.iter().any(|g| around(&d.paths[g.path].bbox, b));
        let members: Vec<&str> = (group.nodes.iter())
            .filter(|&&n| !held(&nodes[n].bbox))
            .map(|&n| names[n].as_str())
            .chain(
                (inner.iter())
                    .filter(|g| !held(&d.paths[g.path].bbox))
                    .filter_map(|g| g.title)
                    .map(|title| d.labels[title].text.as_str()),
            )
            .collect();
        let part = match group.title {
            Some(title) => {
                format!("{} contains {}", d.labels[title].text, members.join(", "))
            }
            // One outline just around another: how a final state is drawn.
            None if members.len() == 1 => format!("Double outline: {}", members[0]),
            None => format!("Together: {}", members.join(", ")),
        };
        for &n in &group.nodes {
            said[n] = true;
        }
        parts.push(part);
    }
    for link in &links {
        for &l in &link.labels {
            d.labels[l].used = true;
        }
    }
    for group in &groups {
        if let Some(title) = group.title {
            d.labels[title].used = true;
        }
    }
    for (node, said) in nodes.iter().zip(said) {
        for &l in &node.labels {
            d.labels[l].used |= said;
        }
    }
    Some(Graph { text: parts.join("; "), links: linked, body })
}

/// The nodes, the groups and the links as data.
fn body(
    d: &Drawing,
    nodes: &[Node],
    groups: &[Group],
    links: &[Link],
    kinds: &[Kind],
) -> Option<Body> {
    let mut body = GraphBody::from_origin(MEASURED);
    let texts = |link: &Link| {
        let texts = link.labels.iter().map(|&i| d.labels[i].text.as_str());
        texts.collect::<Vec<_>>().join(" ")
    };
    let mut seen: Vec<(usize, usize, String)> = Vec::new();
    for (i, link) in links.iter().enumerate() {
        let text = texts(link);
        let mut end = |n: usize| {
            // A text at the free end of an arrow is what it leads to.
            let (key, name) = if n == NOWHERE {
                (format!("t{i}"), text.as_str())
            } else {
                let of = groups.iter().position(|g| nodes[n].path == Some(g.path));
                let key = of.map_or_else(|| format!("n{n}"), |g| format!("g{g}"));
                (key, nodes[n].text.as_str())
            };
            body.vertex(&key, name);
            key
        };
        let (from, to) = (end(link.from), end(link.to));
        let is_open = link.from == NOWHERE || link.to == NOWHERE;
        let text = if is_open { String::new() } else { text };
        let direction = match (link.back, link.forth) {
            _ if is_open => Direction::Forward,
            (false, false) => Direction::None,
            (true, true) => Direction::Both,
            _ => Direction::Forward,
        };
        // The lines of a grid say the same thing over and over.
        if direction == Direction::None {
            let line = (link.from, link.to, text.clone());
            if seen.contains(&line) {
                continue;
            }
            seen.push(line);
        }
        let is_back = !is_open && link.back && !link.forth;
        let (from, to) = if is_back { (to, from) } else { (from, to) };
        let edge = body.edge(&from, &to, &text);
        edge.direction = direction;
        edge.kind = kind_of(d, link, kinds).map(Into::into);
    }
    // Each is in the smallest group around it.
    let bbox = |group: &Group| d.paths[group.path].bbox;
    let is_double = |group: &Group| group.title.is_none() && group.nodes.len() == 1;
    let around = |inner: &B, own: Option<usize>, holds: &dyn Fn(&Group) -> bool| {
        (groups.iter().enumerate())
            .filter(|&(g, group)| {
                Some(g) != own
                    && !is_double(group)
                    && holds(group)
                    && around(&bbox(group), inner)
            })
            .min_by(|(_, a), (_, b)| bbox(a).area().total_cmp(&bbox(b).area()))
            .map(|(g, _)| format!("g{g}"))
    };
    for (g, group) in groups.iter().enumerate() {
        if is_double(group) {
            let n = group.nodes[0];
            body.vertex(&format!("n{n}"), &nodes[n].text).kind =
                Some("double outline".into());
            continue;
        }
        let title = group.title.map(|title| d.labels[title].text.as_str());
        let parent = around(&bbox(group), Some(g), &|_| true);
        let vertex = body.vertex(&format!("g{g}"), title.unwrap_or_default());
        if title.is_none() {
            vertex.kind = Some("group".into());
        }
        vertex.parent = parent;
        for &n in &group.nodes {
            let parent = around(&nodes[n].bbox, None, &|group| group.nodes.contains(&n));
            let parent = parent.unwrap_or_else(|| format!("g{g}"));
            body.vertex(&format!("n{n}"), &nodes[n].text).parent = Some(parent);
        }
    }
    body.done()
}

/// The words of a sentence under its tree: a text that nothing leads to,
/// right below a text that ends a branch, is what stands there.
fn words_below(d: &Drawing, nodes: &mut Vec<Node>, links: &mut Vec<Link>) {
    let is_tree = links.len() > 1
        && links.iter().all(|link| {
            !link.back
                && !link.forth
                && link.from != NOWHERE
                && link.to != NOWHERE
                && nodes[link.from].path.is_none()
                && nodes[link.to].path.is_none()
                && nodes[link.from].bbox.y1 < nodes[link.to].bbox.y0
        });
    if !is_tree {
        return;
    }
    let ends: Vec<usize> = (0..nodes.len())
        .filter(|&n| links.iter().any(|link| link.to == n))
        .filter(|&n| !links.iter().any(|link| link.from == n))
        .collect();
    for (i, label) in d.labels.iter().enumerate() {
        let is_taken = label.used
            || links.iter().any(|link| link.labels.contains(&i))
            || links.iter().any(|link| {
                [link.from, link.to].iter().any(|&n| nodes[n].labels.contains(&i))
            });
        if is_taken {
            continue;
        }
        let above = ends.iter().copied().find(|&n| {
            let (over, under) = (nodes[n].bbox, label.bbox);
            let gap = under.y0 - over.y1;
            (over.center().0 - under.center().0).abs() < 2.0
                && gap > -1.0
                && gap < 1.5 * label.size
        });
        let Some(from) = above else { continue };
        let to = nodes.iter().position(|node| node.labels == [i]);
        let to = to.unwrap_or_else(|| {
            nodes.push(Node {
                text: label.text.clone(),
                bbox: label.bbox,
                path: None,
                labels: vec![i],
            });
            nodes.len() - 1
        });
        let (paths, labels) = (Vec::new(), Vec::new());
        links.push(Link { from, to, back: false, forth: false, paths, labels });
    }
}

/// Whether the nodes tied by lines stand in fewer columns than rows: the
/// levels of a tree drawn from left to right.
fn grows_sideways(nodes: &[Node], links: &[Link]) -> bool {
    let tied: Vec<P> = links
        .iter()
        .filter(|link| !link.back && !link.forth)
        .flat_map(|link| [link.from, link.to])
        .filter(|&n| n != NOWHERE)
        .map(|n| nodes[n].bbox.center())
        .collect();
    let levels = |key: fn(&P) -> f64| {
        let mut places: Vec<f64> = tied.iter().map(key).collect();
        places.sort_by(f64::total_cmp);
        places.dedup_by(|a, b| (*a - *b).abs() < 4.0);
        places.len()
    };
    levels(|c| c.0) < levels(|c| c.1)
}

/// Whether `outer` is a larger box around `inner`.
fn around(outer: &B, inner: &B) -> bool {
    outer.holds(inner, 0.5) && outer.area() > 1.05 * inner.area()
}

/// Boxes that touch one after the other and nothing else: layers, a pyramid,
/// the fields of a record. Their order is what the drawing says.
fn pile(nodes: &[Node]) -> Option<String> {
    if nodes.len() < 3 {
        return None;
    }
    let said = |down: bool| {
        // Along the pile, then across it.
        let spans = |b: &B| {
            if down { (b.y0, b.y1, b.center().0) } else { (b.x0, b.x1, b.center().1) }
        };
        let mut order: Vec<&Node> = nodes.iter().collect();
        order.sort_by(|a, b| spans(&a.bbox).0.total_cmp(&spans(&b.bbox).0));
        let piled = order.windows(2).all(|pair| {
            let ((_, end, a), (start, _, b)) =
                (spans(&pair[0].bbox), spans(&pair[1].bbox));
            (start - end).abs() < 1.5 && (a - b).abs() < 1.5
        });
        piled.then(|| order.iter().map(|n| n.text.as_str()).collect::<Vec<_>>())
    };
    if let Some(names) = said(true) {
        Some(format!("From top to bottom: {}", names.join("; ")))
    } else {
        said(false).map(|names| format!("From left to right: {}", names.join("; ")))
    }
}

/// The nodes' names, told apart by a number when two read the same.
fn names(nodes: &[Node]) -> Vec<String> {
    nodes
        .iter()
        .enumerate()
        .map(|(i, node)| {
            let same = |n: &&Node| n.text == node.text;
            if nodes.iter().filter(same).count() < 2 {
                return node.text.clone();
            }
            let rank = nodes[..=i].iter().filter(same).count();
            format!("{} [{rank}]", node.text)
        })
        .collect()
}

/// The shapes that hold a text, and the shapes around them.
fn shapes(d: &Drawing) -> (Vec<Node>, Vec<Group>) {
    let mut held: Vec<Vec<usize>> = vec![Vec::new(); d.paths.len()];
    for (i, label) in d.labels.iter().enumerate() {
        if !label.used
            && let Some(home) = d.home(&label.bbox)
            && !d.paths[home].used
        {
            held[home].push(i);
        }
    }
    let texted: Vec<usize> = (0..d.paths.len())
        .filter(|&i| !held[i].is_empty() && !is_backing(d, i, &held[i]))
        .filter(|&i| !is_set_of_dots(d, i, &held[i]))
        .collect();
    let around =
        |outer: usize, inner: usize| around(&d.paths[outer].bbox, &d.paths[inner].bbox);
    let mut nodes = Vec::new();
    for &i in &texted {
        if texted.iter().any(|&j| around(i, j)) {
            continue;
        }
        let texts: Vec<&str> =
            held[i].iter().map(|&l| d.labels[l].text.as_str()).collect();
        nodes.push(Node {
            text: texts.join(" / "),
            bbox: d.paths[i].bbox,
            path: Some(i),
            labels: held[i].clone(),
        });
    }
    let mut groups = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        // The paper of a drawing is not a frame.
        let paper = path.stroke.is_none()
            && d.paths.iter().all(|p| path.bbox.holds(&p.bbox, 1.0));
        if !path.closed || !path.visible() || path.used || paper {
            continue;
        }
        let members: Vec<usize> = (0..nodes.len())
            .filter(|&n| nodes[n].path.is_some_and(|p| around(i, p)))
            .collect();
        if members.is_empty() {
            continue;
        }
        groups.push(Group { path: i, title: None, nodes: members });
    }
    // A strip all along the top of an area names it: it is no part of it.
    for group in &mut groups {
        let b = d.paths[group.path].bbox;
        // The layers of a stack are all as wide: the first names nothing.
        let spans = |n: usize| {
            let own = nodes[n].bbox;
            let (left, right) = (own.x0 - b.x0, b.x1 - own.x1);
            left < 9.0 && (left - right).abs() < 1.0
        };
        let is_strip = |n: &usize| {
            let own = nodes[*n].bbox;
            nodes[*n].labels.len() == 1
                && spans(*n)
                && own.y0 - b.y0 < 9.0
                && own.h() < 0.6 * b.h()
                && group.nodes.iter().all(|other| other == n || !spans(*other))
        };
        if group.nodes.len() > 1
            && let Some(at) = group.nodes.iter().position(is_strip)
        {
            group.title = Some(nodes[group.nodes.remove(at)].labels[0]);
        }
    }
    // A frame around the whole drawing groups nothing, unless named.
    groups.retain(|group| {
        let is_whole = group.nodes.len() == nodes.len() && held[group.path].is_empty();
        group.title.is_some() || !is_whole
    });
    let titles: Vec<usize> = groups.iter().filter_map(|group| group.title).collect();
    for group in &mut groups {
        group
            .nodes
            .retain(|&n| !nodes[n].labels.iter().any(|l| titles.contains(l)));
    }
    (nodes, groups)
}

/// Take each long and thin filled shape without a text, a line painted with a
/// brush, for the line down its middle.
fn thin_ribbons(d: &mut Drawing) {
    for i in 0..d.paths.len() {
        let path = &d.paths[i];
        let n = path.points.len();
        if path.used || !path.closed || path.stroke.is_some() || n < 12 {
            continue;
        }
        let around: f64 = path.points.windows(2).map(|w| dist(w[0], w[1])).sum();
        let (long, wide) = (around / 2.0, 2.0 * area(&path.points) / around);
        if long < 1.5 * HEAD
            || long < 7.0 * wide
            || wide > 0.75 * HEAD
            || d.labels.iter().any(|l| path.bbox.holds(&l.bbox, 0.0))
        {
            continue;
        }
        // Its two ends are the points furthest apart.
        let furthest = |from: P| {
            (0..n)
                .max_by(|&a, &b| {
                    dist(from, path.points[a]).total_cmp(&dist(from, path.points[b]))
                })
                .unwrap_or_default()
        };
        let a = furthest(path.points[0]);
        let b = furthest(path.points[a]);
        let (a, b) = (a.min(b), a.max(b));
        let there = &path.points[a..=b];
        let back: Vec<P> =
            path.points[b..].iter().chain(&path.points[..=a]).copied().collect();
        let steps = 8;
        let on = |side: &[P], t: usize| side[t * (side.len() - 1) / steps];
        let mut line: Vec<P> = (0..=steps)
            .map(|t| {
                let (p, q) = (on(there, t), on(&back, steps - t));
                ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0)
            })
            .collect();
        // A brush stops short of what it ties.
        for (end, inner) in [(0, 1), (steps, steps - 1)] {
            let (p, q) = (line[end], line[inner]);
            let step = 1.5 * wide / dist(p, q).max(1e-6);
            line[end] = (p.0 + (p.0 - q.0) * step, p.1 + (p.1 - q.1) * step);
        }
        let path = &mut d.paths[i];
        // Its shadow is no line of its own.
        path.used = path.fill.is_some_and(|c| c[3] < 100);
        path.closed = false;
        path.stroke = path.fill.take();
        path.points = line;
    }
}

/// Whether the shape is a set whose elements are dots with a name each, for
/// links to go from one set to another.
fn is_set_of_dots(d: &Drawing, shape: usize, held: &[usize]) -> bool {
    held.len() > 1
        && d.paths[shape].points.len() > 8
        && held.iter().all(|&l| {
            d.paths.iter().any(|dot| {
                dot.closed
                    && dot.visible()
                    && dot.bbox.diag() < 12.0
                    && d.labels[l].bbox.dist(dot.bbox.center()) < 12.0
                    && is_dot(&dot.points)
            })
        })
}

/// The axes of a figure of geometry: a level arrow and an upright one that
/// cross near their tails. They tie nothing, nor do the lines set on them.
fn axes(d: &mut Drawing) {
    let arrows = |d: &Drawing, level: bool| -> Vec<(usize, usize)> {
        let is_long = |path: &Path| {
            let (w, h) = (path.bbox.w(), path.bbox.h());
            let (long, thin) = if level { (w, h) } else { (h, w) };
            !path.used && !path.closed && path.visible() && long > 50.0 && thin < 0.1
        };
        (0..d.paths.len())
            .filter(|&i| is_long(&d.paths[i]))
            .filter_map(|i| Some((i, (0..2).find(|&e| ends_in_head(d, i, e))?)))
            .collect()
    };
    let (level, upright) = (arrows(d, true), arrows(d, false));
    let pairs = level.iter().flat_map(|a| upright.iter().map(move |b| (*a, *b)));
    let crosses = |&(a, b): &((usize, usize), (usize, usize))| {
        let ends = |(i, e): (usize, usize)| {
            let points = &d.paths[i].points;
            let ends = [points[0], points[points.len() - 1]];
            (ends[1 - e], ends[e])
        };
        let ((tail, tip), (foot, top)) = (ends(a), ends(b));
        // How far along each the two cross, from its tail.
        let over = (foot.0 - tail.0) / (tip.0 - tail.0);
        let up = (tail.1 - foot.1) / (top.1 - foot.1);
        let past = |share: f64, long: f64| share * long > 2.0 && share < 0.3;
        past(over, (tip.0 - tail.0).abs()) && past(up, (top.1 - foot.1).abs())
    };
    let found: Vec<_> = pairs.filter(crosses).collect();
    let [((x, _), (y, _))] = found[..] else { return };
    let own = [d.paths[x].points.clone(), d.paths[y].points.clone()];
    let on = |p: &P| own.iter().any(|axis| dist_path(*p, axis) < 1.0);
    for (i, path) in d.paths.iter_mut().enumerate() {
        let ends = [path.points[0], path.points[path.points.len() - 1]];
        let is_square = path
            .points
            .windows(2)
            .all(|w| (w[0].0 - w[1].0).abs() < 0.1 || (w[0].1 - w[1].1).abs() < 0.1);
        let is_head = path.bbox.diag() < HEAD
            && own.iter().any(|axis| {
                [axis[0], axis[axis.len() - 1]]
                    .iter()
                    .any(|p| path.bbox.dist(*p) < 1.0)
            });
        path.used |= i == x
            || i == y
            || is_head
            || (!path.closed && is_square && ends.iter().any(on));
    }
}

/// The circles without a text that links end at, each named by the text over,
/// under or beside it: the places of a Petri net, the dots of a graph.
fn circles(d: &Drawing, nodes: &mut Vec<Node>) {
    let is_round = |path: &Path| {
        let b = path.bbox;
        !path.used
            && path.closed
            && path.visible()
            && (b.w() - b.h()).abs() < 1.0
            && (8.0..40.0).contains(&b.w())
            && (area(&path.points) / b.area() - std::f64::consts::FRAC_PI_4).abs() < 0.03
    };
    let is_met = |path: &Path| {
        d.paths.iter().any(|p| {
            !p.closed
                && p.visible()
                && !p.used
                && [p.points[0], p.points[p.points.len() - 1]]
                    .iter()
                    .any(|p| dist_path(*p, &path.points) < 4.0)
        })
    };
    let mut found: Vec<(usize, usize)> = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        let (b, c) = (path.bbox, path.bbox.center());
        let is_known = nodes.iter().any(|n| n.path == Some(i) || n.bbox.dist(c) == 0.0)
            || found.iter().any(|&(o, _)| d.paths[o].bbox.dist(c) == 0.0);
        if is_known || !is_round(path) || !is_met(path) {
            continue;
        }
        let off = |l: usize| {
            let (own, at) = (d.labels[l].bbox, d.labels[l].bbox.center());
            if (at.0 - c.0).abs() < 2.0 {
                (own.y0 - b.y1).max(b.y0 - own.y1)
            } else if (at.1 - c.1).abs() < 2.5 {
                (own.x0 - b.x1).max(b.x0 - own.x1)
            } else {
                f64::INFINITY
            }
        };
        let name = (0..d.labels.len())
            .filter(|&l| (-1.0..NEAR).contains(&off(l)))
            .filter(|&l| {
                let label = &d.labels[l];
                !label.used
                    && label.text.contains(char::is_alphanumeric)
                    && label.text.chars().count() <= 24
                    && !nodes.iter().any(|n| n.labels.contains(&l))
                    && !found.iter().any(|&(_, o)| o == l)
            })
            .min_by(|&a, &b| off(a).total_cmp(&off(b)));
        // One without a name is a mark of another kind.
        let Some(name) = name else { return };
        found.push((i, name));
    }
    if found.len() < 2 {
        return;
    }
    nodes.extend(found.into_iter().map(|(i, name)| Node {
        text: d.labels[name].text.clone(),
        bbox: d.paths[i].bbox,
        path: Some(i),
        labels: vec![name],
    }));
}

/// A frame with a title that a link ends at, from outside, is a node too.
fn frames(d: &Drawing, nodes: &mut Vec<Node>, groups: &mut [Group]) {
    for group in groups {
        let frame = &d.paths[group.path];
        let is_reached = d.paths.iter().any(|path| {
            let n = path.points.len();
            !path.closed
                && path.visible()
                && !path.used
                && path.bbox.diag() > HEAD
                && [(0, 1), (n - 1, n - 2)].iter().any(|&(end, inner)| {
                    dist_path(path.points[end], &frame.points) < 9.0
                        && frame.bbox.dist(path.points[inner]) > 0.0
                        && frame.bbox.dist(path.points[end]) > 0.0
                })
        });
        if !is_reached {
            continue;
        }
        let title = group.title.or_else(|| title(d, group, nodes, &[]));
        let Some(title) = title else { continue };
        group.title = Some(title);
        nodes.push(Node {
            text: d.labels[title].text.clone(),
            bbox: frame.bbox,
            path: Some(group.path),
            labels: vec![title],
        });
    }
}

/// The small circles without a text where several links meet, the summing
/// point of a control loop: named by the text over or under them, if any.
fn junctions(d: &mut Drawing, nodes: &mut Vec<Node>) {
    let mut found = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        let b = path.bbox;
        let round = (b.w() - b.h()).abs() < 1.0
            && (area(&path.points) / b.area() - std::f64::consts::FRAC_PI_4).abs() < 0.03;
        if path.used
            || !path.closed
            || !path.visible()
            || !round
            || !(10.0..40.0).contains(&b.w())
            || nodes
                .iter()
                .any(|n| n.path == Some(i) || b.dist(n.bbox.center()) == 0.0)
            || found
                .iter()
                .any(|(_, o, _): &(usize, B, _)| o.dist(b.center()) == 0.0)
        {
            continue;
        }
        let met = d
            .paths
            .iter()
            .filter(|p| !p.closed && p.visible() && !p.used)
            .flat_map(|p| [p.points[0], p.points[p.points.len() - 1]])
            .filter(|p| dist_path(*p, &path.points) < 2.5)
            .count();
        if met < 3 {
            continue;
        }
        let name = (0..d.labels.len()).find(|&l| {
            let label = &d.labels[l];
            let c = label.bbox.center();
            !label.used
                && (c.0 - b.center().0).abs() < 2.0
                && label.bbox.dist((c.0, c.1.clamp(b.y0, b.y1))) < NEAR
                && !nodes.iter().any(|n| n.labels.contains(&l))
                && label.text.contains(char::is_alphanumeric)
        });
        found.push((i, b, name));
    }
    if 2 * found.len() > nodes.len() {
        return;
    }
    nodes.extend(found.into_iter().map(|(i, bbox, name)| Node {
        text: name.map_or("○".into(), |l| d.labels[l].text.clone()),
        bbox,
        path: Some(i),
        labels: name.into_iter().collect(),
    }));
}

/// The sides of the figures of geometry: a triangle whose corners have names,
/// and the lines from its corners to the points named inside.
fn polygons(d: &mut Drawing, nodes: &mut Vec<Node>) -> Vec<Link> {
    let mut links = Vec::new();
    // The name closest to a point, and not `inside` the figure unless it is.
    let name = |d: &Drawing, p: P, outline: Option<&[P]>| {
        (0..d.labels.len())
            .filter(|&l| {
                let label = &d.labels[l];
                let inside = |line| super::geom::inside(label.bbox.center(), line);
                !label.used
                    && label.text.chars().count() <= 3
                    && label.text.starts_with(char::is_alphabetic)
                    && !outline.is_some_and(inside)
            })
            .map(|l| (l, d.labels[l].bbox.dist(p)))
            .filter(|(_, far)| *far < 14.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(l, _)| l)
    };
    for i in 0..d.paths.len() {
        let path = &d.paths[i];
        let mut corners = path.points.clone();
        corners.dedup_by(|a, b| dist(*a, *b) < 0.5);
        if corners.len() > 1 && dist(corners[0], corners[corners.len() - 1]) < 0.5 {
            corners.pop();
        }
        if path.used
            || !path.closed
            || !path.visible()
            || !(3..=8).contains(&corners.len())
            || path.bbox.diag() < 30.0
        {
            continue;
        }
        let names = corners.iter().map(|&p| name(d, p, Some(&path.points)));
        let Some(mut names) = names.collect::<Option<Vec<_>>>() else {
            continue;
        };
        if (1..names.len()).any(|i| names[..i].contains(&names[i])) {
            continue;
        }
        // The lines inside: from a corner, to another point where lines meet.
        let mut points = corners.clone();
        let sides = corners.len();
        let mut ties: Vec<(usize, usize, usize)> =
            (0..sides).map(|k| (k, (k + 1) % sides, i)).collect();
        let outline = path.clone();
        let within = |p: P| super::geom::inside(p, &outline.points);
        let is_line =
            |o: &Path| !o.used && !o.closed && o.visible() && o.points.len() == 2;
        for j in (0..d.paths.len()).filter(|&j| is_line(&d.paths[j])) {
            let ends = [d.paths[j].points[0], d.paths[j].points[1]];
            let at = |points: &[P], p: P| points.iter().position(|q| dist(*q, p) < 1.0);
            let Some(e) = ends.iter().position(|p| at(&corners, *p).is_some()) else {
                continue;
            };
            let (from, end) = (at(&corners, ends[e]).unwrap_or_default(), ends[1 - e]);
            let to = match at(&points, end) {
                Some(to) => to,
                None => {
                    let meet = |o: &&Path| is_line(o) && at(&o.points, end).is_some();
                    let count = d.paths.iter().filter(meet).count();
                    let Some(l) = name(d, end, None) else { continue };
                    if !within(end) || count < 2 || names.contains(&l) {
                        continue;
                    }
                    points.push(end);
                    names.push(l);
                    points.len() - 1
                }
            };
            ties.push((from, to, j));
        }
        // What stands in it is no text of a box.
        if points.len() > sides {
            for node in nodes.iter_mut().filter(|node| node.path == Some(i)) {
                node.labels.clear();
            }
        }
        let own: Vec<usize> = names
            .iter()
            .map(|&l| {
                let known = nodes.iter().position(|node| node.labels.contains(&l));
                known.unwrap_or_else(|| {
                    nodes.push(Node {
                        text: d.labels[l].text.clone(),
                        bbox: d.labels[l].bbox,
                        path: None,
                        labels: vec![l],
                    });
                    nodes.len() - 1
                })
            })
            .collect();
        for (from, to, line) in ties {
            // Each side is a line of its own, for the text set along it.
            let line = if line == i {
                let mut side = outline.clone();
                side.points = vec![points[from], points[to]];
                side.bbox = B::of(&side.points);
                side.closed = false;
                d.paths.push(side);
                d.paths.len() - 1
            } else {
                line
            };
            d.paths[line].used = true;
            links.push(Link {
                from: own[from],
                to: own[to],
                back: false,
                forth: false,
                paths: vec![line],
                labels: Vec::new(),
            });
        }
    }
    // A figure whose inside was told is no node.
    let gone: Vec<usize> = (0..nodes.len())
        .filter(|&n| nodes[n].path.is_some() && nodes[n].labels.is_empty())
        .filter(|&n| links.iter().all(|link| link.from != n && link.to != n))
        .filter(|&n| {
            let outline = &d.paths[nodes[n].path.unwrap_or_default()].points;
            links.iter().any(|link| {
                link.paths.iter().any(|&p| {
                    d.paths[p]
                        .points
                        .iter()
                        .all(|q| outline.iter().any(|c| dist(*c, *q) < 0.5))
                })
            })
        })
        .collect();
    for &n in gone.iter().rev() {
        nodes.remove(n);
        for end in links.iter_mut().flat_map(|link| [&mut link.from, &mut link.to]) {
            *end -= usize::from(*end > n);
        }
    }
    links
}

/// Whether the shape is only the ground of a link's label: cut to its text,
/// with a stroke that goes through it.
fn is_backing(d: &Drawing, shape: usize, held: &[usize]) -> bool {
    let &[label] = held else { return false };
    let (b, label) = (&d.paths[shape].bbox, &d.labels[label]);
    b.h() < 1.8 * label.size
        && b.w() < label.bbox.w() + 1.5 * label.size
        && d.paths.iter().any(|path| {
            !path.closed
                && path.visible()
                && dist_path(b.center(), &path.points) < 0.3 * b.h()
                && [path.points.first(), path.points.last()]
                    .into_iter()
                    .flatten()
                    .all(|end| b.dist(*end) > 1.0)
        })
}

/// The arrows set as characters between two nodes.
fn glyph_links(d: &mut Drawing, nodes: &[Node]) -> Vec<Link> {
    let mut links = Vec::new();
    for label in &mut d.labels {
        let Some((dx, dy, back, forth)) = arrow_glyph(&label.text) else { continue };
        let (c, b) = (label.bbox.center(), label.bbox);
        // The closest node on each side, on the arrow's own line.
        let side = |sign: f64| {
            nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| {
                    let to = n.bbox.center();
                    let along = (to.0 - c.0) * dx + (to.1 - c.1) * dy;
                    let level = if dx != 0.0 {
                        n.bbox.overlap_y(&b) > 0.0
                    } else {
                        n.bbox.overlap_x(&b) > 0.0
                    };
                    along * sign > 0.0 && level
                })
                .min_by(|(_, a), (_, b)| a.bbox.dist(c).total_cmp(&b.bbox.dist(c)))
                .map(|(i, _)| i)
        };
        if let (Some(from), Some(to)) = (side(-1.0), side(1.0)) {
            label.used = true;
            links.push(Link {
                from,
                to,
                back,
                forth,
                paths: Vec::new(),
                labels: Vec::new(),
            });
        }
    }
    links
}

/// The arrows drawn as one solid shape between two nodes.
fn shape_links(d: &Drawing, nodes: &[Node]) -> Vec<Link> {
    let mut links = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        if path.used || !path.closed || !path.visible() {
            continue;
        }
        let head = lone_head(d, i);
        let Some((tail, tip)) = arrow_shape(&path.points).or(head) else { continue };
        // The closest node beyond each end.
        let beyond = |at: P, from: P| {
            nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.path != Some(i) && n.bbox.dist(at) < BARE)
                .filter(|(_, n)| {
                    let c = n.bbox.center();
                    let along =
                        (c.0 - at.0) * (at.0 - from.0) + (c.1 - at.1) * (at.1 - from.1);
                    // A head alone must point right at a shape, away from another.
                    let straight = dist(c, at) * dist(at, from) * 0.96;
                    if head.is_some() {
                        along > straight && n.path.is_some()
                    } else {
                        along > 0.0
                    }
                })
                .min_by(|(_, a), (_, b)| a.bbox.dist(at).total_cmp(&b.bbox.dist(at)))
                .map(|(n, _)| n)
        };
        if let (Some(from), Some(to)) = (beyond(tail, tip), beyond(tip, tail))
            && from != to
        {
            links.push(Link {
                from,
                to,
                back: false,
                forth: true,
                paths: vec![i],
                labels: Vec::new(),
            });
        }
    }
    links
}

/// The middle of the back and the tip of a solid arrowhead between two shapes
/// so close that nothing is left of its line.
fn lone_head(d: &Drawing, i: usize) -> Option<(P, P)> {
    let head = &d.paths[i];
    let mut corners = head.points.clone();
    corners.dedup_by(|a, b| dist(*a, *b) < 0.1);
    if corners.len() > 1 && dist(corners[0], corners[corners.len() - 1]) < 0.1 {
        corners.pop();
    }
    if head.bbox.diag() > HEAD || !(3..=4).contains(&corners.len()) {
        return None;
    }
    // A line that comes out of it is a stroke like any other.
    let has_line = d.paths.iter().any(|o| {
        !o.closed
            && o.visible()
            && o.points.iter().any(|p| head.bbox.dist(*p) < 3.0)
            && o.points.iter().any(|p| head.bbox.dist(*p) > 1.5)
    });
    let c = centroid(&corners);
    let far = |p: &&P| dist(**p, c);
    let tip = *corners.iter().max_by(|a, b| far(a).total_cmp(&far(b)))?;
    // Two sides of the same length meet at the tip.
    let wings: Vec<P> = corners.iter().copied().filter(|p| dist(*p, tip) > 0.1).collect();
    let lengths = [dist(wings[0], tip), dist(wings[wings.len() - 1], tip)];
    let is_even = (lengths[0] - lengths[1]).abs() < 0.05 * lengths[0];
    let back = (2.0 * c.0 - tip.0, 2.0 * c.1 - tip.1);
    (!has_line && is_even).then_some((back, tip))
}

/// The tail and the tip of an outline shaped as an arrow: a shaft of four
/// corners, two wings and a tip.
fn arrow_shape(outline: &[P]) -> Option<(P, P)> {
    let mut corners = outline.to_vec();
    corners.dedup_by(|a, b| dist(*a, *b) < 0.1);
    if corners.len() > 1 && dist(corners[0], corners[corners.len() - 1]) < 0.1 {
        corners.pop();
    }
    if corners.len() != 7 {
        return None;
    }
    let near = |a: f64, b: f64| (a - b).abs() < 0.05 * a.max(b);
    (0..7).find_map(|t| {
        let at = |k: usize| corners[(t + k) % 7];
        let (tip, a, b) = (at(0), at(3), at(4));
        let tail = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let even = (1..4).all(|k| near(dist(tip, at(k)), dist(tip, at(7 - k))));
        let winged = dist(at(1), at(6)) > 1.2 * dist(at(2), at(5));
        let straight = near(dist(at(2), at(5)), dist(a, b));
        (even && winged && straight).then_some((tail, tip))
    })
}

/// The direction of an arrow character, and which ends it points to.
fn arrow_glyph(text: &str) -> Option<(f64, f64, bool, bool)> {
    Some(match text {
        "→" | "⟶" | "⇒" | "⟹" | "➜" | "➔" | "➡" | "▶" | "►" | "⇾" | "↦" => {
            (1.0, 0.0, false, true)
        }
        "←" | "⟵" | "⇐" | "⟸" | "⬅" | "◀" => (1.0, 0.0, true, false),
        "↔" | "⟷" | "⇔" | "⇄" | "⇆" => (1.0, 0.0, true, true),
        "↓" | "⇓" | "⬇" | "▼" => (0.0, 1.0, false, true),
        "↑" | "⇑" | "⬆" | "▲" => (0.0, 1.0, true, false),
        "↕" | "⇕" => (0.0, 1.0, true, true),
        _ => return None,
    })
}

/// The links drawn as strokes.
fn stroke_links(d: &Drawing, nodes: &mut Vec<Node>) -> Vec<Link> {
    let holds_text = |i: usize| nodes.iter().any(|n| n.path == Some(i));
    // A single line this long is more often a short link.
    let small = |i: usize| {
        let line = !d.paths[i].closed && d.paths[i].points.len() == 2;
        d.paths[i].bbox.diag() <= if line { 0.85 * HEAD } else { HEAD }
    };
    // Every open stroke, with the node each end reaches.
    let mut strokes: Vec<Stroke> = Vec::new();
    let mut heads: Vec<usize> = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        if path.used || !path.visible() || holds_text(i) {
            continue;
        }
        if path.closed {
            if small(i) {
                heads.push(i);
            }
            continue;
        }
        let at = [path.points[0], path.points[path.points.len() - 1]];
        // A stroke that runs along the side of a shape is its border, or the
        // rule of a table, and one that runs through it a line of its grid.
        let inner = [path.points[1], path.points[path.points.len() - 2]];
        let mut borders = [false; 2];
        let ends = [0, 1].map(|e| {
            let long = dist(at[e], inner[e]);
            // The place on the stroke so far from its end.
            let back = |far: f64| {
                let step = far / long.max(1e-6);
                (
                    at[e].0 + (inner[e].0 - at[e].0) * step,
                    at[e].1 + (inner[e].1 - at[e].1) * step,
                )
            };
            // Infinite past what is asked of it, at most 2.
            let off = |n: usize, p: P| {
                let outline = nodes[n].path.map(|path| d.paths[path].points.as_slice());
                outline
                    .filter(|line| may_reach(p, line, 2.0))
                    .map_or(f64::INFINITY, |line| dist_path(p, line))
            };
            // A slanted one leaves the side, however slowly.
            let level =
                (at[e].0 - inner[e].0).abs() < 0.1 || (at[e].1 - inner[e].1).abs() < 0.1;
            let far = if level { 6.0 } else { long.clamp(6.0, 20.0) };
            let along =
                |n: usize| long > 6.0 && off(n, at[e]) < 2.0 && off(n, back(far)) < 1.5;
            borders[e] = (0..nodes.len()).any(along);
            let node = shape_at(d, nodes, at[e], REACH).filter(|&n| {
                let b = nodes[n].bbox;
                let deep = 0.6 * b.w().min(b.h());
                let through =
                    off(n, at[e]) < 2.0 && long > deep && b.dist(back(deep)) == 0.0;
                !along(n) && !through
            });
            End { node, head: false }
        });
        if borders == [true; 2] {
            continue;
        }
        let bridges = matches!(
            (ends[0].node, ends[1].node), (Some(a), Some(b)) if a != b
        );
        // The rounded corner of a link drawn in pieces is no arrowhead.
        let meets = |p: &P, small_too: bool| {
            d.paths.iter().enumerate().any(|(j, other)| {
                j != i
                    && !other.closed
                    && (small_too || !small(j))
                    && other
                        .points
                        .first()
                        .into_iter()
                        .chain(other.points.last())
                        .any(|q| dist(*p, *q) < 0.5)
            })
        };
        // Nor is the short piece that leaves a node.
        let touches = |p: &P| shape_at(d, nodes, *p, 1.0).is_some();
        let joins = at.iter().all(|p| meets(p, false))
            || (path.points.len() == 2
                && [(at[0], at[1]), (at[1], at[0])]
                    .iter()
                    .any(|(a, b)| touches(a) && meets(b, true)));
        // Nor is a short line from one text to another, in a tree.
        // One apart from any other line may stand further from its texts.
        let is_apart = || {
            !d.paths.iter().enumerate().any(|(j, o)| {
                j != i
                    && !o.closed
                    && o.visible()
                    && at.iter().any(|p| dist_path(*p, &o.points) < 2.0)
            })
        };
        let near = if is_apart() { 9.0 } else { 7.0 };
        let texts = |at: P, from: P| {
            d.labels.iter().any(|l| {
                let c = l.bbox.center();
                !l.used
                    && l.bbox.dist(at) < near
                    && (c.0 - at.0) * (at.0 - from.0) + (c.1 - at.1) * (at.1 - from.1)
                        > 0.0
            })
        };
        let joins = joins
            || (path.points.len() == 2 && texts(at[0], at[1]) && texts(at[1], at[0]));
        // Nor is one from a shape to the dot of a text beside it.
        let dots = |p: &P| {
            d.paths.iter().any(|o| {
                o.closed
                    && o.visible()
                    && o.bbox.diag() < HEAD / 2.0
                    && o.bbox.dist(*p) < 1.0
                    && is_dot(&o.points)
            })
        };
        let joins = joins
            || (path.points.len() == 2
                && [(at[0], at[1]), (at[1], at[0])]
                    .iter()
                    .any(|(a, b)| touches(a) && dots(b)));
        // Nor is the short line of an arrow that leaves a node, not another
        // line, and has a solid head of its own.
        let headed = path.points.len() == 2
            && [0, 1].iter().any(|&e| {
                d.paths.iter().any(|o| {
                    o.closed
                        && o.visible()
                        && o.points.len() < 8
                        && o.bbox.diag() <= HEAD
                        && o.bbox.dist(at[e]) < 0.5
                }) && ends_in_head(d, i, e)
                    && shape_at(d, nodes, at[1 - e], REACH).is_some()
                    && !d.paths.iter().enumerate().any(|(j, o)| {
                        j != i && !o.closed && dist_path(at[1 - e], &o.points) < 0.5
                    })
            });
        if small(i) && !bridges && !joins && !headed {
            heads.push(i);
        } else {
            strokes.push(Stroke { path: i, ends, at });
        }
    }

    // Each mark goes to the closest end of a stroke.
    let mut marks: Vec<(usize, usize, bool, Vec<P>)> = Vec::new();
    for &h in &heads {
        let head = &d.paths[h];
        let c = head.bbox.center();
        let best = strokes
            .iter()
            .enumerate()
            .flat_map(|(s, stroke)| [(s, 0, stroke.at[0]), (s, 1, stroke.at[1])])
            .filter(|(_, _, p)| head.bbox.dist(*p) <= 3.0)
            .min_by(|(_, _, a), (_, _, b)| {
                // The stroke it was drawn for ends right at one of its corners.
                let off = |p: P| !head.points.iter().any(|q| dist(*q, p) < 0.2);
                let far = dist(*a, c).total_cmp(&dist(*b, c));
                (head.closed && off(*a)).cmp(&(head.closed && off(*b))).then(far)
            });
        let Some((s, e, _)) = best else { continue };
        match marks.iter_mut().find(|m| (m.0, m.1) == (s, e)) {
            Some(mark) => mark.3.extend(&head.points),
            None => marks.push((s, e, head.closed, head.points.clone())),
        }
    }
    // Together they are an arrowhead when they point outwards; the stroke
    // then reaches as far as the tip. A tail (a hook, a bar) only ends it.
    let mut dotted: Vec<(usize, usize, P)> = Vec::new();
    for (s, e, solid, mark) in marks {
        let stroke = &mut strokes[s];
        if solid && is_dot(&mark) {
            dotted.push((s, e, B::of(&mark).center()));
            // So short a line ends near the shape it starts from.
            if stroke.ends[e].node == stroke.ends[1 - e].node {
                stroke.ends[e].node = None;
                continue;
            }
        }
        let points = &d.paths[stroke.path].points;
        let inner = if e == 0 { points[1] } else { points[points.len() - 2] };
        stroke.ends[e].head = points_out(&mark, solid, inner, stroke.at[e]);
        let other = stroke.at[1 - e];
        for tip in mark {
            if dist(tip, other) > dist(stroke.at[e], other) {
                stroke.at[e] = tip;
            }
        }
        if let Some(node) = shape_at(d, nodes, stroke.at[e], REACH) {
            stroke.ends[e].node = Some(node);
        }
    }

    // An end that reaches no shape may reach a bare text ahead of it.
    let mut bare: Vec<(usize, usize)> = Vec::new();
    let tips: Vec<[P; 2]> = strokes.iter().map(|stroke| stroke.at).collect();
    // Where each stroke comes from, next to its ends.
    let inners: Vec<[P; 2]> = strokes
        .iter()
        .map(|stroke| {
            let points = &d.paths[stroke.path].points;
            [points[1], points[points.len() - 2]]
        })
        .collect();
    for (s, stroke) in strokes.iter_mut().enumerate() {
        let points = &d.paths[stroke.path].points;
        for e in 0..2 {
            if stroke.ends[e].node.is_some() {
                continue;
            }
            let p = stroke.at[e];
            let goes_on = tips
                .iter()
                .enumerate()
                .any(|(t, ends)| t != s && ends.iter().any(|q| dist(*q, p) < 0.5));
            // Unless they meet right at a text: the top of a tree.
            let topped = d.labels.iter().any(|l| {
                let c = l.bbox.center();
                !l.used
                    && l.bbox.dist(p) < 9.0
                    && ((c.0 - p.0).abs() < 2.0 || (c.1 - p.1).abs() < 2.0)
                    && tips.iter().flatten().filter(|q| dist(**q, p) < 0.5).count() > 1
                    && tips
                        .iter()
                        .zip(&inners)
                        .filter(|(t, _)| t.iter().any(|q| dist(*q, p) < 0.5))
                        .map(|(t, from)| from[usize::from(dist(t[0], p) >= 0.5)])
                        .all(|o| {
                            (c.0 - p.0) * (p.0 - o.0) + (c.1 - p.1) * (p.1 - o.1) > 0.0
                        })
            });
            if goes_on && !topped {
                continue;
            }
            let inner = if e == 0 { points[1] } else { points[points.len() - 2] };
            let ahead = |label: &Label| {
                let (c, b) = (label.bbox.center(), &label.bbox);
                // One along the page points at the text: a rule under it, a
                // margin down its left do not.
                let points_at = if (p.1 - inner.1).abs() < 0.1 {
                    b.y0 - 1.0 < p.1 && p.1 < b.y1 + 1.0
                } else if (p.0 - inner.0).abs() < 0.1 {
                    (c.0 - p.0).abs() < 0.3 * b.w() + 4.0
                } else {
                    true
                };
                points_at
                    && (c.0 - p.0) * (p.0 - inner.0) + (c.1 - p.1) * (p.1 - inner.1) > 0.0
            };
            // A dot at the end of a line is what the text beside it names.
            // Between two dots, it is a link as any other.
            let is_shape = |n: usize| nodes[n].path.is_some();
            let dot = dotted
                .iter()
                .find(|dot| (dot.0, dot.1) == (s, e))
                .filter(|_| stroke.ends[1 - e].node.is_some_and(is_shape));
            let from = dot.map_or(p, |dot| dot.2);
            let found = d
                .labels
                .iter()
                .enumerate()
                .filter(|(_, l)| !l.used && l.bbox.dist(p) <= BARE)
                .filter(|(_, l)| ahead(l) || dot.is_some())
                .filter(|(_, l)| {
                    d.home(&l.bbox)
                        .is_none_or(|h| !nodes.iter().any(|n| n.path == Some(h)))
                })
                .min_by(|(_, a), (_, b)| a.bbox.dist(from).total_cmp(&b.bbox.dist(from)))
                .map(|(i, _)| i);
            let Some(l) = found else { continue };
            let node = match bare.iter().find(|(label, _)| *label == l) {
                Some((_, node)) => *node,
                None => {
                    nodes.push(Node {
                        text: d.labels[l].text.clone(),
                        bbox: d.labels[l].bbox,
                        path: None,
                        labels: vec![l],
                    });
                    bare.push((l, nodes.len() - 1));
                    nodes.len() - 1
                }
            };
            stroke.ends[e].node = Some(node);
        }
    }

    // An end on the way of a stroke that leaves one node only: a lifeline.
    let lifelines: Vec<(usize, usize)> = strokes
        .iter()
        .enumerate()
        .filter_map(|(s, stroke)| {
            let one = match (stroke.ends[0].node, stroke.ends[1].node) {
                (Some(a), Some(b)) if nodes[a].text == nodes[b].text => Some(a),
                (Some(a), None) | (None, Some(a)) => Some(a),
                _ => None,
            }?;
            Some((s, one))
        })
        .collect();
    let mut landed = Vec::new();
    for (s, stroke) in strokes.iter().enumerate() {
        for e in 0..2 {
            if stroke.ends[e].node.is_some() {
                continue;
            }
            let p = stroke.at[e];
            let line = lifelines.iter().find(|(l, _)| {
                *l != s
                    && dist_path(p, &d.paths[strokes[*l].path].points) <= 4.0
                    && strokes[*l].at.iter().all(|q| dist(p, *q) > 4.0)
            });
            if let Some((_, node)) = line {
                landed.push((s, e, *node));
            }
        }
    }
    for (s, e, node) in landed {
        strokes[s].ends[e].node = Some(node);
    }

    // The strokes that meet where there is no node are one link.
    let mut home: Vec<usize> = (0..strokes.len()).collect();
    fn root(home: &[usize], mut i: usize) -> usize {
        while home[i] != i {
            i = home[i];
        }
        i
    }
    for (s, stroke) in strokes.iter().enumerate() {
        for e in 0..2 {
            if stroke.ends[e].node.is_some() || stroke.ends[e].head {
                continue;
            }
            for t in 0..strokes.len() {
                if t != s
                    && dist_path(stroke.at[e], &d.paths[strokes[t].path].points) <= 0.8
                {
                    let (a, b) = (root(&home, s), root(&home, t));
                    home[a.max(b)] = a.min(b);
                }
            }
        }
    }

    let mut links = Vec::new();
    for r in 0..strokes.len() {
        if home[r] != r {
            continue;
        }
        let members: Vec<usize> =
            (0..strokes.len()).filter(|&s| root(&home, s) == r).collect();
        if let Some((at, tips)) = fan(d, &strokes, &members) {
            // The root of a tree of chances has no name.
            nodes.push(Node {
                text: "•".into(),
                bbox: B {
                    x0: at.0 - 1.0,
                    y0: at.1 - 1.0,
                    x1: at.0 + 1.0,
                    y1: at.1 + 1.0,
                },
                path: None,
                labels: Vec::new(),
            });
            links.extend(tips.into_iter().map(|(node, s)| Link {
                from: nodes.len() - 1,
                to: node,
                back: false,
                forth: false,
                paths: vec![strokes[s].path],
                labels: Vec::new(),
            }));
            continue;
        }
        let mut ends: Vec<(usize, bool, usize)> = Vec::new();
        for &s in &members {
            for end in strokes[s].ends {
                let Some(node) = end.node else { continue };
                match ends.iter_mut().find(|(n, ..)| *n == node) {
                    Some(known) => known.1 |= end.head,
                    None => ends.push((node, end.head, strokes[s].path)),
                }
            }
        }
        let paths = |own: &[usize]| {
            if ends.len() == 2 {
                members.iter().map(|&s| strokes[s].path).collect()
            } else {
                own.to_vec()
            }
        };
        // Whether it ends in an arrowhead that points to no node.
        let leaves = |members: &[usize]| {
            let free = |end: &&End| end.node.is_none() && end.head;
            members.iter().flat_map(|&s| &strokes[s].ends).filter(free).count() == 1
        };
        match ends[..] {
            [] => {}
            // A loop, or an arrow that comes from nowhere: where one starts.
            [(node, head, _)] => {
                let loops = members.iter().any(|&s| {
                    let stroke = &strokes[s];
                    stroke.ends.iter().all(|end| end.node.is_some())
                        // A stroke in a frame is part of what it holds.
                        && !nodes[node].bbox.holds(&d.paths[stroke.path].bbox, 1.0)
                        && d.paths[stroke.path]
                            .bbox
                            .w()
                            .min(d.paths[stroke.path].bbox.h())
                            > 4.0
                });
                if head && (loops || nodes[node].path.is_some()) {
                    links.push(Link {
                        from: if loops { node } else { NOWHERE },
                        to: node,
                        back: false,
                        forth: true,
                        paths: members.iter().map(|&s| strokes[s].path).collect(),
                        labels: Vec::new(),
                    });
                } else if !head && nodes[node].path.is_some() && leaves(&members) {
                    links.push(Link {
                        from: node,
                        to: NOWHERE,
                        back: false,
                        forth: true,
                        paths: members.iter().map(|&s| strokes[s].path).collect(),
                        labels: Vec::new(),
                    });
                }
            }
            [(from, back, _), (to, forth, _)] => links.push(Link {
                from,
                to,
                back,
                forth,
                paths: paths(&[]),
                labels: Vec::new(),
            }),
            _ => {
                // A trunk: from the ends without a head to those with one;
                // without any head, from the highest node, then leftmost.
                let headed = ends.iter().any(|end| end.1);
                let first = ends
                    .iter()
                    .map(|end| end.0)
                    .min_by(|a, b| {
                        let key = |n: usize| {
                            let c = nodes[n].bbox;
                            (c.y0 / 4.0).round() * 1e4 + c.x0
                        };
                        key(*a).total_cmp(&key(*b))
                    })
                    .unwrap_or_default();
                let starts = |end: &(usize, bool, usize)| {
                    if headed { !end.1 } else { end.0 == first }
                };
                for from in ends.iter().filter(|end| starts(end)) {
                    for to in ends.iter().filter(|end| !starts(end)) {
                        links.push(Link {
                            from: from.0,
                            to: to.0,
                            back: false,
                            forth: headed,
                            paths: paths(&[from.2, to.2]),
                            labels: Vec::new(),
                        });
                    }
                }
            }
        }
    }
    links
}

/// The point where slanted strokes meet and nothing is written, with the node
/// at the other end of each.
fn fan(
    d: &Drawing,
    strokes: &[Stroke],
    members: &[usize],
) -> Option<(P, Vec<(usize, usize)>)> {
    let mut at: Option<P> = None;
    let mut tips: Vec<(usize, usize)> = Vec::new();
    for &s in members {
        let stroke = &strokes[s];
        let path = &d.paths[stroke.path];
        let free = stroke.ends.iter().position(|end| end.node.is_none())?;
        let node = stroke.ends[1 - free].node?;
        let is_slanted = path.points.len() == 2 && path.bbox.w().min(path.bbox.h()) > 4.0;
        if !is_slanted
            || stroke.ends.iter().any(|end| end.head)
            || tips.iter().any(|tip| tip.0 == node)
            || at.is_some_and(|at| dist(at, stroke.at[free]) > 0.8)
        {
            return None;
        }
        at = at.or(Some(stroke.at[free]));
        tips.push((node, s));
    }
    (tips.len() > 1).then_some((at?, tips))
}

/// Whether a path is small enough for the mark at the end of a stroke.
pub fn is_mark(d: &Drawing, i: usize) -> bool {
    d.paths[i].bbox.diag() <= HEAD && (d.paths[i].closed || d.paths[i].points.len() > 2)
}

/// Whether the stroke `i` has an arrowhead at its end `e`.
pub fn ends_in_head(d: &Drawing, i: usize, e: usize) -> bool {
    let points = &d.paths[i].points;
    let last = points.len() - 1;
    let (at, inner) =
        if e == 0 { (points[0], points[1]) } else { (points[last], points[last - 1]) };
    let marks: Vec<usize> = (0..d.paths.len())
        .filter(|&j| {
            j != i
                && d.paths[j].visible()
                && d.paths[j].bbox.diag() <= HEAD
                && d.paths[j].bbox.dist(at) <= 3.0
        })
        .collect();
    let solid = marks.iter().any(|&j| d.paths[j].closed);
    let mark: Vec<P> = marks
        .iter()
        .flat_map(|&j| d.paths[j].points.iter().copied())
        .collect();
    !mark.is_empty() && points_out(&mark, solid, inner, at)
}

/// The same where several arrows meet: a solid head is that of the stroke it
/// lies along, its weight behind its tip.
pub fn has_own_head(d: &Drawing, i: usize, e: usize) -> bool {
    let points = &d.paths[i].points;
    let last = points.len() - 1;
    let (at, inner) =
        if e == 0 { (points[0], points[1]) } else { (points[last], points[last - 1]) };
    let heads: Vec<P> = d
        .paths
        .iter()
        .enumerate()
        .filter(|(j, head)| {
            *j != i
                && head.closed
                && head.visible()
                && head.bbox.diag() <= HEAD
                && head.bbox.dist(at) <= 3.0
        })
        .map(|(_, head)| centroid(&head.points))
        .collect();
    if heads.is_empty() {
        return ends_in_head(d, i, e);
    }
    let len = dist(inner, at).max(1e-6);
    let (dx, dy) = ((at.0 - inner.0) / len, (at.1 - inner.1) / len);
    let is_along = |c: &P| ((c.0 - at.0) * dy - (c.1 - at.1) * dx).abs() < 0.7;
    heads.iter().any(is_along) && ends_in_head(d, i, e)
        || heads
            .iter()
            .any(|c| is_along(c) && (c.0 - at.0) * dx + (c.1 - at.1) * dy < -0.5)
}

/// Whether an outline is a small disk or ring.
fn is_dot(outline: &[P]) -> bool {
    let b = B::of(outline);
    let (c, half) = (b.center(), b.w() / 2.0);
    outline.len() > 8
        && outline
            .iter()
            .all(|p| (dist(*p, c) - half).abs() < 0.1 * half.max(0.5))
}

/// The middle of the area inside an outline.
fn centroid(outline: &[P]) -> P {
    let (mut area, mut x, mut y) = (0.0, 0.0, 0.0);
    let origin = outline[0];
    for i in 0..outline.len() {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        let a = (a.0 - origin.0, a.1 - origin.1);
        let b = (b.0 - origin.0, b.1 - origin.1);
        let cross = a.0 * b.1 - b.0 * a.1;
        area += cross;
        x += (a.0 + b.0) * cross;
        y += (a.1 + b.1) * cross;
    }
    if area.abs() < 1e-9 {
        return B::of(outline).center();
    }
    (origin.0 + x / (3.0 * area), origin.1 + y / (3.0 * area))
}

/// Whether the mark at the end `at` of a stroke coming from `inner` is an
/// arrowhead: wings on both sides, set back from its tip, or a solid shape
/// heavier behind than ahead, even one not turned quite along the stroke.
fn points_out(mark: &[P], solid: bool, inner: P, at: P) -> bool {
    let len = dist(inner, at).max(1e-6);
    let (dx, dy) = ((at.0 - inner.0) / len, (at.1 - inner.1) / len);
    // Each point along the stroke, and across it.
    let turned: Vec<P> = mark
        .iter()
        .map(|p| {
            let (x, y) = (p.0 - at.0, p.1 - at.1);
            (x * dx + y * dy, y * dx - x * dy)
        })
        .collect();
    let b = B::of(&turned);
    if solid {
        let (cx, cy) = centroid(mark);
        let along = (cx - at.0) * dx + (cy - at.1) * dy;
        let tipped = mark.iter().any(|p| dist(*p, at) < 0.5);
        // The stroke ends in the notch between the wings.
        let notched = tipped && b.x0 < -0.1 * b.w() && b.x1 > 0.5 * b.w();
        // Its tip ahead on the stroke's line, its two wings behind.
        let on_line = |y: f64| y.abs() < 0.15 * b.h();
        let swept = turned.iter().any(|p| b.x1 - p.0 < 0.02 * b.w() && on_line(p.1))
            && [b.y0, b.y1].iter().all(|far| {
                turned.iter().all(|p| {
                    (p.1 - far).abs() > 0.05 * b.h() || p.0 - b.x0 < 0.35 * b.w()
                })
            });
        return b.x1 - along > 0.57 * b.w()
            || swept
            || (tipped && along < -0.25 * b.w())
            || notched;
    }
    let wing = |far: f64| {
        turned
            .iter()
            .filter(|p| p.1 / far > 0.85)
            .map(|p| p.0)
            .fold(f64::INFINITY, f64::min)
    };
    b.y0 < -0.5
        && b.y1 > 0.5
        && b.y1.min(-b.y0) > 0.4 * b.y1.max(-b.y0)
        && [b.y0, b.y1].iter().all(|far| wing(*far) - b.x0 < 0.4 * b.w())
}

/// The node whose shape is within `reach` of `p`, the closest one, the
/// innermost on a tie.
fn shape_at(d: &Drawing, nodes: &[Node], p: P, reach: f64) -> Option<usize> {
    nodes
        .iter()
        .enumerate()
        .filter_map(|(i, node)| {
            let path = &d.paths[node.path?];
            let is_in = node.bbox.dist(p) == 0.0;
            // Of many nodes, few are close.
            if !is_in && !may_reach(p, &path.points, reach) {
                return None;
            }
            let is_frame =
                nodes.iter().any(|o| o.path.is_some() && around(&node.bbox, &o.bbox));
            let far = if is_in && !is_frame { 0.0 } else { dist_path(p, &path.points) };
            (far <= if is_frame { reach.min(3.0) } else { reach }).then_some((
                i,
                far,
                node.bbox.area(),
            ))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)))
        .map(|(i, ..)| i)
}

/// The key of the lines: samples of at least two styles, each a short level
/// line that ties nothing with a text right after it, set in a row or in a
/// column. The samples and their texts are then no part of the graph.
fn line_kinds(d: &mut Drawing, nodes: &[Node]) -> Vec<Kind> {
    let style = |path: &Path| (path.stroke, path.dashed);
    let is_level = |path: &Path| {
        !path.closed
            && !path.used
            && path.visible()
            && path.bbox.h() < 0.1
            && (8.0..70.0).contains(&path.bbox.w())
    };
    // A frame around the key holds the samples with their texts.
    let is_apart = |n: &Node, sample: &B| !n.bbox.holds(sample, 1.0);
    let mut found: Vec<(Kind, B)> = Vec::new();
    let mut samples: Vec<usize> = Vec::new();
    for (i, path) in d.paths.iter().enumerate().filter(|(_, path)| is_level(path)) {
        let (b, (_, y)) = (path.bbox, path.bbox.center());
        let after = |l: &usize| {
            let label = d.labels[*l].bbox;
            (-1.0..16.0).contains(&(label.x0 - b.x1)) && label.y0 < y && y < label.y1
        };
        let is_free = |l: &usize| {
            !d.labels[*l].used
                && !nodes.iter().any(|n| n.labels.contains(l) && is_apart(n, &b))
        };
        let Some(label) = (0..d.labels.len()).filter(after).find(is_free) else {
            continue;
        };
        // Its other end is at nothing: a text there, or a shape, is tied.
        let start = (b.x0, y);
        let tied = (0..d.labels.len()).any(|l| {
            let sample_before = found.iter().any(|(kind, _)| kind.label == l);
            l != label && !sample_before && d.labels[l].bbox.dist(start) < 6.0
        }) || nodes
            .iter()
            .filter(|n| is_apart(n, &b))
            .any(|n| n.bbox.dist(start) < 6.0 || n.bbox.dist((b.x1, y)) < 6.0);
        if tied {
            continue;
        }
        samples.push(i);
        // A double line is one sample.
        if !found.iter().any(|(kind, _)| kind.label == label) {
            found.push((Kind { style: style(path), label }, d.labels[label].bbox));
        }
    }
    let is_set = found.windows(2).all(|two| {
        let (a, b) = (two[0].1, two[1].1);
        (a.center().1 - b.center().1).abs() < 2.0 || (a.x0 - b.x0).abs() < 2.0
    });
    let is_told = |kind: &Kind| {
        let same = found.iter().filter(|(other, _)| other.style == kind.style);
        let drawn = d.paths.iter().enumerate();
        let mut drawn = drawn.filter(|(i, _)| !samples.contains(i));
        same.count() == 1
            && drawn.any(|(_, p)| !p.closed && p.visible() && style(p) == kind.style)
    };
    if found.len() < 2 || !is_set || !found.iter().all(|(kind, _)| is_told(kind)) {
        return Vec::new();
    }
    // The heads of the samples go with them.
    let ends: Vec<B> = samples.iter().map(|&i| d.paths[i].bbox).collect();
    for path in &mut d.paths {
        path.used |= path.bbox.diag() < HEAD
            && ends.iter().any(|b| b.dist(path.bbox.center()) < 4.0);
    }
    for i in samples {
        d.paths[i].used = true;
    }
    for (kind, _) in &found {
        d.labels[kind.label].used = true;
    }
    found.into_iter().map(|(kind, _)| kind).collect()
}

/// What the key says of the line a link is drawn with.
fn kind_of<'a>(d: &'a Drawing, link: &Link, kinds: &[Kind]) -> Option<&'a str> {
    let mut styles = link.paths.iter().map(|&p| &d.paths[p]);
    let style = styles.next().map(|path| (path.stroke, path.dashed))?;
    let kind = kinds.iter().find(|kind| kind.style == style)?;
    Some(d.labels[kind.label].text.as_str())
}

/// Give each text left on its own to the link it is set against.
fn label_links(d: &Drawing, nodes: &[Node], groups: &[Group], links: &mut [Link]) {
    let headers = headers(d);
    for (l, label) in d.labels.iter().enumerate() {
        if label.used
            || nodes.iter().any(|n| n.labels.contains(&l))
            || headers.contains(&l)
            || is_in_column(d, nodes, l)
        {
            continue;
        }
        let home = d.home(&label.bbox);
        let best = links
            .iter()
            .enumerate()
            .flat_map(|(i, link)| link.paths.iter().map(move |&p| (i, p)))
            .map(|(i, p)| (i, label.bbox.dist_path_within(&d.paths[p].points, NEAR)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((link, far)) = best else { continue };
        // A group's title sits at its edge, away from the links.
        let titled = groups
            .iter()
            .any(|g| Some(g.path) == home && at_edge(label, &d.paths[g.path].bbox));
        // One in its corner is a title, however close a link runs.
        let cornered = titled
            && home.is_some_and(|home| {
                let (b, own) = (d.paths[home].bbox, label.bbox);
                let side = (own.x0 - b.x0).min(b.x1 - own.x1);
                side < 1.6 * label.size && b.w() > 2.0 * own.w()
            });
        if !cornered && far <= if titled { NEAR / 2.0 } else { NEAR } {
            links[link].labels.push(l);
        }
    }
    // A text set further goes to a link that has none yet, if it is the
    // closest one to it.
    for (l, label) in d.labels.iter().enumerate() {
        let taken = label.used
            || headers.contains(&l)
            || is_in_column(d, nodes, l)
            || nodes.iter().any(|n| n.labels.contains(&l))
            || links.iter().any(|link| link.labels.contains(&l))
            || groups.iter().any(|g| at_edge(label, &d.paths[g.path].bbox));
        if taken {
            continue;
        }
        let far = |link: &Link| {
            link.paths
                .iter()
                .map(|&p| label.bbox.dist_path_within(&d.paths[p].points, 1.7 * NEAR))
                .fold(f64::INFINITY, f64::min)
        };
        let best = links.iter_mut().min_by(|a, b| far(a).total_cmp(&far(b)));
        if let Some(link) = best
            && link.labels.is_empty()
            && far(link) < 1.7 * NEAR
        {
            link.labels.push(l);
        }
    }
    // Between large shapes, the middle of a level link has room for a text
    // further over it.
    for (l, label) in d.labels.iter().enumerate() {
        let taken = label.used
            || nodes.iter().any(|n| n.labels.contains(&l))
            || links.iter().any(|link| link.labels.contains(&l))
            || d.home(&label.bbox).is_some();
        if taken {
            continue;
        }
        let gap = |link: &Link| -> Option<f64> {
            let &[path] = &link.paths[..] else { return None };
            let (line, own) = (d.paths[path].bbox, label.bbox);
            let gap = (line.y0 - own.y1).max(own.y0 - line.y1);
            let is_over = line.h() < 0.1
                && (line.center().0 - own.center().0).abs() < 4.0
                && own.w() < line.w()
                && [link.from, link.to]
                    .iter()
                    .all(|&n| n != NOWHERE && nodes[n].bbox.overlap_y(&own) > 0.0);
            (is_over && gap > 0.0).then_some(gap)
        };
        let free = links.iter_mut().filter(|link| link.labels.is_empty());
        let best = free
            .filter_map(|link| Some((gap(link)?, link)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, link)) = best {
            link.labels.push(l);
        }
    }
}

/// The texts that each stand over or under at least three boxes, as the names
/// of their fields do.
fn headers(d: &Drawing) -> FxHashSet<usize> {
    let is_over_box = |label: &Label| {
        let own = label.bbox;
        d.paths.iter().any(|path| {
            let b = path.bbox;
            let gap = (b.y0 - own.y1).max(own.y0 - b.y1);
            path.closed
                && path.visible()
                && b.x0 - 2.0 < own.x0
                && own.x1 < b.x1 + 2.0
                && (-1.0..8.0).contains(&gap)
        })
    };
    let mut alike: FxHashMap<&str, Vec<usize>> = FxHashMap::default();
    for (l, label) in d.labels.iter().enumerate() {
        alike.entry(label.text.as_str()).or_default().push(l);
    }
    alike
        .into_values()
        .filter(|same| {
            let top = d.labels[same[0]].bbox.y0;
            same.len() > 2
                && same.iter().all(|&l| (d.labels[l].bbox.y0 - top).abs() < 1.0)
                && same.iter().all(|&l| is_over_box(&d.labels[l]))
        })
        .flatten()
        .collect()
}

/// Whether a text stands in one column with the bare texts that arrows leave
/// from, as one more of them that none does.
fn is_in_column(d: &Drawing, nodes: &[Node], l: usize) -> bool {
    let c = d.labels[l].bbox.center();
    let bare = nodes.iter().filter(|n| n.path.is_none() && !n.labels.is_empty());
    let (own, others): (Vec<&Node>, Vec<&Node>) =
        bare.partition(|n| (n.bbox.center().0 - c.0).abs() < 0.5);
    // In a drawing of two columns.
    let is_column = |nodes: &[&Node]| {
        nodes.len() > 1
            && nodes
                .iter()
                .all(|n| (n.bbox.center().0 - nodes[0].bbox.center().0).abs() < 0.5)
    };
    is_column(&own) && is_column(&others)
}

/// Whether a text is set along the top or the bottom of a box, where its
/// title goes.
fn at_edge(label: &Label, bbox: &B) -> bool {
    let edge = (label.bbox.y0 - bbox.y0).min(bbox.y1 - label.bbox.y1);
    edge < 1.6 * label.size
}

/// Name each group by its own text closest to its edge.
fn title_groups(d: &Drawing, nodes: &[Node], links: &[Link], groups: &mut Vec<Group>) {
    for group in groups.iter_mut() {
        if group.title.is_some() {
            continue;
        }
        group.title = title(d, group, nodes, links);
    }
    // A frame around the whole drawing, without a title, groups nothing.
    let shapes = nodes.iter().filter(|n| n.path.is_some()).count();
    groups.retain(|g| g.title.is_some() || g.nodes.len() < shapes || shapes == 1);
}

/// The text of a group closest to its edge, or the only one it has.
fn title(d: &Drawing, group: &Group, nodes: &[Node], links: &[Link]) -> Option<usize> {
    let bbox = d.paths[group.path].bbox;
    let own: Vec<usize> = (0..d.labels.len())
        .filter(|&l| {
            !d.labels[l].used
                && at_edge(&d.labels[l], &bbox)
                && d.home(&d.labels[l].bbox) == Some(group.path)
                && !nodes.iter().any(|n| n.labels.contains(&l))
                && !links.iter().any(|link| link.labels.contains(&l))
        })
        .collect();
    let edge = |l: usize| {
        let b = d.labels[l].bbox;
        (b.y0 - bbox.y0).min(bbox.y1 - b.y1)
    };
    own.into_iter().min_by(|&a, &b| edge(a).total_cmp(&edge(b)))
}
