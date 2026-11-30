//! The CND is read once, from the layout the compilation converged on.
//!
//! Typst lays a document out again until its introspections stabilize; the
//! layouts before the last one are discarded. The CND conversion must not
//! run on them. The test counts the timing scopes of a compilation, which
//! are process-wide: it lives in a test binary of its own, with a single
//! test, so that no other compilation runs alongside it.

use std::path::PathBuf;

use typst::foundations::Dict;
use typst_cnd::world::CndWorld;

#[test]
fn the_conversion_runs_once_on_the_converged_layout() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/footnotes.typ");
    let world = CndWorld::new_with_options(&path, Dict::default(), false).unwrap();

    typst_timing::clear();
    typst_timing::enable();
    let output = typst_cnd::compile(&world).output;
    typst_timing::disable();
    let mut json = Vec::new();
    typst_timing::export_json(&mut json, |_| (String::new(), 0)).unwrap();
    output.unwrap_or_else(|errors| panic!("{errors:?}"));

    let events: Vec<serde_json::Value> = serde_json::from_slice(&json).unwrap();
    let started = |name: &str| {
        events.iter().filter(|e| e["name"] == name && e["ph"] == "B").count()
    };
    assert!(
        started("layout document") >= 2,
        "the example must need more than one layout to test anything"
    );
    assert_eq!(started("cnd conversion"), 1);
}
