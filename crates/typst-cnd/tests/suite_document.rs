mod common;

use common::{
    NodeStats, all_example_files, all_nodes, all_nodes_full, assert_cnd_contract,
    assert_json_roundtrip, assert_labels_globally_unique, assert_refs_resolve,
    assert_unique_ids, block_quotes, cnd_for_example, compile_example, example_cnds,
    example_path, find_by_label, find_lists, first_paragraph, heading_texts,
    incoming_count, item_text, label_exists, mark_slices, nested_items, nested_lists,
    node_type, node_types, occurrences, outer_lists, paragraph_text,
    paragraph_texts_in_order, paragraph_values, table_stats, value, walk_nodes,
};
use typst_cnd::{CndNode, cnd_to_json};

#[test]
fn all_examples_compile() {
    let files = all_example_files();
    assert!(
        files.len() >= 9,
        "expected at least 9 example documents, found {}",
        files.len()
    );

    for path in files {
        let name = path.file_name().unwrap().to_string_lossy();
        let doc = compile_example(&name);
        assert!(
            !doc.nodes().is_empty() || name == "minimal.typ",
            "{name} produced no nodes"
        );
    }
}

#[test]
fn all_examples_produce_valid_cnds() {
    for path in all_example_files() {
        let name = path.file_name().unwrap().to_string_lossy();
        let cnd = cnd_for_example(&name);
        assert_cnd_contract(&cnd);
        assert_unique_ids(&cnd.nodes);
        assert_labels_globally_unique(&cnd);
        assert_json_roundtrip(&cnd);
    }
}

#[test]
fn minimal_document_structure() {
    let doc = compile_example("minimal.typ");
    let mut stats = NodeStats::default();
    walk_nodes(doc.nodes(), &mut stats);

    assert_eq!(stats.headings, 1);
    assert_eq!(stats.paragraphs, 1);
    assert_eq!(stats.tables, 0);
    assert_eq!(stats.max_heading_level, 1);
}

#[test]
fn comprehensive_document_structure() {
    let cnd = cnd_for_example("comprehensive.typ");
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);

    let root_paragraphs = cnd
        .nodes
        .iter()
        .filter(|n| matches!(n, CndNode::Paragraph(_)))
        .count();
    assert_eq!(root_paragraphs, 1, "expected one pre-heading paragraph at document root");
    // The flow paragraphs; cells hold their own.
    assert_eq!(paragraph_texts_in_order(&cnd.nodes).len(), 8);
    assert!(stats.max_heading_level >= 3);
    assert_eq!(stats.tables, 4);

    let tables = table_stats(&cnd.nodes);
    assert_eq!(tables.with_caption, 4);
    assert_eq!(tables.with_fig_number, 4);
    assert_eq!(tables.with_label, 4);

    let arch =
        find_by_label(&cnd.nodes, "ch-architecture").expect("architecture heading");
    let CndNode::Heading(arch) = arch else {
        panic!("expected heading");
    };
    let para = arch
        .children
        .iter()
        .find(|n| matches!(n, CndNode::Paragraph(_)))
        .expect("paragraph under architecture");
    let CndNode::Paragraph(para) = para else {
        panic!("expected paragraph");
    };
    assert_eq!(
        para.base.state_metadata.get("revision").and_then(|v| v.as_str()),
        Some("4.2")
    );
    assert_eq!(
        para.base.state_metadata.get("status").and_then(|v| v.as_str()),
        Some("approved")
    );

    assert_refs_resolve(&cnd.nodes);
}

/// Real-world newsletter template using `@preview/dashing-dept-news`.
///
/// First compile needs network access to fetch the package from Typst Universe.
#[test]
fn newsletter_dashing_dept_news_template() {
    let cnd = cnd_for_example("newsletter/main.typ");
    assert_eq!(cnd.cnd_version, typst_cnd::CND_VERSION);
    assert!(cnd.source.as_ref().expect("source").hash.starts_with("sha256:"));
    assert_eq!(cnd.doc.title, "Chemistry Department");
    assert_unique_ids(&cnd.nodes);
    assert_json_roundtrip(&cnd);
    assert_refs_resolve(&cnd.nodes);

    assert_eq!(cnd.doc.title, "Chemistry Department");

    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);
    assert!(stats.headings >= 5);
    // The flow paragraphs; the quote holds its own.
    assert!(paragraph_texts_in_order(&cnd.nodes).len() >= 10);

    let headings = heading_texts(&cnd.nodes);
    for expected in [
        "The Sixtus Award goes to Purview",
        "Guest lecture from Dr. Elizabeth Lee",
        "Safety first",
        "Tigers win big",
        "Another Success",
    ] {
        assert!(
            headings.iter().any(|h| h.contains(expected)),
            "missing heading containing {expected:?}, got {headings:?}"
        );
    }

    // The template lays the page out in a grid, which is a `layout`: the
    // articles sit in its cells, each heading once, opening a section in
    // its cell only.
    fn find_heading<'a>(nodes: &'a [CndNode], needle: &str) -> Option<&'a CndNode> {
        all_nodes(nodes)
            .into_iter()
            .find(|n| matches!(n, CndNode::Heading(h) if h.text.value.contains(needle)))
    }
    let CndNode::Layout(page) = &cnd.nodes[0] else {
        panic!("the template's page grid comes first: {:?}", node_type(&cnd.nodes[0]));
    };
    let in_cell = |cell: &typst_cnd::Cell| -> Vec<String> {
        cell.children
            .iter()
            .filter_map(|n| match n {
                CndNode::Heading(h) => Some(h.text.value.clone()),
                _ => None,
            })
            .collect()
    };
    let cell_headings: Vec<Vec<String>> = page.cells.iter().map(in_cell).collect();
    assert!(
        cell_headings.contains(&vec!["The Sixtus Award goes to Purview".to_string()]),
        "the main article is a cell of the page grid: {cell_headings:?}"
    );
    assert!(
        cell_headings.contains(&vec![
            "Guest lecture from Dr. Elizabeth Lee".to_string(),
            "Safety first".to_string(),
            "Tigers win big".to_string(),
        ]),
        "the side articles are a cell of the page grid: {cell_headings:?}"
    );
    assert_eq!(headings.len(), 5, "each heading once: {headings:?}");

    let sixtus = find_heading(&cnd.nodes, "Sixtus Award").expect("sixtus heading");
    let CndNode::Heading(sixtus) = sixtus else { panic!() };
    let sixtus_paragraphs: Vec<&str> = sixtus
        .children
        .iter()
        .filter_map(|c| match c {
            CndNode::Paragraph(p) => Some(p.text.value.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        sixtus_paragraphs.len(),
        4,
        "award section has exactly four prose paragraphs, got {sixtus_paragraphs:?}"
    );
    // The template boxes the quote's body and attribution in a grid: the
    // quote still holds its body once, and its attribution is its own.
    let quotes: Vec<&typst_cnd::QuoteNode> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|n| match n {
            CndNode::Quote(q) => Some(q),
            _ => None,
        })
        .collect();
    assert_eq!(quotes.len(), 1);
    assert_eq!(value(&quotes[0].attribution), Some("Prof. Herzog"));
    // The template's caption rule writes dashes and the number around the
    // body: the caption is the body alone.
    let captions: Vec<&str> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|n| match n {
            CndNode::Figure(figure) => value(&figure.caption),
            _ => None,
        })
        .collect();
    assert!(captions.contains(&"Our new department rectangle"), "{captions:?}");
    assert_eq!(node_types(&quotes[0].children), ["paragraph"]);
    assert_eq!(
        first_paragraph(&quotes[0].children).trim(),
        "Our Lab has synthesized the most elements of them all."
    );
    assert_eq!(occurrences(&cnd, "Our Lab has synthesized"), 1);
    assert_eq!(occurrences(&cnd, "Herzog"), 1);
    // The quote's attribution and the figure's caption belong to the
    // QuoteNode and FigureNode respectively; they must not also surface as
    // paragraphs of the section.
    for leaked in ["Prof. Herzog", "Our new department rectangle"] {
        assert!(
            !sixtus_paragraphs.iter().any(|p| p.contains(leaked)),
            "container content {leaked:?} leaked into a paragraph: {sixtus_paragraphs:?}"
        );
    }
}

#[test]
fn rich_document_node_types() {
    let cnd = cnd_for_example("rich.typ");
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);

    // The only quote is inline: text of its paragraph, not a node (cnd-sdk
    // spec §6.4). An inline quote does not show its attribution.
    assert_eq!(stats.quotes, 0, "an inline quote is not a node");
    assert!(paragraph_texts_in_order(&cnd.nodes).contains(
        &"\u{201c}Programs must be written for people to read.\u{201d}".into()
    ));
    assert!(!cnd_to_json(&cnd).expect("serialize").contains("Ada Lovelace"));
    assert!(outer_lists(&cnd.nodes).len() >= 2, "expected bullet and numbered lists");
    assert!(stats.code >= 1, "expected a code block node");
    assert!(stats.math >= 1, "expected a block math node");
    // Every captioned float is now a figure wrapper, including the
    // grid-in-figure — so this counts the image figure plus the grid figure.
    assert!(stats.figures >= 1, "expected at least one figure node");
    assert!(stats.layouts >= 1, "expected a grid-in-figure layout node");

    let grid_fig = find_by_label(&cnd.nodes, "rich-grid").expect("grid figure");
    let CndNode::Figure(grid_fig) = grid_fig else {
        panic!("expected grid figure node");
    };
    assert!(value(&grid_fig.caption).is_some_and(|c| c.contains("grid")));
    // A grid is a `layout` in 0.5, the former grid-kind table.
    assert!(
        grid_fig.children.iter().any(|c| matches!(c, CndNode::Layout(_))),
        "grid layout child"
    );

    assert_refs_resolve(&cnd.nodes);
}

#[test]
fn rich_document_no_duplicate_container_paragraphs() {
    let cnd = cnd_for_example("rich.typ");
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);

    assert_eq!(
        paragraphs,
        vec![
            "A paragraph before structured blocks.".to_string(),
            // An inline quote is text of its own paragraph.
            "\u{201c}Programs must be written for people to read.\u{201d}".to_string(),
            "See Equation\u{a0}1, Figure\u{a0}1, and Figure\u{a0}2.".to_string(),
        ],
        "list/code/math content must not also appear as paragraph nodes"
    );
}

#[test]
fn complex_semantic_all_node_types_and_xrefs() {
    let cnd = cnd_for_example("complex_semantic.typ");
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);

    assert_eq!(cnd.doc.title, "Hardcore semantic fixture — CND integration");
    assert!(cnd.doc.authors.len() >= 2);
    assert!(cnd.doc.keywords.iter().any(|k| k.contains("quote")));

    assert!(stats.headings >= 8);
    // The block quote only: the inline one is text of its paragraph.
    assert_eq!(stats.quotes, 1);
    // Lists written in the flow; a nested list is a node inside its item.
    assert!(outer_lists(&cnd.nodes).len() >= 2);
    assert_eq!(stats.code, 2);
    assert_eq!(stats.math, 2);
    // Two tables and a grid, which is a `layout` in 0.5.
    assert_eq!(stats.tables, 2);
    assert_eq!(stats.layouts, 1);
    // Three figure wrappers: the two captioned tables/grids (tab-signals,
    // fig-grid-zones) plus the one true non-table figure (fig-diagram).
    assert_eq!(stats.figures, 3);
    // The flow paragraphs, the inline quote's included; list items, cells
    // and the block quote hold their own.
    assert_eq!(paragraph_texts_in_order(&cnd.nodes).len(), 9);

    for label in [
        "ch-corpus",
        "eq-golden",
        "eq-sum",
        "tab-signals",
        "fig-grid-zones",
        "fig-diagram",
        "sec-xrefs",
        "ch-annex",
    ] {
        assert!(label_exists(&cnd.nodes, label), "missing label {label}");
    }

    // An inline quote is not a node (cnd-sdk spec §6.4): its words stay in
    // their paragraph, quotation marks included, and its label names no
    // node, since none carries it exactly. Typst does not show an inline
    // quote's attribution, so neither does the CND.
    assert!(!label_exists(&cnd.nodes, "quote-knuth"), "an inline quote's label");
    assert_eq!(incoming_count(&cnd.nodes, "quote-knuth"), 0);
    let knuth: Vec<String> = paragraph_texts_in_order(&cnd.nodes)
        .into_iter()
        .filter(|p| p.contains("Programs are meant to be read"))
        .collect();
    assert_eq!(
        knuth,
        [
            "\u{201c}Programs are meant to be read by humans and only incidentally for machines to execute.\u{201d}"
        ]
    );
    assert!(!cnd_to_json(&cnd).expect("serialize").contains("Donald Knuth"));
    let hopper = block_quotes(&cnd.nodes);
    assert_eq!(hopper.len(), 1);
    assert_eq!(value(&hopper[0].attribution), Some("Grace Hopper"));
    assert_eq!(
        paragraph_values(&hopper[0].children),
        [
            "The most dangerous phrase in the language is: we\u{2019}ve always done it this way."
        ]
    );

    let grid_fig = find_by_label(&cnd.nodes, "fig-grid-zones").expect("grid");
    let CndNode::Figure(grid_fig) = grid_fig else {
        panic!("expected grid figure node");
    };
    assert!(value(&grid_fig.caption).is_some_and(|c| c.contains("Zone layout")));
    assert!(
        grid_fig.children.iter().any(|c| matches!(c, CndNode::Layout(_))),
        "grid layout child"
    );

    let signals = find_by_label(&cnd.nodes, "tab-signals").expect("signals");
    let CndNode::Figure(signals) = signals else {
        panic!("expected figure");
    };
    assert!(
        incoming_count(&cnd.nodes, signals.base.label.as_deref().expect("label")) >= 2
    );

    let corpus = find_by_label(&cnd.nodes, "ch-corpus").expect("corpus");
    let CndNode::Heading(corpus) = corpus else {
        panic!("expected heading");
    };
    let overview = corpus
        .children
        .iter()
        .find_map(|n| match n {
            CndNode::Paragraph(p) if p.text.value.contains("Overview paragraph") => {
                Some(p)
            }
            _ => None,
        })
        .expect("overview paragraph");
    assert_eq!(
        overview.base.state_metadata.get("domain").and_then(|v| v.as_str()),
        Some("semantic")
    );
    assert_eq!(
        overview.base.state_metadata.get("revision").and_then(|v| v.as_str()),
        Some("hard-1")
    );

    let xrefs = find_by_label(&cnd.nodes, "sec-xrefs").expect("xrefs section");
    let CndNode::Heading(xrefs) = xrefs else {
        panic!("expected heading");
    };
    let closing = xrefs
        .children
        .iter()
        .find_map(|n| match n {
            CndNode::Paragraph(p) if p.text.value.contains("Closing paragraph") => {
                Some(p)
            }
            _ => None,
        })
        .expect("closing xref paragraph");
    assert!(closing.text.refs.len() >= 5);
    // A label is now the edge itself, not an optional decoration on it —
    // an unlabelled edge cannot be represented (ADR 0017).
    assert!(
        closing.text.refs.iter().all(|reference| !reference.label.is_empty()),
        "refs should carry Typst labels: {:?}",
        closing.text.refs
    );
    assert!(
        closing
            .text
            .refs
            .iter()
            .any(|reference| reference.label == "eq-golden"),
        "expected @eq-golden in refs"
    );
    assert_eq!(
        closing.base.state_metadata.get("section").and_then(|v| v.as_str()),
        Some("xrefs")
    );

    let lists = find_lists(&cnd.nodes);
    let bullet = lists
        .iter()
        .find(|list| {
            !list.ordered && list.items.iter().any(|item| !nested_lists(item).is_empty())
        })
        .expect("bullet list with nested children");
    assert_eq!(bullet.items.len(), 3);
    assert_eq!(nested_items(&bullet.items[1]).len(), 2);
    assert!(item_text(nested_items(&bullet.items[1])[1]).contains("LI-B2"));

    let annex = find_by_label(&cnd.nodes, "ch-annex").expect("annex");
    let CndNode::Heading(annex) = annex else {
        panic!("expected heading");
    };
    let standalone = annex
        .children
        .iter()
        .find_map(|n| match n {
            CndNode::Table(t) => Some(t),
            _ => None,
        })
        .expect("standalone bare table");
    assert!(
        standalone
            .cells
            .iter()
            .any(|c| first_paragraph(&c.children).contains("complex_semantic"))
    );

    assert_refs_resolve(&cnd.nodes);
}

#[test]
fn complex_semantic_no_duplicate_container_paragraphs() {
    let cnd = cnd_for_example("complex_semantic.typ");
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);

    // The inline quote is a paragraph of the flow, once; the block quote
    // holds its own paragraph.
    assert_eq!(
        paragraphs
            .iter()
            .filter(|p| p.contains("Programs are meant to be read"))
            .count(),
        1
    );
    for leaked in [
        "The most dangerous phrase",
        "Grace Hopper",
        "Root item Alpha",
        "Nested Beta-1",
        "Numbered one with tag",
        "fn checksum",
        "phi.alt",
    ] {
        assert!(
            paragraphs.iter().all(|p| !p.contains(leaked)),
            "paragraph leaked container content {leaked:?}: {paragraphs:?}"
        );
    }
}

#[test]
fn inline_code_not_duplicated_in_paragraphs() {
    let cnd = cnd_for_example("inline_code.typ");
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);

    for text in &paragraphs {
        for token in &["typst-cnd", "extract_text", "plain_text", "foo"] {
            let count = text.matches(token).count();
            assert!(
                count <= 1,
                "inline code token {token:?} appears {count}× in paragraph (expected ≤1): {text:?}"
            );
        }
    }

    // Each inline code run is a `code` mark over its one occurrence.
    let text = paragraph_text(&cnd, "Call ");
    assert_eq!(mark_slices(text, typst_cnd::CODE), ["extract_text", "plain_text"]);

    let lists = find_lists(&cnd.nodes);
    assert!(!lists.is_empty(), "inline_code.typ should produce at least one list");
    for list in lists {
        for item in &list.items {
            for token in &["typst-cnd", "cargo test", "inline code"] {
                let count = item_text(item).matches(token).count();
                assert!(
                    count <= 1,
                    "inline code token {token:?} appears {count}× in list item (expected ≤1): {:?}",
                    item_text(item)
                );
            }
        }
    }

    let quote_texts: Vec<String> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Quote(q) => Some(first_paragraph(&q.children).to_string()),
            _ => None,
        })
        .collect();
    assert!(!quote_texts.is_empty(), "inline_code.typ should produce at least one quote");
    for text in &quote_texts {
        let count = text.matches("extract_text").count();
        assert!(
            count <= 1,
            "inline code token 'extract_text' appears {count}× in quote (expected ≤1): {text:?}"
        );
    }
}

#[test]
fn example_files_exist() {
    for name in [
        "minimal.typ",
        "cnd_0_5_elements.typ",
        "structured.typ",
        "comprehensive.typ",
        "complex_multipage.typ",
        "complex_refs.typ",
        "complex_tables.typ",
        "complex_columns.typ",
        "complex_semantic.typ",
        "complex_hardcore.typ",
        "rich.typ",
        "terms.typ",
        "image_figure.typ",
        "bare_image.typ",
        "footnotes.typ",
        "citations.typ",
        "nonflat_markers.typ",
        "newsletter/main.typ",
        "paragraph_identity.typ",
        "nested_lists.typ",
        "list_in_float_long.typ",
        "list_in_float_short.typ",
        "list_in_bare_float.typ",
        "list_in_bare_float_block.typ",
        "par_in_float_beside_list.typ",
        "float_in_list_item.typ",
        "list_in_footnote_item.typ",
        "list_in_footnote_par.typ",
        "box_identity.typ",
        "_box_identity_lib.typ",
        "box_float_text.typ",
        "_box_float_text_lib.typ",
        "float_scope_let.typ",
        "float_scope_helper.typ",
        "float_holds_by_range.typ",
        "float_holds_by_range_quote.typ",
        "_float_holds_lib.typ",
        "_float_holds_chapter.typ",
        "float_held_by_text.typ",
        "_float_text_chapter.typ",
        "float_held_by_text_detached.typ",
        "float_held_by_text_whole.typ",
        "float_held_by_text_prefix.typ",
        "float_held_by_text_reused.typ",
        "handbuilt_toc.typ",
        "figure_bodies.typ",
        "terms_and_paragraphs.typ",
        "quote_with_list.typ",
        "figure_raw.typ",
        "figure_helper_drawing.typ",
        "containers_lists.typ",
        "containers_grids.typ",
        "tables_across_pages.typ",
        "figure_kinds.typ",
        "figure_drawings.typ",
        "containers_quotes_notes.typ",
        "footnote_across_pages.typ",
        "footnote_list_across_pages.typ",
        "footnote_reused_content.typ",
        "quote_attribution_reuse.typ",
        "marks.typ",
        "bib_rich.typ",
        "lang.typ",
        "smartquotes.typ",
        "smartquotes_containers.typ",
        "table_kinds.typ",
        "figure_description.typ",
        "ref_exact_targets.typ",
        "math_refs.typ",
        "math_linear.typ",
        "doc_metadata.typ",
        "doc_metadata_markers.typ",
        "admonitions.typ",
        "admonition_across_pages.typ",
        "admonition_floats.typ",
        "admonition_boxed.typ",
        "boxed_blocks.typ",
        "admonition_stray_marker.typ",
        "admonition_containers.typ",
        "admonition_columns.typ",
        "float_pages.typ",
        "float_pages_earlier.typ",
    ] {
        assert!(example_path(name).is_file(), "missing example file: {name}");
    }
}

/// Paragraphs are deduplicated by element identity: a paragraph that merely
/// starts like a heading, a list item or a callout title is the author's own
/// and must survive, and inline PDF artifacts never reach a paragraph's text.
#[test]
fn paragraph_identity_dedupe_and_inline_artifacts() {
    let cnd = cnd_for_example("paragraph_identity.typ");
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);
    for expected in [
        "Decision taken by the team, without a spec.",
        "First item of a list that is long enough, followed by more text.",
        "A",
        "Decision We keep option 3.",
        "Before after.",
        "Paragraph after the artifact.",
        "Lead words trailing words.",
    ] {
        let count = paragraphs.iter().filter(|p| p.as_str() == expected).count();
        assert_eq!(
            count, 1,
            "paragraph {expected:?} must appear exactly once, got: {paragraphs:?}"
        );
    }
    assert!(
        !paragraphs.iter().any(|p| p.contains("decoration")),
        "artifact-only text leaked into a paragraph: {paragraphs:?}"
    );
    assert!(
        !paragraphs.iter().any(|p| p.contains('\u{2605}')),
        "inline artifact glyph leaked into a paragraph: {paragraphs:?}"
    );
    assert_eq!(
        paragraphs.len(),
        7,
        "exactly the seven authored paragraphs, got: {paragraphs:?}"
    );
    // The author's `#strong` is a mark; the inline artifact leaves none.
    assert_eq!(
        mark_slices(paragraph_text(&cnd, "option 3"), typst_cnd::STRONG),
        ["Decision"]
    );
    assert!(paragraph_text(&cnd, "Before after.").marks.is_empty());
    // The quote a show rule boxes into the paragraph is left out of the
    // paragraph's text, so it is a node of its own, holding its words once.
    let quotes = block_quotes(&cnd.nodes);
    assert_eq!(quotes.len(), 1);
    assert_eq!(paragraph_values(&quotes[0].children), ["Quoted aside"]);
    assert_eq!(occurrences(&cnd, "Quoted aside"), 1);
}

/// Every example's CND as the JSON this producer writes.
fn example_json() -> Vec<(String, serde_json::Value)> {
    example_cnds()
        .iter()
        .map(|(name, cnd)| {
            let json = cnd_to_json(cnd).expect("serialize");
            (name.clone(), serde_json::from_str(&json).expect("parse"))
        })
        .collect()
}

/// Walk a CND's JSON structurally, calling `f(path, parent key, object,
/// is_node)` on every object. A node is an element of an array under
/// `nodes` or `children`. Free-form objects (`state_metadata`, `fields`)
/// are never entered.
fn walk_json(
    value: &serde_json::Value,
    path: &str,
    key: &str,
    in_node_list: bool,
    f: &mut impl FnMut(&str, &str, &serde_json::Map<String, serde_json::Value>, bool),
) {
    match value {
        serde_json::Value::Object(object) => {
            f(path, key, object, in_node_list);
            for (k, v) in object {
                if k == "state_metadata" || k == "fields" {
                    continue;
                }
                walk_json(v, &format!("{path}.{k}"), k, false, f);
            }
        }
        serde_json::Value::Array(items) => {
            let nodes = key == "nodes" || key == "children";
            for (i, item) in items.iter().enumerate() {
                walk_json(item, &format!("{path}[{i}]"), key, nodes, f);
            }
        }
        _ => {}
    }
}

#[test]
fn cnd_version_is_0_5_0() {
    for (name, cnd) in example_cnds() {
        assert_eq!(cnd.cnd_version, "0.5.0", "{name}");
    }
}

/// No key the 0.5 node model removed is written.
#[test]
fn no_removed_04_keys() {
    for (name, json) in example_json() {
        walk_json(&json, "", "", false, &mut |path, key, object, is_node| {
            for removed in ["tight", "block", "counter_label", "content_kind"] {
                assert!(!object.contains_key(removed), "{name}: {path} has {removed:?}");
            }
            let kind = object.get("type").and_then(|t| t.as_str());
            if is_node && matches!(kind, Some("heading" | "figure" | "math")) {
                assert!(!object.contains_key("number"), "{name}: {path} has \"number\"");
            }
            if key == "items" && object.contains_key("term") {
                assert!(
                    !object.contains_key("description"),
                    "{name}: {path} is a terms item with \"description\""
                );
            }
            if is_node {
                for family in ["refs", "cites", "footnotes", "links"] {
                    assert!(
                        !object.contains_key(family),
                        "{name}: node {path} has {family:?}; edges live on texts"
                    );
                }
            }
        });
    }
}

/// Every default-valued field is omitted, as the reference writer does
/// (spec §6, *Defaults*). Required fields are written even when empty: of
/// the list and object fields, that is `heading_path` and the top-level
/// `nodes` (`schema/cnd.schema.json`).
#[test]
fn defaults_are_omitted() {
    fn is_empty(value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::Array(items) => items.is_empty(),
            serde_json::Value::Object(object) => object.is_empty(),
            _ => false,
        }
    }
    for (name, json) in example_json() {
        walk_json(&json, "", "", false, &mut |path, _, object, is_node| {
            let required: &[&str] = if path.is_empty() {
                &["nodes"]
            } else if is_node
                && object.get("type").and_then(|t| t.as_str()) == Some("heading")
            {
                &["heading_path"]
            } else {
                &[]
            };
            for (key, value) in object {
                let at = format!("{name}: {path}.{key}");
                assert!(!value.is_null(), "{at} is null");
                if !required.contains(&key.as_str()) {
                    assert!(!is_empty(value), "{at} is {value}");
                }
                if let serde_json::Value::Array(items) = value {
                    for (i, item) in items.iter().enumerate() {
                        assert!(!is_empty(item), "{at}[{i}] is {item}");
                    }
                }
                match key.as_str() {
                    "ordered" | "is_header" => {
                        assert_ne!(value, &serde_json::Value::Bool(false), "{at}");
                    }
                    "rowspan" | "colspan" => {
                        assert_ne!(value, &serde_json::json!(1), "{at}");
                    }
                    _ => {}
                }
            }
        });
    }
}

#[test]
fn doc_status_version_extra() {
    let cnd = cnd_for_example("doc_metadata.typ");
    assert_eq!(cnd.doc.status.as_deref(), Some("Approved"));
    assert_eq!(cnd.doc.version.as_deref(), Some("1.2"));
    let extra: Vec<_> = cnd.doc.extra.iter().collect();
    assert_eq!(extra, [(&"client".to_string(), &"ACME".to_string())]);
}

#[test]
fn code_title_from_helper() {
    let cnd = cnd_for_example("doc_metadata.typ");
    let codes: Vec<_> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Code(code) => Some(code),
            _ => None,
        })
        .collect();
    let titles: Vec<_> = codes.iter().map(|c| c.title.as_deref()).collect();
    assert_eq!(titles, [Some("main.py"), None]);
    for node in all_nodes_full(&cnd) {
        assert!(
            !node.base().state_metadata.contains_key("code-title"),
            "a {} keeps the hint",
            node_type(node)
        );
    }
}

#[test]
fn outline_and_bibliography_headings_with_nothing_after_are_no_nodes() {
    let cnd = cnd_for_example("generated_headings.typ");
    assert_eq!(heading_texts(&cnd.nodes), ["Intro"]);
    assert_eq!(node_types(&cnd.nodes), ["heading"]);
    let CndNode::Heading(intro) = &cnd.nodes[0] else { unreachable!() };
    assert_eq!(paragraph_values(&intro.children), ["Text citing [1]."]);
    // The bibliography stays in its pool.
    let keys: Vec<&str> =
        cnd.bibliography.iter().map(|entry| entry.label.as_str()).collect();
    assert_eq!(keys, ["smith2024"]);
}

#[test]
fn outline_and_bibliography_headings_keep_the_content_that_follows_them() {
    let cnd = cnd_for_example("generated_headings_followed.typ");
    assert_eq!(heading_texts(&cnd.nodes), ["Contents", "Intro", "Bibliography"]);
    assert_eq!(node_types(&cnd.nodes), ["heading", "heading", "heading"]);
    let children = |index: usize| match &cnd.nodes[index] {
        CndNode::Heading(heading) => paragraph_values(&heading.children),
        _ => unreachable!(),
    };
    assert_eq!(children(0), ["A paragraph after the outline."]);
    assert_eq!(children(1), ["Text citing [1]."]);
    assert_eq!(children(2), ["An appendix note after the bibliography."]);
    let keys: Vec<&str> =
        cnd.bibliography.iter().map(|entry| entry.label.as_str()).collect();
    assert_eq!(keys, ["smith2024"]);
}
