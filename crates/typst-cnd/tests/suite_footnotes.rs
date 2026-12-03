mod common;

use common::{
    all_list_item_texts, all_nodes, all_nodes_full, all_texts, assert_cnd_contract,
    assert_labels_globally_unique, assert_pool_refs_resolve, assert_refs_resolve,
    cnd_for_example, codepoint_slice, figure_by_label, find_by_label, find_heading,
    find_lists, find_terms, first_paragraph, footnote_pairs, footnote_text,
    footnote_with, heading_by_label, item_text, label_exists, list_starting_with,
    node_types, occurrences, paragraph_at, paragraph_text, paragraph_texts_in_order,
    paragraph_values, ref_pairs, span_slices, word_counts,
};
use typst_cnd::{CndNode, cnd_to_json};

#[test]
fn footnotes_pool_and_edges() {
    let cnd = cnd_for_example("footnotes.typ");

    // Three declaration footnotes become pool entries; the labelled note is
    // referenced twice (its declaration plus a `#footnote(<label>)` marker).
    let labels: Vec<&str> = cnd.footnotes.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(labels, vec!["1", "2", "3"]);
    // Each note holds its paragraph, without the number its entry starts
    // with.
    let contents: Vec<Vec<&str>> =
        cnd.footnotes.iter().map(|f| paragraph_values(&f.children)).collect();
    assert_eq!(
        contents,
        [
            ["First noted in the 2023 audit of the ingestion path."],
            ["See the follow-up report for details."],
            ["The canonical definition lives in the glossary."],
        ]
    );
    assert!(
        cnd.footnotes.iter().any(|f| footnote_text(f).contains("2023 audit")),
        "footnote body text is captured in the pool"
    );

    assert_pool_refs_resolve(&cnd);

    // Collect footnote edges per paragraph in reading order.
    let mut edges: Vec<Vec<String>> = Vec::new();
    fn walk(nodes: &[CndNode], out: &mut Vec<Vec<String>>) {
        for node in nodes {
            match node {
                CndNode::Paragraph(p) => {
                    out.push(p.text.footnotes.iter().map(|r| r.label.clone()).collect());
                }
                CndNode::Heading(h) => walk(&h.children, out),
                _ => {}
            }
        }
    }
    walk(&cnd.nodes, &mut edges);
    // The middle paragraph carries two markers (note 2 and the re-reference
    // to note 3); the last paragraph declares note 3.
    assert!(
        edges.iter().any(|e| e.len() == 2
            && e.contains(&"2".to_string())
            && e.contains(&"3".to_string())),
        "a paragraph should carry both note 2 and the re-referenced note 3: {edges:?}"
    );
    assert!(edges.iter().any(|e| e == &vec!["1".to_string()]));

    // Text spans (ADR 0013): a footnote marker renders its ordinal digit
    // into the node text, so its span is 1 code point wide over that digit.
    fn footnote_spans(
        nodes: &[CndNode],
        out: &mut Vec<(String, String, Option<Vec<i64>>)>,
    ) {
        for node in nodes {
            match node {
                CndNode::Paragraph(p) => {
                    for reference in &p.text.footnotes {
                        out.push((
                            p.text.value.clone(),
                            reference.label.clone(),
                            reference.text_span.clone(),
                        ));
                    }
                }
                CndNode::Heading(h) => footnote_spans(&h.children, out),
                _ => {}
            }
        }
    }
    let mut spans = Vec::new();
    footnote_spans(&cnd.nodes, &mut spans);
    for (text, label, span) in &spans {
        let span = span.as_ref().expect("footnote in a paragraph carries a text span");
        assert_eq!(span[1] - span[0], 1, "footnote marker span is 1 code point wide");
        assert_eq!(
            &codepoint_slice(text, span),
            label,
            "the footnote span covers its rendered ordinal digit"
        );
    }
    // The re-referenced note 3 appears with a span in two distinct nodes.
    assert!(
        spans.iter().filter(|(_, label, _)| label == "3").count() >= 2,
        "note 3 is positioned in both the declaring and re-referencing paragraphs"
    );

    assert_refs_resolve(&cnd.nodes);
}

#[test]
fn lists_in_footnotes_live_in_the_footnote_pool_only() {
    for (name, tokens) in [
        ("list_in_footnote_item.typ", &["FL1", "FL2"][..]),
        ("list_in_footnote_par.typ", &["FL3"][..]),
    ] {
        let cnd = cnd_for_example(name);
        // The note's paragraph and list are its children, and each list
        // item holds its own paragraph.
        assert_eq!(cnd.footnotes.len(), 1, "{name}");
        let note = &cnd.footnotes[0];
        assert_eq!(node_types(&note.children), ["paragraph", "list"], "{name}");
        let CndNode::List(list) = &note.children[1] else { unreachable!() };
        let items: Vec<&str> = list.items.iter().map(item_text).collect();
        assert_eq!(items.len(), tokens.len(), "{name}: {items:?}");
        for (item, token) in items.iter().zip(tokens) {
            assert!(item.starts_with(token), "{name}: {item:?}");
        }
        let texts = all_list_item_texts(&cnd);
        let counts = word_counts(&cnd);
        for token in tokens {
            assert!(
                !texts.iter().any(|text| text.contains(token)),
                "{name}: {token} must not be in a body list node: {texts:?}"
            );
            assert!(
                cnd.footnotes.iter().any(|note| footnote_text(note).contains(token)),
                "{name}: {token} must be in the footnote pool"
            );
            assert_eq!(counts.get(*token).copied(), Some(1), "{name}: {token} once");
        }
    }
}

#[test]
fn decorative_footnote_entry_is_not_emitted() {
    let cnd = cnd_for_example("containers_quotes_notes.typ");
    for node in all_nodes_full(&cnd) {
        for text in node.texts() {
            assert!(!text.value.contains("DN1"), "decorative note emitted: {text:?}");
        }
    }
    let json = cnd_to_json(&cnd).expect("serialize");
    assert!(!json.contains("DN1"), "decorative note reached the CND");
    // The kept note keeps the number the page shows, and its edge.
    let kept = footnote_with(&cnd, "NK1");
    assert_eq!(kept.label, "4");
    let carrier = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|node| match node {
            CndNode::Paragraph(p) if p.text.value.starts_with("Decorative") => Some(p),
            _ => None,
        })
        .expect("the paragraph beside the decorative note");
    assert_eq!(
        carrier
            .text
            .footnotes
            .iter()
            .map(|f| f.label.as_str())
            .collect::<Vec<_>>(),
        ["4"]
    );
    assert_pool_refs_resolve(&cnd);
}

#[test]
fn footnote_children_are_nodes() {
    let cnd = cnd_for_example("containers_quotes_notes.typ");
    let note = footnote_with(&cnd, "NA1");
    assert_eq!(node_types(&note.children), ["paragraph", "paragraph", "list"]);
    let values = paragraph_values(&note.children);
    assert!(!values[0].starts_with(&note.label), "the number leaked: {values:?}");
    assert_eq!(values[0], "NA1 first note paragraph.");
    let CndNode::List(list) = &note.children[2] else { unreachable!() };
    assert_eq!(
        list.items.iter().map(item_text).collect::<Vec<_>>(),
        ["NA3 note item", "NA4 note item"]
    );
    // Every note starts with its own text, never with its number.
    for note in &cnd.footnotes {
        let first = first_paragraph(&note.children);
        assert!(
            !first.starts_with(char::is_numeric),
            "note {} starts with its number: {first:?}",
            note.label
        );
    }
    // No word of a note is in the body.
    for token in ["NA1", "NA2", "NA3", "NA4", "QN1", "NK1", "NP1"] {
        assert_eq!(occurrences(&cnd, token), 1, "{token} is kept once");
        assert!(
            all_nodes(&cnd.nodes)
                .into_iter()
                .flat_map(|node| node.texts())
                .all(|text| !text.value.contains(token)),
            "{token} leaked into the body"
        );
    }
    assert_cnd_contract(&cnd);
}

#[test]
fn footnote_content_carries_print_page() {
    let cnd = cnd_for_example("containers_quotes_notes.typ");
    let note = footnote_with(&cnd, "NP1");
    assert!(!note.children.is_empty());
    for node in all_nodes(&note.children) {
        assert_eq!(node.base().location.page, 2, "{node:?}");
    }
    for node in all_nodes(&footnote_with(&cnd, "NA1").children) {
        assert_eq!(node.base().location.page, 1, "{node:?}");
    }
}

#[test]
fn ref_inside_footnote_resolves() {
    let cnd = cnd_for_example("containers_quotes_notes.typ");
    let note = footnote_with(&cnd, "NA2");
    let paragraph = note
        .children
        .iter()
        .find_map(|node| match node {
            CndNode::Paragraph(p) if p.text.value.starts_with("NA2") => Some(p),
            _ => None,
        })
        .expect("the second note paragraph");
    let refs: Vec<&str> = paragraph.text.refs.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(refs, ["eq-1"]);
    let span = paragraph.text.refs[0].text_span.as_ref().expect("a span");
    assert_eq!(codepoint_slice(&paragraph.text.value, span), "Equation\u{a0}1");
    assert_pool_refs_resolve(&cnd);
}

#[test]
fn a_broken_footnote_keeps_its_rest() {
    // The rest of a note too long for its page is printed on the next page
    // with no entry around it, while a list of the flow is open across the
    // same break. It is the note's content, never the body's, and it
    // carries the page it is printed on.
    let cnd = cnd_for_example("footnote_across_pages.typ");
    assert_eq!(cnd.footnotes.len(), 1);
    let note = &cnd.footnotes[0];
    assert_eq!(
        node_types(&note.children),
        ["paragraph", "paragraph", "paragraph", "paragraph", "list", "paragraph"]
    );
    let CndNode::List(list) = &note.children[4] else { unreachable!() };
    assert_eq!(
        list.items.iter().map(item_text).collect::<Vec<_>>(),
        ["SN5 note item one", "SN6 note item two"]
    );
    let pages: Vec<i32> =
        note.children.iter().map(|node| node.base().location.page).collect();
    assert_eq!(pages.first(), Some(&1));
    assert_eq!(pages.last(), Some(&2), "the rest is printed on page 2: {pages:?}");
    for token in ["SN1", "SN2", "SN3", "SN4", "SN5", "SN6", "SN7"] {
        assert_eq!(occurrences(&cnd, token), 1, "{token} once");
    }
    for text in all_texts(&cnd.nodes) {
        assert!(!text.value.contains("SN"), "the note leaked into the body: {text:?}");
    }
    // The flow list keeps its nine items, each its own paragraph.
    let flow = list_starting_with(&find_lists(&cnd.nodes), "LA1");
    assert_eq!(flow.items.len(), 9);
    for item in &flow.items {
        assert_eq!(node_types(&item.children), ["paragraph"]);
    }
    assert_eq!(
        paragraph_texts_in_order(&cnd.nodes),
        [
            "BA1 body line one.",
            "BA2 body line two carries a long note.1",
            "BA3 after the list."
        ]
    );
}

#[test]
fn a_list_broken_with_its_footnote_stays_the_notes() {
    // The note's list itself breaks: its second item is printed on the next
    // page while a flow list is open across the same break. It stays the
    // second item of the note's list, and the flow list keeps its own nine
    // items, each with its own text.
    let cnd = cnd_for_example("footnote_list_across_pages.typ");
    assert_eq!(cnd.footnotes.len(), 1);
    let note = &cnd.footnotes[0];
    assert_eq!(
        node_types(&note.children),
        ["paragraph", "paragraph", "paragraph", "paragraph", "list", "paragraph"]
    );
    let CndNode::List(list) = &note.children[4] else { unreachable!() };
    assert_eq!(
        list.items.iter().map(item_text).collect::<Vec<_>>(),
        ["SN5 note item one", "SN6 note item two"]
    );
    let pages: Vec<i32> = list
        .items
        .iter()
        .map(|item| item.children[0].base().location.page)
        .collect();
    assert_eq!(pages, [1, 2], "the second item is printed on the next page");
    let flow = list_starting_with(&find_lists(&cnd.nodes), "LA1");
    let expected: Vec<String> =
        ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine"]
            .iter()
            .enumerate()
            .map(|(i, word)| format!("LA{} flow item {word}", i + 1))
            .collect();
    assert_eq!(flow.items.iter().map(item_text).collect::<Vec<_>>(), expected);
    for token in ["SN5", "SN6", "SN7", "LA9"] {
        assert_eq!(occurrences(&cnd, token), 1, "{token} once");
    }
}

#[test]
fn a_footnote_of_reused_content_takes_nothing_from_the_flow() {
    let cnd = cnd_for_example("footnote_reused_content.typ");
    // The flow keeps everything written between a `#let` and the note that
    // uses it, and its own copy of content a note shows too.
    let section = &find_heading(&cnd.nodes, "Section").children;
    assert_eq!(
        node_types(section),
        [
            "paragraph",
            "list",
            "paragraph",
            "paragraph",
            "paragraph",
            "paragraph",
            "list",
            "paragraph",
        ]
    );
    assert_eq!(
        paragraph_values(section),
        [
            "RA1 first flow paragraph.",
            "RA2 second flow paragraph.1",
            "RA3 introduces a note.2",
            "RS2 shared sentence used twice.",
            "RA4 introduces a list note.3",
            "RA5 after.",
        ]
    );
    let notes: Vec<Vec<&str>> =
        cnd.footnotes.iter().map(|note| node_types(&note.children)).collect();
    assert_eq!(notes, [vec!["paragraph"], vec!["paragraph"], vec!["list"]]);
    assert_eq!(
        paragraph_values(&cnd.footnotes[0].children),
        ["RS1 source: annual report. See page 4."]
    );
    assert_eq!(
        paragraph_values(&cnd.footnotes[1].children),
        ["RS2 shared sentence used twice."]
    );
    // Shown twice by the author: once in the flow, once in a note.
    for token in ["RS2 shared sentence", "RL1 shared list item", "RL2 shared list item"] {
        assert_eq!(occurrences(&cnd, token), 2, "{token}");
    }
    for token in ["RS1", "RA1", "RP1", "RP2", "RA2"] {
        assert_eq!(occurrences(&cnd, token), 1, "{token}");
    }
}

#[test]
fn footnote_marker_has_no_sup_mark() {
    let cnd = cnd_for_example("marks.typ");
    let text = paragraph_text(&cnd, "A claim");
    assert_eq!(text.footnotes.len(), 1);
    let span = text.footnotes[0].text_span.as_ref().expect("a span");
    assert_eq!(codepoint_slice(&text.value, span), "1");
    assert!(
        !text.marks.iter().any(|m| m.start < span[1] && m.end > span[0]),
        "no mark may cover the footnote marker: {:?}",
        text.marks
    );
}

#[test]
fn a_footnote_in_a_heading_a_caption_or_a_term_is_an_edge_of_it() {
    let cnd = cnd_for_example("label_texts_realized.typ");
    let heading = find_by_label(&cnd.nodes, "noted").expect("heading noted");
    let CndNode::Heading(heading) = heading else { panic!("noted is a heading") };
    let caption = figure_by_label(&cnd, "cap").caption.clone().expect("a caption");
    let term = find_terms(&cnd.nodes)[0].items[0].term.clone();
    for (text, note) in [
        (&heading.text, "A note in a heading."),
        (&caption, "A note in a caption."),
        (&term, "A note in a term."),
    ] {
        let notes = footnote_pairs(text);
        assert_eq!(notes.len(), 1, "{:?}: {notes:?}", text.value);
        let entry = cnd
            .footnotes
            .iter()
            .find(|entry| entry.label == notes[0].0)
            .expect("the edge resolves in the pool");
        assert_eq!(footnote_text(entry), note);
        // The span covers the rendered marker, a number.
        let marker = span_slices(text, &notes);
        assert!(marker[0].chars().all(|c| c.is_ascii_digit()), "{marker:?}");
    }
    assert_eq!(caption.value.split(char::is_numeric).next(), Some("Cap with note"));
    assert_eq!(ref_pairs(&caption).iter().map(|r| r.0).collect::<Vec<_>>(), ["intro"]);
    assert_eq!(span_slices(&caption, &ref_pairs(&caption)), ["Section\u{a0}1"]);
    // Nothing written in the term lands on its description.
    let definition = paragraph_at(&find_terms(&cnd.nodes)[0].items[0].children, 0);
    assert_eq!(definition.text.value, "The description.");
    assert!(definition.text.footnotes.is_empty(), "{:?}", definition.text.footnotes);
    assert_pool_refs_resolve(&cnd);
}

#[test]
fn a_footnote_marker_stays_out_of_the_heading_path() {
    let cnd = cnd_for_example("label_texts_realized.typ");
    let heading = heading_by_label(&cnd, "noted");
    // The text keeps the marker and its edge, as a paragraph does.
    assert_eq!(heading.text.value, "Noted1");
    assert_eq!(span_slices(&heading.text, &footnote_pairs(&heading.text)), ["1"]);
    assert_eq!(heading.heading_path.last().map(String::as_str), Some("1.2. Noted"));
}

#[test]
fn a_restarted_footnote_counter_keeps_labels_unique() {
    let cnd = cnd_for_example("footnote_counter_restart.typ");
    let labels: Vec<&str> =
        cnd.footnotes.iter().map(|note| note.label.as_str()).collect();
    assert_eq!(labels, ["1", "2", "1~2"]);
    assert_labels_globally_unique(&cnd);
    assert_pool_refs_resolve(&cnd);
    // Each marker points at its own note, whatever number it shows.
    let note_of = |label: &str| {
        let note = cnd.footnotes.iter().find(|note| note.label == label).unwrap();
        footnote_text(note)
    };
    let first = paragraph_text(&cnd, "First");
    let first_notes: Vec<String> =
        first.footnotes.iter().map(|edge| note_of(&edge.label)).collect();
    assert_eq!(first_notes, ["Note A1", "Note A2"]);
    let second = paragraph_text(&cnd, "Second");
    let second_notes: Vec<String> =
        second.footnotes.iter().map(|edge| note_of(&edge.label)).collect();
    assert_eq!(second_notes, ["Note B1"]);
    // The marker's span still covers the number the document shows.
    let span = second.footnotes[0].text_span.as_ref().expect("a span");
    assert_eq!(codepoint_slice(&second.value, span), "1");
}

#[test]
fn a_footnote_number_a_node_carries_takes_a_suffix() {
    let cnd = cnd_for_example("footnote_label_clash.typ");
    assert!(label_exists(&cnd.nodes, "1"), "the heading keeps its label");
    let labels: Vec<&str> =
        cnd.footnotes.iter().map(|note| note.label.as_str()).collect();
    assert_eq!(labels, ["1~2"]);
    assert_labels_globally_unique(&cnd);
    let par = paragraph_text(&cnd, "A paragraph with a note");
    let edges: Vec<&str> = par.footnotes.iter().map(|edge| edge.label.as_str()).collect();
    assert_eq!(edges, ["1~2"]);
}
