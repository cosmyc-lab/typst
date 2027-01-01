//! The tables a package lays out by itself.
//!
//! `tablex` places the cells of a row in one box, and stacks the rows in a
//! grid of one column: what is laid out has no columns. Its adapter
//! (`typst-eval/adapters/tablex.typ`) puts marks around the table and around
//! the content of each cell, `metadata` elements that say which cell it is.
//! The grid was converted to a `layout`; here it gets its real cells, and is
//! a `table` when the package's table is one.

use rustc_hash::{FxHashMap, FxHashSet};
use typst_library::foundations::{Content, Dict, Value};
use typst_library::introspection::{Location, MetadataElem, Tag};

use crate::emit::convert::ConvertContext;
use crate::model::{Cell, CndNode, TableNode};

const TABLE: &str = "cnd-table";
const CELL: &str = "cnd-cell";

/// The marked tables of a document, and what is laid out in their cells.
#[derive(Debug, Default)]
pub struct DrawnTables {
    tables: Vec<Drawn>,
    /// The tables open where the walk is, with their open cell.
    open: Vec<(usize, Option<usize>)>,
    /// The elements begun between two cells and not ended: the paragraph of a
    /// cell begins before the mark that is its first word.
    begun: Vec<Location>,
    /// Each element laid out in cells: the cells around it, outermost first.
    around: FxHashMap<Location, Vec<(usize, usize)>>,
}

#[derive(Debug, Default)]
struct Drawn {
    /// The package only arranges with it.
    is_grid: bool,
    header: i64,
    cells: Vec<Cell>,
    /// The cells that repeat an earlier one: the header of the next page.
    copies: FxHashSet<usize>,
}

/// The value of `content` when it is a mark with this label.
fn mark<'a>(content: &'a Content, name: &str) -> Option<&'a Value> {
    let mark = content.to_packed::<MetadataElem>()?;
    let label = content.label()?;
    (label.resolve().as_str() == name).then_some(&mark.value)
}

/// Whether `content` is the mark of a cell. What holds one is no drawing.
pub fn is_cell(content: &Content) -> bool {
    mark(content, CELL).is_some()
}

fn number(said: &Dict, field: &str) -> Option<i64> {
    match said.get(field) {
        Ok(Value::Int(number)) => Some(*number),
        _ => None,
    }
}

impl DrawnTables {
    /// Follow a tag of the frames.
    pub fn follow(&mut self, tag: &Tag) {
        let content = match tag {
            Tag::Start(content, _) => content,
            Tag::End(location, ..) => {
                self.begun.retain(|begun| begun != location);
                return;
            }
        };
        if let Some(said) = mark(content, TABLE) {
            self.table(said);
        } else if let Some(said) = mark(content, CELL) {
            self.cell(said);
        } else if let Some(location) = content.location() {
            if matches!(self.open.last(), Some((_, None))) {
                self.begun.push(location);
            }
            let cells = self.cells();
            if !cells.is_empty() {
                self.around.entry(location).or_insert(cells);
            }
        }
    }

    /// The open cells, outermost first.
    fn cells(&self) -> Vec<(usize, usize)> {
        self.open
            .iter()
            .filter_map(|&(table, cell)| Some((table, cell?)))
            .collect()
    }

    fn table(&mut self, said: &Value) {
        let drawn = match said {
            Value::Dict(said) => {
                // Called by the package's own grid, which said so just before.
                let is_grid = matches!(self.open.last(), Some((table, None)) if self.tables[*table].is_grid);
                let header = number(said, "header").unwrap_or_default();
                Drawn { is_grid, header, ..Drawn::default() }
            }
            Value::Str(kind) if kind.as_str() == "grid" => {
                Drawn { is_grid: true, ..Drawn::default() }
            }
            _ => {
                self.open.pop();
                return;
            }
        };
        self.open.push((self.tables.len(), None));
        self.tables.push(drawn);
    }

    fn cell(&mut self, said: &Value) {
        let Some((table, open)) = self.open.last_mut() else { return };
        *open = None;
        let Value::Dict(said) = said else { return };
        let of = |field: &str| number(said, field).and_then(|n| i32::try_from(n).ok());
        let (Some(col), Some(row)) = (of("x"), of("y")) else { return };
        let drawn = &mut self.tables[*table];
        let index = drawn.cells.len();
        if drawn.cells.iter().any(|cell| (cell.row, cell.col) == (row, col)) {
            drawn.copies.insert(index);
        }
        drawn.cells.push(Cell {
            row,
            col,
            rowspan: of("rowspan").unwrap_or(1),
            colspan: of("colspan").unwrap_or(1),
            is_header: i64::from(row) < drawn.header,
            children: Vec::new(),
        });
        *open = Some(index);
        let cells = self.cells();
        for location in std::mem::take(&mut self.begun) {
            self.around.insert(location, cells.clone());
        }
    }

    pub fn is_empty(&self) -> bool {
        self.around.is_empty()
    }
}

/// Give the `layout` of each marked table its cells.
pub fn settle(ctx: &mut ConvertContext, tables: &DrawnTables) {
    if tables.is_empty() {
        return;
    }
    let mut roots = std::mem::take(&mut ctx.roots);
    settle_in(&mut roots, ctx, tables, None);
    ctx.roots = roots;
}

fn settle_in(
    nodes: &mut [CndNode],
    ctx: &ConvertContext,
    tables: &DrawnTables,
    within: Option<usize>,
) {
    for node in nodes {
        let mut within = within;
        if let CndNode::Layout(layout) = node
            && let Some((table, places)) = table_of(&layout.cells, ctx, tables, within)
        {
            let drawn = &tables.tables[table];
            let mut cells = drawn.cells.clone();
            let children =
                layout.cells.iter_mut().flat_map(|cell| cell.children.drain(..));
            for (child, place) in children.zip(places) {
                cells[place].children.push(child);
            }
            let mut index = 0..;
            cells.retain(|_| !drawn.copies.contains(&index.next().unwrap_or_default()));
            cells.sort_by_key(|cell| (cell.row, cell.col));
            layout.cells = cells;
            if !drawn.is_grid {
                let (base, cells) =
                    (layout.base.clone(), std::mem::take(&mut layout.cells));
                *node = CndNode::Table(TableNode { base, kind: None, cells });
            }
            within = Some(table);
        }
        for children in node.child_lists_mut() {
            settle_in(children, ctx, tables, within);
        }
    }
}

/// The one marked table all these cells' nodes are laid out in, the
/// outermost inside `within`, and the cell of each node.
fn table_of(
    cells: &[Cell],
    ctx: &ConvertContext,
    tables: &DrawnTables,
    within: Option<usize>,
) -> Option<(usize, Vec<usize>)> {
    let mut table = None;
    let mut places = Vec::new();
    for child in cells.iter().flat_map(|cell| &cell.children) {
        let location = ctx.records.get(&child.id())?.location?;
        let around = tables.around.get(&location)?;
        let inner = match within {
            Some(outer) => around.iter().position(|(table, _)| *table == outer)? + 1,
            None => 0,
        };
        let &(found, place) = around.get(inner)?;
        if *table.get_or_insert(found) != found {
            return None;
        }
        places.push(place);
    }
    Some((table?, places))
}
