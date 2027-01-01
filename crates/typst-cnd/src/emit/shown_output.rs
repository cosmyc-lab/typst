//! What the show rule of a code block prints beside the code.
//!
//! A manual or a course runs the code it shows: its show rule prints the
//! block, then what the code makes. All of it is laid out inside the code
//! block's own element, whose paragraphs are otherwise its listing, printed
//! by the `code` node. The listing is known by the lines Typst made of the
//! code or, when a rule writes them again from the text, by its words: it
//! repeats the code, with line numbers or the name of its language.

use std::cell::Cell;
use std::ops::ControlFlow;

use rustc_hash::FxHashSet;
use typst_library::foundations::{
    Content, NativeElement, SequenceElem, StyleChain, StyledElem,
};
use typst_library::layout::{BoxElem, GridElem};
use typst_library::math::EquationElem;
use typst_library::model::{
    EnumElem, FigureElem, HeadingElem, ListElem, ParElem, QuoteElem, TableElem, TermsElem,
};
use typst_library::text::RawElem;
use typst_library::visualize::ImageElem;

use typst_syntax::Span;

use crate::emit::ancestry::body_spans;
use crate::emit::extract;

/// The code of an open code block.
pub struct Listing {
    /// The spans of its lines, which a rule that lays them out keeps.
    spans: FxHashSet<Span>,
    /// Its text, without spaces nor numbers (see [`solid`]).
    solid: String,
    /// Its words, numbers aside.
    words: FxHashSet<String>,
    /// What its language is called.
    names: Vec<String>,
    /// How many letters its words have, and how many of them were met so far:
    /// once all are, the same words said again are what the code prints.
    letters: usize,
    met: Cell<usize>,
    /// Its lines, without their spaces.
    lines: Vec<String>,
}

impl Listing {
    /// The listing of `inner`, for a block of code.
    pub fn of(inner: &Content) -> Option<Self> {
        let raw = inner.to_packed::<RawElem>()?;
        let styles = StyleChain::default();
        if !raw.block.get(styles) {
            return None;
        }
        let mut spans = FxHashSet::default();
        for line in raw.lines.iter().flatten() {
            spans.extend(body_spans(&line.body));
        }
        let lang = raw.lang.get_cloned(styles).unwrap_or_default();
        Some(Self::new(&extract::extract_text(inner), &lang, spans))
    }

    fn new(text: &str, lang: &str, spans: FxHashSet<Span>) -> Self {
        let mut names: Vec<String> = RawElem::languages()
            .into_iter()
            .filter(|(_, tags)| tags.iter().any(|tag| tag.eq_ignore_ascii_case(lang)))
            .map(|(name, _)| name.to_lowercase())
            .collect();
        names.push(lang.to_lowercase());
        Self {
            spans,
            solid: solid(text),
            words: words(text).map(str::to_owned).collect(),
            letters: words(text).map(str::len).sum(),
            names,
            met: Cell::new(0),
            lines: text.lines().map(solid).collect(),
        }
    }

    /// Whether `inner`, laid out in the code block, is an output of the show
    /// rule and no part of the listing.
    pub fn is_output(&self, inner: &Content) -> bool {
        let elem = inner.elem();
        let is_block = elem == ListElem::ELEM
            || elem == EnumElem::ELEM
            || elem == TermsElem::ELEM
            || elem == FigureElem::ELEM && has_caption(inner)
            || elem == QuoteElem::ELEM
            || elem == HeadingElem::ELEM
            || elem == EquationElem::ELEM && is_block_equation(inner);
        // A listing may be laid out in tables, one a line.
        let is_text = [ParElem::ELEM, RawElem::ELEM, TableElem::ELEM, FigureElem::ELEM]
            .contains(&elem);
        if !(is_block || is_text) {
            return false;
        }
        // Code in a paragraph is met on its own.
        let is_met_here = elem == RawElem::ELEM
            || inner
                .to_packed::<ParElem>()
                .is_some_and(|par| !extract::holds_code(&par.body));
        let holds_line = self.holds_line(inner);
        if holds_line || extract::holds_code_lines(inner) {
            if holds_line && is_met_here {
                self.meet(&extract::extract_text(inner));
            }
            return false;
        }
        // A block has a form that the code does not have, whatever its words.
        if is_block {
            return true;
        }
        // A paragraph that lays out boxes alone, or a grid, says what they
        // hold: each is looked at on its own.
        if elem == ParElem::ELEM && holds::<GridElem>(inner) {
            let mut free = Vec::new();
            free_parts(inner, &mut free);
            let has_text =
                |part: &Content| !extract::extract_text(part).trim().is_empty();
            if !free.iter().any(has_text) || free.iter().any(holds::<GridElem>) {
                return false;
            }
        }
        // Not the supplement of a figure, which prints none without a caption.
        let text = match inner.to_packed::<FigureElem>() {
            Some(figure) => extract::extract_text(&figure.body),
            None => extract::extract_text(inner),
        };
        // What a table or a figure holds is met in it.
        if is_met_here { !self.hears(&text) } else { !self.repeats(&text) }
    }

    /// Whether `text` is of the listing, which then has said it. The number
    /// of a line is none of its words.
    fn hears(&self, text: &str) -> bool {
        let repeats = self.repeats(text);
        if repeats && numbers(text).is_none() {
            self.meet(text);
        }
        repeats
    }

    /// Note the words of the code that `text`, a part of the listing, says.
    fn meet(&self, text: &str) {
        let said: usize = words(text)
            .filter(|word| self.words.contains(*word))
            .map(str::len)
            .sum();
        self.met.set(self.met.get() + said);
    }

    /// Whether all of the listing was met.
    fn is_over(&self) -> bool {
        self.letters > 0 && self.met.get() >= self.letters
    }

    /// Whether a line of the code, as Typst made it, stands in `inner`.
    fn holds_line(&self, inner: &Content) -> bool {
        inner
            .traverse(&mut |element: Content| {
                if self.spans.contains(&element.span()) {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            })
            .is_break()
    }

    /// Whether these words are the listing's own: some of the code, the
    /// numbers of its lines, the name of its language.
    fn repeats(&self, text: &str) -> bool {
        let text = text.trim();
        // An icon is drawn with a glyph of its font.
        if text.chars().filter(|c| c.is_alphanumeric()).count() < 2
            && !text.contains(|c: char| c.is_ascii_digit())
        {
            return true;
        }
        // "Shell" stands for "Bourne Again Shell (bash)".
        let lower = text.to_lowercase();
        let is_name = |name: &String| *name == lower || words(name).any(|w| w == lower);
        if self.names.iter().any(is_name) {
            return true;
        }
        // Numbers may start at any, or follow the line they count.
        if let Some(numbers) = numbers(text) {
            return !self.is_over()
                || numbers.iter().all(|n| (1..=self.lines.len()).contains(n));
        }
        // A rule may write the code again from its text, with a mark on it.
        let said = solid(text);
        if self.is_over() {
            // A line without a word may come last.
            return words(text).next().is_none() && self.lines.contains(&said);
        }
        !said.is_empty() && self.solid.contains(&said) || {
            let mut said = words(text).peekable();
            said.peek().is_some() && said.all(|word| self.words.contains(word))
        }
    }
}

/// The numbers that `text` is made of, if it is of nothing else.
fn numbers(text: &str) -> Option<Vec<usize>> {
    text.split_whitespace()
        .map(|word| word.trim_end_matches(['.', ':', ')']).parse().ok())
        .collect()
}

/// Whether a figure has a caption that says something: a package draws each
/// line of a listing as a figure, to give it a label.
pub fn has_caption(inner: &Content) -> bool {
    let Some(figure) = inner.to_packed::<FigureElem>() else { return false };
    let caption = figure.caption.get_ref(StyleChain::default());
    caption
        .as_ref()
        .is_some_and(|caption| !extract::extract_text(&caption.body).trim().is_empty())
}

/// Whether `inner`, laid out in a listing, is a figure that shows nothing but
/// a line of it.
pub fn is_line(inner: &Content) -> bool {
    inner.is::<FigureElem>() && !has_caption(inner) && !holds::<ImageElem>(inner)
}

/// `text` without its spaces, which a listing drops or adds, nor the number
/// of a line, which may touch the word after it.
fn solid(text: &str) -> String {
    text.split_whitespace()
        .map(|word| word.trim_start_matches(|c: char| c.is_ascii_digit()))
        .collect()
}

/// The words of `text`, whatever stands between them, numbers aside.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.contains(char::is_alphabetic))
}

fn is_block_equation(inner: &Content) -> bool {
    inner
        .to_packed::<EquationElem>()
        .is_some_and(|equation| equation.block.get(StyleChain::default()))
}

/// The parts of the paragraph `inner` that are in no box.
fn free_parts(inner: &Content, out: &mut Vec<Content>) {
    if let Some(par) = inner.to_packed::<ParElem>() {
        free_parts(&par.body, out);
    } else if let Some(sequence) = inner.to_packed::<SequenceElem>() {
        sequence.children.iter().for_each(|child| free_parts(child, out));
    } else if let Some(styled) = inner.to_packed::<StyledElem>() {
        free_parts(&styled.child, out);
    } else if !inner.is::<BoxElem>() {
        out.push(inner.clone());
    }
}

/// Whether a `T` stands in `inner`.
fn holds<T: NativeElement>(inner: &Content) -> bool {
    inner
        .traverse(&mut |element: Content| {
            if element.is::<T>() {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .is_break()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_its_numbers_and_its_language_are_the_listing() {
        let code =
            || Listing::new("Hello *world*\n#let a = 1", "typ", FxHashSet::default());
        for text in [
            "Hello *world*",
            "1 Hello *world* 2 #let a = 1",
            "1Hello *world* 2#let a = 1",
            "1 | Hello·*world*",
            "1 2",
            "Typst",
            "…",
        ] {
            assert!(code().repeats(text), "{text}");
        }
        for text in ["Result: 42", "Hello to all", "Tokyo"] {
            assert!(!code().repeats(text), "{text}");
        }
    }

    #[test]
    fn the_same_words_after_the_listing_are_the_output() {
        let code = Listing::new("Hello world\n1 + 1", "typ", FxHashSet::default());
        for line in ["1", "Hello world", "2", "1 + 1"] {
            assert!(code.hears(line), "{line}");
        }
        for line in ["Hello world", "3"] {
            assert!(!code.repeats(line), "{line}");
        }
    }
}
