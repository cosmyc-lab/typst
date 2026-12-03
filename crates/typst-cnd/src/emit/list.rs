//! Lists, enums and term lists.
//!
//! Each item's `children` are the blocks laid out in its body — paragraphs,
//! nested lists, code, tables… — which `convert::assemble` routes into it
//! from the realized layout. The nodes built here only hold the items, in
//! the order the list lays them out, with what the realized body does not
//! say: an enum item's number and a term.
//!
//! A list has no text of its own, so it captures no edge: a footnote or a
//! citation written in an item is an edge of the paragraph it sits in. A
//! term is a text of its own, read where it is laid out, at the start of its
//! description's paragraph (`Realized::term`): what is written in it is its
//! edges.

use typst_library::engine::Engine;
use typst_library::foundations::{Packed, Smart, StyleChain};
use typst_library::introspection::Introspector;
use typst_library::model::{EnumElem, EnumItem, ListElem, TermsElem};

use crate::emit::ancestry::SlotKind;
use crate::emit::convert::{self, NodeRecord};
use crate::emit::realized::Realized;
use crate::location::placeholder_location;
use crate::model::{
    ListItem as CndListItem, ListNode, RichText, TermItem as CndTermItem, TermsNode,
    TextSlot,
};

pub fn from_list(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    list: &Packed<ListElem>,
) -> typst_library::diag::SourceResult<(ListNode, NodeRecord)> {
    let record = convert::make_record(engine, introspector, &list.clone().pack())?;
    let mut node = ListNode::new(uuid::Uuid::new_v4(), placeholder_location());
    node.items = list.children.iter().map(|_| item(None)).collect();
    Ok((node, record))
}

pub fn from_enum(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    enum_: &Packed<EnumElem>,
    styles: StyleChain,
) -> typst_library::diag::SourceResult<(ListNode, NodeRecord)> {
    let record = convert::make_record(engine, introspector, &enum_.clone().pack())?;
    let mut node = ListNode::new(uuid::Uuid::new_v4(), placeholder_location());
    node.ordered = true;
    // The element is materialized: `start` and `reversed` hold the values
    // its styles gave them, a `#set enum(start: 5)` in a parent item
    // included.
    let start = enum_.start.get(styles);
    let reversed = enum_.reversed.get(styles);
    node.items = enum_numbers(enum_.children.iter(), start, reversed, styles)
        .into_iter()
        .map(|number| item(Some(number as i32)))
        .collect();
    Ok((node, record))
}

/// Convert a Typst definition list (`/ term: description`) into a
/// `TermsNode`. Each description's blocks are routed into its item.
///
/// A term is read as the page shows it; the `strong` the terms rule lays it
/// out in is presentation, no mark of it.
pub fn from_terms(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    terms: &Packed<TermsElem>,
    realized: &Realized,
) -> typst_library::diag::SourceResult<(TermsNode, NodeRecord)> {
    let packed = terms.clone().pack();
    let mut record = convert::make_record(engine, introspector, &packed)?;
    let slots: Vec<_> = packed
        .location()
        .map(|location| realized.item_slots(location))
        .unwrap_or_default()
        .iter()
        .filter(|slot| slot.kind() == SlotKind::TermDescription)
        .collect();
    let mut node = TermsNode::new(uuid::Uuid::new_v4(), placeholder_location());
    for (index, item) in terms.children.iter().enumerate() {
        let read = slots
            .get(index)
            .and_then(|slot| realized.term(engine, slot.location(), item.term.clone()));
        let term = match read {
            Some((term, mut edges)) => {
                edges.slot = TextSlot::Term(index);
                record.add_text(edges);
                term
            }
            None => RichText::plain(""),
        };
        node.items.push(CndTermItem { term, children: Vec::new() });
    }
    Ok((node, record))
}

fn item(number: Option<i32>) -> CndListItem {
    CndListItem { number, checked: None, children: Vec::new() }
}

/// The numbers an enum displays, following its layout: it starts at `start`
/// (1, or the item count when reversed), an item with an explicit number
/// (`5.` in markup) restarts the count there, and each item steps it by one.
fn enum_numbers<'a>(
    items: impl ExactSizeIterator<Item = &'a Packed<EnumItem>>,
    start: Smart<u64>,
    reversed: bool,
    styles: StyleChain,
) -> Vec<u64> {
    let count = items.len() as u64;
    let mut number = start.custom().unwrap_or(if reversed { count } else { 1 });
    items
        .map(|item| {
            number = item.number.get(styles).custom().unwrap_or(number);
            let current = number;
            number = if reversed {
                number.saturating_sub(1)
            } else {
                number.saturating_add(1)
            };
            current
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use typst_library::foundations::{Content, NativeElement};
    use typst_library::text::TextElem;

    use super::*;

    fn items(numbers: &[Option<u64>]) -> Vec<Packed<EnumItem>> {
        numbers
            .iter()
            .map(|number| {
                let mut item = EnumItem::new(TextElem::packed("x"));
                if let Some(number) = number {
                    item = item.with_number(Smart::Custom(*number));
                }
                let content: Content = item.pack();
                content.into_packed::<EnumItem>().unwrap()
            })
            .collect()
    }

    fn numbers(numbers: &[Option<u64>], start: Smart<u64>, reversed: bool) -> Vec<u64> {
        enum_numbers(items(numbers).iter(), start, reversed, StyleChain::default())
    }

    #[test]
    fn an_enum_counts_from_one() {
        assert_eq!(numbers(&[None, None, None], Smart::Auto, false), [1, 2, 3]);
    }

    #[test]
    fn an_enum_counts_from_its_start() {
        assert_eq!(numbers(&[None, None], Smart::Custom(5), false), [5, 6]);
        assert_eq!(numbers(&[None, None], Smart::Custom(0), false), [0, 1]);
    }

    #[test]
    fn an_explicit_number_restarts_the_count() {
        assert_eq!(
            numbers(&[None, Some(7), None, Some(2), None], Smart::Auto, false),
            [1, 7, 8, 2, 3]
        );
    }

    #[test]
    fn a_reversed_enum_counts_down_from_its_length() {
        assert_eq!(numbers(&[None, None, None], Smart::Auto, true), [3, 2, 1]);
        assert_eq!(numbers(&[None, None], Smart::Custom(10), true), [10, 9]);
        assert_eq!(numbers(&[None, Some(4), None], Smart::Auto, true), [3, 4, 3]);
    }

    #[test]
    fn a_reversed_count_stops_at_zero() {
        assert_eq!(numbers(&[None, None, None], Smart::Custom(1), true), [1, 0, 0]);
    }

    #[test]
    fn an_empty_enum_has_no_numbers() {
        assert!(numbers(&[], Smart::Auto, false).is_empty());
    }
}
