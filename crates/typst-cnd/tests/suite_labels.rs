mod common;

use common::{
    all_nodes, all_nodes_full, cnd_for_example, figure_by_label, find_by_label,
    find_terms, heading_by_label, heading_texts, mark_slices, node_types, paragraph_text,
    paragraph_texts_in_order, ref_pairs, span_slices, value,
};
use typst_cnd::CndNode;

#[test]
fn heading_show_rules_do_not_duplicate_headings_as_paragraphs() {
    // A show rule that re-emits `it.body` inside fresh markup realizes an
    // extra paragraph carrying the heading's own text; the emitter must
    // keep exactly the author's paragraphs.
    let cnd = cnd_for_example("heading_show_rules.typ");
    let headings = heading_texts(&cnd.nodes);
    assert_eq!(
        headings,
        vec!["1. Overview", "1.1 Details", "2. Operations"],
        "headings should survive custom show rules"
    );
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);
    assert_eq!(
        paragraphs.len(),
        3,
        "exactly the three authored paragraphs, got: {paragraphs:?}"
    );
    for heading in &headings {
        assert!(
            !paragraphs.iter().any(|p| p == heading),
            "heading {heading:?} duplicated as a paragraph: {paragraphs:?}"
        );
    }
    // Each heading holds its own paragraph, and nothing else of text.
    let shapes: Vec<(String, Vec<&str>)> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Heading(h) => Some((h.text.value.clone(), node_types(&h.children))),
            _ => None,
        })
        .collect();
    assert_eq!(
        shapes,
        [
            ("1. Overview".to_string(), vec!["paragraph", "heading"]),
            ("1.1 Details".to_string(), vec!["paragraph"]),
            ("2. Operations".to_string(), vec!["paragraph"]),
        ]
    );
}

#[test]
fn a_reference_in_a_heading_reads_as_rendered() {
    let cnd = cnd_for_example("label_texts_realized.typ");
    let heading = find_by_label(&cnd.nodes, "see").expect("heading see");
    let CndNode::Heading(heading) = heading else { panic!("see is a heading") };
    // A reference renders its supplement and number joined by a no-break
    // space.
    assert_eq!(heading.text.value, "See Section\u{a0}1 for more");
    let refs = ref_pairs(&heading.text);
    assert_eq!(refs.len(), 1, "{refs:?}");
    assert_eq!(refs[0].0, "intro");
    assert_eq!(span_slices(&heading.text, &refs), ["Section\u{a0}1"]);
    assert_eq!(
        heading.heading_path,
        ["1. Intro", "1.1. See Section\u{a0}1 for more"],
        "the path reads the text as rendered"
    );
}

#[test]
fn a_caption_built_with_context_reads_its_value() {
    let cnd = cnd_for_example("label_texts_realized.typ");
    let figure = figure_by_label(&cnd, "ctx");
    assert_eq!(value(&figure.caption), Some("Caption via X"));
}

#[test]
fn a_text_show_rule_applies_in_a_heading() {
    let cnd = cnd_for_example("label_texts_realized.typ");
    let heading = find_by_label(&cnd.nodes, "acme").expect("heading acme");
    let CndNode::Heading(heading) = heading else { panic!("acme is a heading") };
    assert_eq!(heading.text.value, "About Acme Corp");
    assert_eq!(
        heading.heading_path.last().map(String::as_str),
        Some("1.3. About Acme Corp")
    );
}

#[test]
fn a_replaced_first_word_under_the_default_rule_stays() {
    // Under Typst's own heading rule nothing is trimmed beyond the
    // numbering: a text show rule's replacement at either edge stays.
    let cnd = cnd_for_example("label_texts_realized.typ");
    assert_eq!(heading_by_label(&cnd, "acme-first").text.value, "Acme Corp first");
}

#[test]
fn a_term_replaced_by_a_text_show_rule_stays() {
    // The terms rule is Typst's own: the replacement is the whole term.
    let cnd = cnd_for_example("label_texts_realized.typ");
    let terms = find_terms(&cnd.nodes);
    let last = terms.last().expect("terms").items.last().expect("an item");
    assert_eq!(last.term.value, "Acme Corp");
}

#[test]
fn an_unnumbered_label_under_a_custom_rule_is_its_body() {
    let cnd = cnd_for_example("label_texts_realized.typ");
    assert_eq!(
        value(&figure_by_label(&cnd, "unnum-cap").caption),
        Some("Plain unnumbered")
    );
    let heading = heading_by_label(&cnd, "unnum-head");
    assert_eq!(heading.text.value, "Plain unnumbered heading");
    assert_eq!(
        heading.heading_path.last().map(String::as_str),
        Some("Plain unnumbered heading")
    );
    // No paragraph repeats the decorated caption.
    let paragraphs = all_paragraph_values(&cnd);
    assert!(!paragraphs.iter().any(|p| p.contains("Plain unnumbered")), "{paragraphs:?}");
}

#[test]
fn a_reference_in_an_inline_box_reads_as_rendered() {
    let cnd = cnd_for_example("label_texts_realized.typ");
    let text = paragraph_text(&cnd, "Texte");
    assert_eq!(text.value, "Texte boxed Section\u{a0}1 fin.");
    let refs = ref_pairs(text);
    assert_eq!(refs.len(), 1, "{refs:?}");
    assert_eq!(span_slices(text, &refs), ["Section\u{a0}1"]);
}

#[test]
fn a_custom_supplement_and_separator_are_left_out_of_a_caption() {
    // The separator `---` is a symbol, realized into its text: the caption
    // still starts after it.
    let cnd = cnd_for_example("label_texts_realized.typ");
    let figure = figure_by_label(&cnd, "sep");
    assert_eq!(value(&figure.caption), Some("Custom separator"));
    let numbering = figure.numbering.as_ref().expect("a number");
    assert_eq!(numbering.name.as_deref(), Some("Fig."));
}

#[test]
fn a_custom_show_rule_keeps_what_the_author_wrote() {
    let cnd = cnd_for_example("label_texts_realized.typ");
    // The rule's `§`, numbering, `--` and `¶` are left out; the authored
    // emphasis and the rendered reference stay, with their spans.
    let heading = heading_by_label(&cnd, "decorated");
    assert_eq!(heading.text.value, "Decorated heading Section\u{a0}1");
    assert_eq!(mark_slices(&heading.text, typst_cnd::EMPH), ["heading"]);
    assert_eq!(span_slices(&heading.text, &ref_pairs(&heading.text)), ["Section\u{a0}1"]);
    // The caption rule's dashes and number are left out.
    let figure = figure_by_label(&cnd, "deco-cap");
    assert_eq!(value(&figure.caption), Some("Decorated caption"));
    // The paragraph the caption is laid out in repeats none of it.
    let paragraphs = all_paragraph_values(&cnd);
    assert!(
        !paragraphs.iter().any(|p| p.contains("Decorated caption")),
        "{paragraphs:?}"
    );
}

#[test]
fn a_label_paragraph_of_only_a_replacement_stays_under_the_default_rule() {
    let cnd = cnd_for_example("label_texts_realized.typ");
    assert_eq!(
        value(&figure_by_label(&cnd, "two-part").caption),
        Some("First part Acme Corp")
    );
}

#[test]
fn a_decoration_made_of_a_text_rules_output_is_kept() {
    // The known limit: the rule's `SEC` is replaced by `show "SEC"`, so
    // nothing marks it as decoration, and the label keeps it.
    let cnd = cnd_for_example("label_texts_realized.typ");
    assert_eq!(heading_by_label(&cnd, "deco-limit").text.value, "Sec. Limit body");
}

#[test]
fn a_spaced_replacement_next_to_the_decoration_is_kept() {
    // An accepted limit: the rule's `SPACED` is replaced by `[Spaced. ]`,
    // whose trailing space takes the place of the rule's own, so the
    // replacement touches the authored text and is kept with it. The `¶`
    // after the body is left out.
    let cnd = cnd_for_example("label_texts_realized.typ");
    assert_eq!(heading_by_label(&cnd, "deco-spaced").text.value, "Spaced. Spaced body");
}

/// The value of every paragraph, in every slot and footnote.
fn all_paragraph_values(cnd: &typst_cnd::Cnd) -> Vec<String> {
    all_nodes_full(cnd)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Paragraph(p) => Some(p.text.value.clone()),
            _ => None,
        })
        .collect()
}
