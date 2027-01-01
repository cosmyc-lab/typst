//! What a page prints in its margins: said once it is content, repeated it is
//! furniture.

mod common;

use common::{all_nodes, cnd_for_example, occurrences};
use typst_cnd::{Cnd, CndNode};

fn paragraphs(cnd: &Cnd) -> Vec<&str> {
    all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Paragraph(par) => Some(par.text.value.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_letterhead_and_a_title_page_are_read_where_they_stand() {
    let cnd = cnd_for_example("page_margins.typ");
    let paragraphs = paragraphs(&cnd);
    assert_eq!(
        paragraphs[..4],
        [
            "A title page set in front",
            "Vandelay Industries",
            "Date: 3 March 2026",
            "Dear Ms Chen,",
        ]
    );
}

#[test]
fn running_heads_and_page_numbers_are_not_read() {
    let cnd = cnd_for_example("page_margins.typ");
    for furniture in ["Page", "offer 12", "Part", "Do not read this"] {
        assert_eq!(occurrences(&cnd, furniture), 0, "{furniture}");
    }
}

#[test]
fn a_slide_title_is_read_once_over_the_pages_of_its_slide() {
    let cnd = cnd_for_example("slide_titles.typ");
    let paragraphs = paragraphs(&cnd);
    assert_eq!(
        paragraphs[..5],
        ["Budget Acme", "Rent.", "Rent and power.", "Risks Acme", "Late crates."]
    );
}

/// A header that lays out a box alone says what the box holds.
#[test]
fn a_header_in_a_boxed_grid_is_read() {
    let cnd = cnd_for_example("header_boxed_grid.typ");
    for text in ["School of the harbour", "Surname:"] {
        assert_eq!(occurrences(&cnd, text), 1, "{text}");
    }
}
