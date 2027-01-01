//! Boxes set side by side that are one thing: the keys of a node in a tree of
//! blocks, the value and the pointer of an entry.

use super::chart::number;
use super::collect::{Drawing, Path};
use super::geom::{B, P, area};

/// How far two boxes that touch may be apart.
const TOUCH: f64 = 0.8;

/// How far from a box a line to it may end: where its arrowhead starts.
const REACH: f64 = 8.0;

/// Take each run of boxes that touch for one box, in a drawing of several
/// runs that lines tie together. The cells of a grid touch above and below as
/// well, and a single run is an array, whose cells are pointed to one by one.
pub fn join(d: &mut Drawing) {
    enclose(d);
    let is_box = |path: &Path| {
        let b = &path.bbox;
        path.closed
            && path.visible()
            && !path.used
            && b.w() > 4.0
            && b.h() > 4.0
            && path.points.iter().all(|p| {
                let x = (p.0 - b.x0).min(b.x1 - p.0);
                let y = (p.1 - b.y0).min(b.y1 - p.1);
                x < 0.1 && y < 0.1
            })
    };
    let mut boxes: Vec<usize> =
        (0..d.paths.len()).filter(|&i| is_box(&d.paths[i])).collect();
    boxes.sort_by(|&a, &b| d.paths[a].bbox.x0.total_cmp(&d.paths[b].bbox.x0));
    let mut runs: Vec<(B, Vec<usize>)> = Vec::new();
    for i in boxes {
        let b = d.paths[i].bbox;
        let next = |(run, _): &&mut (B, Vec<usize>)| {
            (run.x1 - b.x0).abs() < TOUCH
                && (run.y0 - b.y0).abs() < TOUCH
                && (run.y1 - b.y1).abs() < TOUCH
        };
        match runs.iter_mut().find(next) {
            Some((run, cells)) => {
                *run = run.union(b);
                cells.push(i);
            }
            None => runs.push((b, vec![i])),
        }
    }
    let above = |a: &B, b: &B| (a.y1 - b.y0).abs() < TOUCH && a.overlap_x(b) > TOUCH;
    let is_grid = |run: &B| runs.iter().any(|(o, _)| above(o, run) || above(run, o));
    let joined: Vec<(B, Vec<usize>)> = runs
        .iter()
        .filter(|(run, cells)| cells.len() > 1 && !is_grid(run))
        .cloned()
        .collect();
    let tied = |run: &B| {
        d.paths.iter().any(|path| {
            !path.closed
                && [path.points.first(), path.points.last()]
                    .into_iter()
                    .flatten()
                    .any(|p| run.dist(*p) < REACH)
        })
    };
    if joined.len() < 2 || !joined.iter().all(|(run, _)| tied(run)) {
        return;
    }
    for (run, cells) in joined {
        let mut whole = d.paths[cells[0]].clone();
        whole.bbox = run;
        whole.points = outline(&run);
        for cell in cells {
            d.paths[cell].used = true;
        }
        d.paths.push(whole);
    }
    d.paths.retain(|path| !path.used);
}

/// Take each row of cells ruled with strokes, two level ones and the upright
/// ones between them, for a box, in a drawing of several rows apart.
fn enclose(d: &mut Drawing) {
    let strokes: Vec<(usize, B)> = d
        .paths
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.closed && !p.used && p.visible() && p.points.len() == 2)
        .map(|(i, p)| (i, p.bbox))
        .collect();
    let near = |a: f64, b: f64| (a - b).abs() < 0.1;
    let mut level: Vec<B> = strokes
        .iter()
        .map(|s| s.1)
        .filter(|b| b.h() < 0.1 && b.w() > 4.0)
        .collect();
    level.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    let mut rows: Vec<B> = Vec::new();
    for (i, top) in level.iter().enumerate() {
        let below = level[i + 1..]
            .iter()
            .find(|b| near(b.x0, top.x0) && near(b.x1, top.x1) && b.y0 > top.y0 + 4.0);
        let Some(row) = below.map(|b| top.union(*b)) else { continue };
        let side = |x: f64| {
            strokes.iter().any(|(_, b)| {
                b.w() < 0.1 && near(b.x0, x) && near(b.y0, row.y0) && near(b.y1, row.y1)
            })
        };
        if side(row.x0) && side(row.x1) {
            rows.push(row);
        }
    }
    let touch = |a: &B, b: &B| {
        a.x0 < b.x1 + TOUCH
            && b.x0 < a.x1 + TOUCH
            && a.y0 < b.y1 + TOUCH
            && b.y0 < a.y1 + TOUCH
    };
    let is_apart = |(i, row): (usize, &B)| {
        rows.iter().enumerate().all(|(j, other)| i == j || !touch(row, other))
    };
    if rows.len() < 2 || !rows.iter().enumerate().all(is_apart) {
        return;
    }
    for row in rows {
        // The upright strokes between its cells part what it holds.
        let is_rule = |b: &B| {
            let is_side = b.h() < 0.1 && near(b.x0, row.x0) && near(b.x1, row.x1);
            let is_upright = b.w() < 0.1 && near(b.y0, row.y0) && near(b.y1, row.y1);
            row.holds(b, 0.1) && (is_side || is_upright)
        };
        let mut whole = None;
        for (i, b) in &strokes {
            if is_rule(b) {
                d.paths[*i].used = true;
                whole.get_or_insert_with(|| d.paths[*i].clone());
            }
        }
        if let Some(mut whole) = whole {
            whole.used = false;
            whole.closed = true;
            whole.bbox = row;
            whole.points = outline(&row);
            d.paths.push(whole);
        }
    }
    d.paths.retain(|path| !path.used);
}

/// The sides of `b`, all four of them: arrows arrive on the last one too.
fn outline(b: &B) -> Vec<P> {
    vec![(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1), (b.x0, b.y0)]
}

/// Take each stack of boxes under a title, a class with its fields and its
/// methods or a table with its columns, for one box named by its title. Gives
/// what the stacks hold; `None` unless several of them are tied by lines.
pub fn stacks(d: &mut Drawing) -> Option<String> {
    let mut boxes: Vec<usize> = (0..d.paths.len())
        .filter(|&i| {
            let path = &d.paths[i];
            let b = &path.bbox;
            path.closed
                && path.visible()
                && !path.used
                && b.w() > 12.0
                && b.h() > 6.0
                && area(&path.points) > 0.95 * b.area()
        })
        .collect();
    boxes.sort_by(|&a, &b| d.paths[a].bbox.y0.total_cmp(&d.paths[b].bbox.y0));
    let mut runs: Vec<(B, Vec<usize>)> = Vec::new();
    for i in boxes {
        let b = d.paths[i].bbox;
        let next = |(run, _): &&mut (B, Vec<usize>)| {
            (run.y1 - b.y0).abs() < TOUCH
                && (run.x0 - b.x0).abs() < TOUCH
                && (run.x1 - b.x1).abs() < TOUCH
        };
        match runs.iter_mut().find(next) {
            Some((run, cells)) => {
                *run = run.union(b);
                cells.push(i);
            }
            None => runs.push((b, vec![i])),
        }
    }
    let tied = |run: &B| {
        d.paths.iter().any(|path| {
            !path.closed
                && [path.points.first(), path.points.last()]
                    .into_iter()
                    .flatten()
                    .any(|p| run.dist(*p) < 20.0 && !run.holds(&path.bbox, 1.0))
        })
    };
    // The texts of each box, top down; the first box is a title when it is
    // colored or set another way than the others.
    let mut found = Vec::new();
    for (run, cells) in runs {
        let texts: Vec<Vec<usize>> = cells
            .iter()
            .map(|&cell| {
                let b = d.paths[cell].bbox;
                (0..d.labels.len())
                    .filter(|&l| !d.labels[l].used && b.holds(&d.labels[l].bbox, 1.5))
                    .collect()
            })
            .collect();
        let centered = |l: &usize| {
            (d.labels[*l].bbox.center().0 - run.center().0).abs() < 0.03 * run.w()
        };
        let titled = d.paths[cells[0]].fill != d.paths[*cells.get(1)?].fill
            || (texts[0].iter().all(centered)
                && !texts[1..].iter().flatten().any(centered));
        // Numbers along the squares of a grid are an axis.
        let numbered = texts[0].iter().all(|&l| number(&d.labels[l].text).is_some());
        if texts[0].is_empty() || numbered || !titled || !tied(&run) {
            return None;
        }
        found.push((run, cells, texts));
    }
    if found.len() < 2 {
        return None;
    }
    let mut said = Vec::new();
    for (run, cells, texts) in found {
        let join = |labels: &[usize], by: &str| {
            let texts: Vec<&str> =
                labels.iter().map(|&l| d.labels[l].text.as_str()).collect();
            texts.join(by)
        };
        let title = join(&texts[0], " ");
        let held = texts[1..].concat();
        if !held.is_empty() {
            said.push(format!("{title}: {}", join(&held, ", ")));
        }
        for &l in texts[0][1..].iter().chain(&held) {
            d.labels[l].used = true;
        }
        d.labels[texts[0][0]].text = title;
        let mut whole = d.paths[cells[0]].clone();
        whole.bbox = run;
        whole.points = outline(&run);
        // The boxes, and their borders drawn as shapes of their own.
        for path in &mut d.paths {
            path.used |= path.closed && run.holds(&path.bbox, 1.0);
        }
        d.paths.push(whole);
    }
    d.paths.retain(|path| !path.used);
    (!said.is_empty()).then(|| said.join("; "))
}
