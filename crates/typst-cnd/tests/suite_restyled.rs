//! Blocks laid out another way than Typst's own: by a show rule, in a box, by
//! a package that rebuilds them. What they hold is said once, in its place.

mod common;

use common::{
    all_nodes, cnd_for_example, find_heading, heading_texts, node_types, occurrences,
    value,
};
use typst_cnd::CndNode;

/// The text of each item of each list under the heading `section`.
fn lists(cnd: &typst_cnd::Cnd, section: &str) -> Vec<Vec<String>> {
    all_nodes(&find_heading(&cnd.nodes, section).children)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::List(list) => Some(
                list.items
                    .iter()
                    .map(|item| common::item_text(item).trim().to_string())
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

#[test]
fn a_list_a_show_rule_lays_out_keeps_its_items() {
    let cnd = cnd_for_example("restyled_blocks.typ");
    assert_eq!(
        lists(&cnd, "Lists"),
        [["One bold", "Two"], ["Alpha", "Beta"], ["red", "green"]]
    );
    assert_eq!(occurrences(&cnd, "never shown"), 0);
    assert_eq!(occurrences(&cnd, "•"), 0);
}

#[test]
fn a_table_made_again_is_one_table() {
    let cnd = cnd_for_example("restyled_blocks.typ");
    let section = find_heading(&cnd.nodes, "Tables");
    assert_eq!(node_types(&section.children), ["table"]);
    assert_eq!(occurrences(&cnd, "Value"), 1);
}

#[test]
fn a_boxed_block_is_a_block() {
    let cnd = cnd_for_example("restyled_blocks.typ");
    let section = find_heading(&cnd.nodes, "Boxes");
    assert_eq!(node_types(&section.children), ["figure", "list", "list", "paragraph"]);
    let CndNode::Figure(figure) = &section.children[0] else { unreachable!() };
    assert_eq!(value(&figure.caption), Some("Framed"));
    assert_eq!(node_types(&figure.children), ["table"]);
    assert_eq!(lists(&cnd, "Boxes"), [["left"], ["right"]]);
}

#[test]
fn a_heading_that_is_not_shown_keeps_its_text() {
    let cnd = cnd_for_example("restyled_blocks.typ");
    assert_eq!(heading_texts(&cnd.nodes), ["Lists", "Tables", "Boxes", "Not shown here"]);
}

/// A float holds what is drawn in it, not what is written at the same place
/// in the source.
#[test]
fn floats_of_a_rebuilt_document_hold_only_their_own_content() {
    let cnd = cnd_for_example("floats_rebuilt.typ");
    assert_eq!(heading_texts(&cnd.nodes), ["Title", "Section"]);
    let section = find_heading(&cnd.nodes, "Section");
    assert_eq!(node_types(&section.children), ["figure", "figure", "paragraph"]);
}

/// A heading whose end falls on the next page takes nothing drawn before it:
/// no page number, no header, no text of another cell.
#[test]
fn a_heading_across_pages_keeps_to_its_words() {
    let cnd = cnd_for_example("heading_across_pages.typ");
    let headings: Vec<&str> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Heading(heading) => Some(heading.text.value.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(headings, ["Split title"]);
    assert_eq!(occurrences(&cnd, "After it."), 1);
    assert_eq!(occurrences(&cnd, "Running header"), 0);
}

/// A show rule can print a heading in the line of the text it titles: that
/// text is a paragraph of the heading's section.
#[test]
fn the_text_after_a_run_in_heading_is_kept_in_its_section() {
    let cnd = cnd_for_example("run_in_headings.typ");
    let paragraphs = |title: &str| {
        find_heading(&cnd.nodes, title)
            .children
            .iter()
            .filter_map(|node| match node {
                CndNode::Paragraph(paragraph) => Some(paragraph.text.value.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(paragraphs("Methods"), ["An introduction."]);
    assert_eq!(
        paragraphs("Style"),
        ["Consistent style is important.", "A second paragraph."]
    );
    assert_eq!(paragraphs("Tools"), ["Tools are listed in Section\u{a0}1.0.1."]);
    assert_eq!(paragraphs("Colors"), ["Two colors are enough."]);
    assert_eq!(paragraphs("Empty"), [""; 0]);
    assert_eq!(paragraphs("Results"), ["The end."]);
}

/// A word built from boxes is one word, wherever the boxes were made.
#[test]
fn a_word_made_by_code_is_read_whole() {
    let cnd = cnd_for_example("words_from_code.typ");
    let paragraphs: Vec<&str> = cnd
        .nodes
        .iter()
        .filter_map(|node| match node {
            CndNode::Paragraph(paragraph) => Some(paragraph.text.value.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        paragraphs,
        ["A TEX file, then a LATEX file, and TEX again.", "LATEX and LATEX."]
    );
    let section = find_heading(&cnd.nodes, "LATEX files");
    let [CndNode::Paragraph(text)] = section.children.as_slice() else {
        panic!("one paragraph: {:?}", section.children);
    };
    assert_eq!(text.text.value, "LATEX and TEX files.");
}

/// Code of several lines is a listing, block or not, and whatever a show rule
/// lays its lines out in.
#[test]
fn a_listing_whose_lines_are_laid_out_apart_is_kept() {
    let cnd = cnd_for_example("listings_in_lines.typ");
    let mut listings = Vec::new();
    let mut texts = Vec::new();
    let mut nodes: Vec<&CndNode> = cnd.nodes.iter().collect();
    while let Some(node) = nodes.pop() {
        match node {
            CndNode::Code(code) => listings.push(code.text.as_str()),
            CndNode::Paragraph(paragraph) => texts.push(paragraph.text.value.as_str()),
            CndNode::Figure(figure) => nodes.extend(&figure.children),
            _ => {}
        }
    }
    assert_eq!(listings, ["fn main() {\n  println!(\"one\");\n}"; 3]);
    texts.reverse();
    assert_eq!(texts, ["Outside:", "After.", "In a line: a = 1 b = 2 is code."]);
}

/// A callout made by hand from a box keeps its title, its paragraphs and the
/// words code computes in them.
#[test]
fn a_boxed_callout_is_read_paragraph_by_paragraph() {
    let cnd = cnd_for_example("boxed_callouts.typ");
    let mut texts = Vec::new();
    let mut nodes: Vec<&CndNode> = cnd.nodes.iter().rev().collect();
    while let Some(node) = nodes.pop() {
        match node {
            CndNode::Paragraph(paragraph) => texts.push(paragraph.text.value.as_str()),
            CndNode::Figure(figure) => nodes.extend(figure.children.iter().rev()),
            _ => {}
        }
    }
    assert_eq!(
        texts,
        [
            "Note",
            "First words.",
            "Artificial (AI): more words.",
            "Tip",
            "Only words with Artificial (AI).",
            "Two labels: new hot.",
            "Baker",
            "Bakes: + bread",
            "Smith",
            "Shoes horses.",
        ]
    );
}

#[test]
fn a_paragraph_written_with_par_holds_what_it_prints() {
    let cnd = cnd_for_example("written_paragraphs.typ");
    let method = find_heading(&cnd.nodes, "Method");
    let text = |node: &CndNode| match node {
        CndNode::Paragraph(paragraph) => paragraph.text.clone(),
        node => panic!("{node:?}"),
    };
    assert_eq!(text(&cnd.nodes[0]).value, "Keywords: one, two.");
    assert_eq!(text(&cnd.nodes[0]).marks.len(), 1);
    let see = text(&method.children[0]);
    assert_eq!(see.value, "See Section\u{a0}1.");
    assert!(see.refs[0].text_span.is_some());
    assert_eq!(text(&method.children[1]).value, "Tab A-1 lists the crates.");
}

#[test]
fn a_panel_of_figures_or_a_sentence_is_no_drawing() {
    let cnd = cnd_for_example("panels_and_prose.typ");
    let [CndNode::Figure(panel), CndNode::Figure(definition)] = cnd.nodes.as_slice()
    else {
        panic!("{:?}", cnd.nodes);
    };
    let panels = all_nodes(&panel.children)
        .into_iter()
        .filter(|node| matches!(node, CndNode::Figure(_)));
    assert_eq!(panels.count(), 2);
    assert!(panel.description.is_none() && definition.description.is_none());
    let [CndNode::Paragraph(text)] = definition.children.as_slice() else {
        panic!("{:?}", definition.children);
    };
    assert_eq!(text.text.value, "A number is called prime when nothing divides it.");
}

#[test]
fn a_caption_holds_the_statement_its_metadata_gives() {
    let cnd = cnd_for_example("restyled_captions.typ");
    let theorem = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|node| match node {
            CndNode::Figure(figure) => Some(figure),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        value(&theorem.caption),
        Some("(Bound). Stock never exceeds forty crates.")
    );
}

/// The grid comes from the template: the words in it are the paragraph's,
/// not those of a block laid out in it.
#[test]
fn a_paragraph_a_show_rule_sets_in_a_grid_keeps_its_words() {
    let cnd = cnd_for_example("par_grid.typ");
    for words in [
        "Harbor office",
        "Clerk in charge of the lights.",
        "Guide for the winter.",
        "Keeper of the maps.",
    ] {
        assert_eq!(occurrences(&cnd, words), 1, "{words}");
    }
}

#[test]
fn a_caption_keeps_the_words_printed_after_it() {
    let cnd = cnd_for_example("caption_notes.typ");
    let captions: Vec<_> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Figure(figure) => value(&figure.caption),
            _ => None,
        })
        .collect();
    assert_eq!(
        captions,
        [
            "Yearly stock Taken from Smith (2024)",
            "Yearly sales (own work)",
            "Yearly costs",
            // The number, A.4, is the figure's.
            "Tabla Yearly gains"
        ]
    );
    assert_eq!(heading_texts(&cnd.nodes), ["Results", "A sound end"]);
}

#[test]
fn a_box_in_a_box_says_its_text_once() {
    let cnd = cnd_for_example("boxes_in_boxes.typ");
    for text in ["Second piece", "First piece", "Words one two around."] {
        assert_eq!(occurrences(&cnd, text), 1, "{text}");
    }
    assert_eq!(occurrences(&cnd, "two"), 1);
}

/// A rule that numbers paragraphs makes each one again: the numbered one is
/// the node, and the only one.
#[test]
fn a_paragraph_made_again_with_its_number_is_one() {
    let cnd = cnd_for_example("paragraphs_numbered.typ");
    let said: Vec<&str> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter_map(|node| match node {
            CndNode::Paragraph(par) => Some(par.text.value.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        said,
        [
            "§1 The lender keeps the original.",
            "§2 The borrower returns it, see Section\u{a0}1.",
            "§3 Both sign.",
        ]
    );
}

/// A list whose end a note moves to the next page is drawn again there from
/// its first item: it is one list, and each item is said once.
#[test]
fn a_list_drawn_again_on_the_next_page_is_one() {
    let cnd = cnd_for_example("list_drawn_twice.typ");
    let [CndNode::List(list)] = &cnd.nodes[..] else {
        panic!("one list: {} nodes", cnd.nodes.len());
    };
    let said: Vec<usize> = list.items.iter().map(|item| item.children.len()).collect();
    assert_eq!(said, [1, 1, 2, 2]);
    for text in ["Open the box", "Read the sheet", "Check the parts", "and store it"] {
        assert_eq!(occurrences(&cnd, text), 1, "{text}");
    }
}

/// A template that boxes its tables keeps the text of their cells, the caption
/// of a figure in one of them, and says each caption once.
#[test]
fn a_boxed_table_keeps_its_text_and_captions() {
    let cnd = cnd_for_example("tables_boxed.typ");
    let tables = cnd.nodes.iter().filter(|node| matches!(node, CndNode::Table(_)));
    assert!(tables.count() >= 2, "a boxed table is a table");
    for text in [
        "The only cell",
        "Left cell",
        "What the drawing shows",
        "Inner cell",
        "What it shows",
        "Two numbers",
        "A plan",
    ] {
        assert_eq!(occurrences(&cnd, text), 1, "{text}");
    }
    // A line of boxes, laid out in a block, on a page whose footer is a table.
    assert_eq!(occurrences(&cnd, "First tag Second tag Third tag"), 1);
    assert_eq!(occurrences(&cnd, "Second tag"), 1);
}

/// A note whose mark a show rule draws again in its entry is kept, also where
/// Typst's own counter has lost it.
#[test]
fn a_note_whose_mark_is_drawn_again_is_kept() {
    let cnd = cnd_for_example("note_mark_redrawn.typ");
    assert_eq!(cnd.footnotes.len(), 1);
    assert_eq!(occurrences(&cnd, "It runs for thirty days"), 1);
}

/// A figure in a box keeps its caption, in a line of boxes and in a sentence.
#[test]
fn a_boxed_figure_keeps_its_caption() {
    let cnd = cnd_for_example("figures_boxed.typ");
    let captions: Vec<String> = cnd
        .nodes
        .iter()
        .filter_map(|node| match node {
            CndNode::Figure(figure) => Some(figure.caption.as_ref()?.value.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(captions, ["The way to the library1", "The reading room", "The door"]);
    assert_eq!(occurrences(&cnd, "The reading room"), 1);
}

/// A show rule may print what a block of code makes beside its listing: the
/// output is said, and the listing once.
#[test]
fn what_a_code_block_shows_beside_its_listing_is_kept() {
    let cnd = cnd_for_example("code_with_output.typ");
    assert_eq!(
        node_types(&cnd.nodes),
        [
            "paragraph",
            "code",
            "list",
            "paragraph",
            "code",
            "paragraph",
            "code",
            "paragraph"
        ]
    );
    for text in ["Go to the site.", "Answer of the program: 42 degrees."] {
        assert_eq!(occurrences(&cnd, text), 1, "{text}");
    }
    let CndNode::Paragraph(link) = &cnd.nodes[3] else { unreachable!() };
    assert_eq!(link.text.links[0].href, "https://example.org");
}

/// A box as wide as the page, written after a line of text, is in the
/// paragraph: so is the text of the blocks it holds, once, whatever rule sets
/// the marker of a list.
#[test]
fn a_card_in_a_paragraph_keeps_the_blocks_it_holds() {
    let cnd = cnd_for_example("card_in_paragraph.typ");
    let cards: Vec<_> = cnd
        .nodes
        .iter()
        .filter_map(|node| match node {
            CndNode::Paragraph(card) => Some(&card.text),
            // The one in the grid.
            CndNode::Figure(_) => None,
            _ => panic!("a paragraph"),
        })
        .collect();
    let texts: Vec<_> = cards.iter().map(|card| card.value.to_string()).collect();
    assert_eq!(
        texts,
        [
            "Text before the list card. Try this Alpha step Beta step \
             Text after the list card.",
            "Text before the code card. Read this Some words. age = 20 \
             Term Its description Text after the code card.",
            "Text before the table card. Compare Left cell Right cell",
            "Words beside it, then words below it.",
            "Name of the author: 作者",
        ]
    );
    assert!(cards[..3].iter().all(|card| card.marks.len() == 1), "a bold title");
}

/// A figure with a caption that stands in a box of a line is a node of its
/// own, with what it holds, and the line says nothing of it. The notes and the
/// references of the lists there are those of the line.
#[test]
fn a_figure_in_a_line_is_a_node_with_its_content() {
    let cnd = cnd_for_example("figure_in_a_line.typ");
    let nodes = &find_heading(&cnd.nodes, "Start").children;
    let lines: Vec<_> = nodes
        .iter()
        .filter_map(|node| match node {
            CndNode::Paragraph(line) => Some(&line.text),
            _ => None,
        })
        .collect();
    let texts: Vec<_> = lines.iter().map(|line| line.value.to_string()).collect();
    assert_eq!(
        texts,
        [
            "Words before words in the box words under it and words after.",
            "Beside: wrapping text end.",
            "List Item1 of Section\u{a0}1 Term Told2 in Section\u{a0}1 end.",
            "Moved here InsideKept and there.",
        ]
    );
    assert_eq!((lines[2].refs.len(), lines[2].footnotes.len()), (2, 2));
    assert!(lines[2].refs.iter().all(|edge| edge.text_span.is_some()));

    let figures: Vec<_> = nodes
        .iter()
        .filter_map(|node| match node {
            CndNode::Figure(figure) => {
                let caption = figure.caption.as_ref().expect("a caption");
                Some((caption.value.to_string(), figure.children.len()))
            }
            _ => None,
        })
        .collect();
    let expected = [
        ("Boxed table", 1),
        ("Wrapped figure", 1),
        ("Restyled3", 1),
        ("Listing", 1),
        ("Kept", 0),
    ];
    assert_eq!(figures, expected.map(|(caption, held)| (caption.to_string(), held)));
    assert_eq!(occurrences(&cnd, "Left"), 1);
    // The code node says it, no paragraph does.
    assert_eq!(occurrences(&cnd, "delta = four"), 0);
}

/// `examples/made_again.typ`: a figure or an equation that a show rule makes
/// again, to number it by section under another label, is one node, with the
/// number the page shows. The label written in the source leads to it too.
#[test]
fn an_element_made_again_by_a_show_rule_is_one_node() {
    let cnd = cnd_for_example("made_again.typ");
    let nodes = common::all_nodes(&cnd.nodes);
    let shown: Vec<_> = nodes
        .iter()
        .filter_map(|node| match node {
            CndNode::Figure(figure) => Some((
                figure.base.label.as_deref(),
                figure.numbering.as_ref()?.value.as_str(),
            )),
            CndNode::Math(math) => Some((
                math.base.label.as_deref(),
                math.numbering.as_ref()?.value.as_str(),
            )),
            _ => None,
        })
        .collect();
    let expected = [
        (Some("fig:plot"), "1.1"),
        (Some("eqt:first"), "(1.2)"),
        // The label the rule gives to every other equation names none.
        (None, "(1.4)"),
        (None, "(1.6)"),
        (Some("eqt:last"), "(1.8)"),
        // Its rule prints more than the figure it makes again.
        (Some("note"), "1"),
        (None, "1"),
        // Made again in two parts.
        (Some("parts"), "(9)"),
        // The one its rule hides is not it.
        (Some("eqt:hidden"), "(1.17)"),
    ];
    assert_eq!(shown, expected);

    let refs: Vec<_> = nodes
        .iter()
        .filter_map(|node| match node {
            CndNode::Paragraph(paragraph) => Some(&paragraph.text.refs),
            _ => None,
        })
        .flatten()
        .map(|edge| edge.label.as_str())
        .collect();
    assert_eq!(refs, ["fig:plot", "eqt:first", "eqt:last", "fig:plot"]);

    // The source is the formula's, not the rule's.
    let sources: Vec<_> = nodes
        .iter()
        .filter_map(|node| match node {
            CndNode::Math(math) => Some(math.raw.as_ref()?.value.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(sources[0], "$ a = b $");

    let plot = nodes.iter().find_map(|node| match node {
        CndNode::Figure(figure) => Some(figure.description.as_ref()?.value.as_str()),
        _ => None,
    });
    assert_eq!(plot, Some("A frame"));

    let headings: Vec<_> = nodes
        .iter()
        .filter_map(|node| match node {
            CndNode::Heading(heading) => Some((
                heading.numbering.as_ref()?.value.as_str(),
                heading.text.value.as_str(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(headings, [("1.", "One"), ("B", "Two"), ("Appendix C", "Appendix C")]);
}
