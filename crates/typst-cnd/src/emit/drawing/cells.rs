//! A grid of cells with the names of its rows and columns around it: a
//! confusion matrix, the table of a game, a heat map with its values.

use super::chart::number;
use super::collect::Drawing;
use super::geom::B;

pub fn read(d: &mut Drawing) -> Option<String> {
    let cells = lattice(d)?;
    let (rows, columns) = (cells.len(), cells[0].len());
    let of = |row: usize, column: usize| d.paths[cells[row][column]].bbox;
    let all = of(0, 0).union(of(rows - 1, columns - 1));

    // What each cell holds, and the texts around the grid.
    let mut held = vec![vec![Vec::new(); columns]; rows];
    let mut around = Vec::new();
    for (i, label) in d.labels.iter().enumerate() {
        let c = label.bbox.center();
        let within = |b: B| b.x0 < c.0 && c.0 < b.x1 && b.y0 < c.1 && c.1 < b.y1;
        let at = (0..rows)
            .flat_map(|r| (0..columns).map(move |k| (r, k)))
            .find(|&(r, k)| within(of(r, k)));
        match at {
            _ if label.used => {}
            Some((r, k)) => held[r][k].push(i),
            None => around.push(i),
        }
    }
    let filled = held.iter().flatten().filter(|cell| !cell.is_empty()).count();
    if 2 * filled < rows * columns {
        return None;
    }

    let bbox = |i: usize| d.labels[i].bbox;
    // The names on one side of the grid: one line of texts, as many as there
    // are cells along it, all set the same way against them. `gap` is how
    // far a text is from the grid, `off` how far along from its cell.
    let names =
        |count: usize, gap: &dyn Fn(&B) -> f64, off: &dyn Fn(&B, usize) -> f64| {
            let mut near: Vec<usize> = around
                .iter()
                .copied()
                .filter(|&i| (-1.0..40.0).contains(&gap(&bbox(i))))
                .collect();
            near.sort_by(|&a, &b| gap(&bbox(a)).total_cmp(&gap(&bbox(b))));
            near.iter().find_map(|&seed| {
                let mut line: Vec<usize> = near
                    .iter()
                    .copied()
                    .filter(|&i| (gap(&bbox(i)) - gap(&bbox(seed))).abs() < 4.0)
                    .collect();
                line.sort_by(|&a, &b| off(&bbox(a), 0).total_cmp(&off(&bbox(b), 0)));
                if line.len() != count {
                    return None;
                }
                let offs: Vec<f64> =
                    line.iter().enumerate().map(|(n, &i)| off(&bbox(i), n)).collect();
                offs.iter()
                    .all(|o| o.abs() < 1.0 && (o - offs[0]).abs() < 0.35)
                    .then_some(line)
            })
        };
    let from_row = |b: &B, r: usize| {
        let cell = of(r, 0);
        (b.center().1 - cell.center().1) / cell.h()
    };
    let from_column = |b: &B, k: usize| {
        let cell = of(0, k);
        (b.center().0 - cell.center().0) / cell.w()
    };
    let row_names = names(rows, &|b| all.x0 - b.x1, &from_row)
        .or_else(|| names(rows, &|b| b.x0 - all.x1, &from_row))?;
    let column_names = names(columns, &|b| all.y0 - b.y1, &from_column)
        .or_else(|| names(columns, &|b| b.y0 - all.y1, &from_column))?;

    // What the rows and the columns are, further out and in the middle.
    let is_name = |i: usize| row_names.contains(&i) || column_names.contains(&i);
    let title = |flat: bool| {
        around
            .iter()
            .copied()
            .filter(|&i| !is_name(i) && number(&d.labels[i].text).is_none())
            .find(|&i| {
                let (c, mid) = (bbox(i).center(), all.center());
                if flat {
                    (c.0 - mid.0).abs() < 3.0 && !(all.y0..all.y1).contains(&c.1)
                } else {
                    (c.1 - mid.1).abs() < 3.0 && !(all.x0..all.x1).contains(&c.0)
                }
            })
    };
    let (down, across) = (title(false), title(true).filter(|_| columns > 1));

    let text = |i: usize| d.labels[i].text.as_str();
    let mut parts = Vec::new();
    let what: Vec<String> = [("rows", down), ("columns", across)]
        .into_iter()
        .filter_map(|(side, title)| Some(format!("{side}: {}", text(title?))))
        .collect();
    if !what.is_empty() {
        parts.push(what.join(", "));
    }
    for (r, &name) in row_names.iter().enumerate() {
        let values: Vec<String> = (0..columns)
            .filter(|&k| !held[r][k].is_empty())
            .map(|k| {
                let words: Vec<&str> = held[r][k].iter().map(|&i| text(i)).collect();
                let words = words.join(" ");
                // A pair keeps its values together.
                let words =
                    if words.contains(',') { format!("({words})") } else { words };
                format!("{} = {words}", text(column_names[k]))
            })
            .collect();
        if !values.is_empty() {
            parts.push(format!("{}: {}", text(name), values.join(", ")));
        }
    }

    // The numbers of a color scale, in a column or a row away from the grid.
    let scale: Vec<usize> = around
        .iter()
        .copied()
        .filter(|&i| !is_name(i) && number(&d.labels[i].text).is_some())
        .collect();
    let said: Vec<usize> = held.into_iter().flatten().flatten().collect();
    let said = said.into_iter().chain(row_names).chain(column_names);
    for i in said.chain(down).chain(across).chain(scale) {
        d.labels[i].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    Some(format!("Grid, {}", parts.join("; ")))
}

/// The cells of a full grid of boxes that touch or nearly, by row and column.
fn lattice(d: &Drawing) -> Option<Vec<Vec<usize>>> {
    // Boxes of one size, the most common one.
    let boxes: Vec<usize> = (0..d.paths.len())
        .filter(|&i| {
            let path = &d.paths[i];
            let b = path.bbox;
            !path.used
                && path.closed
                && (path.fill.is_some() || path.stroke.is_some())
                && b.w() > 8.0
                && b.h() > 8.0
                && path.points.iter().all(|p| {
                    (p.0 - b.x0).min(b.x1 - p.0) < 0.1
                        && (p.1 - b.y0).min(b.y1 - p.1) < 0.1
                })
        })
        .collect();
    let alike = |a: &B, b: &B| (a.w() - b.w()).abs() < 1.0 && (a.h() - b.h()).abs() < 1.0;
    let size = |i: usize| &d.paths[i].bbox;
    let same = |i: usize| -> Vec<usize> {
        boxes.iter().copied().filter(|&j| alike(size(i), size(j))).collect()
    };
    let mut cells = boxes.iter().map(|&i| same(i)).max_by_key(Vec::len)?;
    if cells.len() < 4 {
        return None;
    }
    let places = |key: fn(&B) -> f64| {
        let mut places: Vec<f64> = cells.iter().map(|&i| key(size(i))).collect();
        places.sort_by(f64::total_cmp);
        places.dedup_by(|a, b| (*a - *b).abs() < 1.0);
        places
    };
    let (xs, ys) = (places(|b| b.x0), places(|b| b.y0));
    let (w, h) = (size(cells[0]).w(), size(cells[0]).h());
    let tight = |places: &[f64], side: f64| {
        places.len() > 1 && places.windows(2).all(|p| p[1] - p[0] < 1.15 * side)
    };
    if !tight(&xs, w) || !tight(&ys, h) {
        return None;
    }
    // One box in every place; the last one drawn when there are two.
    cells.reverse();
    ys.iter()
        .map(|y| {
            xs.iter()
                .map(|x| {
                    cells.iter().copied().find(|&i| {
                        (size(i).x0 - x).abs() < 1.0 && (size(i).y0 - y).abs() < 1.0
                    })
                })
                .collect()
        })
        .collect()
}
