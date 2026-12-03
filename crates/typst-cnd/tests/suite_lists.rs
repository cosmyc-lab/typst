mod common;

use common::{
    NodeStats, all_list_item_texts, all_nodes, all_nodes_full, assert_refs_resolve,
    cnd_for_example, find_lists, find_terms, first_paragraph, heading_texts, item_text,
    list_starting_with, nested_items, nested_lists, node_types, occurrences, outer_lists,
    paragraph_texts_in_order, paragraph_values, walk_nodes, word_counts,
};
use typst_cnd::{CndNode, ListItem, cnd_to_json};

#[test]
fn terms_definition_lists() {
    let cnd = cnd_for_example("terms.typ");
    let mut stats = NodeStats::default();
    walk_nodes(&cnd.nodes, &mut stats);

    // Two definition lists. The list nested in a term description is a node
    // of that description, never also one of the flow.
    assert_eq!(stats.terms, 2);
    assert_eq!(stats.lists, 1, "the nested list is one node, in the term");
    let flow_lists = |nodes: &[CndNode]| -> usize {
        fn count(nodes: &[CndNode]) -> usize {
            nodes
                .iter()
                .map(|node| match node {
                    CndNode::List(_) => 1,
                    CndNode::Heading(h) => count(&h.children),
                    _ => 0,
                })
                .sum()
        }
        count(nodes)
    };
    assert_eq!(flow_lists(&cnd.nodes), 0, "the nested list is not a flow node");

    let terms: Vec<&CndNode> = all_nodes(&cnd.nodes)
        .into_iter()
        .filter(|node| matches!(node, CndNode::Terms(_)))
        .collect();
    assert_eq!(terms.len(), 2);

    // `tight` is gone in 0.5 (spacing is presentation): the tight and the
    // wide list are two distinct nodes, each with its own items.
    let CndNode::Terms(tight) = terms[0] else { panic!() };
    assert_eq!(tight.items.len(), 3);
    assert_eq!(tight.items[0].term.value, "manifest");
    assert_eq!(
        first_paragraph(&tight.items[0].children),
        "The serialized document tree."
    );

    let CndNode::Terms(wide) = terms[1] else { panic!() };
    assert_ne!(tight.base.id, wide.base.id);
    assert_eq!(wide.items.len(), 3);
    let consumer = &wide.items[1];
    assert_eq!(consumer.term.value, "consumer");
    assert_eq!(node_types(&consumer.children), ["paragraph", "list"]);
    assert_eq!(
        first_paragraph(&consumer.children),
        "A reader of the manifest. Consumers include:"
    );
    let CndNode::List(nested) = &consumer.children[1] else { unreachable!() };
    assert!(!nested.ordered);
    assert_eq!(
        nested.items.iter().map(item_text).collect::<Vec<_>>(),
        ["the search indexer", "the agent orchestrator", "export tooling"]
    );

    assert_refs_resolve(&cnd.nodes);
}

/// `(text, number)` of each item, for compact assertions on one level.
fn item_summary<'a>(
    items: impl IntoIterator<Item = &'a ListItem>,
) -> Vec<(&'a str, Option<i32>)> {
    items.into_iter().map(|item| (item_text(item), item.number)).collect()
}

#[test]
fn nested_list_items_are_children_of_their_parent() {
    let cnd = cnd_for_example("nested_lists.typ");
    let lists = find_lists(&cnd.nodes);

    // One outer list node per list written at the top level, plus the ones
    // inside the figure and the quote, which are their blocks. Nested lists
    // are list nodes inside their parent item.
    let nested: std::collections::HashSet<uuid::Uuid> = lists
        .iter()
        .flat_map(|list| list.items.iter())
        .flat_map(nested_lists)
        .map(|list| list.base.id)
        .collect();
    let mut firsts: Vec<&str> = lists
        .iter()
        .filter(|list| !nested.contains(&list.base.id))
        .map(|list| item_text(&list.items[0]))
        .collect();
    firsts.sort_unstable();
    assert_eq!(
        firsts,
        [
            "NA1 top one",
            "NB1 enum one",
            "NC1 bullet with enum children",
            "ND1 bullet with explicit numbers",
            "NE1 explicit list inside",
            "NF2 quote list item",
            "NG2 list item in figure",
        ]
    );

    // Three bullet levels.
    let a = list_starting_with(&lists, "NA1");
    assert_eq!(
        item_summary(&a.items),
        [("NA1 top one", None), ("NA2 top two", None), ("NA6 top three", None)]
    );
    assert_eq!(
        item_summary(nested_items(&a.items[1])),
        [("NA3 child one", None), ("NA4 child two", None)]
    );
    assert_eq!(
        item_summary(nested_items(nested_items(&a.items[1])[1])),
        [("NA5 grandchild", None)]
    );
    assert!(nested_lists(nested_items(&a.items[1])[0]).is_empty());
    assert_eq!(node_types(&a.items[0].children), ["paragraph"]);
    assert_eq!(node_types(&a.items[1].children), ["paragraph", "list"]);
    assert_eq!(node_types(&nested_items(&a.items[1])[1].children), ["paragraph", "list"]);

    // Bullets under an enum.
    let b = list_starting_with(&lists, "NB1");
    assert!(b.ordered);
    assert_eq!(
        item_summary(&b.items),
        [("NB1 enum one", Some(1)), ("NB2 enum two", Some(2))]
    );
    assert_eq!(
        item_summary(nested_items(&b.items[1])),
        [("NB3 bullet in enum", None), ("NB4 bullet in enum", None)]
    );
    assert!(nested_lists(&b.items[1]).iter().all(|list| !list.ordered));

    // An enum under a bullet, started at 5 by a set rule.
    let c = list_starting_with(&lists, "NC1");
    assert_eq!(item_summary(&c.items), [("NC1 bullet with enum children", None)]);
    assert_eq!(
        item_summary(nested_items(&c.items[0])),
        [("NC2 enum at five", Some(5)), ("NC3 enum at six", Some(6))]
    );
    assert!(nested_lists(&c.items[0]).iter().all(|list| list.ordered));
    assert_eq!(node_types(&c.items[0].children), ["paragraph", "list"]);

    // An enum under a bullet, started at 5 by explicit markup.
    let d = list_starting_with(&lists, "ND1");
    assert_eq!(item_summary(&d.items), [("ND1 bullet with explicit numbers", None)]);
    assert_eq!(
        item_summary(nested_items(&d.items[0])),
        [("ND2 explicit five", Some(5)), ("ND3 follows five", Some(6))]
    );

    // An explicit `#list` call inside an item.
    let e = list_starting_with(&lists, "NE1");
    assert_eq!(item_summary(&e.items), [("NE1 explicit list inside", None)]);
    assert_eq!(node_types(&e.items[0].children), ["paragraph", "list"]);
    assert_eq!(
        item_summary(nested_items(&e.items[0])),
        [("NE2 explicit child", None), ("NE3 explicit child", None)]
    );

    // Every authored line of the lists, the quote's and the figure's
    // included, is in the document exactly once.
    let json = cnd_to_json(&cnd).expect("serialize");
    for token in [
        "NA1", "NA2", "NA3", "NA4", "NA5", "NA6", "NB1", "NB2", "NB3", "NB4", "NC1",
        "NC2", "NC3", "ND1", "ND2", "ND3", "NE1", "NE2", "NE3", "NF1", "NF2", "NF3",
        "NG2", "NG3", "NH1",
    ] {
        assert_eq!(json.matches(token).count(), 1, "{token} must appear exactly once");
    }

    // The quote holds its paragraph and its list.
    let quote = cnd
        .nodes
        .iter()
        .find_map(|node| match node {
            CndNode::Quote(quote) => Some(quote),
            _ => None,
        })
        .expect("a quote");
    assert_eq!(node_types(&quote.children), ["paragraph", "list"]);
    let f = list_starting_with(&lists, "NF2");
    assert_eq!(
        item_summary(&f.items),
        [("NF2 quote list item", None), ("NF3 quote list item", None)]
    );
}

#[test]
fn lists_in_floats_beside_open_lists_are_kept_once() {
    // A float is laid out wherever it fits, which can be while a list,
    // written elsewhere, spans the page. The list inside the float's figure
    // must not be taken for that list's nested content.
    for name in ["list_in_float_long.typ", "list_in_float_short.typ"] {
        let cnd = cnd_for_example(name);
        let counts = word_counts(&cnd);
        let last = if name == "list_in_float_long.typ" { 29 } else { 2 };
        let mut tokens = vec!["FLB1".to_string(), "FLB2".into(), "FLT1".into()];
        for i in 0..=last {
            tokens.push(format!("PA{i}"));
            tokens.push(format!("QA{i}"));
        }
        for token in tokens {
            assert_eq!(
                counts.get(&token).copied().unwrap_or(0),
                1,
                "{name}: {token} must appear exactly once"
            );
        }
        let texts = all_list_item_texts(&cnd);
        for token in ["FLB1", "FLB2", "FLT1"] {
            assert!(
                texts.iter().any(|text| text.contains(token)),
                "{name}: {token} must be carried by a list node"
            );
        }
        // The open lists' items hold their own paragraph only: the float's
        // list is not routed into whichever item is open where it is drawn.
        let open_items: Vec<&ListItem> = find_lists(&cnd.nodes)
            .into_iter()
            .flat_map(|list| list.items.iter())
            .filter(|item| {
                item_text(item).starts_with("PA") || item_text(item).starts_with("QA")
            })
            .collect();
        assert_eq!(open_items.len(), 2 * (last + 1), "{name}");
        for item in open_items {
            assert_eq!(
                node_types(&item.children),
                ["paragraph"],
                "{name}: {}",
                item_text(item)
            );
        }
    }
}

#[test]
fn lists_in_bare_floats_beside_open_lists_are_kept_once() {
    // Without a figure around it, nothing in the frames encloses the drawn
    // list: the float's tags close where it is written. The list open
    // around the drawn body is not what the float was written in.
    for (name, tokens) in [
        ("list_in_bare_float.typ", &["FLB1", "FLB2", "FLT1", "FLT2"][..]),
        ("list_in_bare_float_block.typ", &["FLB1"][..]),
    ] {
        let cnd = cnd_for_example(name);
        let counts = word_counts(&cnd);
        let texts = all_list_item_texts(&cnd);
        for token in tokens {
            assert_eq!(
                counts.get(*token).copied().unwrap_or(0),
                1,
                "{name}: {token} must appear exactly once"
            );
            assert!(
                texts.iter().any(|text| text.contains(token)),
                "{name}: {token} must be carried by a list node"
            );
        }
        for i in 0..30 {
            for prefix in ["PA", "QA"] {
                let token = format!("{prefix}{i}");
                if prefix == "QA" && name != "list_in_bare_float.typ" {
                    continue;
                }
                assert_eq!(
                    counts.get(&token).copied().unwrap_or(0),
                    1,
                    "{name}: {token} must appear exactly once"
                );
            }
        }
    }

    // The list nested in the float's own list stays its child.
    let cnd = cnd_for_example("list_in_bare_float.typ");
    let parent = find_lists(&cnd.nodes)
        .into_iter()
        .flat_map(|list| list.items.iter())
        .find(|item| item_text(item).contains("FLT1"))
        .expect("FLT1 item");
    assert!(
        nested_items(parent)
            .iter()
            .any(|child| item_text(child).contains("FLT2")),
        "FLT2 must be FLT1's child, not a list of its own"
    );
}

#[test]
fn a_float_paragraph_beside_an_open_list_is_kept() {
    let cnd = cnd_for_example("par_in_float_beside_list.typ");
    let counts = word_counts(&cnd);
    assert_eq!(counts.get("FPB1").copied().unwrap_or(0), 1, "FPB1 must appear once");
    assert!(
        paragraph_texts_in_order(&cnd.nodes)
            .iter()
            .any(|text| text.contains("FPB1")),
        "FPB1 must be a paragraph"
    );
}

#[test]
fn a_float_written_in_a_list_item_is_kept_once() {
    // The item carries the float's text; the float is written in the list,
    // so the list open where its body is drawn is a real ancestor.
    let cnd = cnd_for_example("float_in_list_item.typ");
    let counts = word_counts(&cnd);
    assert_eq!(counts.get("FIL1").copied().unwrap_or(0), 1, "FIL1 must appear once");
    // Its paragraph is a child of the item it is written in, drawn on an
    // earlier page than that item's body.
    let lists = outer_lists(&cnd.nodes);
    let list = list_starting_with(&lists, "First item");
    assert_eq!(list.items.len(), 3);
    let second = paragraph_values(&list.items[1].children);
    assert_eq!(second.len(), 2, "{second:?}");
    assert_eq!(second[0], "FIL1 aside written in an item.");
    assert!(second[1].starts_with("Second item"), "{second:?}");
}

#[test]
fn handbuilt_toc_emits_each_boxed_number_once() {
    // The number in a styled box is part of its grid cell's paragraph: it
    // must come out once, not once more as a paragraph of its own. The title
    // cells repeat headings, which stay nodes of their own.
    let cnd = cnd_for_example("handbuilt_toc.typ");
    let counts = word_counts(&cnd);
    for token in ["TP1", "TP2"] {
        assert_eq!(
            counts.get(token).copied(),
            Some(1),
            "{token} must appear exactly once"
        );
    }
    let headings = heading_texts(&cnd.nodes);
    assert_eq!(headings, ["TA1 first part", "TB1 second part"]);
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);
    for body in ["TA2 body.", "TB2 body."] {
        assert_eq!(
            paragraphs.iter().filter(|p| p.as_str() == body).count(),
            1,
            "{body:?} must be one paragraph: {paragraphs:?}"
        );
    }
}

#[test]
fn terms_never_swallow_paragraphs_that_start_like_them() {
    let cnd = cnd_for_example("terms_and_paragraphs.typ");
    let nodes = all_nodes(&cnd.nodes);
    let terms: Vec<(&str, &str)> = nodes
        .iter()
        .filter_map(|n| match n {
            CndNode::Terms(t) => Some(t),
            _ => None,
        })
        .flat_map(|t| {
            t.items
                .iter()
                .map(|i| (i.term.value.as_str(), first_paragraph(&i.children)))
        })
        .collect();
    assert_eq!(terms, [("Status", "accepted"), ("Owner", "someone")]);
    for item in find_terms(&cnd.nodes).iter().flat_map(|terms| terms.items.iter()) {
        assert_eq!(node_types(&item.children), ["paragraph"], "{:?}", item.term.value);
    }
    let paragraphs = paragraph_texts_in_order(&cnd.nodes);
    assert_eq!(
        paragraphs,
        [
            "Status of the rollout is still open, and this sentence stays.",
            "Owner wanted. This sentence stays as well.",
            "The owner field is set, and this sentence does not start with a term.",
        ]
    );
}

#[test]
fn list_item_children_are_realized_blocks() {
    let cnd = cnd_for_example("containers_lists.typ");
    let lists = outer_lists(&cnd.nodes);
    let bullets = list_starting_with(&lists, "First item.");
    assert!(!bullets.ordered);
    assert_eq!(
        item_summary(&bullets.items),
        [
            ("First item.", None),
            ("Second item, first paragraph.", None),
            ("Third item ends with a note.1", None),
        ]
    );
    assert_eq!(node_types(&bullets.items[0].children), ["paragraph"]);
    assert_eq!(node_types(&bullets.items[2].children), ["paragraph"]);

    let second = &bullets.items[1];
    assert_eq!(node_types(&second.children), ["paragraph", "paragraph", "list"]);
    assert_eq!(
        paragraph_values(&second.children),
        ["Second item, first paragraph.", "Second item, second paragraph."]
    );
    let CndNode::List(nested) = &second.children[2] else { unreachable!() };
    assert!(nested.ordered);
    assert_eq!(
        item_summary(&nested.items),
        [("Nested five.", Some(5)), ("Nested six.", Some(6))]
    );
    for item in &nested.items {
        assert_eq!(node_types(&item.children), ["paragraph"]);
    }
}

#[test]
fn nested_list_keeps_its_own_kind() {
    let cnd = cnd_for_example("containers_lists.typ");
    let lists = outer_lists(&cnd.nodes);
    let enumeration = list_starting_with(&lists, "Enum item with bullets:");
    assert!(enumeration.ordered);
    assert_eq!(
        item_summary(&enumeration.items),
        [("Enum item with bullets:", Some(1)), ("Second enum item.", Some(2))]
    );
    let first = &enumeration.items[0];
    assert_eq!(node_types(&first.children), ["paragraph", "list"]);
    let sub = nested_lists(first);
    assert_eq!(sub.len(), 1);
    assert!(!sub[0].ordered, "the sub-list under the enum item is a bullet list");
    assert_eq!(
        item_summary(&sub[0].items),
        [("Inner bullet one.", None), ("Inner bullet two.", None)]
    );
}

#[test]
fn term_item_splits_term_and_definition() {
    let cnd = cnd_for_example("containers_lists.typ");
    let terms = find_terms(&cnd.nodes);
    assert_eq!(terms.len(), 1);
    let items = &terms[0].items;
    assert_eq!(items.len(), 2);

    let latency = &items[0];
    assert_eq!(latency.term.value, "Latency");
    assert_eq!(node_types(&latency.children), ["paragraph", "paragraph"]);
    let values = paragraph_values(&latency.children);
    assert_eq!(values, ["The time a request waits.", "It is measured end to end [1]."]);
    for value in values {
        assert!(
            !value.contains("Latency") && !value.contains(':'),
            "the term and its separator stay out of the definition: {value:?}"
        );
    }

    assert_eq!(items[1].term.value, "Throughput");
    assert_eq!(paragraph_values(&items[1].children), ["The work done per second."]);
}

#[test]
fn list_markers_are_not_paragraphs() {
    for name in ["containers_lists.typ", "nested_lists.typ"] {
        let cnd = cnd_for_example(name);
        for node in all_nodes_full(&cnd) {
            if let CndNode::Paragraph(paragraph) = node {
                let value = paragraph.text.value.as_str();
                assert!(
                    !["•", "‣", "–", "1.", "2.", "5.", "6."].contains(&value),
                    "{name}: a list marker became a paragraph: {value:?}"
                );
            }
        }
    }
}

#[test]
fn an_inline_list_in_a_box_is_kept_once() {
    let cnd = cnd_for_example("containers_grids.typ");
    assert_eq!(occurrences(&cnd, "Boxed list entry."), 1);
    let sentence = all_nodes(&cnd.nodes)
        .into_iter()
        .find_map(|node| match node {
            CndNode::Paragraph(p) if p.text.value.starts_with("A sentence with") => {
                Some(p.text.value.as_str())
            }
            _ => None,
        })
        .expect("the sentence holding the box");
    assert!(sentence.contains("Boxed list entry."), "{sentence:?}");
    // The boxed list is the sentence's text, not a list of its own: the only
    // lists are the one in the quote's cell, the item holding a table and
    // the list in its cell (the note's list is in the pool), and no item is
    // left empty.
    let lists = find_lists(&cnd.nodes);
    assert_eq!(
        lists.iter().map(|list| item_text(&list.items[0])).collect::<Vec<_>>(),
        ["Quoted cell item one.", "Item holding a table:", "Itemized cell entry one."]
    );
    for list in lists {
        for item in &list.items {
            assert!(!item.children.is_empty(), "an empty item in {list:?}");
        }
    }
}
