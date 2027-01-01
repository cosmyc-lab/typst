//! Programs in pseudocode, laid out as a grid or a table.
//!
//! Packages that set algorithms put each line in a row: its number in the
//! first column, then the line, moved to the right by its depth. Read cell
//! after cell, the depth is gone, and with it what a loop or a condition
//! holds: many algorithms are written with no "end". A program is a nested
//! list instead, each line an item that keeps its number, and what a line
//! holds a list below it.
//!
//! The depth is read off the page, where each line starts: packages write it
//! as an empty column, a padding or a space.

use rustc_hash::FxHashMap;
use typst_library::introspection::{Location, Tag};
use typst_library::layout::{Frame, FrameItem, GridCell, Transform};
use typst_library::model::TableCell;
use uuid::Uuid;

use crate::emit::parts::Parts;
use crate::location::placeholder_location;
use crate::model::{Cell, CndNode, LayoutNode, ListItem, ListNode, NodeBase, TableNode};

/// How far two lines of the same depth may start from each other, in points.
const SAME: f64 = 1.0;

/// Where the text of each table and grid cell starts, in points from the
/// left of the page, by the cell's location.
pub fn cell_starts(frames: &[&Frame]) -> FxHashMap<Location, f64> {
    let mut found = FxHashMap::default();
    // Tags stay open across pages.
    let mut open = Vec::new();
    let mut parts = Parts::default();
    for frame in frames {
        starts(frame, Transform::identity(), &mut open, &mut parts, &mut found);
    }
    found
}

fn starts(
    frame: &Frame,
    ts: Transform,
    open: &mut Vec<Location>,
    parts: &mut Parts<Vec<Location>>,
    found: &mut FxHashMap<Location, f64>,
) {
    for (pos, item) in frame.items() {
        match item {
            FrameItem::Group(group) => {
                let ts = ts
                    .pre_concat(Transform::translate(pos.x, pos.y))
                    .pre_concat(group.transform);
                let around = parts.enter(group, open);
                starts(&group.frame, ts, open, parts, found);
                parts.leave(group, open, around);
            }
            FrameItem::Tag(tag @ Tag::Start(inner, _)) => {
                if inner.is::<GridCell>() || inner.is::<TableCell>() {
                    open.extend(inner.location());
                    parts.follow(tag, open);
                }
            }
            FrameItem::Tag(Tag::End(location, ..)) => {
                if let Some(at) = open.iter().rposition(|cell| cell == location) {
                    open.remove(at);
                }
            }
            FrameItem::Text(text) if !text.text.trim().is_empty() => {
                let x = (ts.tx + pos.x * ts.sx.get() + pos.y * ts.kx.get()).to_pt();
                for cell in open.iter() {
                    let start = found.entry(*cell).or_insert(x);
                    *start = start.min(x);
                }
            }
            _ => {}
        }
    }
}

/// A line of a program.
struct Line {
    number: Option<i32>,
    start: f64,
    content: Vec<CndNode>,
}

/// What stands for a grid or a table that sets a program.
pub struct Program {
    pub nodes: Vec<CndNode>,
    /// The lists made for it, each with a node of its first line.
    pub lists: Vec<(Uuid, Uuid)>,
    /// The numbers a reference can name, each with the node of its line,
    /// which the reference is to.
    pub targets: Vec<(Uuid, Uuid)>,
}

/// Read the `node` as a program when it is one, or give it back. `start` is
/// where the text of the cell at a column and a row starts.
pub fn read(
    node: CndNode,
    start: impl Fn(&Cell) -> Option<f64>,
) -> Result<Program, CndNode> {
    let (cells, base, is_table) = match &node {
        CndNode::Layout(layout) => (&layout.cells, &layout.base, false),
        CndNode::Table(table) => (&table.cells, &table.base, true),
        _ => return Err(node),
    };
    let targets = targets(cells);
    let Some((title, lines)) = lines(cells, start) else { return Err(node) };
    // A ranking is numbered down its first column as well, and anything can
    // be set in a grid: a table, or lines with no number, are a program only
    // when they go in and out.
    let bare = lines.iter().all(|line| line.number.is_none());
    if !steps(&lines, is_table || bare) {
        return Err(node);
    }
    let base = base.clone();
    let mut nodes = title;
    let mut lists = Vec::new();
    let mut lines = lines.into_iter().peekable();
    nest(&mut lines, f64::NEG_INFINITY, &mut nodes, &mut lists);
    // The first list stands for the grid itself: its label, its page.
    if let Some(CndNode::List(list)) =
        nodes.iter_mut().find(|node| matches!(node, CndNode::List(_)))
    {
        lists.retain(|(id, _)| *id != list.base.id);
        list.base = NodeBase { ..base };
    }
    Ok(Program { nodes, lists, targets })
}

/// The title set above the lines and the lines, when the rows can be those of
/// a program.
fn lines(
    cells: &[Cell],
    start: impl Fn(&Cell) -> Option<f64>,
) -> Option<(Vec<CndNode>, Vec<Line>)> {
    let mut rows: Vec<Vec<&Cell>> = Vec::new();
    for cell in cells.iter().filter(|cell| !cell.children.is_empty()) {
        if cell.is_header {
            return None;
        }
        match rows.last_mut() {
            Some(row) if row[0].row == cell.row => row.push(cell),
            _ => rows.push(vec![cell]),
        }
    }
    let line_number =
        |row: &[&Cell]| (row[0].col == 0).then(|| number(&row[0].children)).flatten();
    let bare = rows.iter().all(|row| line_number(row).is_none());
    let mut title = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    let (mut numbered, mut noted) = (0, 0);
    let mut last = None;
    for row in &rows {
        let number = line_number(row);
        let content = if number.is_some() { &row[1..] } else { &row[..] };
        if let Some(number) = number {
            // Years count up as well: a program starts at its first line.
            if last.map_or(number > 1, |last| number != last + 1) {
                return None;
            }
            last = Some(number);
            numbered += 1;
        }
        // A line, and a note on it.
        let first = match content {
            // A line left empty.
            [] => continue,
            [first] => first,
            [first, _] => {
                noted += 1;
                first
            }
            _ => return None,
        };
        let nodes = content.iter().flat_map(|cell| only_text(&cell.children));
        let is_text = matches!(first.children[0], CndNode::Paragraph(_));
        if number.is_none() && !bare && (first.col == 0 || !is_text) {
            if !lines.is_empty() {
                return None;
            }
            title.extend(nodes);
            continue;
        }
        lines.push(Line {
            number,
            start: start(first)?,
            content: nodes.collect(),
        });
    }
    // Boxes to tick are no lines.
    let says = |line: &Line| {
        line.content.iter().all(|node| match node {
            CndNode::Paragraph(par) => par.text.value.contains(char::is_alphanumeric),
            _ => false,
        })
    };
    // Lines set in with none back out are a signature, a title.
    let goes_out = |lines: &[Line]| {
        lines.windows(2).any(|pair| pair[1].start < pair[0].start - SAME)
    };
    let enough = if bare {
        // A second cell is a note, or the value of a label: more values are
        // set below it then, with nothing in the first column.
        let labels = noted > 0 && rows.iter().any(|row| row[0].col != rows[0][0].col);
        !labels && lines.len() >= 4 && goes_out(&lines) && lines.iter().all(says)
    } else {
        numbered >= 2 && 2 * numbered >= lines.len()
    };
    (enough && 2 * noted <= lines.len()).then_some((title, lines))
}

/// The number a cell holds, if it holds nothing else.
fn number(children: &[CndNode]) -> Option<i32> {
    let (par, target) = match children {
        [CndNode::Paragraph(par)] => (par, false),
        // A number that can be referred to is a figure of its own, for what
        // the reference prints: "2 Line" then.
        [CndNode::Paragraph(par), CndNode::Figure(_)] => (par, true),
        _ => return None,
    };
    let text = par.text.value.trim();
    let text = if target { text.split_whitespace().next()? } else { text };
    text.trim_end_matches([':', '.', ')', '|']).parse().ok()
}

/// What a cell holds, out of the table its line can be set in: one whose
/// other cells are empty, for the depth.
fn only_text(children: &[CndNode]) -> Vec<CndNode> {
    if let [node] = children
        && let CndNode::Table(TableNode { cells, .. })
        | CndNode::Layout(LayoutNode { cells, .. }) = node
        && let [cell] = cells
            .iter()
            .filter(|cell| !cell.children.is_empty())
            .collect::<Vec<_>>()
            .as_slice()
    {
        return cell.children.clone();
    }
    children.to_vec()
}

/// The numbers that are figures, each with the first node of its line.
fn targets(cells: &[Cell]) -> Vec<(Uuid, Uuid)> {
    cells
        .iter()
        .enumerate()
        .filter_map(|(i, cell)| {
            let [_, CndNode::Figure(figure)] = cell.children.as_slice() else {
                return None;
            };
            let line = cells[i + 1..]
                .iter()
                .take_while(|other| other.row == cell.row)
                .find_map(|other| other.children.first())?;
            Some((figure.base.id, line.id()))
        })
        .collect()
}

/// Whether each line that goes back out starts where one before it did. When
/// `strict`, some line must go in, and all by the same step.
fn steps(lines: &[Line], strict: bool) -> bool {
    let mut open: Vec<f64> = Vec::new();
    let mut step: Option<f64> = None;
    for line in lines {
        let out = open.iter().any(|at| *at > line.start + SAME);
        open.retain(|at| *at <= line.start + SAME);
        match open.last() {
            Some(at) if (line.start - at).abs() <= SAME => {}
            Some(_) | None if out => return false,
            Some(at) => {
                let by = line.start - at;
                if strict && step.is_some_and(|step| (by - step).abs() > SAME) {
                    return false;
                }
                step.get_or_insert(by);
                open.push(line.start);
            }
            None => open.push(line.start),
        }
    }
    !strict || step.is_some()
}

/// Put the lines that start further than `outer` in `out`, as lists.
fn nest(
    lines: &mut std::iter::Peekable<std::vec::IntoIter<Line>>,
    outer: f64,
    out: &mut Vec<CndNode>,
    lists: &mut Vec<(Uuid, Uuid)>,
) {
    let mut own: Option<f64> = None;
    let mut items: Vec<(bool, ListItem)> = Vec::new();
    while let Some(line) = lines.next_if(|line| line.start > outer + SAME) {
        let start = *own.get_or_insert(line.start);
        let mut children = line.content;
        nest(lines, start, &mut children, lists);
        items.push((
            line.number.is_some(),
            ListItem { number: line.number, checked: None, children },
        ));
    }
    // A line with no number is no item of a numbered list.
    let mut items = items.into_iter().peekable();
    while let Some((ordered, first)) = items.next() {
        let mut list = ListNode::new(Uuid::new_v4(), placeholder_location());
        list.ordered = ordered;
        lists.extend(first.children.first().map(|child| (list.base.id, child.id())));
        list.items.push(first);
        while let Some((_, item)) = items.next_if(|(other, _)| *other == ordered) {
            list.items.push(item);
        }
        out.push(CndNode::List(list));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(number: i32, start: f64) -> Line {
        Line { number: Some(number), start, content: Vec::new() }
    }

    fn at(starts: &[f64]) -> Vec<Line> {
        starts
            .iter()
            .zip(1..)
            .map(|(start, number)| line(number, *start))
            .collect()
    }

    #[test]
    fn lines_go_in_by_one_step_and_back_to_a_line_before() {
        assert!(steps(&at(&[10.0, 20.0, 30.0, 10.0]), true));
        assert!(!steps(&at(&[10.0, 20.0, 15.0]), false));
        assert!(!steps(&at(&[10.0, 20.0, 37.0]), true));
    }

    #[test]
    fn a_table_with_no_line_going_in_is_no_program() {
        assert!(!steps(&at(&[10.0, 10.0]), true));
        assert!(steps(&at(&[10.0, 10.0]), false));
    }

    #[test]
    fn what_a_line_holds_is_a_list_below_it() {
        let mut out = Vec::new();
        let mut lines = at(&[10.0, 20.0, 20.0, 10.0]).into_iter().peekable();
        nest(&mut lines, f64::NEG_INFINITY, &mut out, &mut Vec::new());
        let [CndNode::List(list)] = out.as_slice() else { panic!("one list") };
        assert_eq!(list.items.len(), 2);
        let [CndNode::List(inner)] = list.items[0].children.as_slice() else {
            panic!("one list below the first line")
        };
        let numbers: Vec<_> = inner.items.iter().map(|item| item.number).collect();
        assert_eq!(numbers, [Some(2), Some(3)]);
    }
}
