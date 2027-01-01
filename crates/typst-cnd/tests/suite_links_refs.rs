mod common;

use common::{
    NodeStats, all_example_files, all_nodes, all_nodes_full, all_texts,
    assert_labels_globally_unique, assert_pool_refs_resolve, assert_refs_resolve,
    block_quotes, cite_pairs, cnd_for_example, codepoint_slice, figure_by_label,
    find_by_label, find_heading, find_lists, find_paragraph, find_terms, first_paragraph,
    footnote_pairs, heading_by_label, incoming_count, label_exists, list_starting_with,
    mark_slices, node_types, outer_lists, paragraph_at, paragraph_text, paragraph_values,
    ref_pairs, span_slices, value, walk_nodes,
};
use typst_cnd::{CndNode, RichText};

/// `(bibliography key, citation form, supplement)` on one node.
type CiteTuple = (String, Option<String>, Option<String>);

/// `(node text, bibliography key, citation form, the marker's text span)`.
type CiteSpanTuple = (String, String, Option<String>, Option<Vec<i64>>);

#[test]
fn structured_cross_references() {
    let cnd = cnd_for_example("structured.typ");
    assert!(label_exists(&cnd.nodes, "tab-params-nominaux"));

    let figure = find_by_label(&cnd.nodes, "tab-params-nominaux").expect("figure");
    let CndNode::Figure(figure) = figure else {
        panic!("expected figure node");
    };
    assert_eq!(value(&figure.caption), Some("Paramètres nominaux de fonctionnement."));
    assert!(figure.numbering.as_ref().is_some_and(|n| n.value.contains('1')));
    let table = figure
        .children
        .iter()
        .find_map(|c| match c {
            CndNode::Table(t) => Some(t),
            _ => None,
        })
        .expect("table child");
    // `table.raw` is gone in 0.5: the table's content is its cells, each
    // one's text a paragraph child.
    assert!(
        table
            .cells
            .iter()
            .any(|cell| !first_paragraph(&cell.children).is_empty()),
        "the table carries its cell text: {:?}",
        table.cells
    );
    assert!(
        incoming_count(&cnd.nodes, figure.base.label.as_deref().expect("label")) > 0,
        "the captioned figure is a cross-reference target"
    );

    assert_refs_resolve(&cnd.nodes);
}

#[test]
fn complex_refs_dense_graph() {
    let cnd = cnd_for_example("complex_refs.typ");
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);

    assert_eq!(stats.tables, 3);
    assert!(label_exists(&cnd.nodes, "tab-signaux"));
    assert!(label_exists(&cnd.nodes, "tab-boucles"));
    assert!(label_exists(&cnd.nodes, "tab-recap"));

    let overview = find_by_label(&cnd.nodes, "ch-overview").expect("overview");
    let CndNode::Heading(overview) = overview else {
        panic!("expected heading");
    };
    // The references are written in the chapter's first paragraph, which
    // holds them with their spans; the heading's own text holds none.
    assert!(overview.text.refs.is_empty(), "{:?}", overview.text.refs);
    let intro = paragraph_at(&overview.children, 0);
    assert_eq!(
        intro
            .text
            .refs
            .iter()
            .map(|r| {
                let span = r.text_span.as_ref().expect("a span");
                (r.label.as_str(), codepoint_slice(&intro.text.value, span))
            })
            .collect::<Vec<_>>(),
        [
            ("sec-detail", "Section\u{a0}11".to_string()),
            ("tab-signaux", "Tableau\u{a0}1".to_string()),
            ("sec-annexe", "Section\u{a0}2".to_string()),
        ]
    );

    let signaux = find_by_label(&cnd.nodes, "tab-signaux").expect("signaux");
    let CndNode::Figure(signaux) = signaux else {
        panic!("expected figure");
    };
    assert!(
        incoming_count(&cnd.nodes, signaux.base.label.as_deref().expect("label")) >= 2
    );

    let regulation = find_by_label(&cnd.nodes, "sec-regulation").expect("regulation");
    let CndNode::Heading(regulation) = regulation else {
        panic!("expected heading");
    };
    let regulation_para = regulation
        .children
        .iter()
        .find_map(|n| match n {
            CndNode::Paragraph(p)
                if p.base.state_metadata.get("domain").and_then(|v| v.as_str())
                    == Some("regulation") =>
            {
                Some(p)
            }
            _ => None,
        })
        .expect("regulation paragraph with metadata");
    assert!(!regulation_para.text.refs.is_empty());

    assert_refs_resolve(&cnd.nodes);
}

#[test]
fn citations_bibliography_pool_and_cite_edges() {
    let cnd = cnd_for_example("citations.typ");

    // Bibliography pool: two cited works with the curated typed subset.
    let smith = cnd
        .bibliography
        .iter()
        .find(|b| b.label == "smith2024")
        .expect("smith2024 bib entry");
    assert_eq!(smith.type_.as_deref(), Some("article"));
    assert_eq!(smith.year, Some(2024));
    assert!(smith.authors.iter().any(|a| a.contains("Smith")));
    assert_eq!(smith.doi.as_deref(), Some("10.1000/jods.2024.12"));
    assert!(
        value(&smith.formatted).is_some_and(|f| !f.is_empty()),
        "formatted reference string present"
    );
    assert!(smith.fields.get("title").is_some(), "fields carries the full source entry");

    assert!(cnd.bibliography.iter().any(|b| b.label == "jones2022"));

    assert_pool_refs_resolve(&cnd);

    // Collect cite edges per paragraph.
    let mut cites: Vec<Vec<CiteTuple>> = Vec::new();
    fn walk(nodes: &[CndNode], out: &mut Vec<Vec<CiteTuple>>) {
        for node in nodes {
            match node {
                CndNode::Paragraph(p) => out.push(
                    p.text
                        .cites
                        .iter()
                        .map(|c| (c.label.clone(), c.form.clone(), c.supplement.clone()))
                        .collect(),
                ),
                CndNode::Heading(h) => walk(&h.children, out),
                _ => {}
            }
        }
    }
    walk(&cnd.nodes, &mut cites);
    let all: Vec<_> = cites.iter().flatten().collect();

    // Supplement, prose form, and suppressed (form: none) citation captured.
    assert!(
        all.iter().any(|(k, f, s)| k == "smith2024"
            && f.as_deref() == Some("normal")
            && s.as_deref() == Some("p. 104")),
        "page-specific supplement captured: {all:?}"
    );
    assert!(
        all.iter()
            .any(|(k, f, _)| k == "jones2022" && f.as_deref() == Some("prose"))
    );
    assert!(
        all.iter()
            .any(|(k, f, _)| k == "jones2022" && f.as_deref() == Some("none"))
    );

    // Text spans (ADR 0013): the rendered citation marker slices out of the
    // node text; a suppressed (form: none) citation has no marker, no span.
    let mut spans: Vec<CiteSpanTuple> = Vec::new();
    fn cite_spans(nodes: &[CndNode], out: &mut Vec<CiteSpanTuple>) {
        for node in nodes {
            match node {
                CndNode::Paragraph(p) => {
                    for cite in &p.text.cites {
                        out.push((
                            p.text.value.clone(),
                            cite.label.clone(),
                            cite.form.clone(),
                            cite.text_span.clone(),
                        ));
                    }
                }
                CndNode::Heading(h) => cite_spans(&h.children, out),
                _ => {}
            }
        }
    }
    cite_spans(&cnd.nodes, &mut spans);
    assert!(
        spans.iter().any(|(text, k, f, sp)| k == "smith2024"
            && f.as_deref() == Some("normal")
            && sp.as_ref().is_some_and(|s| codepoint_slice(text, s) == "[1]")),
        "the normal smith2024 citation's text_span slices to \"[1]\": {spans:?}"
    );
    assert!(
        spans.iter().any(|(_, k, f, sp)| k == "jones2022"
            && f.as_deref() == Some("none")
            && sp.is_none()),
        "a suppressed (form: none) citation has a null text_span"
    );

    // A `@key` citation is a RefElem but must not create a cross-reference
    // edge — citations resolve in the bibliography, not the node tree.
    for text in all_texts(&cnd.nodes) {
        for reference in &text.refs {
            let label = reference.label.as_str();
            assert!(
                label != "smith2024" && label != "jones2022",
                "citation key leaked into refs: {label}"
            );
        }
    }

    assert_refs_resolve(&cnd.nodes);
}

#[test]
fn ref_text_spans_are_codepoint_offsets() {
    let cnd = cnd_for_example("complex_refs.typ");

    // Collect (node text, ref label, span) for every positioned ref.
    let mut spans: Vec<(String, String, Vec<i64>)> = Vec::new();
    fn walk(nodes: &[CndNode], out: &mut Vec<(String, String, Vec<i64>)>) {
        for node in nodes {
            if let CndNode::Paragraph(p) = node {
                for reference in &p.text.refs {
                    if let Some(span) = &reference.text_span {
                        out.push((
                            p.text.value.clone(),
                            reference.label.clone(),
                            span.clone(),
                        ));
                    }
                }
            }
            if let CndNode::Heading(h) = node {
                walk(&h.children, out);
            }
        }
    }
    walk(&cnd.nodes, &mut spans);
    assert!(!spans.is_empty(), "cross-reference markers should carry text spans");

    // Every span slices to the rendered reference text, and the `\u{a0}`
    // inside "Section 11" / "Tableau 1" is the codepoint-vs-byte canary: a
    // byte offset would land mid-character here.
    //
    // The supplement is whatever `translations/fr.txt` gives for `heading`
    // (upstream #8728 changed it from "Chapitre" to "Section"). If this
    // assertion fails on a word, check that file before suspecting the
    // offsets — the invariant under test is the offset arithmetic, not the
    // wording.
    let mut saw_numbered_heading_ref = false;
    for (text, label, span) in &spans {
        let slice = codepoint_slice(text, span);
        assert!(
            slice.contains('\u{a0}'),
            "ref {label} span {span:?} slices to a numbered reference: {slice:?}"
        );
        if label == "sec-detail" && slice == "Section\u{a0}11" {
            saw_numbered_heading_ref = true;
        }
    }
    assert!(
        saw_numbered_heading_ref,
        "expected a ref rendering \"Section\\u{{a0}}11\" (10 code points, 11 bytes): {spans:?}"
    );
    // Rendering a reference adds no mark of its own.
    for text in all_texts(&cnd.nodes) {
        for reference in &text.refs {
            let Some(span) = &reference.text_span else { continue };
            assert!(
                !text.marks.iter().any(|m| m.start < span[1] && m.end > span[0]),
                "a mark covers the reference {span:?} in {:?}",
                text.value
            );
        }
    }

    assert_refs_resolve(&cnd.nodes);
}

/// `#link` capture (ADR 0024): the three-row mapping (URL -> `links`,
/// label/location -> `refs`, position -> dropped), and the null-span rules
/// for a non-textual body and a non-flat (list item) node.
#[test]
fn link_capture_maps_dest_kinds_and_does_not_disturb_ref_spans() {
    let cnd = cnd_for_example("links.typ");

    // Nested case: a link whose body begins with a ref to the very heading
    // it sits under. `LinkElem` capture goes through `open_frame`, keyed on
    // the `LinkElem`'s own `Location` for both open and close (like
    // cite/footnote) — never through the ref/`LinkMarker` pending-position
    // mechanism, so there is no shared state for the two to collide over.
    // This guards against a future change re-routing link capture through
    // that mechanism: it would assert one `links` entry whose span contains
    // the `refs` entry's span, both non-null, exactly as today.
    let nested = find_paragraph(&cnd.nodes, "and more text")
        .expect("the nested link+ref paragraph");
    let CndNode::Paragraph(nested) = nested else { unreachable!() };

    let link = nested
        .text
        .links
        .iter()
        .find(|l| l.href == "https://example.com")
        .unwrap_or_else(|| panic!("expected a links entry in {:?}", nested.text.links));
    let link_span = link
        .text_span
        .as_ref()
        .unwrap_or_else(|| panic!("expected a non-null span for {link:?}"));

    let reference = nested
        .text
        .refs
        .iter()
        .find(|r| r.label == "sec-overview")
        .unwrap_or_else(|| panic!("expected a refs entry in {:?}", nested.text.refs));
    let ref_span = reference
        .text_span
        .as_ref()
        .unwrap_or_else(|| panic!("expected a non-null span for {reference:?}"));

    assert!(
        link_span[0] <= ref_span[0] && ref_span[1] <= link_span[1],
        "the link's span {link_span:?} must contain the ref's span {ref_span:?}"
    );
    let link_slice = codepoint_slice(&nested.text.value, link_span);
    let ref_slice = codepoint_slice(&nested.text.value, ref_span);
    assert!(
        link_slice.contains(&ref_slice),
        "the link's rendered text {link_slice:?} must contain the ref's {ref_slice:?}"
    );
    assert!(
        link_slice.contains("and more text"),
        "the link's span must cover the whole body, got {link_slice:?}"
    );
    // The paragraph's inline code is marked, and leaves both spans whole.
    assert!(!mark_slices(&nested.text, typst_cnd::CODE).is_empty());

    // Row 1: a plain URL link — `links` entry, href verbatim, span slicing
    // to the rendered (auto) body text.
    let plain =
        find_paragraph(&cnd.nodes, "in running text").expect("the plain-url paragraph");
    let CndNode::Paragraph(plain) = plain else { unreachable!() };
    let plain_link = plain
        .text
        .links
        .iter()
        .find(|l| l.href == "https://example.com/docs")
        .unwrap_or_else(|| panic!("expected a links entry in {:?}", plain.text.links));
    let plain_span = plain_link.text_span.as_ref().expect("non-null span");
    assert_eq!(
        codepoint_slice(&plain.text.value, plain_span),
        "https://example.com/docs"
    );

    // Row 2: `#link(<label>)[body]` is a cross-reference with a custom
    // body — a `refs` entry, not a `links` entry.
    let labelled = find_paragraph(&cnd.nodes, "see the overview")
        .expect("the link-to-label paragraph");
    let CndNode::Paragraph(labelled) = labelled else { unreachable!() };
    let labelled_ref = labelled
        .text
        .refs
        .iter()
        .find(|r| r.label == "sec-overview")
        .unwrap_or_else(|| panic!("expected a refs entry in {:?}", labelled.text.refs));
    assert_eq!(
        codepoint_slice(&labelled.text.value, labelled_ref.text_span.as_ref().unwrap()),
        "see the overview"
    );
    assert!(
        labelled.text.links.is_empty(),
        "a link-to-label must not also surface as a links entry: {:?}",
        labelled.text.links
    );

    // Non-textual body (an empty-bodied link): a `links` entry with a null
    // span — the marker opens and closes with no rendered text in between,
    // not a degenerate `[n, n]`.
    let empty_body_paragraph = find_paragraph(&cnd.nodes, "carries no rendered text")
        .expect("the empty-bodied-link paragraph");
    let CndNode::Paragraph(empty_body_paragraph) = empty_body_paragraph else {
        unreachable!()
    };
    let empty_body_link = empty_body_paragraph
        .text
        .links
        .iter()
        .find(|l| l.href == "https://example.com/cover")
        .unwrap_or_else(|| {
            panic!("expected a links entry in {:?}", empty_body_paragraph.text.links)
        });
    assert!(
        empty_body_link.text_span.is_none(),
        "an empty-bodied link renders no text: expected a null span, got {:?}",
        empty_body_link.text_span
    );

    // Row 3: a page/point position has no label and is not durable — no
    // `links` entry, no `refs` entry.
    let position_link_paragraph =
        find_paragraph(&cnd.nodes, "Go to top").expect("the position-link paragraph");
    let CndNode::Paragraph(position_link_paragraph) = position_link_paragraph else {
        unreachable!()
    };
    assert!(
        position_link_paragraph.text.links.is_empty(),
        "a position destination must be dropped, not emitted as a links entry: {:?}",
        position_link_paragraph.text.links
    );
    assert!(
        position_link_paragraph.text.refs.is_empty(),
        "a position destination must be dropped, not emitted as a refs entry: {:?}",
        position_link_paragraph.text.refs
    );

    // A link inside a list item: the item's body is a realized paragraph of
    // its own (CND 0.5), so the edge sits on that paragraph with a span, like
    // any other paragraph's.
    let lists = find_lists(&cnd.nodes);
    let list = lists.first().expect("the bullet list");
    let list_paragraphs: Vec<&RichText> =
        list.items.iter().flat_map(|item| all_texts(&item.children)).collect();
    let (list_text, list_link) = list_paragraphs
        .iter()
        .find_map(|text| {
            text.links
                .iter()
                .find(|l| l.href == "https://example.com/list")
                .map(|link| (text, link))
        })
        .unwrap_or_else(|| panic!("expected a links entry in {list_paragraphs:?}"));
    let span = list_link.text_span.as_ref().expect("a link in an item is spanned");
    assert_eq!(codepoint_slice(&list_text.value, span), "here");

    // A body that splits into two paragraphs is around both: each is linked
    // whole.
    for half in ["First half of a multi-paragraph", "Second half of the same link body"] {
        let Some(CndNode::Paragraph(half)) = find_paragraph(&cnd.nodes, half) else {
            panic!("no paragraph {half:?}");
        };
        let [link] = &half.text.links[..] else {
            panic!("one link: {:?}", half.text.links);
        };
        let span = link.text_span.as_ref().expect("a linked text is spanned");
        assert_eq!(codepoint_slice(&half.text.value, span), *half.text.value);
    }
}

#[test]
fn edges_inside_containers_sit_on_the_inner_paragraph() {
    let cnd = cnd_for_example("containers_lists.typ");

    // The footnote marker ends the third item: its edge is on that item's
    // paragraph, spanning the rendered marker digit.
    let lists = outer_lists(&cnd.nodes);
    let bullets = list_starting_with(&lists, "First item.");
    let third = paragraph_at(&bullets.items[2].children, 0);
    assert_eq!(third.text.footnotes.len(), 1);
    let note = &third.text.footnotes[0];
    let span = note.text_span.as_ref().expect("the footnote edge has a span");
    assert_eq!(codepoint_slice(&third.text.value, span), "1");
    assert_eq!(cnd.footnotes.len(), 1);
    assert_eq!(cnd.footnotes[0].label, note.label);

    // The citation sits on the definition's second paragraph.
    let terms = find_terms(&cnd.nodes);
    let cited = paragraph_at(&terms[0].items[0].children, 1);
    assert_eq!(cited.text.cites.len(), 1);
    let cite = &cited.text.cites[0];
    assert_eq!(cite.label, "smith2024");
    let span = cite.text_span.as_ref().expect("the citation edge has a span");
    assert_eq!(codepoint_slice(&cited.text.value, span), "[1]");

    // Each edge exists once in the whole document: no copy is left on a
    // container.
    let texts = all_texts(&cnd.nodes);
    assert_eq!(texts.iter().map(|text| text.footnotes.len()).sum::<usize>(), 1);
    assert_eq!(texts.iter().map(|text| text.cites.len()).sum::<usize>(), 1);
    assert_pool_refs_resolve(&cnd);
}

#[test]
fn edges_in_an_attribution_sit_on_the_attribution() {
    let cnd = cnd_for_example("containers_quotes_notes.typ");
    let quotes = block_quotes(&cnd.nodes);

    // A citation written in the attribution is an edge of the attribution,
    // read from the paragraph it is laid out in, the dash before it left
    // out: the edge spans the rendered citation. The body keeps its own
    // reference.
    let grace = quotes[1];
    let attribution = grace.attribution.as_ref().expect("an attribution");
    assert_eq!(attribution.value, "Grace, after [1]");
    let cites = cite_pairs(attribution);
    assert_eq!(cites.iter().map(|c| c.0).collect::<Vec<_>>(), ["knuth"]);
    assert_eq!(span_slices(attribution, &cites), ["[1]"]);
    assert!(attribution.refs.is_empty());
    assert_eq!(node_types(&grace.children), ["paragraph"]);
    let CndNode::Paragraph(body) = &grace.children[0] else { unreachable!() };
    assert_eq!(body.text.value, "QB1 body referring to Equation\u{a0}1.");
    assert!(body.text.cites.is_empty(), "the attribution's cite is on the body");
    assert_eq!(
        body.text.refs.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(),
        ["eq-1"]
    );
    assert!(body.text.refs[0].text_span.is_some());

    // A label attribution is a citation of that label, in prose form: its
    // text is the rendered citation, which the edge spans.
    let cited = quotes[2];
    let attribution = cited.attribution.as_ref().expect("an attribution");
    assert_eq!(attribution.value, "D. Knuth [1]");
    let cites = cite_pairs(attribution);
    assert_eq!(cites.iter().map(|c| c.0).collect::<Vec<_>>(), ["knuth"]);
    assert_eq!(span_slices(attribution, &cites), ["D. Knuth [1]"]);
    assert_eq!(paragraph_values(&cited.children), ["QC1 body."]);
    for node in all_nodes(&cited.children) {
        for text in node.texts() {
            assert!(text.cites.is_empty(), "the attribution's cite is on the body");
        }
    }
    assert_pool_refs_resolve(&cnd);
}

#[test]
fn edges_written_in_a_term_sit_on_the_term() {
    let cnd = cnd_for_example("marks.typ");
    let terms = find_terms(&cnd.nodes);
    let marked = &terms[0].items[2];
    // The term reads as the page shows it: the reference's text, then the
    // footnote's marker.
    assert_eq!(marked.term.value, "Marked Figure\u{a0}22");
    let refs = ref_pairs(&marked.term);
    assert_eq!(refs.iter().map(|r| r.0).collect::<Vec<_>>(), ["fig-b"]);
    assert_eq!(span_slices(&marked.term, &refs), ["Figure\u{a0}2"]);
    assert_eq!(span_slices(&marked.term, &footnote_pairs(&marked.term)), ["2"]);

    // Nothing written in the term lands on the definition.
    let definition = paragraph_at(&marked.children, 0);
    assert_eq!(definition.text.value, "The marked definition.");
    assert!(definition.text.refs.is_empty(), "{:?}", definition.text.refs);
    assert!(definition.text.footnotes.is_empty(), "{:?}", definition.text.footnotes);
    assert!(definition.text.cites.is_empty(), "{:?}", definition.text.cites);

    // A citation in a term sits on the term, spanning its rendered text.
    let cnd = cnd_for_example("bib_rich.typ");
    let terms = find_terms(&cnd.nodes);
    let item = &terms[0].items[0];
    let cites = cite_pairs(&item.term);
    assert_eq!(cites.iter().map(|c| c.0).collect::<Vec<_>>(), ["jones2022"]);
    let cited = span_slices(&item.term, &cites);
    assert_eq!(item.term.value, format!("Prior art {}", cited[0]));
    assert!(item.term.refs.is_empty(), "a citation key is no cross-reference");
    let definition = paragraph_at(&item.children, 0);
    assert!(definition.text.cites.is_empty(), "{:?}", definition.text.cites);
    assert_pool_refs_resolve(&cnd);
}

#[test]
fn a_citation_in_a_caption_reads_as_rendered() {
    let cnd = cnd_for_example("bib_rich.typ");
    let caption = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|node| match node {
            CndNode::Figure(figure) => figure.caption.as_ref(),
            _ => None,
        })
        .expect("a caption");
    assert_eq!(caption.value, "Shown in (Knuth, 1992) and later.");
    let cites = cite_pairs(caption);
    assert_eq!(cites.iter().map(|c| c.0).collect::<Vec<_>>(), ["knuth"]);
    assert_eq!(span_slices(caption, &cites), ["(Knuth, 1992)"]);
}

#[test]
fn ref_never_lands_on_an_unlabelled_target() {
    // Over every example: an edge names a label a node carries, and no
    // heading holds an edge, since no example but `math_refs.typ`,
    // `label_texts_realized.typ` and `refs_per_occurrence.typ` writes a
    // reference in a heading's own text (pinned in
    // `refs_written_in_a_heading_or_caption_sit_there`,
    // `a_reference_in_a_heading_reads_as_rendered` and
    // `every_reference_marker_is_an_edge_of_its_own`).
    for path in all_example_files() {
        let name = path.file_name().and_then(|n| n.to_str()).expect("name");
        let refs_in_headings = matches!(
            name,
            "math_refs.typ" | "label_texts_realized.typ" | "refs_per_occurrence.typ"
        );
        let cnd = cnd_for_example(name);
        let nodes = all_nodes_full(&cnd);
        let carries = |label: &str| {
            nodes.iter().any(|node| node.base().label.as_deref() == Some(label))
        };
        for node in &nodes {
            for text in node.texts() {
                for reference in &text.refs {
                    assert!(
                        carries(&reference.label),
                        "{name}: @{} names no node",
                        reference.label
                    );
                }
            }
            if let CndNode::Heading(heading) = node
                && !refs_in_headings
            {
                assert!(
                    heading.text.refs.is_empty(),
                    "{name}: heading {:?} holds {:?}",
                    heading.text.value,
                    heading.text.refs
                );
            }
        }
    }

    // The last paragraph of a section holds no copy of the references
    // written elsewhere in it (here, in a term above it).
    let cnd = cnd_for_example("marks.typ");
    let last = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|node| match node {
            CndNode::Paragraph(p) if p.text.value == "Une phrase en français." => {
                Some(p)
            }
            _ => None,
        })
        .expect("the French paragraph");
    assert!(last.text.refs.is_empty(), "{:?}", last.text.refs);

    // The figure placed in a drawing is no node: a reference to it has no
    // edge, and its label goes to no other node.
    let cnd = cnd_for_example("ref_exact_targets.typ");
    let labels: Vec<_> = all_nodes_full(&cnd)
        .into_iter()
        .filter_map(|node| node.base().label.as_deref())
        .collect();
    assert_eq!(labels, ["fig-plain", "fig-drawing"]);
    let refs = |text: &RichText| -> Vec<(String, String)> {
        text.refs
            .iter()
            .map(|r| {
                let span = r.text_span.as_ref().expect("a ref in a paragraph has a span");
                (r.label.clone(), codepoint_slice(&text.value, span))
            })
            .collect()
    };
    let targets = find_heading(&cnd.nodes, "Targets");
    assert!(targets.text.refs.is_empty(), "{:?}", targets.text.refs);
    let paragraph = paragraph_at(&targets.children, 2);
    assert_eq!(
        refs(&paragraph.text),
        [
            ("fig-plain".to_string(), "Table\u{a0}1".to_string()),
            ("fig-drawing".to_string(), "Figure\u{a0}1".to_string()),
        ]
    );
    let elsewhere = find_heading(&cnd.nodes, "Elsewhere");
    assert!(elsewhere.text.refs.is_empty(), "{:?}", elsewhere.text.refs);
    let paragraph = paragraph_at(&elsewhere.children, 0);
    assert_eq!(
        refs(&paragraph.text),
        [("fig-plain".to_string(), "Table\u{a0}1".to_string())]
    );
}

#[test]
fn refs_written_in_a_heading_or_caption_sit_there() {
    let cnd = cnd_for_example("math_refs.typ");
    let heading = find_heading(&cnd.nodes, "Section naming Section\u{a0}1");
    let refs = ref_pairs(&heading.text);
    assert_eq!(refs.iter().map(|r| r.0).collect::<Vec<_>>(), ["sec-target"]);
    assert_eq!(span_slices(&heading.text, &refs), ["Section\u{a0}1"]);
    let figure = figure_by_label(&cnd, "fig-naming");
    let caption = figure.caption.as_ref().expect("a caption");
    let refs = ref_pairs(caption);
    assert_eq!(refs.iter().map(|r| r.0).collect::<Vec<_>>(), ["fig-math"]);
    assert_eq!(span_slices(caption, &refs).len(), 1);
    // Nothing else refers to `fig-math`.
    let count = all_nodes_full(&cnd)
        .into_iter()
        .flat_map(|node| node.texts())
        .flat_map(|text| &text.refs)
        .filter(|r| r.label == "fig-math")
        .count();
    assert_eq!(count, 1);
}

#[test]
fn an_inline_caption_holds_its_edges_once() {
    // A caption laid out inline sits in its figure's paragraph: that
    // paragraph leaves it out, so each edge is on the caption alone.
    let cnd = cnd_for_example("label_texts_realized.typ");
    let caption = figure_by_label(&cnd, "inline-cap")
        .caption
        .clone()
        .expect("a caption");
    assert!(caption.value.starts_with("Inline noted"), "{:?}", caption.value);
    assert!(caption.value.ends_with(" and Section\u{a0}1"), "{:?}", caption.value);
    let note = footnote_pairs(&caption)[0].0.to_string();
    let texts: Vec<&RichText> = all_nodes_full(&cnd)
        .into_iter()
        .flat_map(|node| node.texts())
        .collect();
    let holding = |f: &dyn Fn(&RichText) -> bool| texts.iter().filter(|t| f(t)).count();
    assert_eq!(holding(&|t| t.footnotes.iter().any(|f| f.label == note)), 1);
    assert_eq!(holding(&|t| t.value.contains("Inline noted")), 1);
    assert_eq!(
        holding(&|t| t.value.contains("Inline noted")
            && t.refs.iter().any(|r| r.label == "intro")),
        1
    );
}

#[test]
fn an_attribution_in_a_boxed_grid_holds_its_edges_once() {
    // The quote's show rule boxes it in a grid: the attribution is found
    // between the quote's tags, the rule's dash left out.
    let cnd = cnd_for_example("label_texts_realized.typ");
    let quote = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|node| match node {
            CndNode::Quote(quote) => Some(quote),
            _ => None,
        })
        .expect("a quote");
    let attribution = quote.attribution.as_ref().expect("an attribution");
    assert_eq!(attribution.value, "Ada about Section\u{a0}1");
    assert_eq!(span_slices(attribution, &ref_pairs(attribution)), ["Section\u{a0}1"]);
    let holders = all_nodes_full(&cnd)
        .into_iter()
        .flat_map(|node| node.texts())
        .filter(|text| text.value.contains("Ada about"))
        .count();
    assert_eq!(holders, 1);
}

#[test]
fn a_replaced_edge_word_under_a_decorating_rule_stays() {
    // A text rule's replacement touching the authored text is kept with it;
    // the decoration around both is left out.
    let cnd = cnd_for_example("label_texts_realized.typ");
    assert_eq!(heading_by_label(&cnd, "limit").text.value, "Lead Corp words");
    assert_eq!(heading_by_label(&cnd, "deco-acme-first").text.value, "Acme Corp first");
    assert_eq!(heading_by_label(&cnd, "deco-acme-last").text.value, "About Acme Corp");
}

/// Each `refs` edge of `text` as `(label, the text its span covers)`, in
/// span order; a span-less edge covers `None`.
fn ref_occurrences(text: &RichText) -> Vec<(String, Option<String>)> {
    let mut refs: Vec<_> = text.refs.iter().collect();
    refs.sort_by_key(|edge| edge.text_span.clone());
    refs.into_iter()
        .map(|edge| {
            let covered =
                edge.text_span.as_ref().map(|span| codepoint_slice(&text.value, span));
            (edge.label.clone(), covered)
        })
        .collect()
}

#[test]
fn every_reference_marker_is_an_edge_of_its_own() {
    let cnd = cnd_for_example("refs_per_occurrence.typ");
    assert_refs_resolve(&cnd.nodes);
    let some =
        |label: &str, covered: &str| (label.to_string(), Some(covered.to_string()));
    let par = paragraph_text(&cnd, "See the target");
    assert_eq!(
        ref_occurrences(par),
        [
            some("a", "the target"),
            some("a", "Section\u{a0}1"),
            some("a", "Section\u{a0}1")
        ]
    );
    let item = paragraph_text(&cnd, "An item");
    assert_eq!(
        ref_occurrences(item),
        [some("a", "label link"), some("a", "Section\u{a0}1")]
    );
    // A heading is read as rendered: each of its two markers is an edge of
    // its own, with the span of its rendered reference.
    let heading = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|node| match node {
            CndNode::Heading(h) if h.text.value.starts_with("Back to") => Some(&h.text),
            _ => None,
        })
        .expect("the second heading");
    assert_eq!(
        ref_occurrences(heading),
        [some("a", "Section\u{a0}1"), some("a", "Section\u{a0}1")]
    );
    assert_eq!(incoming_count(&cnd.nodes, "a"), 3, "three texts reference it");
}

/// A link written around whole blocks is on each text in them.
#[test]
fn a_link_around_blocks_sits_on_their_texts() {
    let cnd = cnd_for_example("links_around_blocks.typ");
    let linked: Vec<(String, String)> = common::all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Paragraph(paragraph) => {
                let text = &paragraph.text;
                let target = match (&text.links[..], &text.refs[..]) {
                    ([link], []) => link.href.to_string(),
                    ([], [_]) => "start".to_string(),
                    _ => panic!("one edge on {:?}", text.value),
                };
                Some((text.value.to_string(), target))
            }
            _ => None,
        })
        .collect();
    let expected = [
        ("A whole block", "https://example.org/block"),
        ("First of two.", "https://example.org/two"),
        ("Second of two.", "https://example.org/two"),
        ("Item one", "https://example.org/list"),
        ("Item two", "https://example.org/list"),
        ("Back to the start", "start"),
        ("Badge", "https://example.org/pill"),
        ("name", "https://example.org/pill"),
    ];
    let expected = expected.map(|(text, to)| (text.to_string(), to.to_string()));
    assert_eq!(linked, expected);
}

#[test]
fn links_lead_to_labels_on_what_is_no_node() {
    let cnd = cnd_for_example("anchors.typ");
    assert_labels_globally_unique(&cnd);
    let of = |label: &str| find_by_label(&cnd.nodes, label);
    let text = |label: &str| match of(label) {
        Some(CndNode::Paragraph(par)) => par.text.value.clone(),
        other => panic!("{label}: {other:?}"),
    };
    assert_eq!(text("group"), "First of the group.");
    assert!(text("words").starts_with("Some named words in a line"));
    assert!(matches!(of("before-list"), Some(CndNode::List(_))));
    assert_eq!(text("end"), "The last words.");
    // A label after a list is its last item's.
    assert_eq!(text("last-item"), "Two.");
    assert_eq!(text("begun"), "Begun.");
    assert_eq!(text("page-end"), "Closing the page.");
    let note = all_nodes_full(&cnd)
        .into_iter()
        .find(|node| node.base().label.as_deref() == Some("in-note"));
    assert!(
        matches!(note, Some(CndNode::Paragraph(par)) if par.text.value == "Note words."),
        "{note:?}"
    );
    let Some(CndNode::Paragraph(word)) = find_paragraph(&cnd.nodes, "A word of") else {
        panic!("no paragraph with the key");
    };
    assert_eq!(ref_pairs(&word.text), [("entry", Some(vec![10, 17]))]);
    assert!(text("entry").starts_with("Key:"));
    // The second label of one node leads there by the first.
    assert!(!label_exists(&cnd.nodes, "words-too"));
    // Nothing names it, or it is decorative, or it is a note, or a show rule
    // leads its references elsewhere.
    for label in ["unused", "ornament", "note", "key"] {
        assert!(!label_exists(&cnd.nodes, label), "{label} is no node's");
    }

    let Some(CndNode::Paragraph(links)) = find_paragraph(&cnd.nodes, "See a group")
    else {
        panic!("no paragraph of links");
    };
    let pairs = ref_pairs(&links.text);
    let targets: Vec<&str> = pairs.iter().map(|(label, _)| *label).collect();
    assert_eq!(targets, ["group", "words", "words", "before-list", "end"]);
    assert_eq!(
        span_slices(&links.text, &pairs),
        ["a group", "words", "more words", "a list", "the end"]
    );
}

#[test]
fn a_label_on_many_elements_is_numbered() {
    let cnd = cnd_for_example("anchors.typ");
    assert_labels_globally_unique(&cnd);
    assert_eq!(
        find_heading(&cnd.nodes, "Told apart").base.label.as_deref(),
        Some("plain")
    );
    assert_eq!(
        find_heading(&cnd.nodes, "By a rule").base.label.as_deref(),
        Some("plain~2")
    );
}
