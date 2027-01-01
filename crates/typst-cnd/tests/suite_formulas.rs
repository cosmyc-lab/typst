//! Formulas whose parts exist only once a `context` block has run.

mod common;

use common::{all_nodes, cnd_for_example, occurrences};
use typst_cnd::CndNode;

#[test]
fn what_a_context_returns_in_a_formula_is_read() {
    let cnd = cnd_for_example("formula_contexts.typ");
    assert_eq!(occurrences(&cnd, "The rate is (d x)/(d t) here."), 1);
    let formulas: Vec<_> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Math(math) => Some(math.text.clone()),
            _ => None,
        })
        .collect();
    // Scripts that are there but empty are not written.
    assert_eq!(formulas, ["(d f)/(d x) + y/y = R_ν^μ", "k + 1"]);
}
