mod common;

use common::{
    all_nodes, all_nodes_full, assert_pool_refs_resolve, cite_pairs, cnd_for_example,
    codepoint_slice, figure_by_label, find_by_label, find_heading, find_lists,
    find_terms, footnote_text, heading_texts, item_text, mark_slices, node_type,
    node_types, occurrences, paragraph_at, paragraph_text, paragraph_values, ref_pairs,
};
use typst_cnd::{CndNode, RichText};

#[test]
fn markers_in_non_flat_nodes_do_not_leak_or_span() {
    let cnd = cnd_for_example("nonflat_markers.typ");

    // The footnote still enters the pool even though it sits in a list item.
    assert_eq!(cnd.footnotes.len(), 1);
    assert!(footnote_text(&cnd.footnotes[0]).contains("inside a list item"));

    // Leak guard: the footnote body must not bleed into the list item text.
    // The item's paragraph is realized, so it holds the rendered marker, and
    // the edge sits on it with a span over that marker.
    let lists = find_lists(&cnd.nodes);
    let list = lists.first().expect("a bullet list");
    let carrier = list
        .items
        .iter()
        .find(|item| item_text(item).contains("carrying a footnote"))
        .expect("the footnote-carrying item");
    assert_eq!(
        item_text(carrier),
        "An item carrying a footnote.1",
        "the footnote body must not leak into the list item text"
    );
    let CndNode::Paragraph(paragraph) = &carrier.children[0] else { unreachable!() };
    assert_eq!(paragraph.text.footnotes.len(), 1);
    let span = paragraph.text.footnotes[0].text_span.as_ref().expect("a span");
    assert_eq!(codepoint_slice(&paragraph.text.value, span), "1");

    assert_pool_refs_resolve(&cnd);
}

#[test]
fn boxed_terms_math_and_raw_are_text_of_their_paragraph() {
    // A term list, a block equation or a block raw in an inline `box` is
    // laid out in the line of the paragraph that holds it, which renders
    // its text: it is no node. The same blocks in the flow are nodes.
    let cnd = cnd_for_example("boxed_blocks.typ");
    let section = find_heading(&cnd.nodes, "Boxed blocks");
    assert_eq!(
        node_types(&section.children),
        ["paragraph", "paragraph", "paragraph", "terms", "math", "code"]
    );
    let paragraphs = paragraph_values(&section.children);
    assert!(paragraphs[0].contains("BT1 term"), "{paragraphs:?}");
    assert!(paragraphs[1].contains("x + y"), "{paragraphs:?}");
    assert!(paragraphs[2].contains("BR1 boxed raw"), "{paragraphs:?}");
    for text in ["BT1", "BT2", "x + y", "BR1", "Flow term"] {
        assert_eq!(occurrences(&cnd, text), 1, "{text:?} is kept once");
    }
    // The flow's equation and listing are the only math and code nodes.
    let types: Vec<&str> = all_nodes(&cnd.nodes).into_iter().map(node_type).collect();
    assert_eq!(types.iter().filter(|kind| **kind == "math").count(), 1);
    assert_eq!(types.iter().filter(|kind| **kind == "code").count(), 1);
}

#[test]
fn strong_emph_overlap_is_kept() {
    let cnd = cnd_for_example("marks.typ");
    let text = paragraph_text(&cnd, "Start");
    assert_eq!(text.value, "Start bold both italic end.");
    assert_eq!(mark_slices(text, typst_cnd::STRONG), ["bold both"]);
    assert_eq!(mark_slices(text, typst_cnd::EMPH), ["both italic"]);
    let strong = text.marks.iter().find(|m| m.kind == typst_cnd::STRONG).unwrap();
    let emph = text.marks.iter().find(|m| m.kind == typst_cnd::EMPH).unwrap();
    assert!(
        strong.start < emph.start && emph.start < strong.end && strong.end < emph.end
    );
}

#[test]
fn inline_code_is_a_code_mark() {
    let cnd = cnd_for_example("marks.typ");
    let text = paragraph_text(&cnd, "now");
    assert_eq!(text.value.matches("x = 1").count(), 1, "{:?}", text.value);
    assert_eq!(mark_slices(text, typst_cnd::CODE), ["x = 1"]);
}

#[test]
fn inline_math_mark_carries_source() {
    let cnd = cnd_for_example("marks.typ");
    let text = paragraph_text(&cnd, "Speed");
    assert_eq!(text.value, "Speed is v = d/t here.");
    let math: Vec<_> = text.marks.iter().filter(|m| m.kind == typst_cnd::MATH).collect();
    assert_eq!(math.len(), 1, "{:?}", text.marks);
    assert_eq!(codepoint_slice(&text.value, &[math[0].start, math[0].end]), "v = d/t");
    let raw = math[0].raw.as_ref().expect("the math source");
    assert_eq!(raw.format, "typst");
    assert_eq!(raw.value, "v = d/t");
}

#[test]
fn a_paragraph_of_only_inline_math_is_kept() {
    let cnd = cnd_for_example("marks.typ");
    let text = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|node| match node {
            CndNode::Paragraph(p) if p.text.value == "z" => Some(&p.text),
            _ => None,
        })
        .expect("the paragraph holding only `$z$`");
    assert_eq!(text.marks.len(), 1);
    assert_eq!(text.marks[0].kind, typst_cnd::MATH);
    assert_eq!((text.marks[0].start, text.marks[0].end), (0, 1));
}

/// The same once an artifact was left out of the paragraph before the
/// equation: the source still counts as the paragraph's own text.
#[test]
fn inline_math_after_an_artifact_is_kept() {
    let cnd = cnd_for_example("marks.typ");
    let text = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|node| match node {
            CndNode::Paragraph(p) if p.text.value == "w" => Some(&p.text),
            _ => None,
        })
        .expect("the paragraph holding an artifact and `$w$`");
    assert_eq!(mark_slices(text, typst_cnd::MATH), ["w"]);
}

#[test]
fn strike_highlight_sub_underline_are_marks() {
    let cnd = cnd_for_example("marks.typ");
    let text = paragraph_text(&cnd, "Styles:");
    assert_eq!(mark_slices(text, typst_cnd::STRIKE), ["gone"]);
    assert_eq!(mark_slices(text, typst_cnd::HIGHLIGHT), ["lit"]);
    assert_eq!(mark_slices(text, typst_cnd::SUB), ["2"]);
    assert_eq!(mark_slices(text, typst_cnd::UNDERLINE), ["under"]);
}

/// The math marks of `text`: (covered text, raw source).
fn math_marks(text: &RichText) -> Vec<(String, Option<String>)> {
    text.marks
        .iter()
        .filter(|m| m.kind == typst_cnd::MATH)
        .map(|m| {
            (
                codepoint_slice(&text.value, &[m.start, m.end]),
                m.raw.as_ref().map(|raw| raw.value.clone()),
            )
        })
        .collect()
}

/// An equation in a parameterized function's body has the function's
/// source, not this call's: the text is read from this instance instead,
/// with its LaTeX as `raw`. A parameterless one is its own source.
#[test]
fn math_from_a_function_is_this_instance() {
    let cnd = cnd_for_example("marks.typ");
    let text = paragraph_text(&cnd, "Calls:");
    assert!(!text.value.contains("#a"), "{:?}", text.value);
    assert_eq!(text.value, "Calls: y^2 and x + y here.");
    assert_eq!(
        math_marks(text),
        [
            ("y^2".to_string(), Some(r"{\text{y}}^2".to_string())),
            ("x + y".to_string(), Some("x + y".to_string())),
        ]
    );
}

#[test]
fn math_with_inserted_content_keeps_its_source() {
    let cnd = cnd_for_example("marks.typ");
    let text = paragraph_text(&cnd, "Inserted");
    assert_eq!(math_marks(text), [("x + 1".to_string(), Some("#[x] + 1".to_string()))]);
}

/// The text and source of the block equation labelled `label`.
fn math_node(cnd: &typst_cnd::Cnd, label: &str) -> (String, Option<String>) {
    match find_by_label(&cnd.nodes, label) {
        Some(CndNode::Math(math)) => {
            (math.text.clone(), math.raw.as_ref().map(|raw| raw.value.clone()))
        }
        other => panic!("no math node labelled {label:?}: {other:?}"),
    }
}

/// A block equation's text is the linear form of what Typst renders, its
/// `raw` the source (spec §6.6).
#[test]
fn block_math_text_is_a_linear_form() {
    let cnd = cnd_for_example("math_linear.typ");
    assert_eq!(
        math_node(&cnd, "eq-integral"),
        (
            "∫_0^1 x^2 dx = 1/3".to_string(),
            Some("$ integral_0^1 x^2 dif x = 1/3 $".to_string())
        )
    );
    assert_eq!(math_node(&cnd, "eq-matrix").0, "[[1, 2], [3, 4]] (x, y) = (5, 6)");
    assert_eq!(math_node(&cnd, "eq-cases").0, "f(x) = {x if x > 0; 0 otherwise}");
    // An equation built in code: the text of the formula, not its `alt`, and
    // the source of the formula, as for inline math.
    assert_eq!(
        math_node(&cnd, "eq-alt"),
        ("a^2 + b^2".to_string(), Some("$ a^2 + b^2 $".to_string()))
    );
}

/// An inline equation's value is its linear form, and its `math` mark keeps
/// the source as `raw` (spec §4.1).
#[test]
fn inline_math_value_is_a_linear_form() {
    let cnd = cnd_for_example("math_linear.typ");
    let greek = paragraph_text(&cnd, "Greek");
    assert_eq!(greek.value, "Greek: α β ≤ γ in a paragraph.");
    assert_eq!(
        math_marks(greek),
        [("α β ≤ γ".to_string(), Some("alpha beta <= gamma".to_string()))]
    );
    let root = paragraph_text(&cnd, "A root");
    assert_eq!(
        math_marks(root),
        [("sqrt(x^2 + 1)/2".to_string(), Some("sqrt(x^2 + 1)/2".to_string()))]
    );
}

/// An inline equation built with `math.equation(alt: …, $x^2$)`: its mark
/// carries the source of the formula it was given.
#[test]
fn inline_math_built_in_code_keeps_its_formula_source() {
    let cnd = cnd_for_example("math_linear.typ");
    let text = paragraph_text(&cnd, "With alt");
    assert_eq!(text.value, "With alt: x^2 here.");
    assert_eq!(math_marks(text), [("x^2".to_string(), Some("x^2".to_string()))]);
}

#[test]
fn author_superscript_is_a_sup_mark() {
    let cnd = cnd_for_example("marks.typ");
    let text = paragraph_text(&cnd, "The area");
    assert_eq!(mark_slices(text, typst_cnd::SUP), ["2"]);
}

#[test]
fn marks_count_code_points_past_astral_chars() {
    let cnd = cnd_for_example("marks.typ");
    let text = paragraph_text(&cnd, "\u{1F600}");
    assert_eq!(mark_slices(text, typst_cnd::STRONG), ["bold"]);
    assert_eq!(text.refs.len(), 1, "{:?}", text.refs);
    let span = text.refs[0].text_span.as_ref().expect("a span");
    assert_eq!(codepoint_slice(&text.value, span), "Figure\u{a0}1");
}

#[test]
fn adjacent_strong_runs_merge() {
    let cnd = cnd_for_example("marks.typ");
    let text = paragraph_text(&cnd, "Join");
    assert_eq!(mark_slices(text, typst_cnd::STRONG), ["ab"]);
}

#[test]
fn link_over_whole_code_keeps_span() {
    let cnd = cnd_for_example("marks.typ");
    let text = paragraph_text(&cnd, "Read the");
    let code = text.marks.iter().find(|m| m.kind == typst_cnd::CODE).expect("code");
    assert_eq!(codepoint_slice(&text.value, &[code.start, code.end]), "api");
    assert_eq!(text.links.len(), 1);
    assert_eq!(text.links[0].text_span, Some(vec![code.start, code.end]));
}

// Label texts (CND 0.5 §4.1): headings, captions, terms and bibliography
// entries are rich text walked from what the author wrote.

#[test]
fn heading_text_has_marks() {
    let cnd = cnd_for_example("marks.typ");
    let heading = find_heading(&cnd.nodes, "The core model");
    assert_eq!(mark_slices(&heading.text, typst_cnd::STRONG), ["core"]);
    assert_eq!(heading.text.marks.len(), 1, "{:?}", heading.text.marks);
}

#[test]
fn heading_inline_math_keeps_its_source() {
    let cnd = cnd_for_example("marks.typ");
    let heading = find_heading(&cnd.nodes, "Power x^2 rule");
    let math: Vec<_> = heading
        .text
        .marks
        .iter()
        .filter(|m| m.kind == typst_cnd::MATH)
        .collect();
    assert_eq!(math.len(), 1, "{:?}", heading.text.marks);
    assert_eq!(
        codepoint_slice(&heading.text.value, &[math[0].start, math[0].end]),
        "x^2"
    );
    assert_eq!(math[0].raw.as_ref().map(|raw| raw.value.as_str()), Some("x^2"));
    assert_eq!(heading.heading_path.last().map(String::as_str), Some("Power x^2 rule"));
}

#[test]
fn caption_has_marks_and_no_supplement() {
    let cnd = cnd_for_example("marks.typ");
    let figure = find_by_label(&cnd.nodes, "fig-b").expect("figure fig-b");
    let CndNode::Figure(figure) = figure else { panic!("fig-b is a figure") };
    let caption = figure.caption.as_ref().expect("a caption");
    assert_eq!(caption.value, "A small atom");
    assert_eq!(mark_slices(caption, typst_cnd::EMPH), ["small"]);
}

#[test]
fn term_has_no_presentation_strong() {
    let cnd = cnd_for_example("marks.typ");
    let terms = find_terms(&cnd.nodes);
    let plain = &terms[0].items[0];
    assert_eq!(plain.term.value, "Plain");
    assert!(plain.term.marks.is_empty(), "{:?}", plain.term.marks);
    // The author's own strong in a term is a mark.
    let marked = &terms[0].items[1];
    assert_eq!(marked.term.value, "The key idea");
    assert_eq!(mark_slices(&marked.term, typst_cnd::STRONG), ["key"]);
}

#[test]
fn bib_formatted_is_rich_text() {
    let cnd = cnd_for_example("bib_rich.typ");
    let smith = cnd
        .bibliography
        .iter()
        .find(|entry| entry.label == "smith2024")
        .expect("smith2024");
    let formatted = smith.formatted.as_ref().expect("formatted");
    assert!(formatted.value.contains("Journal of Document Systems"), "{formatted:?}");
    assert_eq!(
        mark_slices(formatted, typst_cnd::EMPH),
        ["Journal of Document Systems"],
        "{formatted:?}"
    );
}

#[test]
fn edges_in_inline_math_sit_on_their_text() {
    let cnd = cnd_for_example("math_refs.typ");
    let target = find_heading(&cnd.nodes, "Target");
    let paragraph = paragraph_at(&target.children, 0);
    assert!(paragraph.text.value.starts_with("Inline math"), "{:?}", paragraph.text);
    // Span-less: a span may not reach into the atomic math mark.
    assert_eq!(ref_pairs(&paragraph.text), [("sec-target", None)]);
    assert_eq!(cite_pairs(&paragraph.text), [("knuth", None)]);

    // In a caption, the same.
    let figure = figure_by_label(&cnd, "fig-math");
    let caption = figure.caption.as_ref().expect("a caption");
    assert_eq!(ref_pairs(caption), [("sec-target", None)]);

    // In a term, on the term only.
    let terms = find_terms(&cnd.nodes);
    let item = &terms[0].items[0];
    assert_eq!(ref_pairs(&item.term), [("sec-target", None)]);
    let definition = paragraph_at(&item.children, 0);
    assert!(definition.text.refs.is_empty(), "{:?}", definition.text.refs);

    // A block equation is a math node: no edge, and no copy of its reference
    // anywhere else: every edge to `sec-target` is one of the three above,
    // or the heading that names it.
    let holders: Vec<_> = all_nodes_full(&cnd)
        .into_iter()
        .flat_map(|node| {
            node.texts()
                .into_iter()
                .filter(|text| text.refs.iter().any(|r| r.label == "sec-target"))
                .map(move |text| (node_type(node), text.value.clone()))
        })
        .collect();
    assert_eq!(
        holders,
        [
            ("paragraph", paragraph.text.value.clone()),
            ("figure", caption.value.clone()),
            ("terms", item.term.value.clone()),
            ("heading", "Section naming Section\u{a0}1".to_string()),
        ]
    );
    let after = paragraph_at(&target.children, 2);
    assert_eq!(after.text.value, "After the block equation.");
    assert!(after.text.refs.is_empty(), "{:?}", after.text.refs);
}

#[test]
fn doc_markers_are_not_nodes() {
    let cnd = cnd_for_example("doc_metadata.typ");
    for node in all_nodes_full(&cnd) {
        let json = serde_json::to_string(node).expect("node json");
        assert!(!json.contains("Approved"), "a node holds the marker: {json}");
        assert!(!json.contains("ACME"), "a node holds the marker: {json}");
    }
}

#[test]
fn doc_markers_override_and_drop() {
    let cnd = cnd_for_example("doc_metadata_markers.typ");
    assert_eq!(cnd.doc.status.as_deref(), Some("Final"));
    assert_eq!(cnd.doc.version.as_deref(), Some("0.1"));
    let extra: Vec<_> =
        cnd.doc.extra.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    assert_eq!(extra, [("client", "Globex"), ("team", "Docs")]);
    assert_eq!(cnd.doc.title, "Marker rules");
}

#[test]
fn every_05_node_type_and_mark_kind_is_emitted() {
    use std::collections::BTreeSet;

    let cnd = cnd_for_example("cnd_0_5_elements.typ");
    let nodes = all_nodes_full(&cnd);

    let types: BTreeSet<&str> = nodes.iter().map(|node| node_type(node)).collect();
    let expected_types: BTreeSet<&str> = [
        "heading",
        "paragraph",
        "quote",
        "code",
        "math",
        "image",
        "figure",
        "admonition",
        "list",
        "terms",
        "table",
        "layout",
    ]
    .into();
    assert_eq!(types, expected_types);

    let kinds: BTreeSet<&str> = nodes
        .iter()
        .flat_map(|node| node.texts())
        .flat_map(|text| text.marks.iter().map(|mark| mark.kind.as_str()))
        .collect();
    let expected_kinds: BTreeSet<&str> = [
        "strong",
        "emph",
        "code",
        "strike",
        "sup",
        "sub",
        "underline",
        "highlight",
        "math",
    ]
    .into();
    assert_eq!(kinds, expected_kinds);

    // Every edge family sits on a paragraph inside an item, a cell and a
    // footnote. A footnote's own content cannot hold another footnote.
    type Edges = (bool, bool, bool, bool);
    fn edges(children: &[CndNode]) -> Edges {
        let mut out = (false, false, false, false);
        for node in all_nodes(children) {
            if let CndNode::Paragraph(p) = node {
                out.0 |= !p.text.refs.is_empty();
                out.1 |= !p.text.cites.is_empty();
                out.2 |= !p.text.footnotes.is_empty();
                out.3 |= !p.text.links.is_empty();
            }
        }
        out
    }
    let mut item = None;
    let mut cell = None;
    for node in all_nodes(&cnd.nodes) {
        match node {
            CndNode::List(list) => item = Some(edges(&list.items[0].children)),
            CndNode::Table(table) => {
                cell = Some(edges(&table.cells.last().unwrap().children));
            }
            _ => {}
        }
    }
    assert_eq!(item, Some((true, true, true, true)), "list item");
    assert_eq!(cell, Some((true, true, true, true)), "table cell");
    let note = cnd.footnotes.iter().map(|n| edges(&n.children)).collect::<Vec<_>>();
    assert!(note.contains(&(true, true, false, true)), "footnote: {note:?}");
}

#[test]
fn horizontal_spacing_is_a_space_and_soft_hyphens_are_no_text() {
    let cnd = cnd_for_example("spacing_and_soft_hyphen.typ");
    assert_eq!(heading_texts(&cnd.nodes), ["Name: Heading"]);
    let values: Vec<&str> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Paragraph(p) => Some(p.text.value.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        values,
        [
            "Name: Value.",
            "Left right.",
            "Kerned LA word and glued.",
            "Trailing",
            "A soft-hyphen and an Example with bold after.",
        ]
    );
    // Marks still index the value.
    let soft = paragraph_text(&cnd, "soft-hyphen");
    assert_eq!(mark_slices(soft, typst_cnd::STRONG), ["bold"]);
}
