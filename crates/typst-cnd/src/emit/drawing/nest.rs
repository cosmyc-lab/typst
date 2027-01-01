//! Structograms (Nassi and Shneiderman's diagrams): a box for each step, in
//! the box of the loop that repeats it, and under two slanted lines for what
//! a condition chooses.

use super::collect::Drawing;
use super::geom::{B, P};

struct Step {
    bbox: B,
    labels: Vec<usize>,
    /// Where the slanted lines of a condition meet.
    apex: Option<P>,
    inner: Vec<Self>,
}

pub fn read(d: &mut Drawing) -> Option<String> {
    let mut boxes: Vec<B> = Vec::new();
    let mut slants: Vec<(B, P)> = Vec::new();
    for path in d.paths.iter().filter(|p| !p.used && p.visible()) {
        let b = path.bbox;
        let is_corner = |p: &P| {
            (p.0 - b.x0).abs().min((p.0 - b.x1).abs()) < 0.1
                && (p.1 - b.y0).abs().min((p.1 - b.y1).abs()) < 0.1
        };
        if path.closed && path.points.iter().all(is_corner) {
            if !boxes.iter().any(|o| o.holds(&b, 0.5) && b.holds(o, 0.5)) {
                boxes.push(b);
            }
        } else if let ([from, apex, to], false) = (&path.points[..], path.closed)
            && [from, to].iter().all(|p| (p.1 - b.y0).abs() < 0.1)
            && (b.y1 - apex.1).abs() < 0.1
            && b.x0 < apex.0
            && apex.0 < b.x1
            && b.h() > 4.0
        {
            slants.push((b, *apex));
        } else {
            return None;
        }
    }
    if slants.is_empty() || boxes.len() < 3 {
        return None;
    }
    // The largest first, so that each finds the one around it.
    boxes.sort_by(|a, b| b.area().total_cmp(&a.area()));
    let mut roots: Vec<Step> = Vec::new();
    for bbox in boxes {
        put(
            &mut roots,
            Step {
                bbox,
                labels: Vec::new(),
                apex: None,
                inner: Vec::new(),
            },
        );
    }
    for (bbox, apex) in slants {
        // They start from the top of the step they part.
        let step = smallest(&mut roots, &bbox)?;
        if (step.bbox.y0 - bbox.y0).abs() > 1.0 || step.apex.is_some() {
            return None;
        }
        step.apex = Some(apex);
    }
    for (l, label) in d.labels.iter().enumerate().filter(|(_, l)| !l.used) {
        smallest(&mut roots, &label.bbox)?.labels.push(l);
    }
    let text = roots.iter().map(|step| said(d, step)).collect::<Option<Vec<_>>>()?;
    for label in &mut d.labels {
        label.used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    Some(text.join("; "))
}

fn put(steps: &mut Vec<Step>, step: Step) {
    match steps.iter_mut().find(|outer| outer.bbox.holds(&step.bbox, 0.5)) {
        Some(outer) => put(&mut outer.inner, step),
        None => steps.push(step),
    }
}

/// The smallest step around `bbox`.
fn smallest<'a>(steps: &'a mut [Step], bbox: &B) -> Option<&'a mut Step> {
    let step = steps.iter_mut().find(|step| step.bbox.holds(bbox, 1.0))?;
    if step.inner.iter().any(|inner| inner.bbox.holds(bbox, 1.0)) {
        return smallest(&mut step.inner, bbox);
    }
    Some(step)
}

/// What `step` does, with what it holds between braces.
fn said(d: &Drawing, step: &Step) -> Option<String> {
    let text = |labels: &[usize]| {
        let texts: Vec<&str> =
            labels.iter().map(|&l| d.labels[l].text.as_str()).collect();
        texts.join(" ")
    };
    let inner = |keep: &dyn Fn(&Step) -> bool| -> Option<String> {
        let mut own: Vec<&Step> = step.inner.iter().filter(|s| keep(s)).collect();
        own.sort_by(|a, b| a.bbox.y0.total_cmp(&b.bbox.y0));
        // One under the other: side by side, they are the cases of a choice
        // that is not read.
        if own.windows(2).any(|w| w[0].bbox.overlap_y(&w[1].bbox) > 1.0) {
            return None;
        }
        let texts = own.into_iter().map(|s| said(d, s)).collect::<Option<Vec<_>>>()?;
        Some(texts.join("; "))
    };
    let Some(apex) = step.apex else {
        let steps = inner(&|_| true)?;
        let name = text(&step.labels);
        if steps.is_empty() {
            return Some(name);
        }
        // A loop that is tested last has its test under what it repeats.
        let first = step.inner.iter().map(|s| s.bbox.y0).fold(f64::INFINITY, f64::min);
        let is_last = !step.labels.is_empty()
            && step.labels.iter().all(|&l| d.labels[l].bbox.y0 > first);
        return Some(if is_last {
            format!("{{ {steps} }} {name}")
        } else {
            format!("{name} {{ {steps} }}").trim().to_string()
        });
    };
    // Its test is between the slanted lines, the two answers under them.
    let test = step.labels.iter().copied().min_by(|&a, &b| {
        let off = |l: usize| (d.labels[l].bbox.center().0 - apex.0).abs();
        off(a).total_cmp(&off(b))
    })?;
    let side = |is_left: bool| -> Option<String> {
        let on = |x: f64| (x < apex.0) == is_left;
        let answer: Vec<usize> = step
            .labels
            .iter()
            .copied()
            .filter(|&l| l != test && on(d.labels[l].bbox.center().0))
            .collect();
        let steps = inner(&|s| on(s.bbox.center().0))?;
        Some(
            format!("{} {{ {steps} }}", text(&answer))
                .trim()
                .replace("{  }", "{ }"),
        )
    };
    Some(format!("if {}, {}, {}", d.labels[test].text, side(true)?, side(false)?))
}
