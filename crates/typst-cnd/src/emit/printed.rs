//! Last touches on the tree of nodes, from what the page prints.
//!
//! - A theorem package sets a statement in a figure with no caption and
//!   prints its number itself, "Theorem 2.1", with a counter of its own. The
//!   figure's own counter then says another number, which no reader sees:
//!   the printed one is taken ([`settle_numbers`]).
//! - A package decorates its callouts with pictures of its own files, which
//!   say nothing without an `alt` and are no file of the document
//!   ([`drop_package_pictures`]).

use crate::model::{CndNode, FigureNode};

/// What a function shows for itself, when a figure's `numbering` returns one
/// for the package to call later.
const FUNCTION: &str = "(..) => ..";

/// Give each figure in `nodes` without a caption the number its body opens
/// with after its own word, and none when that word opens it alone.
pub fn settle_numbers(nodes: &mut [CndNode]) {
    crate::model::walk_mut(nodes, &mut |node| {
        let CndNode::Figure(figure) = node else { return };
        if figure.caption.is_none()
            && let Some(rest) = after_word(figure)
        {
            let number = printed_number(&rest);
            figure.numbering =
                figure.numbering.take().zip(number).map(|(mut numbering, number)| {
                    numbering.value = number;
                    numbering
                });
        }
        if figure.numbering.as_ref().is_some_and(|own| own.value == FUNCTION) {
            figure.numbering = None;
        }
    });
}

/// The word that follows the figure's own at the start of its body, when
/// its body starts with that.
fn after_word(figure: &FigureNode) -> Option<String> {
    let name = figure.numbering.as_ref()?.name.as_deref()?;
    let CndNode::Paragraph(first) = figure.children.first()? else { return None };
    let words: Vec<&str> = first.text.value.split_whitespace().collect();
    let count = name.split_whitespace().count();
    let (title, rest) = words.split_at_checked(count)?;
    let ends = ['.', ':'];
    let title = title.join(" ").trim_end_matches(ends).to_lowercase();
    (count > 0 && title == name.to_lowercase())
        .then(|| rest.first().copied().unwrap_or_default().into())
}

/// `word` as a number, "2.1" or "A.3", without the punctuation after it.
fn printed_number(word: &str) -> Option<String> {
    let number = word.trim_end_matches(['.', ':', ',', ')', '—', '–']);
    let is_part = |part: &str| {
        let digits = part.chars().all(|c| c.is_ascii_digit());
        let letter = part.chars().count() == 1 && part.chars().all(char::is_alphabetic);
        !part.is_empty() && (digits || letter)
    };
    (number.contains(|c: char| c.is_ascii_digit()) && number.split('.').all(is_part))
        .then(|| number.into())
}

/// Remove from `nodes` every picture of a package that has no `alt`, but
/// those a figure presents.
pub fn drop_package_pictures(nodes: &mut Vec<CndNode>) {
    nodes.retain_mut(|node| {
        if let CndNode::Image(image) = node {
            let of_package =
                image.path.as_deref().is_some_and(|path| path.starts_with('@'));
            return !of_package || image.alt.is_some();
        }
        if !matches!(node, CndNode::Figure(figure) if figure.children.len() == 1) {
            node.child_lists_mut().into_iter().for_each(drop_package_pictures);
        }
        true
    });
}
