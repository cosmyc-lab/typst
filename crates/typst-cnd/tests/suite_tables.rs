mod common;

use common::{
    NodeStats, all_example_files, all_nodes, all_nodes_full, all_texts,
    assert_pool_refs_resolve, assert_refs_resolve, cnd_for_example, codepoint_slice,
    figure_by_label, find_by_label, find_heading, first_paragraph, footnote_text,
    item_text, label_exists, list_starting_with, node_type, node_types, numbered,
    occurrences, outer_lists, paragraph_at, paragraph_values, table_stats, walk_nodes,
};
use typst_cnd::CndNode;

#[test]
fn complex_tables_standalone_and_figure_variants() {
    let cnd = cnd_for_example("complex_tables.typ");
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);

    assert_eq!(stats.tables, 3);
    assert!(label_exists(&cnd.nodes, "tab-config-standalone"));
    assert!(label_exists(&cnd.nodes, "tab-plages-a"));
    assert!(label_exists(&cnd.nodes, "tab-plages-b"));

    let standalone =
        find_by_label(&cnd.nodes, "tab-config-standalone").expect("standalone");
    let CndNode::Table(standalone) = standalone else {
        panic!("expected bare table (standalone is not figure-wrapped)");
    };
    // Its cells hold the paragraphs laid out in them, in reading order, and
    // the header row is marked.
    assert_eq!(
        standalone
            .cells
            .iter()
            .map(|cell| (first_paragraph(&cell.children), cell.is_header))
            .collect::<Vec<_>>(),
        [
            ("Clé", true),
            ("Valeur", true),
            ("mode", false),
            ("production", false),
            ("revision", false),
            ("3.1", false),
        ]
    );
    for cell in &standalone.cells {
        assert_eq!(node_types(&cell.children), ["paragraph"]);
    }

    let tables = table_stats(&cnd.nodes);
    assert_eq!(tables.with_caption, 2, "only figure tables have captions");
    assert_eq!(tables.with_fig_number, 2);
    assert_eq!(tables.with_label, 3);

    let plages_a = find_by_label(&cnd.nodes, "tab-plages-a").expect("plages a");
    let plages_b = find_by_label(&cnd.nodes, "tab-plages-b").expect("plages b");
    let CndNode::Figure(a) = plages_a else { panic!() };
    let CndNode::Figure(b) = plages_b else { panic!() };
    assert_ne!(a.base.id, b.base.id);
    assert_ne!(a.caption, b.caption);
    // Each figure holds its table only, and no `raw`: only a drawing does.
    for figure in [a, b] {
        assert_eq!(node_types(&figure.children), ["table"]);
        assert!(figure.raw.is_none());
    }
    let a_table = a
        .children
        .iter()
        .find_map(|c| match c {
            CndNode::Table(t) => Some(t),
            _ => None,
        })
        .expect("table child a");
    let b_table = b
        .children
        .iter()
        .find_map(|c| match c {
            CndNode::Table(t) => Some(t),
            _ => None,
        })
        .expect("table child b");
    assert!(
        a_table
            .cells
            .iter()
            .any(|c| first_paragraph(&c.children).contains("PT-A"))
    );
    assert!(
        b_table
            .cells
            .iter()
            .any(|c| first_paragraph(&c.children).contains("PT-C"))
    );

    assert_refs_resolve(&cnd.nodes);
}

/// The cells of a table or a layout.
fn cells_of(node: &CndNode) -> &[typst_cnd::Cell] {
    match node {
        CndNode::Table(table) => &table.cells,
        CndNode::Layout(layout) => &layout.cells,
        other => panic!("a {} has no cells", node_type(other)),
    }
}

#[test]
fn table_cells_hold_blocks() {
    let cnd = cnd_for_example("containers_grids.typ");
    let outer = find_heading(&cnd.nodes, "Outer");
    let table = outer
        .children
        .iter()
        .find(|node| matches!(node, CndNode::Table(_)))
        .expect("the 2×2 table under Outer");
    let cells = cells_of(table);
    assert_eq!(cells.len(), 4);
    assert_eq!(
        cells
            .iter()
            .map(|cell| (cell.row, cell.col, cell.is_header))
            .collect::<Vec<_>>(),
        [(0, 0, true), (0, 1, true), (1, 0, false), (1, 1, false)]
    );
    assert_eq!(paragraph_values(&cells[0].children), ["Notes"]);
    assert_eq!(node_types(&cells[2].children), ["paragraph", "paragraph"]);
    assert_eq!(
        paragraph_values(&cells[2].children),
        ["First paragraph of the alpha notes.", "Second paragraph of the alpha notes."]
    );
    assert_eq!(node_types(&cells[3].children), ["image"]);
    let CndNode::Image(image) = &cells[3].children[0] else { unreachable!() };
    assert_eq!(image.alt.as_deref(), Some("Alpha cover"));
    // The image is the cell's only copy: none escapes beside the table.
    let images = all_nodes(&cnd.nodes)
        .into_iter()
        .filter(|node| matches!(node, CndNode::Image(_)))
        .count();
    assert_eq!(images, 1);
}

#[test]
fn bare_grid_is_a_layout() {
    let cnd = cnd_for_example("containers_grids.typ");
    let outer = find_heading(&cnd.nodes, "Outer");
    let left = "Left block of the bare grid.";
    let right = "Right block of the bare grid.";
    // Outer holds two grids: this one and the sectioned one. Exactly one
    // layout holds the bare grid's blocks.
    let bare: Vec<&CndNode> = outer
        .children
        .iter()
        .filter(|node| {
            matches!(node, CndNode::Layout(_))
                && cells_of(node)
                    .iter()
                    .any(|cell| first_paragraph(&cell.children) == left)
        })
        .collect();
    assert_eq!(bare.len(), 1, "one layout for the bare grid");
    let cells = cells_of(bare[0]);
    assert_eq!(cells.len(), 2);
    assert_eq!(
        cells.iter().map(|cell| (cell.row, cell.col)).collect::<Vec<_>>(),
        [(0, 0), (0, 1)]
    );
    assert_eq!(paragraph_values(&cells[0].children), [left]);
    assert_eq!(paragraph_values(&cells[1].children), [right]);
    for text in [left, right] {
        assert_eq!(occurrences(&cnd, text), 1, "{text:?} is kept once");
    }
    // Each grid of the document is one layout; none is a table.
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);
    assert_eq!(stats.layouts, 2);
}

#[test]
fn heading_in_grid_cell_stays_in_cell() {
    let cnd = cnd_for_example("containers_grids.typ");
    let outer = find_heading(&cnd.nodes, "Outer");
    let sectioned = outer
        .children
        .iter()
        .find(|node| {
            matches!(node, CndNode::Layout(_))
                && cells_of(node).iter().any(|cell| {
                    matches!(cell.children.first(), Some(CndNode::Heading(_)))
                })
        })
        .expect("the sectioned grid under Outer");
    let cells = cells_of(sectioned);
    assert_eq!(node_types(&cells[0].children), ["heading"]);
    let CndNode::Heading(inner) = &cells[0].children[0] else { unreachable!() };
    assert_eq!(inner.text.value, "Inner");
    assert_eq!(inner.heading_path, ["Outer", "Inner"]);
    assert_eq!(node_types(&inner.children), ["paragraph"]);
    assert_eq!(paragraph_values(&inner.children), ["Paragraph under the inner heading."]);
    assert_eq!(
        paragraph_values(&cells[1].children),
        ["Second cell of the sectioned grid."]
    );
    // The heading's section ends with its cell: the paragraph after the
    // grid belongs to Outer.
    assert!(
        paragraph_values(&outer.children).contains(&"After the sectioned grid."),
        "the paragraph after the grid is Outer's"
    );
    assert_eq!(occurrences(&cnd, "After the sectioned grid."), 1);
    assert_eq!(occurrences(&cnd, "Paragraph under the inner heading."), 1);
}

#[test]
fn edge_inside_a_cell_sits_on_the_cell_paragraph() {
    let cnd = cnd_for_example("containers_grids.typ");
    let related = find_heading(&cnd.nodes, "Related");
    let table = related
        .children
        .iter()
        .find(|node| matches!(node, CndNode::Table(_)))
        .expect("the table under Related");
    assert!(table.texts().is_empty(), "a table has no texts");
    let cells = cells_of(table);
    assert_eq!(node_types(&cells[1].children), ["paragraph"]);
    let paragraph = paragraph_at(&cells[1].children, 0);
    let value = paragraph.text.value.as_str();
    assert!(value.starts_with("Cell text pointing to"), "{value:?}");

    assert_eq!(paragraph.text.refs.len(), 1);
    let reference = &paragraph.text.refs[0];
    assert_eq!(reference.label, "grid-note");
    let span = reference.text_span.as_ref().expect("the ref edge has a span");
    assert_eq!(codepoint_slice(value, span), "Section\u{a0}1");

    assert_eq!(paragraph.text.footnotes.len(), 1);
    let note = &paragraph.text.footnotes[0];
    let span = note.text_span.as_ref().expect("the footnote edge has a span");
    assert_eq!(codepoint_slice(value, span), note.label);

    // No other node carries the edge: not the heading of the section, nor
    // any paragraph of it.
    for node in all_nodes(&cnd.nodes) {
        if node.id() == paragraph.base.id {
            continue;
        }
        for text in node.texts() {
            assert!(
                text.refs.iter().all(|r| r.label != "grid-note"),
                "a {} also refers to grid-note: {:?}",
                node_type(node),
                text.refs
            );
        }
    }
    let texts = all_texts(&cnd.nodes);
    let edges_to_note = texts
        .iter()
        .flat_map(|text| &text.footnotes)
        .filter(|edge| edge.label == note.label)
        .count();
    assert_eq!(edges_to_note, 1);
    assert_pool_refs_resolve(&cnd);
}

#[test]
fn a_list_in_a_cell_is_kept_once_whatever_holds_the_table() {
    let cnd = cnd_for_example("containers_grids.typ");
    for text in [
        "Quoted cell item one.",
        "Quoted cell item two.",
        "Noted cell item one.",
        "Noted cell item two.",
        "Itemized cell entry one.",
        "Itemized cell entry two.",
    ] {
        assert_eq!(occurrences(&cnd, text), 1, "{text:?} is kept once");
    }

    // A table in a list item is a block of that item, and its cell holds
    // the list.
    let lists = outer_lists(&cnd.nodes);
    let holder = list_starting_with(&lists, "Item holding a table:");
    let item = &holder.items[0];
    assert_eq!(node_types(&item.children), ["paragraph", "table"]);
    let cells = cells_of(&item.children[1]);
    assert_eq!(cells.len(), 1);
    assert_eq!(node_types(&cells[0].children), ["list"]);
    let CndNode::List(list) = &cells[0].children[0] else { unreachable!() };
    assert_eq!(
        list.items.iter().map(item_text).collect::<Vec<_>>(),
        ["Itemized cell entry one.", "Itemized cell entry two."]
    );

    // A table in a block quote is a block of that quote, and one in a
    // footnote a block of the note: in each, the cell holds the list.
    let in_cell_list = |children: &[CndNode]| -> Vec<String> {
        assert_eq!(node_types(children), ["table"]);
        let cells = cells_of(&children[0]);
        assert_eq!(cells.len(), 1);
        assert_eq!(node_types(&cells[0].children), ["list"]);
        let CndNode::List(list) = &cells[0].children[0] else { unreachable!() };
        list.items.iter().map(|item| item_text(item).to_string()).collect()
    };
    let quote = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|node| match node {
            CndNode::Quote(quote) => Some(quote),
            _ => None,
        })
        .expect("the block quote");
    assert_eq!(
        in_cell_list(&quote.children),
        ["Quoted cell item one.", "Quoted cell item two."]
    );
    let note = cnd
        .footnotes
        .iter()
        .find(|note| footnote_text(note).contains("Noted"))
        .expect("the footnote holding a table");
    assert_eq!(
        in_cell_list(&note.children),
        ["Noted cell item one.", "Noted cell item two."]
    );

    // No table of the body holds the note's list: the 2×2 table, the
    // Related table, the quote's table and the item's table.
    let tables: Vec<&CndNode> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter(|node| matches!(node, CndNode::Table(_)))
        .collect();
    for table in &tables {
        for cell in cells_of(table) {
            for node in all_nodes(&cell.children) {
                for text in node.texts() {
                    assert!(!text.value.contains("Noted"), "{:?}", text.value);
                }
            }
        }
    }
    assert_eq!(tables.len(), 4);
}

#[test]
fn a_table_across_pages_keeps_each_cell_once() {
    let cnd = cnd_for_example("tables_across_pages.typ");
    // The header and footer repeat on every page the table spans; each is
    // one cell, once.
    for text in ["Header key", "Header value", "Footer key", "Footer value"] {
        assert_eq!(occurrences(&cnd, text), 1, "{text:?} is kept once");
    }
    for i in 1..=8 {
        for text in [format!("Body key {i}"), format!("Body value {i}")] {
            assert_eq!(occurrences(&cnd, &text), 1, "{text:?} is kept once");
        }
    }

    let section = find_heading(&cnd.nodes, "Long table");
    assert_eq!(node_types(&section.children), ["table"]);
    let cells = cells_of(&section.children[0]);
    assert_eq!(cells.len(), 2 * 11);
    assert_eq!(
        cells[..2]
            .iter()
            .map(|cell| (
                cell.row,
                cell.col,
                cell.is_header,
                first_paragraph(&cell.children)
            ))
            .collect::<Vec<_>>(),
        [(0, 0, true, "Header key"), (0, 1, true, "Header value")]
    );
    assert!(cells[2..].iter().all(|cell| !cell.is_header));
    let first_page = section.children[0].base().location.page;
    for cell in &cells[..2] {
        assert_eq!(cell.children[0].base().location.page, first_page);
    }

    // The row too tall for one page: each of its cells holds all of its
    // content, in order, though layout draws it outside the cells' tags and
    // both columns continue on the next page.
    let tall = &cells[2 * 9..2 * 10];
    for (cell, prefix, count, suffix) in [
        (&tall[0], "Left paragraph", 8, "of the broken row."),
        (&tall[1], "Tall paragraph", 12, "of the broken cell."),
    ] {
        let expected: Vec<String> =
            (1..=count).map(|i| format!("{prefix} {i} {suffix}")).collect();
        assert_eq!(paragraph_values(&cell.children), expected);
        let pages: Vec<i32> =
            cell.children.iter().map(|node| node.base().location.page).collect();
        assert!(
            pages.last() > pages.first() && *pages.first().unwrap() > first_page,
            "{prefix}: the row breaks across pages: {pages:?}"
        );
    }
    assert_eq!(
        cells[2 * 10..]
            .iter()
            .map(|cell| (cell.row, first_paragraph(&cell.children)))
            .collect::<Vec<_>>(),
        [(10, "Footer key"), (10, "Footer value")]
    );
}

#[test]
fn table_cells_carry_spans_and_a_multi_row_header() {
    let cnd = cnd_for_example("tables_across_pages.typ");
    let section = find_heading(&cnd.nodes, "Spans");
    let cells = cells_of(&section.children[0]);
    assert_eq!(
        cells
            .iter()
            .map(|cell| (
                cell.row,
                cell.col,
                cell.rowspan,
                cell.colspan,
                cell.is_header,
                first_paragraph(&cell.children),
            ))
            .collect::<Vec<_>>(),
        [
            (0, 0, 1, 3, true, "Top header"),
            (1, 0, 1, 1, true, "Sub one"),
            (1, 1, 1, 1, true, "Sub two"),
            (1, 2, 1, 1, true, "Sub three"),
            (2, 0, 2, 1, false, "Tall span"),
            (2, 1, 1, 1, false, "Row one middle"),
            (2, 2, 1, 1, false, "Row one end"),
            (3, 1, 1, 2, false, "Wide span"),
        ]
    );
}

/// The paragraph values of each cell of the only table or layout under the
/// heading `section`.
fn cell_paragraphs(cnd: &typst_cnd::Cnd, section: &str) -> Vec<Vec<String>> {
    let heading = find_heading(&cnd.nodes, section);
    let grid = heading
        .children
        .iter()
        .find(|node| matches!(node, CndNode::Table(_) | CndNode::Layout(_)))
        .unwrap_or_else(|| panic!("no table under {section:?}"));
    cells_of(grid)
        .iter()
        .map(|cell| {
            paragraph_values(&cell.children)
                .into_iter()
                .map(String::from)
                .collect()
        })
        .collect()
}

#[test]
fn a_broken_row_survives_empty_header_and_footer_cells() {
    let cnd = cnd_for_example("tables_across_pages.typ");
    assert_eq!(
        cell_paragraphs(&cnd, "Empty header cell"),
        [
            vec![],
            vec!["Header right".to_string()],
            numbered("Empty header left", 11),
            numbered("Empty header right", 13),
        ]
    );
    assert_eq!(
        cell_paragraphs(&cnd, "Empty footer cell"),
        [
            numbered("Empty footer left", 11),
            numbered("Empty footer right", 13),
            vec!["Footer total".to_string()],
            vec![],
        ]
    );
    // Every paragraph of the two rows is kept, once.
    for (prefix, count) in [
        ("Empty header left", 11),
        ("Empty header right", 13),
        ("Empty footer left", 11),
        ("Empty footer right", 13),
    ] {
        for text in numbered(prefix, count) {
            assert_eq!(occurrences(&cnd, &text), 1, "{text:?} is kept once");
        }
    }
}

#[test]
fn a_broken_row_in_a_grid_stays_in_its_cell() {
    let cnd = cnd_for_example("tables_across_pages.typ");
    assert_eq!(
        cell_paragraphs(&cnd, "Broken grid"),
        [vec!["Short grid cell.".to_string()], numbered("Grid paragraph", 13)]
    );
    for text in numbered("Grid paragraph", 13) {
        assert_eq!(occurrences(&cnd, &text), 1, "{text:?} is kept once");
    }
    // The grid breaks across pages, and the paragraph after it is the
    // section's, not the grid's.
    let section = find_heading(&cnd.nodes, "Broken grid");
    assert_eq!(node_types(&section.children), ["layout", "paragraph"]);
    let cells = cells_of(&section.children[0]);
    let pages: Vec<i32> = cells[1]
        .children
        .iter()
        .map(|node| node.base().location.page)
        .collect();
    assert!(pages.last() > pages.first(), "the grid breaks: {pages:?}");
}

/// What one column leaves open at the end of a page, a table or a list, is not
/// open in the column beside it.
#[test]
fn columns_across_pages_keep_apart() {
    let cnd = cnd_for_example("columns_across_pages.typ");
    let [CndNode::Layout(first), CndNode::Layout(second)] = &cnd.nodes[..] else {
        panic!("two grids: {:?}", node_types(&cnd.nodes));
    };
    let CndNode::Table(table) = &first.cells[0].children[0] else {
        panic!("a table: {:?}", node_types(&first.cells[0].children));
    };
    let inner: Vec<_> = table
        .cells
        .iter()
        .map(|cell| first_paragraph(&cell.children))
        .collect();
    assert_eq!(inner, ["A1", "B1", "A2", "B2", "A3", "B3"]);
    let beside: Vec<_> = first.cells[1..]
        .iter()
        .map(|cell| first_paragraph(&cell.children))
        .collect();
    assert_eq!(beside, ["Beside the table.", "Under the table.", "Last."]);
    for (cell, items) in second
        .cells
        .iter()
        .zip([["a1", "a2", "a3", "a4"], ["b1", "b2", "b3", "b4"]])
    {
        let [CndNode::List(list)] = &cell.children[..] else {
            panic!("one list: {:?}", node_types(&cell.children));
        };
        let said: Vec<_> = list
            .items
            .iter()
            .map(|item| first_paragraph(&item.children))
            .collect();
        assert_eq!(said, items);
    }
}

/// The item paragraphs of the lists and term lists in the broken cell of
/// the table or layout under `section`: one entry per container, each its
/// items' paragraph values in order.
fn broken_cell_items(
    cnd: &typst_cnd::Cnd,
    section: &str,
) -> Vec<(&'static str, Vec<Vec<String>>)> {
    let heading = find_heading(&cnd.nodes, section);
    let cells = cells_of(&heading.children[0]);
    assert!(!first_paragraph(&cells[0].children).is_empty());
    cells[1]
        .children
        .iter()
        .map(|node| {
            let items: Vec<Vec<String>> = match node {
                CndNode::List(list) => list
                    .items
                    .iter()
                    .map(|item| {
                        paragraph_values(&item.children)
                            .into_iter()
                            .map(String::from)
                            .collect()
                    })
                    .collect(),
                CndNode::Terms(terms) => terms
                    .items
                    .iter()
                    .map(|item| {
                        paragraph_values(&item.children)
                            .into_iter()
                            .map(String::from)
                            .collect()
                    })
                    .collect(),
                other => {
                    panic!("{section}: a stray {} in the broken cell", node_type(other))
                }
            };
            (node_type(node), items)
        })
        .collect()
}

#[test]
fn tight_items_in_a_broken_row_keep_their_paragraphs() {
    let cnd = cnd_for_example("tables_across_pages.typ");
    for (section, name) in [
        ("Broken row with tight items", "Table"),
        ("Broken grid with tight items", "Grid"),
    ] {
        let heading = find_heading(&cnd.nodes, section);
        let cells = cells_of(&heading.children[0]);
        let pages: Vec<i32> = all_nodes(&cells[1].children)
            .iter()
            .map(|node| node.base().location.page)
            .collect();
        assert!(pages.last() > pages.first(), "{section}: the row breaks: {pages:?}");

        let long = |middle: &str, repeat: usize, end: &str| {
            format!("{}{end}", middle.repeat(repeat))
        };
        let expected = [
            (
                "list",
                vec![
                    vec![format!("{name} bullet one.")],
                    vec![format!(
                        "{name} bullet two {}",
                        long("runs on and on ", 40, "until it ends.")
                    )],
                    vec![format!("{name} bullet three.")],
                ],
            ),
            (
                "list",
                vec![
                    vec![format!("{name} enum one.")],
                    vec![format!(
                        "{name} enum two {}",
                        long("keeps going ", 30, "to its end.")
                    )],
                ],
            ),
            (
                "terms",
                vec![
                    vec![format!(
                        "{name} description {}",
                        long("goes further ", 30, "to its close.")
                    )],
                    vec![format!("{name} short description.")],
                ],
            ),
        ];
        assert_eq!(broken_cell_items(&cnd, section), expected, "{section}");
        for text in [
            format!("{name} bullet one."),
            format!("{name} bullet two"),
            format!("{name} bullet three."),
            format!("{name} enum one."),
            format!("{name} enum two"),
            format!("{name} description"),
            format!("{name} short description."),
        ] {
            assert_eq!(occurrences(&cnd, &text), 1, "{text:?} is kept once");
        }
    }
    // The paragraph after the grid is the section's.
    let section = find_heading(&cnd.nodes, "Broken grid with tight items");
    assert_eq!(node_types(&section.children), ["layout", "paragraph"]);
}

/// Every table of `table_kinds.typ`, in reading order, figures entered.
fn tables_of(cnd: &typst_cnd::Cnd) -> Vec<&typst_cnd::TableNode> {
    all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Table(table) => Some(table),
            _ => None,
        })
        .collect()
}

#[test]
fn table_kind_comes_from_the_hint() {
    let cnd = cnd_for_example("table_kinds.typ");
    let kinds: Vec<_> = tables_of(&cnd)
        .iter()
        .map(|table| (first_paragraph(&table.cells[0].children), table.kind.as_deref()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("Sensor", Some("data")),
            ("Plan", Some("content")),
            ("North", None),
            ("1", Some("matrix")),
            // A non-string hint says nothing.
            ("Numbered hint", None),
            ("Year", Some("data")),
        ]
    );
    // The kind is the table's: the figure around one has its own.
    let figure = figure_by_label(&cnd, "tab-counts");
    assert_eq!(figure.kind.as_deref(), Some("table"));
}

#[test]
fn table_kind_hint_never_leaks() {
    for path in all_example_files() {
        let name = path.file_name().and_then(|n| n.to_str()).expect("name");
        let cnd = cnd_for_example(name);
        for node in all_nodes_full(&cnd) {
            assert!(
                !node.base().state_metadata.contains_key("table-kind"),
                "{name}: a {} keeps the hint: {:?}",
                node_type(node),
                node.base().state_metadata
            );
        }
    }
    // The author's own metadata stays, on the tables and in their cells.
    let cnd = cnd_for_example("table_kinds.typ");
    for table in tables_of(&cnd) {
        let section = table.base.state_metadata.get("section");
        assert_eq!(section.and_then(|v| v.as_str()), Some("tables"));
        for cell in &table.cells {
            for node in &cell.children {
                let section = node.base().state_metadata.get("section");
                assert_eq!(section.and_then(|v| v.as_str()), Some("tables"));
            }
        }
    }
}

/// A package that lays its table out by itself has no columns on the page:
/// the marks of its adapter give each cell its place back.
#[test]
fn a_table_a_package_lays_out_has_its_cells() {
    fn said(node: &CndNode) -> String {
        let cells = |cells: &[typst_cnd::Cell]| {
            let one = |cell: &typst_cnd::Cell| {
                let words: Vec<String> = cell.children.iter().map(said).collect();
                let head = if cell.is_header { "#" } else { "" };
                format!("{},{}{head} {}", cell.row, cell.col, words.join(" "))
            };
            cells.iter().map(one).collect::<Vec<_>>().join("; ")
        };
        match node {
            CndNode::Table(table) => format!("table({})", cells(&table.cells)),
            CndNode::Layout(layout) => format!("layout({})", cells(&layout.cells)),
            node => node.texts().iter().map(|text| text.value.as_str()).collect(),
        }
    }
    let cnd = cnd_for_example("table_drawn.typ");
    let read: Vec<String> = cnd.nodes.iter().map(said).collect();
    assert_eq!(
        read,
        [
            "table(0,0# Name; 0,1# Age; 1,0 Bob; 1,1 40; 2,1 41; 3,0 Ana; 3,1 )",
            "table(0,0 Outer; 0,1 table(0,0 a; 0,1 b))",
            "layout(0,0 Left; 0,1 Right)",
        ]
    );
}

/// An author's function that the package calls finds a cell as they wrote it,
/// without the marks of the adapter, and the table keeps its cells.
#[test]
fn a_table_whose_author_reads_its_cells_is_read() {
    let cnd = cnd_for_example("table_mapped.typ");
    let [CndNode::Table(table)] = &cnd.nodes[..] else {
        panic!("one table: {:?}", node_types(&cnd.nodes));
    };
    let said = |cell: &typst_cnd::Cell| {
        let words = cell.children.iter().flat_map(CndNode::texts);
        let words: Vec<String> = words.map(|text| text.value.to_string()).collect();
        format!("{},{} {}", cell.row, cell.col, words.join(" "))
    };
    let said: Vec<String> = table.cells.iter().map(said).collect();
    assert_eq!(said, ["0,0 1", "0,1 20", "1,0 3", "1,1 40", "2,0 4", "2,1 60"]);
}

/// When an author's function still fails because of an adapter, the document
/// is read without it.
#[test]
fn an_adapter_an_author_function_fails_on_leaves_the_document() {
    let cnd = cnd_for_example("table_adapter_fails.typ");
    let nodes = all_nodes(&cnd.nodes).into_iter();
    let said: Vec<String> = nodes
        .flat_map(|node| node.texts())
        .map(|text| text.value.to_string())
        .collect();
    assert_eq!(said, ["12"]);
}

/// A figure that floats out of a cell is drawn after the row's next cells and
/// is still the cell's.
#[test]
fn a_figure_floating_in_a_broken_row_stays_in_its_cell() {
    let cnd = cnd_for_example("floats_across_pages.typ");
    let [CndNode::Table(table)] = &cnd.nodes[..] else {
        panic!("one table: {:?}", node_types(&cnd.nodes));
    };
    let [left, right] = &table.cells[..] else { panic!("two cells") };
    let [_, CndNode::Figure(hall), _] = &left.children[..] else {
        panic!("a figure between two texts: {:?}", node_types(&left.children));
    };
    assert_eq!(first_paragraph(&hall.children), "Plan of the hall");
    let [CndNode::Figure(theorem)] = &right.children[..] else {
        panic!("a theorem: {:?}", node_types(&right.children));
    };
    assert_eq!(node_types(&theorem.children), ["paragraph", "paragraph"]);
}
