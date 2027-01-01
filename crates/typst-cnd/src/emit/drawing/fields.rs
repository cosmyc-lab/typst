//! The fields of a register, an instruction or a packet: a strip cut in
//! parts, its bits numbered along it, and what each part is for at the end
//! of a line that leaves it.

use super::collect::Drawing;
use super::geom::{B, P};

pub fn read(d: &mut Drawing) -> Option<String> {
    let mut said = Vec::new();
    let mut used = Vec::new();
    for path in d.paths.iter().filter(|p| p.closed && p.stroke.is_some() && !p.used) {
        if let Some((text, labels)) = strip(d, path.bbox) {
            said.push(text);
            used.extend(labels);
        }
    }
    if said.is_empty() {
        return None;
    }
    for l in used {
        d.labels[l].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    Some(format!("Fields: {}", said.join(". ")))
}

/// The fields of the strip in `frame`, with the labels they are read from.
fn strip(d: &Drawing, frame: B) -> Option<(String, Vec<usize>)> {
    if frame.w() < 3.0 * frame.h() {
        return None;
    }
    let bits = bits(d, &frame)?;
    // Where it is cut, from top to bottom.
    let mut cuts = vec![frame.x0, frame.x1];
    for path in d.paths.iter().filter(|p| !p.closed && p.visible()) {
        let b = path.bbox;
        if b.w() < 0.1
            && (b.y0 - frame.y0).abs() < 1.0
            && (b.y1 - frame.y1).abs() < 1.0
            && frame.x0 + 1.0 < b.x0
            && b.x0 < frame.x1 - 1.0
        {
            cuts.push(b.x0);
        }
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    if cuts.len() < 3 {
        return None;
    }
    let mut used: Vec<usize> = bits.iter().map(|bit| bit.1).collect();
    let mut parts = Vec::new();
    for cut in cuts.windows(2) {
        let across = |x: f64| cut[0] < x && x < cut[1];
        let names: Vec<usize> = (0..d.labels.len())
            .filter(|&l| {
                let (x, y) = d.labels[l].bbox.center();
                across(x) && frame.y0 < y && y < frame.y1
            })
            .collect();
        let held: Vec<i64> =
            bits.iter().filter(|(x, ..)| across(*x)).map(|bit| bit.2).collect();
        let (first, last) = (held.first()?, held.last()?);
        let texts: Vec<&str> = names.iter().map(|&l| d.labels[l].text.as_str()).collect();
        let name = if names.is_empty() { "unnamed".into() } else { texts.join(" ") };
        let mut part = if first == last {
            format!("{name} ({first})")
        } else {
            format!("{name} ({first}–{last})")
        };
        used.extend(&names);
        // The text a line goes to from under the field.
        let leaves = |p: P| across(p.0) && frame.dist(p) < 16.0;
        let told = (0..d.labels.len()).find(|&l| {
            let label = d.labels[l].bbox;
            frame.dist(label.center()) > 0.0
                && !used.contains(&l)
                && d.paths.iter().filter(|p| !p.closed && p.visible()).any(|path| {
                    let (a, b) = (path.points[0], path.points[path.points.len() - 1]);
                    [(a, b), (b, a)].iter().any(|(from, to)| {
                        leaves(*from) && label.dist(*to) < 6.0 && !leaves(*to)
                    })
                })
        });
        if let Some(l) = told {
            part.push_str(&format!(": {}", d.labels[l].text));
            used.push(l);
        }
        parts.push(part);
    }
    Some((parts.join("; "), used))
}

/// The numbers of the bits along `frame`, evenly set, one after the other:
/// the place, the label and the number of each.
fn bits(d: &Drawing, frame: &B) -> Option<Vec<(f64, usize, i64)>> {
    let mut bits: Vec<(f64, usize, i64)> = d
        .labels
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            let b = &l.bbox;
            let gap = (frame.y0 - b.y1).max(b.y0 - frame.y1);
            !l.used
                && (-0.5..1.5 * l.size).contains(&gap)
                && frame.x0 < b.center().0
                && b.center().0 < frame.x1
        })
        .filter_map(|(i, l)| Some((l.bbox.center().0, i, l.text.parse().ok()?)))
        .collect();
    bits.sort_by(|a, b| a.0.total_cmp(&b.0));
    if bits.len() < 4 {
        return None;
    }
    let step = (bits[1].0 - bits[0].0, bits[1].2 - bits[0].2);
    let even = bits.windows(2).all(|pair| {
        (pair[1].0 - pair[0].0 - step.0).abs() < 1.0 && pair[1].2 - pair[0].2 == step.1
    });
    let full = (frame.w() / step.0 - bits.len() as f64).abs() < 0.2;
    (even && full && step.1.abs() == 1).then_some(bits)
}
