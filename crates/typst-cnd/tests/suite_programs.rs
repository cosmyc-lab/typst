//! Programs in pseudocode: the lines of a grid or a table, by their depth.

mod common;

use common::{all_nodes, cnd_for_example, node_types};
use typst_cnd::{CndNode, ListNode};

/// A list as one line: each item's number and words, then what it holds.
fn said(list: &ListNode) -> String {
    let items: Vec<String> = list
        .items
        .iter()
        .map(|item| {
            let number = item.number.map(|n| format!("{n} ")).unwrap_or_default();
            let parts: Vec<String> = item
                .children
                .iter()
                .map(|node| match node {
                    CndNode::Paragraph(par) => par.text.value.clone(),
                    CndNode::List(list) => format!("({})", said(list)),
                    other => panic!("unexpected {other:?}"),
                })
                .collect();
            format!("{number}{}", parts.join(" "))
        })
        .collect();
    items.join("; ")
}

/// What a line holds is a list below it, numbered as the page numbers it.
#[test]
fn a_program_is_a_nested_list() {
    let cnd = cnd_for_example("programs.typ");
    let nodes = all_nodes(&cnd.nodes);
    let nested: Vec<_> = nodes
        .iter()
        .filter_map(|node| match node {
            CndNode::List(list) => Some(list),
            _ => None,
        })
        .collect();
    assert_eq!(
        said(nested[0]),
        "1 while a crate is open do (2 fill it; 3 close it); 4 ring the bell"
    );
    assert!(nested[0].ordered);
    // `nested[1]` is the list inside the first.
    assert_eq!(
        said(nested[2]),
        "for each tray (knead; if the oven is cold (light it); bake); serve"
    );
    assert!(!nested[2].ordered);
}

/// A ranking, a statement with its parts set in, a centered title, labels with
/// their values, boxes to tick and years are none.
#[test]
fn other_grids_stay_what_they_are() {
    let cnd = cnd_for_example("programs.typ");
    let types = node_types(&cnd.nodes);
    assert_eq!(
        types,
        ["list", "figure", "table", "table", "layout", "layout", "layout", "layout"]
    );
}
