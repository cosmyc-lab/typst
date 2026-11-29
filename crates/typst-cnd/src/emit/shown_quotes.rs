//! The quotation marks the page shows, read off the laid-out text.
//!
//! A smart quote (`"`, `'`) is resolved by Typst at layout: the language,
//! the region, the nesting, the `smartquote` settings and the character
//! before it decide the glyphs. Realization keeps no style chain with a
//! paragraph, so the text a walk reads holds the unresolved element and its
//! straight fallback. The laid-out frames hold the answer, and every glyph
//! of a smart quote carries the span of its element: this module records,
//! for each enclosing text (a paragraph, a heading, a quote, a list, a
//! footnote's entry...) and each span, the text the page shows, in layout
//! order. A span laid out in several texts (a function called twice, an
//! outline entry repeating a heading) is thus read in the text asking.
//!
//! The record is built while the frames are walked ([`ShownQuotes::record`])
//! and handed to the extraction through a thread-local ([`install`]), as
//! extraction is called from many places with no shared context. The text
//! asking is named the same way ([`within`]); outside any scope, and for a
//! quote the layout did not show there, the straight quote is kept.
//!
//! Extraction functions read these thread-locals: they must never be
//! `#[comemo::memoize]`d, a cached result would ignore the record.

use std::cell::RefCell;

use ecow::EcoString;
use rustc_hash::FxHashMap;
use typst_library::introspection::Location;
use typst_library::text::{Glyph, TextItem};
use typst_syntax::Span;

/// For each enclosing text and span, the texts the page shows, in layout
/// order.
#[derive(Debug, Default)]
pub struct ShownQuotes {
    by_scope: FxHashMap<(Location, Span), Vec<EcoString>>,
    /// The span the last recorded glyph belonged to, to put back together a
    /// quote a font fallback split across two runs.
    last: Option<Span>,
}

impl ShownQuotes {
    /// Record what a run of laid-out text shows for each span its glyphs
    /// carry, under each of the `scopes` it is laid out in.
    ///
    /// A glyph at offset zero of its span's text starts a new written
    /// element: two quotes of one span that touch (a function called twice
    /// in a row) are two entries, and a quote split across two runs is one.
    pub fn record(&mut self, item: &TextItem, scopes: &[Location]) {
        if scopes.is_empty() {
            return;
        }
        // Glyphs of a right-to-left run come in visual order: read them in
        // the order of the text.
        let mut glyphs: Vec<&Glyph> = item.glyphs.iter().collect();
        if !glyphs.is_sorted_by_key(|glyph| glyph.range.start) {
            glyphs.sort_by_key(|glyph| glyph.range.start);
        }
        let mut index = 0;
        while index < glyphs.len() {
            let (span, offset) = glyphs[index].span;
            let mut end = index;
            let mut range = glyphs[index].range();
            while end + 1 < glyphs.len() {
                let next = glyphs[end + 1];
                let starts_anew =
                    next.span.1 == 0 && next.range.start != glyphs[end].range.start;
                if next.span.0 != span || starts_anew {
                    break;
                }
                end += 1;
                let next = next.range();
                range = range.start.min(next.start)..range.end.max(next.end);
            }
            index = end + 1;

            let continued = offset != 0 && self.last == Some(span);
            self.last = Some(span);
            let Some(text) = item.text.get(range) else { continue };
            if span.is_detached() {
                continue;
            }
            for &scope in scopes {
                match self.by_scope.get_mut(&(scope, span)) {
                    Some(entries) if continued => {
                        if let Some(last) = entries.last_mut() {
                            last.push_str(text);
                        }
                    }
                    // The spaces between words are not quotes; a no-break or
                    // narrow space may be (the start of `"\u{202f}»"`).
                    _ if !continued && !text.chars().all(|c| c.is_ascii_whitespace()) => {
                        self.by_scope.entry((scope, span)).or_default().push(text.into());
                    }
                    _ => {}
                }
            }
        }
    }

    fn get(&self, scope: Location, span: Span, nth: usize) -> Option<&EcoString> {
        self.by_scope.get(&(scope, span))?.get(nth)
    }
}

thread_local! {
    static SHOWN: RefCell<Option<ShownQuotes>> = const { RefCell::new(None) };
    static SCOPES: RefCell<Vec<Location>> = const { RefCell::new(Vec::new()) };
}

/// Make `shown` the record extraction reads, until the guard is dropped.
pub fn install(shown: ShownQuotes) -> Installed {
    Installed(SHOWN.with(|slot| slot.borrow_mut().replace(shown)))
}

/// Keeps a [`ShownQuotes`] installed; restores the previous one on drop.
#[must_use]
pub struct Installed(Option<ShownQuotes>);

impl Drop for Installed {
    fn drop(&mut self) {
        let previous = self.0.take();
        SHOWN.with(|slot| *slot.borrow_mut() = previous);
    }
}

/// Name the texts the extraction that follows reads: the quotes it asks for
/// are looked up under each of `scopes`, in order, until the guard is
/// dropped.
pub fn within(scopes: &[Location]) -> Scoped {
    Scoped(
        SCOPES.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), scopes.to_vec())),
    )
}

/// Keeps scopes named; restores the previous ones on drop.
#[must_use]
pub struct Scoped(Vec<Location>);

impl Drop for Scoped {
    fn drop(&mut self) {
        let previous = std::mem::take(&mut self.0);
        SCOPES.with(|slot| *slot.borrow_mut() = previous);
    }
}

/// The text the page shows for the `nth` smart quote written at `span` in
/// the scope being read, or `None` when no record is installed, no scope is
/// named or the layout showed nothing there.
pub fn shown(span: Span, nth: usize) -> Option<EcoString> {
    if span.is_detached() {
        return None;
    }
    SHOWN.with(|shown| {
        let shown = shown.borrow();
        let shown = shown.as_ref()?;
        SCOPES.with(|scopes| {
            scopes
                .borrow()
                .iter()
                .find_map(|&scope| shown.get(scope, span, nth).cloned())
        })
    })
}
