//! What the page hides is not read, a title that a header prints again is
//! still the title of its section, and parts laid out side by side are apart.

mod common;

use common::{all_nodes, cnd_for_example, occurrences};
use typst_cnd::CndNode;

#[test]
fn hidden_content_is_not_read() {
    let cnd = cnd_for_example("hidden.typ");
    assert_eq!(occurrences(&cnd, "leaves 0.5 line above."), 1);
    for hidden in ["nobody", "covered", "Covered"] {
        assert_eq!(occurrences(&cnd, hidden), 0, "{hidden}");
    }
}

#[test]
fn a_title_printed_by_the_header_is_the_title_of_its_section() {
    let cnd = cnd_for_example("hidden.typ");
    let titles: Vec<_> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Heading(heading) => Some(heading.text.value.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(titles, ["Report", "Costs", "Revenue"]);
}

#[test]
fn parts_placed_side_by_side_are_words_apart() {
    let cnd = cnd_for_example("boxed_places.typ");
    assert_eq!(occurrences(&cnd, "A link: Client Server follows."), 1);
    assert_eq!(occurrences(&cnd, "The B2B offer. If p cancel(|) n, stop."), 1);
}
