mod common;

use common::{
    NodeStats, admonitions, all_list_item_texts, all_nodes, all_nodes_full, all_texts,
    assert_cnd_contract, assert_pool_refs_resolve, assert_refs_resolve,
    assert_tag_sequence, cite_pairs, cnd_for_example, codepoint_slice, compile_example,
    example_cnds, example_path, figure_by_label, find_by_label, find_lists,
    find_paragraph, first_paragraph, footnote_pairs, footnote_text, incoming_count,
    item_text, node_type, node_types, occurrences, paragraph_texts_in_order,
    paragraph_values, ref_pairs, span_slices, table_stats, tags_under_heading, value,
    walk_nodes, word_counts,
};
use typst_cnd::{CndNode, cnd_to_json};

#[test]
fn complex_multipage_spans_pages() {
    let cnd = cnd_for_example("complex_multipage.typ");
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);

    assert!(
        stats.pages.len() >= 2,
        "expected content on multiple pages: {:?}",
        stats.pages
    );
    assert!(stats.headings >= 5);
    assert_eq!(stats.tables, 2);

    let f101 = find_by_label(&cnd.nodes, "sec-f101").expect("f101 heading");
    let CndNode::Heading(f101) = f101 else {
        panic!("expected heading");
    };
    let para = f101
        .children
        .iter()
        .find_map(|n| match n {
            CndNode::Paragraph(p) if p.base.state_metadata.contains_key("zone") => {
                Some(p)
            }
            _ => None,
        })
        .expect("paragraph with zone metadata");
    assert_eq!(
        para.base.state_metadata.get("criticality").and_then(|v| v.as_str()),
        Some("high")
    );

    let tables = table_stats(&cnd.nodes);
    assert_eq!(tables.with_caption, 2);
    assert_eq!(tables.with_fig_number, 2);

    assert_refs_resolve(&cnd.nodes);
}

#[test]
fn complex_columns_reading_order_flatten() {
    let cnd = cnd_for_example("complex_columns.typ");
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);
    // Columns stay flattened: only a grid is a `layout`.
    assert_eq!(stats.layouts, 0);

    assert_tag_sequence(
        &cnd.nodes,
        &[
            "INTRO", "L1", "L2", "M1", "M2", "R1", "OUT-L", "IN-L1", "IN-R1", "OUT-R",
            "PC1", "PC2", "PC3", "PC4", "PC5", "PC6", "PC7", "PC8", "POST",
        ],
    );

    assert_eq!(
        tags_under_heading(&cnd.nodes, "sec-three-cols"),
        vec!["L1", "L2", "M1", "M2", "R1"]
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        tags_under_heading(&cnd.nodes, "sec-nested-cols"),
        vec!["OUT-L", "IN-L1", "IN-R1", "OUT-R"]
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        tags_under_heading(&cnd.nodes, "ch-page-cols"),
        (1..=8).map(|i| format!("PC{i}")).collect::<Vec<_>>()
    );

    let three_cols = find_by_label(&cnd.nodes, "sec-three-cols").expect("three cols");
    let CndNode::Heading(three_cols) = three_cols else {
        panic!("expected heading");
    };
    let l1 = three_cols
        .children
        .iter()
        .find_map(|n| match n {
            CndNode::Paragraph(p) if p.text.value.starts_with("[L1]") => Some(p),
            _ => None,
        })
        .expect("L1 paragraph");
    assert_eq!(
        l1.base.state_metadata.get("track").and_then(|v| v.as_str()),
        Some("left")
    );

    let figure = find_by_label(&cnd.nodes, "tab-bus-col").expect("figure");
    let CndNode::Figure(figure) = figure else {
        panic!("expected figure");
    };
    assert!(value(&figure.caption).is_some_and(|c| c.contains("bus")));
    let table = figure
        .children
        .iter()
        .find_map(|c| match c {
            CndNode::Table(t) => Some(t),
            _ => None,
        })
        .expect("table child");
    assert_eq!(table.cells.len(), 6);

    let page_cols = find_by_label(&cnd.nodes, "ch-page-cols").expect("page cols");
    let CndNode::Heading(page_cols) = page_cols else {
        panic!("expected heading");
    };
    assert!(
        page_cols
            .children
            .iter()
            .filter_map(|n| match n {
                CndNode::Paragraph(p) => Some(p.base.location.page),
                _ => None,
            })
            .all(|page| page >= 2),
        "page-column paragraphs should start after the pagebreak"
    );

    let post = find_by_label(&cnd.nodes, "ch-single")
        .and_then(|n| match n {
            CndNode::Heading(h) => h.children.iter().find_map(|c| match c {
                CndNode::Paragraph(p) if p.text.value.starts_with("[POST]") => Some(p),
                _ => None,
            }),
            _ => None,
        })
        .expect("post paragraph");
    assert!(!post.text.refs.is_empty());

    assert_refs_resolve(&cnd.nodes);
}

#[test]
fn complex_hardcore_columns_semantics_and_reading_order() {
    let cnd = cnd_for_example("complex_hardcore.typ");
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);

    assert_eq!(cnd.doc.title, "Hardcore mixed layout + semantics");
    assert!(stats.pages.len() >= 2, "expected multipage layout: {:?}", stats.pages);
    // Its only quote is inline: text of its paragraph (cnd-sdk spec §6.4).
    assert_eq!(stats.quotes, 0);
    assert_eq!(stats.code, 1);
    assert_eq!(stats.math, 1);
    assert_eq!(stats.lists, 1);
    // A table and a grid, which is a `layout` in 0.5.
    assert_eq!(stats.tables, 1);
    assert_eq!(stats.layouts, 1);

    assert_tag_sequence(
        &cnd.nodes,
        &[
            "HC-0", "HC-L1", "HC-R1", "HC-R2", "HC-NL", "HC-IL", "HC-IR", "TAIL-1",
            "TAIL-3",
        ],
    );

    let cols = find_by_label(&cnd.nodes, "sec-cols-blocks").expect("cols section");
    let CndNode::Heading(cols) = cols else {
        panic!("expected heading");
    };
    // The inline quote is a paragraph of the column, once, with the
    // column's state; Typst does not show an inline quote's attribution.
    let quoted: Vec<&typst_cnd::ParagraphNode> = cols
        .children
        .iter()
        .filter_map(|n| match n {
            CndNode::Paragraph(p) if p.text.value.contains("Quote trapped") => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(quoted.len(), 1, "the quote's words are in one paragraph");
    assert_eq!(
        quoted[0].base.state_metadata.get("track").and_then(|v| v.as_str()),
        Some("left")
    );
    assert_eq!(occurrences(&cnd, "Quote trapped"), 1);
    assert!(!cnd_to_json(&cnd).expect("serialize").contains("Source L"));

    let grid_fig = find_by_label(&cnd.nodes, "fig-hc-grid").expect("grid");
    let CndNode::Figure(grid_fig) = grid_fig else {
        panic!("expected grid figure");
    };
    assert!(
        grid_fig.children.iter().any(|c| matches!(c, CndNode::Layout(_))),
        "grid layout child"
    );
    let layout = grid_fig
        .children
        .iter()
        .find_map(|c| match c {
            CndNode::Layout(layout) => Some(layout),
            _ => None,
        })
        .expect("layout");
    assert_eq!(
        layout
            .cells
            .iter()
            .map(|cell| first_paragraph(&cell.children))
            .collect::<Vec<_>>(),
        ["X", "Y", "1", "2"]
    );

    let tail = find_by_label(&cnd.nodes, "sec-tail").expect("tail");
    let CndNode::Heading(tail) = tail else {
        panic!("expected heading");
    };
    let tail_para = tail
        .children
        .iter()
        .find_map(|n| match n {
            CndNode::Paragraph(p) if p.text.value.starts_with("[TAIL-1]") => Some(p),
            _ => None,
        })
        .expect("tail paragraph");
    assert!(
        tail_para.text.value.contains("Équation")
            && tail_para.text.value.contains("Tableau"),
        "tail paragraph should contain resolved reference text"
    );

    let energy = find_by_label(&cnd.nodes, "eq-hc-energy").expect("energy eq");
    let CndNode::Math(energy) = energy else {
        panic!("expected math");
    };
    assert!(
        incoming_count(&cnd.nodes, energy.base.label.as_deref().expect("label")) > 0,
        "equation should be referenced from tail paragraph"
    );

    assert_refs_resolve(&cnd.nodes);
}

#[test]
fn image_figure_carries_path_and_alt() {
    let cnd = cnd_for_example("image_figure.typ");
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);
    assert_eq!(stats.images, 1, "the captioned image is an ImageNode child");

    let figure = find_by_label(&cnd.nodes, "fig-cover").expect("figure");
    let CndNode::Figure(figure) = figure else {
        panic!("expected figure wrapper");
    };
    assert_eq!(figure.kind.as_deref(), Some("image"));
    assert!(value(&figure.caption).is_some_and(|c| c.contains("cover art")));

    let image = figure
        .children
        .iter()
        .find_map(|c| match c {
            CndNode::Image(img) => Some(img),
            _ => None,
        })
        .expect("image child");
    assert!(
        image
            .path
            .as_deref()
            .is_some_and(|p| p.contains("newsletter-cover.png")),
        "image path preserved: {:?}",
        image.path
    );
    assert_eq!(image.alt.as_deref(), Some("Department cover art"));
    assert_eq!(node_types(&figure.children), ["image"]);
    assert!(figure.raw.is_none(), "an image figure is no drawing");
    // The figure owns its label and location; the image its own.
    assert!(image.base.label.is_none());
    let see = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|n| match n {
            CndNode::Paragraph(p) if p.text.value.starts_with("See ") => Some(p),
            _ => None,
        })
        .expect("the referring paragraph");
    assert_eq!(
        see.text.refs.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(),
        ["fig-cover"]
    );

    assert_refs_resolve(&cnd.nodes);
}

#[test]
fn bare_image_emits_a_standalone_image_node() {
    // "A bare image outside any figure is an ImageNode with no wrapper"
    // (the CND model's own words) — not silence. Regression: the emitter
    // used to extract images only inside `#figure`, so a document whose
    // only visual was a bare `#image(...)` indexed with no image node at
    // all, and nothing downstream could ever find or show it.
    let cnd = cnd_for_example("bare_image.typ");
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);
    assert_eq!(stats.images, 1, "the bare image is a standalone ImageNode");
    assert_eq!(stats.figures, 0, "no figure wrapper is invented for it");
    assert_eq!(stats.paragraphs, 2, "the two authored paragraphs survive");

    fn find_image(nodes: &[CndNode]) -> Option<&typst_cnd::ImageNode> {
        nodes.iter().find_map(|n| match n {
            CndNode::Image(img) => Some(img),
            CndNode::Heading(h) => find_image(&h.children),
            _ => None,
        })
    }
    let image = find_image(&cnd.nodes).expect("standalone image node under the heading");
    assert!(
        image
            .path
            .as_deref()
            .is_some_and(|p| p.contains("newsletter-cover.png")),
        "image path preserved: {:?}",
        image.path
    );
    assert_eq!(image.alt.as_deref(), Some("Cover art, bare"));
}

#[test]
fn a_package_image_path_names_its_package() {
    // A path alone is relative to the root it resolved in: `logo.svg` from a
    // package and `logo.svg` from the project are different files. The
    // package image's path names its package, the project image's does not.
    let cnd = cnd_for_example("package_image.typ");
    let paths: Vec<&str> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|n| match n {
            CndNode::Image(i) => i.path.as_deref(),
            _ => None,
        })
        .collect();
    assert_eq!(
        paths,
        ["@local/pkgimg:0.1.0/logo.svg", "newsletter/newsletter-cover.png"]
    );
}

#[test]
fn figure_wrapped_image_is_not_also_emitted_bare() {
    // The bare-image collection must not double-emit an image that a
    // figure already carries as its child.
    let cnd = cnd_for_example("image_figure.typ");
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);
    assert_eq!(stats.images, 1, "exactly the figure's child, no bare twin");
    assert_eq!(stats.figures, 1);
    let CndNode::Figure(figure) = find_by_label(&cnd.nodes, "fig-cover").expect("figure")
    else {
        panic!("expected figure wrapper");
    };
    assert_eq!(node_types(&figure.children), ["image"]);
}

/// Text carried by a layout-only container — a `block`, a grid cell, a
/// `place`, a user function's output — must reach the CND.
///
/// Typst does not build a `ParElem` for a fragment body that is entirely
/// inline, so such text is laid out but never located, and the emit pipeline
/// (which reads `Introspector::query`) cannot see it. `Feature::CndSemantics`
/// forces the paragraph to exist; `emit::ancestry` then keeps the extra
/// paragraphs that creates from duplicating text that is already emitted.
#[test]
fn layout_container_content_is_not_lost() {
    let cnd = cnd_for_example("layout_containers.typ");
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);
    let joined = paragraphs.join("\n");

    for expected in [
        // `block(..)[..]` emitted by a user function, both of whose blocks
        // hold nothing but inline content.
        "KICKER LINE",
        "Title inside a block",
        // A card: the title, then one block per item, inside a grid cell.
        "LEFT CARD",
        "Left item one",
        "Left item two",
        "RIGHT CARD",
        "Right item one",
        "Right item two",
        // A `place`d block.
        "Placed punch line at the bottom.",
    ] {
        assert!(
            paragraphs.iter().any(|p| p.contains(expected)),
            "container content {expected:?} missing from the CND, got {paragraphs:?}"
        );
    }

    // The cards' grid is a `layout`: each card's blocks are its cell's
    // paragraphs, in reading order.
    let layouts: Vec<&typst_cnd::LayoutNode> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Layout(layout) => Some(layout),
            _ => None,
        })
        .collect();
    assert_eq!(layouts.len(), 1);
    assert_eq!(
        layouts[0]
            .cells
            .iter()
            .map(|cell| paragraph_values(&cell.children))
            .collect::<Vec<_>>(),
        [
            ["LEFT CARD", "Left item one", "Left item two"],
            ["RIGHT CARD", "Right item one", "Right item two"],
        ]
    );

    // An inline `box` is part of its enclosing paragraph, which already
    // renders its text — it must not also become a paragraph of its own.
    for chip in ["FIRST CHIP", "SECOND CHIP"] {
        assert_eq!(
            joined.matches(chip).count(),
            1,
            "inline box content {chip:?} was emitted more than once: {paragraphs:?}"
        );
    }

    // The box is dropped because it is written inside this paragraph, not
    // because its text matches — a word the sentence uses in its own right
    // must survive on both sides of the box.
    assert!(
        paragraphs.iter().any(|p| p
            == "A paragraph where idem repeats a word the sentence itself uses: idem."),
        "a box whose text recurs in its own sentence lost content, got {paragraphs:?}"
    );

    // A running footer is page furniture, repeated on every page.
    assert!(
        !joined.contains("RUNNING FOOTER"),
        "page furniture leaked into the document body: {paragraphs:?}"
    );

    // A hard line break carries no text of its own; without a separator the
    // words on either side of it run together.
    assert!(
        paragraphs.iter().any(|p| p.contains("first line second line")),
        "hard line break did not separate the lines, got {paragraphs:?}"
    );
}

#[test]
fn inline_boxes_are_absorbed_and_floats_are_not() {
    let cnd = cnd_for_example("inline_boxes_and_floats.typ");
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);
    let joined = paragraphs.join("\n");

    // The body of an inline `box` is realized into a paragraph of its own,
    // which the paragraph holding the box already renders.
    assert_eq!(
        paragraphs.iter().filter(|p| p.contains("boxed")).count(),
        1,
        "an inline box became a paragraph of its own: {paragraphs:?}"
    );
    // The box is read as the page shows it, its reference rendered, once.
    assert_eq!(
        paragraphs.iter().filter(|p| p.contains("see Section")).count(),
        1,
        "a box holding a cross-reference was dropped or emitted twice: {paragraphs:?}"
    );

    // A float written inside a paragraph is deferred to wherever it fits,
    // and its tags can land inside a *later* paragraph's still-open range.
    // It is not part of that paragraph and must survive.
    assert_eq!(
        paragraphs.iter().filter(|p| p.contains("FLOATED BODY TEXT")).count(),
        1,
        "the float body was dropped or duplicated: {paragraphs:?}"
    );

    // Page furniture. Upstream marks the header, the footer and the
    // background as artifacts but not the foreground; without that the stamp
    // is one paragraph per page.
    assert!(
        !joined.contains("DRAFT STAMP"),
        "the page foreground leaked into the document: {paragraphs:?}"
    );

    // A rendered bibliography entry: its text belongs to the pool, and with
    // `title: none` no generated heading's source range hides it.
    assert!(
        !joined.contains("Context-native pipelines"),
        "a bibliography entry leaked as prose: {paragraphs:?}"
    );
    assert!(
        cnd.bibliography.iter().any(|entry| entry.label == "smith2024"),
        "the bibliography pool lost its entry"
    );

    // Dropping the box's paragraph must not drop the edges only it carries:
    // its realized body is spliced into the enclosing paragraph, each edge
    // spanning the marker the box renders.
    let Some(CndNode::Paragraph(host)) = find_paragraph(&cnd.nodes, "A sentence with")
    else {
        panic!("no host paragraph")
    };
    assert_eq!(
        host.text.value,
        "A sentence with see Section\u{a0}1, with [1], and with boxed1 tail in it."
    );
    assert_eq!(span_slices(&host.text, &ref_pairs(&host.text)), ["Section\u{a0}1"]);
    assert_eq!(span_slices(&host.text, &cite_pairs(&host.text)), ["[1]"]);
    assert_eq!(span_slices(&host.text, &footnote_pairs(&host.text)), ["1"]);
    let edges = paragraph_edges(&cnd.nodes, "A sentence with");
    assert!(
        edges.footnotes.contains(&"1".to_string()),
        "the footnote written inside a box lost its edge: {edges:?}"
    );
    assert!(
        edges.cites.contains(&"smith2024".to_string()),
        "the citation written inside a box lost its edge: {edges:?}"
    );
    assert!(
        edges.refs.contains(&"sec".to_string()),
        "the reference written inside a box lost its edge: {edges:?}"
    );
    assert_eq!(
        edges.refs.len(),
        1,
        "absorbing the box's reference duplicated an edge the host already had: {edges:?}"
    );

    assert_cnd_contract(&cnd);
    assert_pool_refs_resolve(&cnd);
}

#[derive(Debug, Default)]
struct ParagraphEdges {
    refs: Vec<String>,
    cites: Vec<String>,
    footnotes: Vec<String>,
}

/// The out-of-tree edges of the first paragraph whose text contains `needle`.
fn paragraph_edges(nodes: &[CndNode], needle: &str) -> ParagraphEdges {
    let Some(CndNode::Paragraph(p)) = find_paragraph(nodes, needle) else {
        return ParagraphEdges::default();
    };
    ParagraphEdges {
        refs: p.text.refs.iter().map(|r| r.label.clone()).collect(),
        cites: p.text.cites.iter().map(|c| c.label.clone()).collect(),
        footnotes: p.text.footnotes.iter().map(|f| f.label.clone()).collect(),
    }
}

#[test]
fn inline_box_bodies_are_emitted_once_whatever_their_origin() {
    // A box body is realized as a paragraph of its own inside the line of the
    // paragraph that holds it. Whether its spans are detached (a string
    // passed through a styling function) or come from another file, it is
    // part of that paragraph — and a floated body is still content.
    let cnd = cnd_for_example("box_identity.typ");
    let counts = word_counts(&cnd);
    let mut tokens: Vec<String> = Vec::new();
    for letter in 'A'..='J' {
        tokens.push(format!("Q{letter}1"));
        tokens.push(format!("Q{letter}2"));
    }
    tokens.extend(["QK1", "QL1", "QM1"].map(String::from));
    for token in ["RA1", "RA2", "RB1", "RB2", "RC1", "RD1", "RE1", "RE2", "RF1"] {
        tokens.push(token.into());
    }
    for token in ["SA1", "SA2", "SA3", "SA4"] {
        tokens.push(token.into());
    }
    let mut wrong = Vec::new();
    for token in &tokens {
        let count = counts.get(token).copied().unwrap_or(0);
        if count != 1 {
            wrong.push(format!("{token}={count}"));
        }
    }
    assert!(wrong.is_empty(), "each token must appear exactly once: {wrong:?}");
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);
    assert!(
        paragraphs.iter().any(|p| p.contains("SA3 FLOATED BODY")),
        "the floated body must be a paragraph: {paragraphs:?}"
    );
    assert!(
        paragraphs
            .iter()
            .any(|p| p.starts_with("RE1 see") && p.contains("RE2")),
        "the imported box holding a reference stays in its paragraph: {paragraphs:?}"
    );
    // Known limit: a box body written in another file, whose reference
    // resolves to text ("Section 1") that the unrealized paragraph around it
    // does not have, is neither inside that paragraph's source nor found in
    // its text. It is kept as a paragraph of its own: a duplicate, never a
    // loss.
    assert!(
        paragraphs
            .iter()
            .any(|p| p.starts_with("RF1 then") && p.contains("RF2")),
        "the paragraph around a box written in another file keeps it: {paragraphs:?}"
    );
    assert!(
        counts.get("RF2").copied().unwrap_or(0) >= 1,
        "a box written in another file holding a reference is never lost"
    );
    // The paragraphs of a card that a package lays out are its own, and the
    // line that holds nothing but its box is none.
    let of_card: Vec<&String> = paragraphs.iter().filter(|p| p.contains("CD")).collect();
    assert_eq!(of_card, ["CD1 pay the bill", "CD2 high"]);
    // A number whose parts are boxed to align it is read once, whole, also
    // when it has no decimals.
    let start = paragraphs.iter().position(|p| p.starts_with("7155")).unwrap();
    assert_eq!(paragraphs[start..], ["7155.85± 0.02", "7122± 1", "7199"]);
}

#[test]
fn floats_from_another_file_survive_matching_text() {
    // A float whose spans are in another file is not tested by source
    // containment; it must not be taken for a box body because the
    // paragraph it lands in holds the same sentence, or a longer word.
    let cnd = cnd_for_example("box_float_text.typ");
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);
    for float in [
        ["Yes indeed it is so."; 6].join(" "),
        // A float of two paragraphs: the break between them is no glue.
        ["Kept one QA."; 3].join(" "),
        ["Kept two QB."; 2].join(" "),
        // A reference realizes to text the unrealized float does not have.
        ["See Section 1 for QR details in full."; 5].join(" "),
    ] {
        // A reference's supplement is joined by a non-breaking space.
        let count = paragraphs
            .iter()
            .filter(|p| p.split_whitespace().collect::<Vec<_>>().join(" ") == float)
            .count();
        assert_eq!(count, 1, "{float:?} must be one paragraph: {paragraphs:?}");
    }
    let counts = word_counts(&cnd);
    assert_eq!(
        counts.get("Draft").copied().unwrap_or(0),
        1,
        "the floated word must survive beside a longer word: {paragraphs:?}"
    );
}

#[test]
fn floats_defined_earlier_do_not_claim_the_paragraphs_in_between() {
    // A float body built from an earlier `#let`, or a float helper defined in
    // the preamble, spans in the source from the definition to the call. The
    // paragraphs written in between are not that float's, and another float
    // landing in one of them must survive.
    let disclaimer = ["Yes indeed it is so."; 6].join(" ");
    for (name, own) in [
        ("float_scope_let.typ", "Wide note WZ."),
        ("float_scope_helper.typ", "Aside: later note AZ"),
    ] {
        let cnd = cnd_for_example(name);
        let paragraphs = paragraph_texts_in_order(&cnd.nodes);
        for float in [disclaimer.as_str(), own] {
            let count = paragraphs.iter().filter(|p| p.trim() == float).count();
            assert_eq!(
                count, 1,
                "{name}: {float:?} must be one paragraph: {paragraphs:?}"
            );
        }
    }
}

#[test]
fn a_float_quoting_another_file_does_not_claim_its_paragraph() {
    // The second note quotes, word for word, a paragraph written in an
    // included file. That paragraph has a source range of its own, outside
    // the float's, so it is not the float's body: another float landing in it
    // is kept, and so is the quoting float itself.
    let long = std::fs::read_to_string(example_path("_float_holds_chapter.typ"))
        .expect("chapter file");
    let long = long.trim();
    for (name, first) in [
        ("float_holds_by_range.typ", ["Yes indeed it is so."; 6].join(" ")),
        ("float_holds_by_range_quote.typ", ["Zed note here."; 6].join(" ")),
    ] {
        let first = first.as_str();
        let cnd = cnd_for_example(name);
        let paragraphs = paragraph_texts_in_order(&cnd.nodes);
        let count = |text: &str| paragraphs.iter().filter(|p| p.trim() == text).count();
        assert_eq!(
            count(first),
            1,
            "{name}: {first:?} must be one paragraph: {paragraphs:?}"
        );
        assert_eq!(
            count(long),
            2,
            "{name}: the chapter and the note quoting it must both stay: {paragraphs:?}"
        );
    }
}

#[test]
fn a_float_held_only_by_words_is_never_absorbed() {
    // A preamble helper's float reaches, in the source, over the long
    // paragraph, and its body quotes the note word for word (or the long
    // paragraph in full). The note lands in the long paragraph, which is no
    // float's body: the note must survive, whether it has a source range of
    // its own (in an included chapter) or none (a string through `upper`),
    // and even when the long paragraph is content the float also shows.
    let lower = ["Yes indeed it is so."; 6].join(" ");
    let upper = lower.to_uppercase();
    let long = |note: &str| {
        format!(
            "Long paragraph that spans pages: one two three four five six seven \
             eight nine ten. {note} eleven twelve thirteen fourteen fifteen \
             sixteen seventeen eighteen nineteen twenty twentyone twentytwo \
             twentythree twentyfour twentyfive twentysix twentyseven \
             twentyeight twentynine thirty."
        )
    };
    for (name, note, others) in [
        ("float_held_by_text.typ", &lower, vec![(format!("Quoted: {lower}"), 1)]),
        (
            "float_held_by_text_detached.typ",
            &upper,
            vec![(format!("Quoted: {upper}"), 1), (long(&upper), 1)],
        ),
        ("float_held_by_text_whole.typ", &lower, vec![(long(&lower), 2)]),
        ("float_held_by_text_prefix.typ", &lower, vec![(long(&lower), 1)]),
        ("float_held_by_text_reused.typ", &lower, vec![(long(&lower), 2)]),
    ] {
        let cnd = cnd_for_example(name);
        let paragraphs = paragraph_texts_in_order(&cnd.nodes);
        let count = |text: &str| paragraphs.iter().filter(|p| p.trim() == text).count();
        assert_eq!(
            count(note),
            1,
            "{name}: {note:?} must be one paragraph: {paragraphs:?}"
        );
        for (text, expected) in others {
            assert_eq!(
                count(&text),
                expected,
                "{name}: {text:?} must be {expected} paragraph(s): {paragraphs:?}"
            );
        }
    }
}

#[test]
fn figure_bodies_are_not_duplicated() {
    let cnd = cnd_for_example("figure_bodies.typ");
    let nodes = all_nodes(&cnd.nodes);
    let captions: Vec<&str> = nodes
        .iter()
        .filter_map(|n| match n {
            CndNode::Figure(f) => value(&f.caption),
            _ => None,
        })
        .collect();
    assert_eq!(
        captions,
        [
            "FA3 caption one",
            "FB5 caption grid",
            "FC3 caption context grid",
            "FD3 caption block grid",
            "FF3 caption table",
        ]
    );
    // A grid in a figure is a `layout` in 0.5, the former grid-kind table.
    let cells: Vec<&str> = nodes
        .iter()
        .filter_map(|n| match n {
            CndNode::Table(t) => Some(&t.cells),
            CndNode::Layout(l) => Some(&l.cells),
            _ => None,
        })
        .flat_map(|cells| cells.iter().map(|c| first_paragraph(&c.children)))
        .collect();
    for cell in ["FB1 key", "FB4 value", "FD1 key", "FD2 value", "FF1 key", "FF2 value"] {
        assert_eq!(
            cells.iter().filter(|c| **c == cell).count(),
            1,
            "{cell:?} must be one table cell: {cells:?}"
        );
    }
    for cell in ["FC1 key", "FC2 value"] {
        assert_eq!(
            cells.iter().filter(|c| **c == cell).count(),
            1,
            "{cell:?} must be one layout cell: {cells:?}"
        );
    }
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);
    assert_eq!(paragraphs, ["FE1 bare grid key", "FE2 bare grid value"]);
    // The framed body's paragraph and list are the figure's children, in
    // reading order, each once.
    let framed = cnd
        .nodes
        .iter()
        .find_map(|n| match n {
            CndNode::Figure(f) if value(&f.caption) == Some("FA3 caption one") => Some(f),
            _ => None,
        })
        .expect("the framed figure");
    assert_eq!(node_types(&framed.children), ["paragraph", "list"]);
    assert_eq!(paragraph_values(&framed.children), ["FA1 paragraph in figure."]);
    assert_eq!(all_list_item_texts(&cnd), ["FA2 list item in figure"]);
    assert!(framed.raw.is_none());
    // Each grid or table figure holds its grid or table, and nothing else.
    let bodies: Vec<(&str, Vec<&str>)> = cnd
        .nodes
        .iter()
        .filter_map(|n| match n {
            CndNode::Figure(f) => Some((value(&f.caption)?, node_types(&f.children))),
            _ => None,
        })
        .collect();
    assert_eq!(
        bodies,
        [
            ("FA3 caption one", vec!["paragraph", "list"]),
            ("FB5 caption grid", vec!["layout"]),
            ("FC3 caption context grid", vec!["layout"]),
            ("FD3 caption block grid", vec!["layout"]),
            ("FF3 caption table", vec!["table"]),
        ]
    );
    let counts = word_counts(&cnd);
    for token in [
        "FA1", "FA2", "FA3", "FB1", "FB4", "FB5", "FC1", "FC2", "FC3", "FD1", "FE1",
        "FE2", "FF1", "FF3",
    ] {
        assert_eq!(
            counts.get(token).copied(),
            Some(1),
            "{token} must appear exactly once"
        );
    }
}

#[test]
fn a_figure_carries_its_raw_block() {
    let cnd = cnd_for_example("figure_raw.typ");
    let figures: Vec<_> = cnd
        .nodes
        .iter()
        .filter_map(|n| match n {
            CndNode::Figure(f) => Some(f),
            _ => None,
        })
        .collect();
    let carried: Vec<(Option<&str>, Vec<&str>)> = figures
        .iter()
        .map(|f| {
            let code = f
                .children
                .iter()
                .filter_map(|c| match c {
                    CndNode::Code(code) => Some(code.text.as_str()),
                    _ => None,
                })
                .collect();
            (value(&f.caption), code)
        })
        .collect();
    assert_eq!(
        carried,
        [
            (Some("RA2 caption"), vec!["ra1: 1"]),
            (Some("RB2 caption styled"), vec!["rb1: 1"]),
            (Some("RC2 caption styled no context"), vec!["rc1: 1"]),
        ]
    );
    // Each raw block is its figure's only child, and is not also emitted
    // beside it.
    for figure in &figures {
        assert_eq!(node_types(&figure.children), ["code"]);
        assert!(figure.raw.is_none());
    }
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);
    assert_eq!(stats.code, 3, "one code node per raw block");
    assert_eq!(node_types(&cnd.nodes), ["figure", "figure", "figure"]);
}

#[test]
fn a_helper_drawing_is_raw() {
    // A figure around a drawing built by a helper (an image, a grid of
    // shapes and a label, each positioned by `place`) is a drawing (spec
    // §6.7): its caption is kept, it has no children, its `raw` holds the
    // helper's source, and nothing laid out in it escapes beside it.
    let cnd = cnd_for_example("figure_helper_drawing.typ");
    let [CndNode::Figure(figure)] = cnd.nodes.as_slice() else {
        panic!("one figure, alone: {:?}", node_types(&cnd.nodes));
    };
    assert_eq!(value(&figure.caption), Some("HA2 caption"));
    assert!(figure.children.is_empty(), "{:?}", node_types(&figure.children));
    let raw = figure.raw.as_ref().expect("raw");
    assert_eq!(raw.format, "typst");
    // The body is the helper's value: its source is where the helper builds
    // it, in the `#let`.
    for part in
        ["place(", "image(\"newsletter/newsletter-cover.png\"", "HA1 callout label"]
    {
        assert!(raw.value.contains(part), "{part:?} in {:?}", raw.value);
    }
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);
    assert_eq!(stats.images, 0, "no bare image escapes the drawing");
    assert_eq!(stats.nodes, 1);
}

/// The `figure_kinds.typ` figure whose caption is `caption`.
fn figure_with_caption<'a>(
    cnd: &'a typst_cnd::Cnd,
    caption: &str,
) -> &'a typst_cnd::FigureNode {
    all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|n| match n {
            CndNode::Figure(f) if value(&f.caption) == Some(caption) => Some(f),
            _ => None,
        })
        .unwrap_or_else(|| panic!("a figure captioned {caption:?}"))
}

#[test]
fn theorem_figure_holds_its_paragraphs() {
    let cnd = cnd_for_example("figure_kinds.typ");
    let theorem = figure_with_caption(&cnd, "KA1 completeness");
    assert_eq!(theorem.kind.as_deref(), Some("theorem"));
    let numbering = theorem.numbering.as_ref().expect("numbering");
    assert_eq!(numbering.name.as_deref(), Some("Theorem"));
    assert_eq!(numbering.value, "1");
    assert_eq!(node_types(&theorem.children), ["paragraph", "paragraph"]);
    assert_eq!(
        paragraph_values(&theorem.children),
        [
            "Every bounded set of real numbers has a least upper bound.",
            "A second paragraph, beside Figure\u{a0}1.",
        ]
    );
    assert!(theorem.raw.is_none());
    // The body's edges sit on its own texts, spanned, and are not repeated
    // on the caption.
    let CndNode::Paragraph(second) = &theorem.children[1] else { unreachable!() };
    assert_eq!(second.text.refs.len(), 1);
    assert_eq!(second.text.refs[0].label, "fig-pair");
    let span = second.text.refs[0].text_span.as_ref().expect("a span");
    assert_eq!(codepoint_slice(&second.text.value, span), "Figure\u{a0}1");
    let caption = theorem.caption.as_ref().expect("caption");
    assert!(caption.refs.is_empty(), "{:?}", caption.refs);
    // Every node keeps its own location: the label resolves to the figure.
    assert!(matches!(
        find_by_label(&cnd.nodes, "thm-complete"),
        Some(CndNode::Figure(f)) if f.kind.as_deref() == Some("theorem")
    ));
    assert_refs_resolve(&cnd.nodes);
}

#[test]
fn figure_grid_is_a_layout_child() {
    let cnd = cnd_for_example("figure_kinds.typ");
    let pair = figure_with_caption(&cnd, "KB1 two covers");
    assert_eq!(node_types(&pair.children), ["layout"]);
    assert!(pair.raw.is_none());
    let CndNode::Layout(layout) = &pair.children[0] else { unreachable!() };
    let cells: Vec<(i32, i32, Vec<Option<&str>>)> = layout
        .cells
        .iter()
        .map(|cell| {
            let alts = cell
                .children
                .iter()
                .map(|child| match child {
                    CndNode::Image(image) => image.alt.as_deref(),
                    other => panic!("an image per cell, got {}", node_type(other)),
                })
                .collect();
            (cell.row, cell.col, alts)
        })
        .collect();
    assert_eq!(
        cells,
        [(0, 0, vec![Some("Left cover")]), (0, 1, vec![Some("Right cover")])]
    );
}

#[test]
fn subfigures_are_nested_figures() {
    let cnd = cnd_for_example("figure_kinds.typ");
    let outer = figure_with_caption(&cnd, "KC3 two parts");
    assert_eq!(node_types(&outer.children), ["figure", "figure"]);
    let parts: Vec<(Option<&str>, Option<&str>, Vec<&str>)> = outer
        .children
        .iter()
        .map(|child| {
            let CndNode::Figure(part) = child else { unreachable!() };
            (part.base.label.as_deref(), value(&part.caption), node_types(&part.children))
        })
        .collect();
    assert_eq!(
        parts,
        [
            (Some("fig-part-a"), Some("KC1 first part"), vec!["image"]),
            (Some("fig-part-b"), Some("KC2 second part"), vec!["image"]),
        ]
    );
    // Each subfigure is nested once, never also a sibling of its parent.
    let figures: Vec<_> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter(|n| matches!(n, CndNode::Figure(_)))
        .collect();
    assert_eq!(figures.len(), 8);
    let counts = word_counts(&cnd);
    for token in ["KC1", "KC2", "KC3"] {
        assert_eq!(counts.get(token).copied(), Some(1), "{token} once");
    }
}

#[test]
fn drawing_figure_has_raw_and_no_children() {
    let cnd = cnd_for_example("figure_kinds.typ");
    let drawing = figure_with_caption(&cnd, "KD1 a drawing");
    assert!(drawing.children.is_empty(), "{:?}", node_types(&drawing.children));
    let raw = drawing.raw.as_ref().expect("raw");
    assert_eq!(raw.format, "typst");
    assert!(raw.value.contains("rect("), "{:?}", raw.value);
    assert_eq!(raw.value, "rect(width: 2cm, height: 1cm)");
    // Only a drawing carries its source.
    let with_raw: Vec<_> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|n| match n {
            CndNode::Figure(f) if f.raw.is_some() => value(&f.caption),
            _ => None,
        })
        .collect();
    assert_eq!(with_raw, ["KD1 a drawing"]);
}

#[test]
fn inline_images_side_by_side_are_the_figure_children() {
    // Two boxed images on one line realize a paragraph holding only the
    // space between them: the images are nodes of their own, so that
    // paragraph has nothing left and is no child.
    let cnd = cnd_for_example("figure_kinds.typ");
    let pair = figure_with_caption(&cnd, "KF1 inline pair");
    assert_eq!(node_types(&pair.children), ["image", "image"]);
    let alts: Vec<Option<&str>> = pair
        .children
        .iter()
        .map(|child| match child {
            CndNode::Image(image) => image.alt.as_deref(),
            _ => None,
        })
        .collect();
    assert_eq!(alts, [Some("Inline left"), Some("Inline right")]);
    assert!(pair.raw.is_none());
}

#[test]
fn a_floating_figure_keeps_its_body() {
    // A figure with a `placement` floats through a `place` its own show
    // rule writes inside it: the figure is not in its own body, and stays
    // in the list item it is written in.
    let cnd = cnd_for_example("figure_kinds.typ");
    let floating = figure_with_caption(&cnd, "KE3 floating caption");
    assert_eq!(floating.base.label.as_deref(), Some("fig-float"));
    assert_eq!(paragraph_values(&floating.children), ["KE2 floating body."]);
    let lists = find_lists(&cnd.nodes);
    let [list] = lists.as_slice() else { panic!("one list: {}", lists.len()) };
    assert_eq!(node_types(&list.items[0].children), ["paragraph", "figure"]);
    let counts = word_counts(&cnd);
    for token in ["KE1", "KE2", "KE3"] {
        assert_eq!(counts.get(token).copied(), Some(1), "{token} once");
    }
}

/// The paragraph texts anywhere in the tree, in reading order.
fn every_paragraph_text(nodes: &[CndNode]) -> Vec<&str> {
    all_nodes(nodes)
        .into_iter()
        .filter_map(|n| match n {
            CndNode::Paragraph(p) => Some(p.text.value.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_boxed_canvas_with_placed_labels_is_raw() {
    // The labels placed in a box are part of the box's paragraph, yet they
    // are positioned pieces of a drawing: they are not lifted out as text.
    let cnd = cnd_for_example("figure_drawings.typ");
    let canvas = figure_with_caption(&cnd, "DA3 boxed canvas");
    assert!(canvas.children.is_empty(), "{:?}", node_types(&canvas.children));
    let raw = canvas.raw.as_ref().expect("raw");
    for part in ["place(line(", "DA1 node start", "DA2 node end"] {
        assert!(raw.value.contains(part), "{part:?} in {:?}", raw.value);
    }
    let paragraphs = every_paragraph_text(&cnd.nodes);
    assert!(
        paragraphs.iter().all(|p| !p.contains("DA1") && !p.contains("DA2")),
        "{paragraphs:?}"
    );
}

#[test]
fn a_boxed_shape_is_a_drawing_and_empty_paragraphs_are_no_nodes() {
    let cnd = cnd_for_example("figure_drawings.typ");
    let shape = figure_with_caption(&cnd, "DB1 boxed shape");
    assert!(shape.children.is_empty(), "{:?}", node_types(&shape.children));
    assert_eq!(
        shape.raw.as_ref().map(|raw| raw.value.as_str()),
        Some("box(rect(width: 1cm, height: 1cm))")
    );
    // A boxed shape alone in the flow realizes a paragraph with no text: it
    // is no node, and the paragraphs around it are kept.
    let paragraphs = every_paragraph_text(&cnd.nodes);
    assert!(paragraphs.iter().all(|p| !p.trim().is_empty()), "{paragraphs:?}");
    assert_eq!(
        paragraph_texts_in_order(&cnd.nodes),
        ["DC1 before the shape.", "DC2 after the shape."]
    );
}

#[test]
fn a_figure_placed_by_a_show_rule_is_no_drawing() {
    // `show figure: it => place(center, it)` lays the figure out in a
    // `place` that is not written in its body: it keeps its children.
    let cnd = cnd_for_example("figure_drawings.typ");
    let framed = figure_with_caption(&cnd, "DD2 framed");
    assert_eq!(framed.kind.as_deref(), Some("framed"));
    assert_eq!(paragraph_values(&framed.children), ["DD1 placed by a rule."]);
    assert!(framed.raw.is_none());
}

/// Content wrapped in `pdf.artifact` is decorative and never reaches the CND
/// (cnd-sdk spec §2, "Decorative content"): no node of any kind, no `refs`
/// edge to a label inside it, no footnote pool entry or edge for a footnote
/// written inside it — not even through a kept re-reference — and no
/// footnote or citation edge from a marker written inside it.
#[test]
fn decorative_content_is_never_emitted() {
    let cnd = cnd_for_example("decorative_content.typ");
    assert_pool_refs_resolve(&cnd);

    let json = serde_json::to_string(&cnd).unwrap();
    assert!(
        !json.to_lowercase().contains("ornament"),
        "decorative content reached the CND: {json}"
    );

    let paragraphs = paragraph_texts_in_order(&cnd.nodes);
    for expected in ["Kept paragraph.", "Inline word kept."] {
        assert!(
            paragraphs.iter().any(|p| p == expected),
            "kept paragraph {expected:?} missing: {paragraphs:?}"
        );
    }
    assert!(
        paragraphs.iter().any(|p| p.starts_with("Kept text refers to")),
        "the paragraph referring to decorative labels is kept: {paragraphs:?}"
    );

    let notes: Vec<String> = cnd.footnotes.iter().map(footnote_text).collect();
    assert_eq!(notes, ["Kept note."], "only the kept footnote is pooled");
    assert_eq!(
        cnd.footnotes[0].label, "3",
        "a kept footnote keeps the ordinal the page shows"
    );
    let mut edges = Vec::new();
    collect_footnote_labels(&cnd.nodes, &mut edges);
    assert_eq!(
        edges,
        ["3"],
        "one footnote edge, from the kept marker; none from decorative markers"
    );

    // `refs` labels and `links` hrefs are part of the JSON checked above, so
    // a decorative `@kept-fig` or `#link(..)` would surface as an edge to
    // "kept-fig" here: the only node pointing at the kept figure is none.
    assert_eq!(
        incoming_count(&cnd.nodes, "kept-fig"),
        0,
        "a reference or link written in decorative content adds no edge"
    );
    assert!(
        paragraphs.iter().any(|p| p == "Kept reused words."),
        "content reused in a decorative float stays where it is kept: {paragraphs:?}"
    );
    assert!(
        paragraphs.iter().any(|p| p == "Kept after the decorative block."),
        "the paragraph after a decorative block is kept: {paragraphs:?}"
    );

    let cites = cites_of_paragraph(&cnd.nodes, "Kept cites")
        .expect("the citing paragraph is kept");
    assert_eq!(cites, ["smith2024"], "a decorative citation adds no edge");
}

fn cites_of_paragraph(nodes: &[CndNode], prefix: &str) -> Option<Vec<String>> {
    all_nodes(nodes).into_iter().find_map(|node| match node {
        CndNode::Paragraph(p) if p.text.value.starts_with(prefix) => {
            Some(p.text.cites.iter().map(|c| c.label.clone()).collect())
        }
        _ => None,
    })
}

fn collect_footnote_labels(nodes: &[CndNode], out: &mut Vec<String>) {
    for text in all_texts(nodes) {
        out.extend(text.footnotes.iter().map(|r| r.label.clone()));
    }
}

/// A decorative float whose `place` comes from a helper must not take kept
/// text with it, nor leak: its source range spans the paragraphs written
/// between the helper and the call, and content reused from a `#let` shares
/// its spans. A float nested in a decorative one is decorative too, and so is
/// a heading a show rule wraps in an artifact.
#[test]
fn decorative_float_helpers_never_drop_kept_text() {
    let cnd = cnd_for_example("decorative_float_helpers.typ");
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);
    for expected in [
        "Kept alpha paragraph.",
        "Kept beta paragraph.",
        "Kept gamma paragraph.",
        "Kept aside words.",
        "Kept delta between.",
        "Kept end.",
    ] {
        assert!(
            paragraphs.iter().any(|p| p == expected),
            "kept paragraph {expected:?} lost: {paragraphs:?}"
        );
    }
    let json = serde_json::to_string(&cnd).unwrap();
    for kept in ["Kept list item", "Kept reused item", "Kept reused cell"] {
        assert!(json.contains(kept), "kept content {kept:?} lost: {json}");
    }
    assert_eq!(
        json.matches("Kept reused item").count(),
        1,
        "the decorative float's copy of a `#let` is dropped, the kept one stays"
    );
    assert_eq!(
        json.matches("Shared item").count(),
        1,
        "a `#let` in a kept float and in a decorative block appears once"
    );
    assert!(!json.contains("Ornament"), "decorative content leaked: {json}");
}

/// A kept float drawn while a multi-page artifact is still open in the
/// frames stays kept, and content written inside a decorative float but
/// shown in the flow through `metadata` or `state` is kept where it shows.
#[test]
fn decorative_multipage_keeps_flow_and_kept_floats() {
    let cnd = cnd_for_example("decorative_multipage.typ");
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);
    for expected in [
        "Kept intro.",
        "Kept via metadata query.",
        "Kept via state.",
        "Kept float paragraph written after.",
        "Kept end.",
    ] {
        assert!(
            paragraphs.iter().any(|p| p == expected),
            "kept paragraph {expected:?} lost: {paragraphs:?}"
        );
    }
    let json = serde_json::to_string(&cnd).unwrap();
    for kept in ["Kept context float item", "Kept context cell"] {
        assert!(json.contains(kept), "kept float content {kept:?} lost: {json}");
    }
    assert!(!json.contains("Ornament"), "decorative content leaked: {json}");
}

#[test]
fn the_paged_layout_is_kept_for_export() {
    // The CND is read from a paged layout; the document keeps it, so a PDF
    // or a page image can be exported without laying it out again.
    assert!(!compile_example("minimal.typ").paged().pages().is_empty());
    assert!(compile_example("complex_multipage.typ").paged().pages().len() > 1);
}

#[test]
fn every_node_has_a_page() {
    for (name, cnd) in example_cnds() {
        for node in all_nodes_full(cnd) {
            assert!(
                node.base().location.page >= 1,
                "{name}: node {} has no page: {node:?}",
                node.id()
            );
        }
    }
}

/// The table of a figure, by the figure's label.
fn figure_table<'a>(nodes: &'a [CndNode], label: &str) -> &'a typst_cnd::TableNode {
    let Some(CndNode::Figure(figure)) = find_by_label(nodes, label) else {
        panic!("no figure {label}");
    };
    figure
        .children
        .iter()
        .find_map(|child| match child {
            CndNode::Table(table) => Some(table),
            _ => None,
        })
        .unwrap_or_else(|| panic!("figure {label} holds no table"))
}

/// Ported from the unit test of the removed source-text caption parser: a
/// table figure's caption is the element's own, exactly.
#[test]
fn parse_caption_from_figure_block() {
    let cnd = cnd_for_example("structured.typ");
    let Some(CndNode::Figure(figure)) = find_by_label(&cnd.nodes, "tab-params-nominaux")
    else {
        panic!("expected the table figure");
    };
    assert_eq!(value(&figure.caption), Some("Paramètres nominaux de fonctionnement."));
    assert!(!figure_table(&cnd.nodes, "tab-params-nominaux").cells.is_empty());
}

#[test]
fn figure_alt_is_description() {
    let cnd = cnd_for_example("figure_description.typ");
    let shares = figure_by_label(&cnd, "fig-shares");
    let description = shares.description.as_ref().expect("a description");
    assert_eq!(description.value, "Bars: A 38 %, B 27 %");
    assert!(description.marks.is_empty() && description.refs.is_empty());
    assert_eq!(value(&shares.caption), Some("Shares"));
    // The image's own alt stays the image's: it is not the figure's.
    let plain = figure_by_label(&cnd, "fig-plain");
    assert!(plain.description.is_none(), "{:?}", plain.description);
    let CndNode::Image(image) = &plain.children[0] else { panic!("an image") };
    assert_eq!(image.alt.as_deref(), Some("Cover art"));
    // A blank `alt` describes nothing.
    let blank = figure_by_label(&cnd, "fig-blank");
    assert!(blank.description.is_none(), "{:?}", blank.description);
}

/// The page on which `needle` is drawn, read off the laid-out frames.
fn drawn_page(doc: &typst_cnd::CndDocument, needle: &str) -> Option<i32> {
    fn text_of(frame: &typst::layout::Frame, text: &mut String) {
        for (_, item) in frame.items() {
            match item {
                typst::layout::FrameItem::Group(group) => text_of(&group.frame, text),
                typst::layout::FrameItem::Text(item) => text.push_str(&item.text),
                _ => {}
            }
        }
    }
    doc.paged()
        .pages()
        .iter()
        .position(|page| {
            let mut text = String::new();
            text_of(&page.frame, &mut text);
            text.contains(needle)
        })
        .map(|index| index as i32 + 1)
}

#[test]
fn a_float_is_on_the_page_it_is_drawn_on() {
    // A floating figure is drawn at the top or bottom of a page, which may
    // be a later one than the page it is written on: the figure and all it
    // holds begin where they are drawn. The flow around it keeps its pages.
    let doc = compile_example("float_pages.typ");
    let cnd = cnd_for_example("float_pages.typ");
    for (label, caption, page) in [
        ("fig-top", "Top float caption.", 2),
        ("fig-bottom", "Bottom float caption.", 4),
        ("fig-stays", "Staying float caption.", 5),
        ("fig-wide", "Wide float caption.", 7),
    ] {
        assert_eq!(drawn_page(&doc, caption), Some(page), "{label} drawn on page {page}");
        let figure = find_by_label(&cnd.nodes, label).expect(label);
        let pages: Vec<(&str, i32)> = all_nodes(std::slice::from_ref(figure))
            .into_iter()
            .map(|node| (node_type(node), node.base().location.page))
            .collect();
        assert!(pages.len() > 1, "{label} holds its body: {pages:?}");
        assert!(
            pages.iter().all(|(_, p)| *p == page),
            "{label} and all it holds begin on page {page}: {pages:?}"
        );
    }
    for (flow, page) in [
        ("Flow before the top float.", 1),
        ("Flow after the top float.", 1),
        ("Flow before the bottom float.", 3),
        ("Flow after the bottom float.", 3),
        ("Flow before the staying float.", 5),
        ("Flow after the staying float.", 5),
        ("Flow before the wide float.", 6),
        ("Flow after the wide float.", 6),
    ] {
        let node = find_paragraph(&cnd.nodes, flow).expect(flow);
        assert_eq!(node.base().location.page, page, "{flow:?} keeps its page");
    }
}

#[test]
fn a_float_drawn_before_its_place_is_on_the_page_it_is_drawn_on() {
    // In two columns, a wide float written as the column fills: its tags
    // fall at the top of the next page, its body at the bottom of the page
    // before. The figure and all it holds begin where they are drawn.
    let doc = compile_example("float_pages_earlier.typ");
    let cnd = cnd_for_example("float_pages_earlier.typ");
    for (label, text, page) in [
        ("fig-note", "A floating note paragraph.", 1),
        ("fig-early", "Wide figure text body.", 1),
    ] {
        assert_eq!(drawn_page(&doc, text), Some(page), "{label} drawn on page {page}");
        let figure = find_by_label(&cnd.nodes, label).expect(label);
        let pages: Vec<(&str, i32)> = all_nodes(std::slice::from_ref(figure))
            .into_iter()
            .map(|node| (node_type(node), node.base().location.page))
            .collect();
        assert!(pages.len() > 1, "{label} holds its body: {pages:?}");
        assert!(
            pages.iter().all(|(_, p)| *p == page),
            "{label} and all it holds begin on page {page}: {pages:?}"
        );
    }
    // The flow after the float keeps its own page.
    assert_eq!(drawn_page(&doc, "Closing"), Some(2));
    let closing = cnd
        .nodes
        .iter()
        .find(|node| matches!(node, CndNode::Heading(h) if h.text.value == "Closing"));
    assert_eq!(closing.map(|node| node.base().location.page), Some(2));
}

#[test]
fn what_a_context_returns_in_an_inline_box_is_kept_once() {
    // `box(context ..)` and `box(layout(..))` lay their body out late: the
    // paragraph around them has no text for it when it is collected.
    let cnd = cnd_for_example("boxed_context.typ");
    for n in 1..=11 {
        let needle = format!("BC{n} ");
        assert_eq!(occurrences(&cnd, &needle), 1, "{needle:?} is kept once");
    }
    let texts = paragraph_values(&cnd.nodes);
    assert!(texts.contains(&"BC1 before in the line after."), "{texts:?}");
    assert!(texts.contains(&"Then BC2 from a helper here."), "{texts:?}");
    // The box is all its paragraph holds: its two paragraphs are two.
    assert!(texts.contains(&"BC4 one.") && texts.contains(&"BC5 two."), "{texts:?}");
    assert_eq!(admonitions(&cnd.nodes).len(), 1);
    let items: Vec<&str> = find_lists(&cnd.nodes)
        .into_iter()
        .flat_map(|list| list.items.iter().map(item_text))
        .collect();
    assert!(items.contains(&"BC7 item") && items.contains(&"BC8 item"), "{items:?}");
}
