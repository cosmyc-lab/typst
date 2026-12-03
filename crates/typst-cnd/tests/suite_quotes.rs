mod common;

use common::{
    all_nodes, all_nodes_full, all_texts, assert_cnd_contract, assert_pool_refs_resolve,
    block_quotes, cnd_for_example, codepoint_slice, find_heading, find_lists,
    footnote_with, item_text, mark_slices, node_types, occurrences, paragraph_text,
    paragraph_texts_in_order, paragraph_values, value, word_counts,
};
use typst_cnd::CndNode;

#[test]
fn a_list_in_a_quote_is_carried_by_the_quote_only() {
    let cnd = cnd_for_example("quote_with_list.typ");
    // The quote holds its paragraph and its list; the list is nowhere else.
    assert_eq!(node_types(&cnd.nodes), ["quote", "paragraph"]);
    let CndNode::Quote(quote) = &cnd.nodes[0] else { unreachable!() };
    assert_eq!(node_types(&quote.children), ["paragraph", "list"]);
    assert_eq!(paragraph_values(&quote.children), ["QW1 quote paragraph."]);
    let CndNode::List(list) = &quote.children[1] else { unreachable!() };
    assert_eq!(
        list.items.iter().map(item_text).collect::<Vec<_>>(),
        ["QW2 quote list item", "QW3 quote list item"]
    );
    assert_eq!(find_lists(&cnd.nodes).len(), 1, "the quote's list only");
    let counts = word_counts(&cnd);
    for token in ["QW1", "QW2", "QW3", "QW4"] {
        assert_eq!(
            counts.get(token).copied(),
            Some(1),
            "{token} must appear exactly once"
        );
    }
    assert_eq!(paragraph_texts_in_order(&cnd.nodes), ["QW4 after."]);
}

#[test]
fn block_quote_children_are_blocks() {
    let cnd = cnd_for_example("containers_quotes_notes.typ");
    let quotes = block_quotes(&cnd.nodes);
    assert_eq!(quotes.len(), 3, "only the block quotes are nodes");
    let quote = quotes[0];
    assert_eq!(node_types(&quote.children), ["paragraph", "paragraph", "list"]);
    assert_eq!(value(&quote.attribution), Some("Ada"));
    for node in all_nodes(&quote.children) {
        for text in node.texts() {
            assert!(!text.value.contains("Ada"), "the attribution leaked: {text:?}");
        }
    }
    assert_eq!(
        paragraph_values(&quote.children),
        [
            "QA1 first quote paragraph.",
            "QA2 second quote paragraph cites [1] and carries a note.1",
        ]
    );
    let CndNode::List(list) = &quote.children[2] else { unreachable!() };
    assert_eq!(
        list.items.iter().map(item_text).collect::<Vec<_>>(),
        ["QA3 quote list item", "QA4 quote list item"]
    );
    assert_cnd_contract(&cnd);
}

#[test]
fn edge_inside_a_block_quote_sits_on_its_paragraph() {
    let cnd = cnd_for_example("containers_quotes_notes.typ");
    let quote = block_quotes(&cnd.nodes)[0];
    let CndNode::Paragraph(second) = &quote.children[1] else {
        panic!("the second child is a paragraph");
    };
    let text = &second.text;
    assert_eq!(
        text.cites.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(),
        ["knuth"]
    );
    let cite_span = text.cites[0].text_span.as_ref().expect("the cite has a span");
    assert_eq!(codepoint_slice(&text.value, cite_span), "[1]");
    assert_eq!(text.footnotes.len(), 1);
    let note_span = text.footnotes[0].text_span.as_ref().expect("the note has a span");
    assert_eq!(codepoint_slice(&text.value, note_span), "1");
    assert_eq!(footnote_with(&cnd, "QN1").label, text.footnotes[0].label);

    let attribution = quote.attribution.as_ref().expect("an attribution");
    assert!(
        attribution.refs.is_empty()
            && attribution.cites.is_empty()
            && attribution.footnotes.is_empty()
            && attribution.links.is_empty(),
        "the attribution carries no edge: {attribution:?}"
    );
    // The cite sits on that paragraph only among the quote's texts.
    let carriers = all_texts(std::slice::from_ref(&cnd.nodes[0]))
        .into_iter()
        .filter(|text| text.cites.iter().any(|c| c.label == "knuth"))
        .count();
    assert_eq!(carriers, 1);
    assert_pool_refs_resolve(&cnd);
}

#[test]
fn inline_quote_is_not_a_node() {
    let cnd = cnd_for_example("containers_quotes_notes.typ");
    for quote in block_quotes(&cnd.nodes) {
        for node in all_nodes(&quote.children) {
            for text in node.texts() {
                assert!(!text.value.contains("short"), "an inline quote is a node");
            }
        }
    }
    let paragraph = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|node| match node {
            CndNode::Paragraph(p) if p.text.value.contains("short") => Some(p),
            _ => None,
        })
        .expect("the paragraph holding the inline quote");
    assert_eq!(
        paragraph.text.value,
        "The paragraph holds an inline \u{201c}short\u{201d} quotation."
    );
    assert_eq!(occurrences(&cnd, "short"), 1);
}

#[test]
fn a_boxed_block_quote_is_text_of_its_paragraph() {
    // A block quote in an inline `box` is laid out in the line of the
    // paragraph that holds it, which renders its text: it is no node.
    let cnd = cnd_for_example("containers_quotes_notes.typ");
    assert_eq!(occurrences(&cnd, "QD1 boxed block quote"), 1);
    let paragraph = paragraph_texts_in_order(&cnd.nodes)
        .into_iter()
        .find(|p| p.contains("QD1"))
        .expect("the sentence holding the box");
    assert_eq!(paragraph, "A sentence holds QD1 boxed block quote inline.");
    assert_eq!(block_quotes(&cnd.nodes).len(), 3);
}

#[test]
fn a_paragraph_drops_the_space_before_a_quote_it_leaves_out() {
    // A block quote boxed by its show rule is a node of its own: the item's
    // paragraph leaves it out, and the space that separated them.
    let cnd = cnd_for_example("boxed_blocks.typ");
    let section = find_heading(&cnd.nodes, "Boxed quote in an item");
    assert_eq!(node_types(&section.children), ["list"]);
    let CndNode::List(list) = &section.children[0] else { unreachable!() };
    let item = &list.items[0];
    assert_eq!(node_types(&item.children), ["paragraph", "quote"]);
    assert_eq!(item_text(item), "BQ1 item text");
    assert_eq!(block_quotes(&item.children).len(), 1);
    for text in ["BQ1", "BQ2 boxed quote."] {
        assert_eq!(occurrences(&cnd, text), 1, "{text:?} is kept once");
    }
}

#[test]
fn a_quote_body_of_reused_content_keeps_its_attribution_apart() {
    let cnd = cnd_for_example("quote_attribution_reuse.typ");
    let quotes = block_quotes(&cnd.nodes);
    let summary: Vec<(Option<&str>, Vec<&str>)> = quotes
        .iter()
        .map(|quote| (value(&quote.attribution), paragraph_values(&quote.children)))
        .collect();
    assert_eq!(
        summary,
        [
            (Some("HA1 Ada"), vec!["HI1 intro shared. HB1 body."]),
            (Some("HA2 Bob"), vec!["HB2 first.", "HB3 second paragraph."]),
            (Some("HA3 Cy"), vec!["HB4 kept."]),
        ]
    );
    for token in ["HA1", "HA2", "HA3", "HI1"] {
        assert_eq!(occurrences(&cnd, token), 1, "{token} once");
    }
    assert_eq!(occurrences(&cnd, "DQ1"), 0, "decorative text is never emitted");

    // Footnote numbers in any style are left out of the notes' text. A
    // custom entry rule that drops the number leaves nothing to exclude.
    let notes: Vec<(&str, Vec<&str>)> = cnd
        .footnotes
        .iter()
        .map(|note| (note.label.as_str(), paragraph_values(&note.children)))
        .collect();
    assert_eq!(
        notes,
        [
            ("i", vec!["FR1 roman note."]),
            ("ii", vec!["FR2 second."]),
            ("x", vec!["FT1 tenth note."]),
            ("xi", vec!["FC1 custom entry."]),
        ]
    );
}

#[test]
fn smart_quotes_are_kept_as_the_page_shows_them() {
    let cnd = cnd_for_example("smartquotes.typ");
    let value = |needle: &str| paragraph_text(&cnd, needle).value.clone();
    assert_eq!(
        value("English:"),
        "English: she said \u{201c}hello\u{201d} and it\u{2019}s \u{2018}fine\u{2019}, \
         \u{201c}outer \u{2018}inner\u{2019} outer\u{201d} at 5\u{2032}."
    );
    // French: the guillemets carry their narrow no-break spaces.
    assert_eq!(
        value("Français"),
        "Français : elle dit \u{ab}\u{202f}bonjour\u{202f}\u{bb} et l\u{2019}autre \
         \u{ab}\u{202f}mot\u{202f}\u{bb} ici."
    );
    assert_eq!(
        value("Deutsch:"),
        "Deutsch: er sagte \u{201e}Hallo\u{201c} und \u{201a}ja\u{2018}."
    );
    assert_eq!(
        value("Schweiz:"),
        "Schweiz: er sagte \u{ab}Hallo\u{bb} und \u{2039}ja\u{203a}."
    );
}

#[test]
fn disabled_and_custom_smart_quotes_follow_their_settings() {
    let cnd = cnd_for_example("smartquotes.typ");
    let value = |needle: &str| paragraph_text(&cnd, needle).value.clone();
    assert_eq!(value("Disabled:"), "Disabled: she said \"dumb\" and it's plain.");
    assert_eq!(value("Custom:"), "Custom: she said (custom) here.");
    assert_eq!(value("Mixed:"), "Mixed: [[single]] and \u{201c}double\u{201d}.");
    // `alternative` has the French default quotes back.
    assert_eq!(value("Alternative:"), "Alternative: elle dit \u{201c}bonjour\u{201d}.");
}

#[test]
fn a_mark_stays_on_its_words_after_a_quote_of_two_code_points() {
    let cnd = cnd_for_example("smartquotes.typ");
    let text = paragraph_text(&cnd, "Français");
    // The opening guillemet is two code points: the mark's offsets move
    // with it and still slice the words it covers.
    assert_eq!(mark_slices(text, typst_cnd::STRONG), ["\u{ab}\u{202f}mot\u{202f}\u{bb}"]);
}

#[test]
fn a_footnote_keeps_its_quotes_as_shown() {
    let cnd = cnd_for_example("smartquotes.typ");
    let note = cnd
        .footnotes
        .iter()
        .flat_map(|note| all_texts(&note.children))
        .find(|text| text.value.starts_with("Note:"))
        .expect("the footnote's text");
    assert_eq!(note.value, "Note: it\u{2019}s \u{201c}quoted\u{201d}.");
}

#[test]
fn a_quote_laid_out_in_several_texts_is_read_in_each() {
    let cnd = cnd_for_example("smartquotes.typ");
    let value = |needle: &str| paragraph_text(&cnd, needle).value.clone();
    // The same function in English, then in French.
    assert_eq!(value("Reuse-en:"), "Reuse-en: \u{201c}one\u{201d}.");
    assert_eq!(value("Reuse-fr:"), "Reuse-fr: \u{ab}\u{202f}deux\u{202f}\u{bb}.");
    // The same function alone, then nested in itself (Typst's quoter reads
    // the second quote as a close, the last as an apostrophe then an open).
    assert_eq!(value("Nest-a:"), "Nest-a: \u{2018}a\u{2019}.");
    assert_eq!(value("Nest-b:"), "Nest-b: \u{2018}\u{2019}b\u{2019}\u{2018}.");
    // A heading whose entry the outline lays out first, in English.
    let heading = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|node| match node {
            CndNode::Heading(heading) if heading.text.value.contains("Titre") => {
                Some(heading.text.value.clone())
            }
            _ => None,
        })
        .expect("the French heading");
    assert_eq!(heading, "\u{ab}\u{202f}Titre\u{202f}\u{bb}");
}

/// The value of the first text of the CND holding `needle`.
fn text_holding(cnd: &typst_cnd::Cnd, needle: &str) -> String {
    all_nodes_full(cnd)
        .into_iter()
        .flat_map(|node| node.texts())
        .find(|text| text.value.contains(needle))
        .unwrap_or_else(|| panic!("no text holding {needle:?}"))
        .value
        .clone()
}

#[test]
fn a_container_text_reads_its_own_quotes() {
    let cnd = cnd_for_example("smartquotes_containers.typ");
    let held = |needle: &str| text_holding(&cnd, needle);
    let (open, close) = ("\u{ab}\u{202f}", "\u{202f}\u{bb}");
    // Term labels share their list's scope: each is read in its own.
    assert_eq!(held("tone"), "\u{201c}tone\u{201d}");
    assert_eq!(held("tthree"), format!("{open}tthree{close}"));
    // A description holds its term, which it leaves out.
    assert_eq!(held("Dnone"), "Dnone \u{201c}done\u{201d}.");
    assert_eq!(held("Dtwo"), format!("Dtwo {open}dtwo{close}."));
    // An attribution does not read its quote's body.
    assert_eq!(held("Auteur"), format!("{open}Auteur{close}"));
    assert_eq!(held("Qbody"), "Qbody: \u{201c}body\u{201d}.");
    // A paragraph skipping an excluded scope still counts its quotes.
    assert_eq!(held("Artpar"), format!("Artpar: then {open}vrai{close}."));
}

#[test]
fn quotes_in_a_list_item_a_cell_a_caption_and_a_title_are_kept() {
    let cnd = cnd_for_example("smartquotes_containers.typ");
    let held = |needle: &str| text_holding(&cnd, needle);
    let (open, close) = ("\u{ab}\u{202f}", "\u{202f}\u{bb}");
    assert_eq!(
        held("Litem"),
        format!("Litem: \u{201c}one\u{201d} and {open}deux{close}.")
    );
    assert_eq!(held("Ccell"), format!("Ccell: {open}cellule{close}"));
    assert_eq!(held("Capt"), format!("Capt: {open}l\u{e9}gende{close}"));
    assert_eq!(held("Atitle"), format!("Atitle {open}titre{close}"));
}

#[test]
fn a_custom_quote_of_several_characters_in_a_right_to_left_text_is_whole() {
    let cnd = cnd_for_example("smartquotes_containers.typ");
    let text = text_holding(&cnd, "Rtl");
    assert!(text.contains("\u{ab}~\u{633}\u{644}\u{627}\u{645}~\u{bb}"), "{text:?}");
    assert!(text.contains("\u{ab}~\u{639}\u{627}\u{644}\u{645}~\u{bb}"), "{text:?}");
}

#[test]
fn a_box_holding_an_artifact_does_not_shift_the_quotes_after_it() {
    let cnd = cnd_for_example("smartquotes_containers.typ");
    assert_eq!(
        text_holding(&cnd, "Boxpar"),
        "Boxpar: then \u{ab}\u{202f}vrai\u{202f}\u{bb}."
    );
}

#[test]
fn a_floating_figures_caption_keeps_its_quotes() {
    let cnd = cnd_for_example("smartquotes_containers.typ");
    let (open, close) = ("\u{ab}\u{202f}", "\u{202f}\u{bb}");
    for (needle, word) in [("Fltop", "haut"), ("Flbot", "bas"), ("Flpar", "parent")] {
        assert_eq!(text_holding(&cnd, needle), format!("{needle} {open}{word}{close}"));
    }
}

#[test]
fn a_footnote_in_a_boxed_artifact_does_not_shift_the_quotes_after_it() {
    let cnd = cnd_for_example("smartquotes_containers.typ");
    // The note's quotes are laid out in the footnote entry, not the paragraph.
    assert_eq!(
        text_holding(&cnd, "Fnpar"),
        "Fnpar: then \u{ab}\u{202f}vrai\u{202f}\u{bb}."
    );
}
