//! Lists and tables that a show rule lays out its own way.
//!
//! A list's items and a table's cells are filled with what is laid out in
//! them, which Typst's own layout marks. A show rule may do without it:
//! `show list: it => stack(..)`, or a table made again with other settings
//! (`show table: it => table(fill: .., ..it.children)`). The element is then
//! still there, with nothing in its items, and what the page shows stands
//! next to it. Such an element is settled here, by what its rule laid out:
//!
//! - another list or table: that one is the node, the first one is not;
//! - one block for each item: each is that item's content;
//! - anything else: those blocks stand for themselves, in no list;
//! - text of the paragraph around it: the list is a node, which holds its
//!   items as they are written, since that paragraph leaves them out;
//! - nothing: no node.

use rustc_hash::{FxHashMap, FxHashSet};
use typst_library::foundations::{Content, NativeElement};
use typst_library::introspection::Location;
use typst_library::layout::GridElem;
use typst_library::model::{EnumElem, ListElem, TableElem, TermsElem};

use crate::emit::ancestry::Ancestry;
use crate::emit::convert::{self, Records, Synthetic};
use crate::emit::extract::extract_text;
use crate::model::{CndNode, RichText};

/// What becomes of each list or table laid out by a show rule.
#[derive(Debug, Default)]
pub struct Restyled {
    /// Those that are no node.
    pub dropped: FxHashSet<Location>,
    /// Those that hold their items as they are written.
    pub written: FxHashSet<Location>,
    /// The blocks that are each an item of a list, in order, by that list.
    pub items: FxHashMap<Location, Vec<Location>>,
}

/// Settle every such element of `items`, which are in reading order.
pub fn settle(items: &[(Location, Content)], ancestry: &Ancestry) -> Restyled {
    let mut inside: FxHashMap<Location, Vec<&(Location, Content)>> = FxHashMap::default();
    for item in items {
        for owner in ancestry.restyled_around(item.0) {
            inside.entry(*owner).or_default().push(item);
        }
    }
    let mut restyled = Restyled::default();
    for (location, content) in items {
        let location = *location;
        let count = item_count(content);
        let is_table = content.is::<TableElem>();
        if (count.is_none() && !is_table)
            || !ancestry.item_slots(location).is_empty()
            || ancestry.cell_slot_count(location) > 0
        {
            continue;
        }
        let Some(blocks) = inside.get(&location) else {
            if ancestry.is_in_par(location) && !is_table {
                restyled.written.insert(location);
            } else if count != Some(0) {
                restyled.dropped.insert(location);
            }
            continue;
        };
        let direct = |block: &&&(Location, Content)| {
            ancestry.restyled_around(block.0).first() == Some(&location)
        };
        let blocks: Vec<Location> =
            if blocks.iter().any(|(_, block)| item_count(block).is_some()) {
                Vec::new()
            } else {
                blocks.iter().filter(direct).map(|block| block.0).collect()
            };
        if Some(blocks.len()) == count {
            restyled.items.insert(location, blocks);
        } else {
            restyled.dropped.insert(location);
        }
    }
    restyled
}

/// How many items a list, an enum or a term list has; `None` for another
/// element. A term list's blocks print its terms, so they are never items.
fn item_count(content: &Content) -> Option<usize> {
    if let Some(list) = content.to_packed::<ListElem>() {
        Some(list.children.len())
    } else if let Some(enum_) = content.to_packed::<EnumElem>() {
        Some(enum_.children.len())
    } else {
        content.is::<TermsElem>().then_some(usize::MAX)
    }
}

/// Whether `inner` may be laid out by a show rule of its own as described
/// above: a list, a term list, a table.
pub fn may_be_restyled(inner: &Content) -> bool {
    let elem = inner.elem();
    item_count(inner).is_some() || elem == TableElem::ELEM
}

/// Whether what is laid out in a restyled element is looked at: what may be
/// a node, or a grid.
pub fn is_grid(inner: &Content) -> bool {
    inner.elem() == GridElem::ELEM
}

/// Give each item of `node`, the list `content`, the text it is written
/// with.
pub fn write_items(content: &Content, node: &mut CndNode) -> Records {
    let mut synthetic = Synthetic::new(content.location());
    let mut paragraph = |body: &Content| {
        let text = extract_text(body);
        let text = text.trim();
        (!text.is_empty()).then(|| {
            synthetic
                .paragraph_with(RichText::plain(text), convert::unrealized_edges(body))
        })
    };
    match node {
        CndNode::List(list) => {
            let bodies: Vec<&Content> =
                if let Some(elem) = content.to_packed::<ListElem>() {
                    elem.children.iter().map(|item| &item.body).collect()
                } else if let Some(elem) = content.to_packed::<EnumElem>() {
                    elem.children.iter().map(|item| &item.body).collect()
                } else {
                    Vec::new()
                };
            for (item, body) in list.items.iter_mut().zip(bodies) {
                item.children.extend(paragraph(body));
            }
        }
        CndNode::Terms(terms) => {
            let Some(elem) = content.to_packed::<TermsElem>() else {
                return Records::default();
            };
            for (item, written) in terms.items.iter_mut().zip(&elem.children) {
                item.term = RichText::plain(extract_text(&written.term).trim());
                item.children.extend(paragraph(&written.description));
            }
        }
        _ => {}
    }
    Records { own: Vec::new(), synthetic: synthetic.records }
}

/// What an item laid out as `nodes` holds: for a grid of a marker and a
/// body, the body.
pub fn without_marker(mut nodes: Vec<CndNode>) -> Vec<CndNode> {
    let [CndNode::Layout(layout)] = nodes.as_mut_slice() else { return nodes };
    let marker = match layout.cells.first().map(|cell| cell.children.as_slice()) {
        Some([]) => true,
        Some([CndNode::Paragraph(par)]) => is_marker(par.text.value.trim()),
        _ => false,
    };
    if marker && layout.cells[1..].iter().any(|cell| !cell.children.is_empty()) {
        return layout.cells.drain(1..).flat_map(|cell| cell.children).collect();
    }
    nodes
}

/// Whether `text` is a bullet or a number: `•`, `–`, `2.`, `(a)`.
fn is_marker(text: &str) -> bool {
    let core = text.trim_matches(|c: char| !c.is_alphanumeric());
    text.chars().count() <= 6
        && (core.is_empty() || (core.len() < text.len() && core.chars().count() <= 4))
}

#[cfg(test)]
mod tests {
    use super::is_marker;

    #[test]
    fn a_marker_is_a_bullet_or_a_number_with_its_sign() {
        for text in ["•", "–", "2.", "(a)", "iv)", "[12]"] {
            assert!(is_marker(text), "{text}");
        }
        for text in ["Yes", "2021", "Python", "a word."] {
            assert!(!is_marker(text), "{text}");
        }
    }
}
