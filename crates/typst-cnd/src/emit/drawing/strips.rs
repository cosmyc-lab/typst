//! Strips cut into parts: the section of a street, the fields of a frame.
//!
//! A **strip** is a row of boxes that touch. Its name stands to its left. A
//! **measure** is a level line as wide as a box, with a tick at each end and
//! a number beside it: the width of that box.

use super::chart::number;
use super::collect::{Drawing, Path};
use super::geom::B;

/// How far two boxes that touch may be apart.
const TOUCH: f64 = 0.8;

/// Several strips, each with its name before it.
pub fn read(d: &mut Drawing) -> Option<String> {
    let mut cells: Vec<usize> = (0..d.paths.len())
        .filter(|&i| {
            let path = &d.paths[i];
            path.closed && !path.used && path.visible() && path.bbox.h() > 6.0
        })
        .collect();
    cells.sort_by(|&a, &b| d.paths[a].bbox.x0.total_cmp(&d.paths[b].bbox.x0));
    let mut rows: Vec<(B, Vec<usize>)> = Vec::new();
    for i in cells {
        let b = d.paths[i].bbox;
        let next = |(row, _): &&mut (B, Vec<usize>)| {
            (row.x1 - b.x0).abs() < TOUCH
                && (row.y0 - b.y0).abs() < TOUCH
                && (row.y1 - b.y1).abs() < TOUCH
        };
        match rows.iter_mut().find(next) {
            Some((row, cells)) => {
                *row = row.union(b);
                cells.push(i);
            }
            None => rows.push((b, vec![i])),
        }
    }
    // Rows that touch are the lines of a table.
    let apart = |a: &B, b: &B| a.y1 + 4.0 < b.y0 || b.y1 + 4.0 < a.y0;
    if rows.len() < 2
        || rows.iter().any(|(_, cells)| cells.len() < 2)
        || rows
            .iter()
            .enumerate()
            .any(|(i, (a, _))| rows[..i].iter().any(|(b, _)| !apart(a, b)))
    {
        return None;
    }
    rows.sort_by(|a, b| a.0.y0.total_cmp(&b.0.y0));
    let mut said = Vec::new();
    let mut used = Vec::new();
    for (row, cells) in &rows {
        let level = |l: &usize| {
            let b = d.labels[*l].bbox;
            b.x1 < row.x0 && b.overlap_y(row) > 0.8 * b.h()
        };
        let mut names = (0..d.labels.len()).filter(level);
        let (name, None) = (names.next()?, names.next()) else { return None };
        let mut parts = Vec::new();
        for &cell in cells {
            let b = d.paths[cell].bbox;
            let own = (0..d.labels.len()).filter(|&l| b.holds(&d.labels[l].bbox, 1.5));
            let own: Vec<usize> = own.collect();
            let words: Vec<&str> =
                own.iter().map(|&l| d.labels[l].text.as_str()).collect();
            if words.is_empty() {
                return None;
            }
            parts.push(words.join(" "));
            used.extend(own);
        }
        said.push(format!("{} contains {}", d.labels[name].text, parts.join(", ")));
        used.push(name);
    }
    for label in used {
        d.labels[label].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    Some(said.join("; "))
}

/// Give each box its measure: "Footway" with a line of its width under it
/// that says 2.5 is "Footway (2.5)".
pub fn measure(d: &mut Drawing) {
    let is_tick = |path: &Path, x: f64, y: f64| {
        path.visible()
            && path.bbox.diag() < 14.0
            && path.bbox.h() > 1.5
            && path.bbox.dist((x, y)) < 1.0
    };
    let mut found: Vec<(usize, usize, usize)> = Vec::new();
    for (i, path) in d.paths.iter().enumerate() {
        let b = path.bbox;
        if path.closed || path.used || !path.visible() || b.h() > 0.1 || b.w() < 6.0 {
            continue;
        }
        let ticked = [b.x0, b.x1].iter().all(|&x| {
            let mut others = d.paths.iter().enumerate().filter(|(j, _)| *j != i);
            others.any(|(_, other)| is_tick(other, x, b.y0))
        });
        // Few level lines have ticks, and the rest takes longer to tell.
        if !ticked {
            continue;
        }
        let label = d.labels.iter().position(|l| {
            let off = l.bbox.center();
            !l.used
                && number(&l.text).is_some()
                && (off.0 - b.center().0).abs() < 2.0
                && (off.1 - b.y0).abs() < 10.0
        });
        let is_as_wide = |other: &B| {
            (other.x0 - b.x0).abs() < 1.5
                && (other.x1 - b.x1).abs() < 1.5
                && (other.y0 - b.y0).abs().min((other.y1 - b.y0).abs()) < 60.0
        };
        let named = d.labels.iter().position(|l| {
            !l.used
                && l.text.contains(char::is_alphabetic)
                && d.home(&l.bbox).is_some_and(|home| is_as_wide(&d.paths[home].bbox))
        });
        if let (Some(label), Some(named)) = (label, named) {
            found.push((i, label, named));
        }
    }
    if found.len() < 2 {
        return;
    }
    for (i, label, named) in found {
        let (b, width) = (d.paths[i].bbox, d.labels[label].text.clone());
        d.labels[named].text.push_str(&format!(" ({width})"));
        d.labels[label].used = true;
        d.paths[i].used = true;
        for path in &mut d.paths {
            path.used |= is_tick(path, b.x0, b.y0) || is_tick(path, b.x1, b.y0);
        }
    }
}
