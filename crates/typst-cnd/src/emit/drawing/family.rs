//! Family trees: a square or a circle for each person, a line between two
//! of them for a union, and a line down from it to their children.

use super::collect::{Drawing, Label};
use super::geom::{B, P, dist, dist_path};
use super::graph::ends_in_head;

/// How far from a person a line may stop.
const REACH: f64 = 1.5;

struct Person {
    bbox: B,
    is_round: bool,
    name: usize,
    /// The color it is filled with, and whether that is only in part.
    fill: Option<(&'static str, bool)>,
    is_struck: bool,
}

/// A small square or circle beside the tree, with what it stands for.
struct Key {
    is_round: bool,
    fill: Option<(&'static str, bool)>,
    label: usize,
}

/// The strokes that meet away from any person.
#[derive(Default)]
struct Family {
    parents: Vec<usize>,
    children: Vec<usize>,
}

pub fn read(d: &mut Drawing) -> Option<String> {
    let (mut people, keys) = people(d)?;
    let at = |people: &[Person], p: P| people.iter().position(|q| q.bbox.dist(p) < REACH);

    let mut strokes: Vec<usize> = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        let ends = [path.points[0], path.points[path.points.len() - 1]];
        if path.used || path.closed || !path.visible() {
            continue;
        }
        // The stroke through someone who died.
        let middle = path.bbox.center();
        let through = people.iter().position(|q| {
            dist(q.bbox.center(), middle) < 0.2 * q.bbox.w()
                && path.bbox.diag() > q.bbox.w()
                && path.bbox.w().min(path.bbox.h()) > 0.5 * q.bbox.w()
        });
        if let Some(person) = through {
            people[person].is_struck = true;
            continue;
        }
        // Lines without arrows, along the page only: other squares and
        // circles are tied some other way.
        // A short line that meets another is no head of it.
        let heads = |end: P| {
            d.paths.iter().any(|o| {
                let is_part =
                    o.closed && people.iter().any(|q| q.bbox.holds(&o.bbox, 0.5));
                o.bbox.dist(end) <= 3.0 && !is_along_page(&o.points) && !is_part
            })
        };
        if !is_along_page(&path.points)
            || [0, 1].iter().any(|&e| ends_in_head(d, i, e) && heads(ends[e]))
        {
            return None;
        }
        if ends.iter().any(|p| dist(*p, ends[0]) > 0.1) {
            strokes.push(i);
        }
    }

    // The strokes that meet out of the persons are one family's.
    let mut home: Vec<usize> = (0..strokes.len()).collect();
    for (s, &i) in strokes.iter().enumerate() {
        let points = &d.paths[i].points;
        for p in [points[0], points[points.len() - 1]] {
            if at(&people, p).is_some() {
                continue;
            }
            for (t, &j) in strokes.iter().enumerate() {
                if s != t && dist_path(p, &d.paths[j].points) < 2.5 {
                    let (from, to) = (home[s].max(home[t]), home[s].min(home[t]));
                    home.iter_mut().filter(|h| **h == from).for_each(|h| *h = to);
                }
            }
        }
    }
    let mut families: Vec<Family> = Vec::new();
    for root in 0..strokes.len() {
        let mut family = Family::default();
        for (_, &i) in strokes.iter().enumerate().filter(|(s, _)| home[*s] == root) {
            let points = &d.paths[i].points;
            let n = points.len();
            for (end, next) in [(points[0], points[1]), (points[n - 1], points[n - 2])] {
                let Some(person) = at(&people, end) else { continue };
                // One's parents are above, one's partner and children not.
                let own = if next.1 < end.1 - 0.1 {
                    &mut family.children
                } else {
                    &mut family.parents
                };
                if !own.contains(&person) {
                    own.push(person);
                }
            }
        }
        family
            .parents
            .sort_by(|&a, &b| left(&people, a).total_cmp(&left(&people, b)));
        family
            .children
            .sort_by(|&a, &b| left(&people, a).total_cmp(&left(&people, b)));
        if family.parents.len() > 2 {
            return None;
        }
        if family.parents.len() + family.children.len() > 1 {
            families.push(family);
        }
    }
    if !families
        .iter()
        .any(|f| f.parents.len() == 2 && !f.children.is_empty())
    {
        return None;
    }
    let top = |f: &Family| {
        let first = f.parents.first().or(f.children.first());
        first.map_or(0.0, |&p| (people[p].bbox.y0 / 4.0).round() * 1e4 + left(&people, p))
    };
    families.sort_by(|a, b| top(a).total_cmp(&top(b)));

    let names = |own: &[usize]| {
        let names: Vec<&str> =
            own.iter().map(|&p| d.labels[people[p].name].text.as_str()).collect();
        names.join(", ")
    };
    let mut parts: Vec<String> = Vec::new();
    let mut say = |part: String| {
        // A union between relatives is drawn as two lines.
        if !parts.contains(&part) {
            parts.push(part);
        }
    };
    for family in &families {
        if let [one, other] = family.parents[..] {
            say(format!("{} — {}", names(&[one]), names(&[other])));
        }
        match (family.parents.is_empty(), family.children.is_empty()) {
            (false, false) => {
                say(format!("{} → {}", names(&family.parents), names(&family.children)));
            }
            (true, false) => say(format!("Siblings: {}", names(&family.children))),
            _ => {}
        }
    }
    // What tells the persons apart.
    let those = |test: &dyn Fn(&Person) -> bool| -> Vec<usize> {
        (0..people.len()).filter(|&p| test(&people[p])).collect()
    };
    let key = |test: &dyn Fn(&Key) -> bool| {
        keys.iter()
            .find(|key| test(key))
            .map(|key| d.labels[key.label].text.clone())
    };
    let shape = |is_round: bool, name: &str| {
        let said = key(&|key| key.is_round == is_round && key.fill.is_none());
        said.unwrap_or_else(|| name.to_string())
    };
    let mut marks = vec![
        (shape(false, "Squares"), those(&|p| !p.is_round)),
        (shape(true, "circles"), those(&|p| p.is_round)),
    ];
    let mut fills: Vec<_> = people.iter().filter_map(|p| p.fill).collect();
    fills.sort_unstable();
    fills.dedup();
    for fill in fills {
        let own = those(&|p| p.fill == Some(fill));
        if own.len() < people.len() {
            let partly = if fill.1 { "partly " } else { "" };
            let said = key(&|key| key.fill == Some(fill));
            let plain = || format!("{partly}filled in {}", fill.0);
            marks.push((said.unwrap_or_else(plain), own));
        }
    }
    marks.push(("struck through".to_string(), those(&|p| p.is_struck)));
    marks.retain(|(_, own)| !own.is_empty());
    let marks: Vec<String> = marks
        .iter()
        .map(|(mark, own)| format!("{mark}: {}", names(own)))
        .collect();
    // What is written before a row of them, as the number of a generation.
    let first = people.iter().map(|p| p.bbox.x0).fold(f64::INFINITY, f64::min);
    let mut rows: Vec<(usize, String)> = Vec::new();
    for (l, label) in d.labels.iter().enumerate() {
        let (at, is_name) =
            (label.bbox.center().1, people.iter().any(|person| person.name == l));
        let mut own = those(&|p| p.bbox.y0 < at && at < p.bbox.y1);
        if label.used || is_name || label.bbox.x1 > first || own.is_empty() {
            continue;
        }
        own.sort_by(|&a, &b| left(&people, a).total_cmp(&left(&people, b)));
        rows.push((l, format!("{}: {}", label.text, names(&own))));
    }
    let rows_said: Vec<&str> = rows.iter().map(|row| row.1.as_str()).collect();
    let rows_said = if rows.is_empty() {
        String::new()
    } else {
        format!("{}. ", rows_said.join("; "))
    };
    let text = format!("{}. {rows_said}{}", parts.join("; "), marks.join("; "));
    for (l, _) in rows {
        d.labels[l].used = true;
    }
    for label in people.iter().map(|p| p.name).chain(keys.iter().map(|key| key.label)) {
        d.labels[label].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    Some(text)
}

/// Whether each piece of a line goes across or down the page.
fn is_along_page(points: &[P]) -> bool {
    points
        .windows(2)
        .all(|w| (w[0].0 - w[1].0).abs().min((w[0].1 - w[1].1).abs()) < 0.1)
}

fn left(people: &[Person], person: usize) -> f64 {
    people[person].bbox.x0
}

/// The squares and circles, all of one size and each with a name in it, under
/// it or, for all of them, beside it; and the smaller ones of a key.
fn people(d: &Drawing) -> Option<(Vec<Person>, Vec<Key>)> {
    let mut found: Vec<(B, bool)> = Vec::new();
    for path in &d.paths {
        let b = path.bbox;
        if path.used
            || !path.closed
            || !path.visible()
            || b.w() < 6.0
            || (b.w() - b.h()).abs() > 0.03 * b.w()
        {
            continue;
        }
        let (c, half) = (b.center(), b.w() / 2.0);
        let is_round = path.points.len() > 8
            && path.points.iter().all(|p| (dist(*p, c) - half).abs() < 0.05 * half);
        let is_square = path.points.iter().all(|p| {
            ((p.0 - c.0).abs() - half).abs() < 0.1
                && ((p.1 - c.1).abs() - half).abs() < 0.1
        });
        if (is_round || is_square) && !found.iter().any(|(o, _)| o.holds(&b, 0.5)) {
            found.retain(|(o, _)| !b.holds(o, 0.5));
            found.push((b, is_round));
        }
    }
    let size = found.iter().map(|(b, _)| b.w()).fold(0.0, f64::max);
    let mut keys: Vec<Key> = Vec::new();
    found.retain(|&(b, is_round)| {
        let beside = |l: &&Label| {
            b.w() < 0.7 * size
                && (0.0..10.0).contains(&(l.bbox.x0 - b.x1))
                && l.bbox.y0 < b.center().1
                && b.center().1 < l.bbox.y1
        };
        let Some(label) = d.labels.iter().position(|l| beside(&l)) else { return true };
        keys.push(Key { is_round, fill: fill(d, &b, is_round), label });
        false
    });
    if found.len() < 3
        || found.iter().any(|(b, _)| (b.w() - size).abs() > 0.05 * size)
        || found.iter().all(|(_, round)| *round)
        || found.iter().all(|(_, round)| !*round)
    {
        return None;
    }
    let named = |is_name: &dyn Fn(&B, &B) -> bool| -> Option<Vec<Person>> {
        let mut people: Vec<Person> = Vec::new();
        for &(bbox, is_round) in &found {
            let (name, _) = d
                .labels
                .iter()
                .enumerate()
                .filter(|(i, l)| {
                    !l.used
                        && !people.iter().any(|p| p.name == *i)
                        && is_name(&l.bbox, &bbox)
                })
                .min_by(|(_, a), (_, b)| a.bbox.y0.total_cmp(&b.bbox.y0))?;
            let fill = fill(d, &bbox, is_round);
            people.push(Person { bbox, is_round, name, fill, is_struck: false });
        }
        Some(people)
    };
    let under = |label: &B, person: &B| {
        (label.center().0 - person.center().0).abs() < 0.3 * size
            && label.y0 > person.y0
            && label.y0 < person.y1 + 0.5 * size
    };
    let beside = |label: &B, person: &B| {
        (0.0..0.5 * size).contains(&(label.x0 - person.x1))
            && (label.center().1 - person.center().1).abs() < 0.4 * size
    };
    Some((named(&under).or_else(|| named(&beside))?, keys))
}

/// The color a person is filled with, by a shape of its own or by several,
/// and whether that is only in part.
fn fill(d: &Drawing, bbox: &B, is_round: bool) -> Option<(&'static str, bool)> {
    let held: Vec<_> = d
        .paths
        .iter()
        .filter(|p| p.closed && p.is_filled() && bbox.holds(&p.bbox, 0.5))
        .collect();
    let area = held.iter().map(|p| super::geom::area(&p.points)).sum::<f64>();
    let whole = if is_round { std::f64::consts::FRAC_PI_4 } else { 1.0 };
    let color = held.first()?.color()?;
    Some((super::chart::color_name(color), area < 0.9 * whole * bbox.area()))
}
