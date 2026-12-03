//! Small, fast checks of what the compiler reads out of a few lines of
//! Typst: table header rows, list numbers and the offsets of marks. Each
//! test writes its own source, so the case it covers is in front of the
//! assertion.

mod common;

use common::{cnd_for_source, find_lists};
use typst_cnd::{Cell, CndNode, RichText};

/// The header flag of every cell of the first table, row by row, one string
/// per row: `H` for a header cell, `.` for a body cell.
fn header_pattern(source: &str) -> Vec<String> {
    let cnd = cnd_for_source(source);
    let mut cells: Option<Vec<Cell>> = None;
    walk_nodes_tables(&cnd.nodes, &mut cells);
    let cells = cells.expect("a table");
    let rows = cells.iter().map(|cell| cell.row).max().unwrap() as usize + 1;
    (0..rows)
        .map(|row| {
            cells
                .iter()
                .filter(|cell| cell.row as usize == row)
                .map(|cell| if cell.is_header { 'H' } else { '.' })
                .collect()
        })
        .collect()
}

fn walk_nodes_tables(nodes: &[CndNode], found: &mut Option<Vec<Cell>>) {
    typst_cnd::walk(nodes, &mut |node| {
        if let CndNode::Table(table) = node
            && found.is_none()
        {
            *found = Some(table.cells.clone());
        }
    });
}

#[test]
fn a_table_with_no_header_marks_no_header_cell() {
    let pattern = header_pattern("#table(columns: 2, [a], [b], [c], [d])");
    assert_eq!(pattern, ["..", ".."]);
}

#[test]
fn a_header_marks_the_rows_it_covers() {
    let pattern =
        header_pattern("#table(columns: 2, table.header([a], [b]), [c], [d], [e], [f])");
    assert_eq!(pattern, ["HH", "..", ".."]);
    let pattern = header_pattern(
        "#table(columns: 2, table.header(level: 1, [a], [b]), \
         table.header(level: 2, [c], [d]), [e], [f])",
    );
    assert_eq!(pattern, ["HH", "HH", ".."]);
}

#[test]
fn a_header_is_counted_in_rows_whatever_the_gutter() {
    // A gutter puts a track between every two rows; a header of two rows
    // still covers two rows of cells.
    let pattern = header_pattern(
        "#table(columns: 2, row-gutter: 4pt, \
         table.header([a], [b], [c], [d]), [e], [f], [g], [h])",
    );
    assert_eq!(pattern, ["HH", "HH", "..", ".."]);
    let pattern = header_pattern(
        "#table(columns: 2, column-gutter: 4pt, row-gutter: 4pt, \
         table.header([a], [b]), [c], [d])",
    );
    assert_eq!(pattern, ["HH", ".."]);
}

#[test]
fn a_grid_used_for_layout_has_no_header_cell() {
    let cnd = cnd_for_source("#grid(columns: 2, [a], [b], [c], [d])");
    let mut layouts = 0;
    typst_cnd::walk(&cnd.nodes, &mut |node| {
        if let CndNode::Layout(layout) = node {
            layouts += 1;
            assert!(layout.cells.iter().all(|cell| !cell.is_header));
        }
    });
    assert_eq!(layouts, 1);
}

#[test]
fn enum_items_carry_the_number_the_page_shows() {
    let cnd = cnd_for_source("+ one\n+ two\n5. five\n+ six\n");
    let lists = find_lists(&cnd.nodes);
    assert_eq!(lists.len(), 1);
    assert!(lists[0].ordered);
    let numbers: Vec<_> = lists[0].items.iter().map(|item| item.number).collect();
    assert_eq!(numbers, [Some(1), Some(2), Some(5), Some(6)]);
}

#[test]
fn a_start_and_a_reversed_enum_set_the_numbers() {
    let cnd = cnd_for_source("#set enum(start: 3)\n+ a\n+ b\n");
    let numbers: Vec<_> = find_lists(&cnd.nodes)[0]
        .items
        .iter()
        .map(|item| item.number)
        .collect();
    assert_eq!(numbers, [Some(3), Some(4)]);

    let cnd = cnd_for_source("#set enum(reversed: true)\n+ a\n+ b\n+ c\n");
    let numbers: Vec<_> = find_lists(&cnd.nodes)[0]
        .items
        .iter()
        .map(|item| item.number)
        .collect();
    assert_eq!(numbers, [Some(3), Some(2), Some(1)]);
}

#[test]
fn a_bullet_list_is_unordered_and_numberless() {
    let cnd = cnd_for_source("- a\n- b\n");
    let lists = find_lists(&cnd.nodes);
    assert!(!lists[0].ordered);
    assert!(lists[0].items.iter().all(|item| item.number.is_none()));
}

fn only_paragraph(source: &str) -> RichText {
    let cnd = cnd_for_source(source);
    let mut found = Vec::new();
    typst_cnd::walk(&cnd.nodes, &mut |node| {
        if let CndNode::Paragraph(paragraph) = node {
            found.push(paragraph.text.clone());
        }
    });
    assert_eq!(found.len(), 1, "{found:?} from {source:?}");
    found.remove(0)
}

fn slice(text: &RichText, start: i64, end: i64) -> String {
    text.value
        .chars()
        .skip(start as usize)
        .take((end - start) as usize)
        .collect()
}

#[test]
fn marks_sit_on_their_words_in_code_points() {
    let text = only_paragraph("é😀 *strong 😀* and _emph_ and `code`.");
    let mut marks: Vec<_> = text
        .marks
        .iter()
        .map(|mark| (mark.kind.clone(), slice(&text, mark.start, mark.end)))
        .collect();
    marks.sort();
    assert_eq!(
        marks,
        [
            ("code".to_string(), "code".to_string()),
            ("emph".to_string(), "emph".to_string()),
            ("strong".to_string(), "strong 😀".to_string()),
        ]
    );
}

#[test]
fn nested_marks_are_ordered_by_start_then_end() {
    let text = only_paragraph("a *b _c_ d* e");
    let order: Vec<_> = text
        .marks
        .iter()
        .map(|mark| (mark.kind.as_str(), mark.start, mark.end))
        .collect();
    assert_eq!(order, [("strong", 2, 7), ("emph", 4, 5)]);
}

#[test]
fn a_reference_span_covers_its_marker_after_astral_characters() {
    let text = only_paragraph(
        "#set heading(numbering: \"1.\")\n= Target <t>\n\n😀😀 see @t now.\n",
    );
    let refs = text.refs.clone();
    assert_eq!(refs.len(), 1);
    let span = refs[0].text_span.clone().expect("a span");
    // Two emoji, a space, "see" and a space: the marker starts at 7 code
    // points (9 UTF-16 units, 13 bytes).
    assert_eq!(span[0], 7, "{span:?} in {:?}", text.value);
    assert!(slice(&text, span[0], span[1]).contains('1'));
}
