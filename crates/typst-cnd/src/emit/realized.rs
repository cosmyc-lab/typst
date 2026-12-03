//! The realized paragraphs of the document, as their texts are read.
//!
//! Every text is read from what realization made of it, never from the
//! content as written: a reference renders its supplement and number, a
//! `context` block its value, a footnote its marker, a text show rule its
//! replacement. Two kinds of content are not realized where they are met,
//! and are taken from the paragraph realization made of them instead:
//!
//! - an inline `box`'s body. The paragraph holding the box keeps it as
//!   written; with `Feature::CndSemantics` the body is realized into a
//!   paragraph of its own, which the enclosing one covers (see
//!   `Ancestry::covering_par`). That paragraph's body is spliced in where
//!   the box sits ([`Realized::paragraph_body`]).
//! - a label text: a heading's text, a figure's caption, a term, a block
//!   quote's attribution, an admonition's printed title. Its realized
//!   paragraphs are absorbed (see `Ancestry::is_absorbed`): no paragraph
//!   node, but the text of their owner ([`Realized::label`]). What a show
//!   rule puts before the text — a heading's numbering, a caption's
//!   supplement and number, an attribution's dash — is left out by
//!   structure (see `extract::prefix_len`).
//!
//! A show rule on the label's own element may also lay it out with pieces
//! of its own: a template that writes `[-- ] + it.body + [ (1) --]` for a
//! caption, `block[§ #it.body ¶]` for a heading, or `[---]` and no space
//! before an attribution. Such text is told apart structurally: after
//! Typst's own prefix is cut out, a leaf at either edge outside the
//! authored text that lays out text is either a text show rule's
//! replacement of an authored word — realization revokes that rule over
//! its output (`Style::Revocation`) — or the element rule's decoration.
//! Only decoration makes the label trimmed to what the authored content
//! gave: from the first leaf that comes from it to the last
//! (`extract::authored_range`), numbered or not, and a paragraph of the
//! label holding none of it is dropped. A leaf comes from it when its span
//! is one of the authored content's, or when it is the tag of an element
//! that is; the text between keeps whatever realization made of it (a
//! rendered reference, a `context` value, a text show rule's replacement),
//! and a replacement touching the range at either edge — the label's first
//! or last word replaced — is kept with it. Under Typst's own rules nothing
//! more than the prefix is ever left out. Either way, `== About ACME` with
//! `show "ACME": [Acme Corp]` reads "About Acme Corp".
//!
//! The known limits, all accepted, come from a decoration that a text
//! show rule's output makes or replaces:
//!
//! - a decoration whose only text is itself a text show rule's output
//!   (`block[SEC #it.body]` with `show "SEC": [Sec.]`) is in a revoked
//!   style like any replacement: nothing marks it as decoration, and the
//!   label keeps it;
//! - a replacement ending in a space, next to the decoration
//!   (`block[SEC #it.body ¶]` with `show "SEC": [Sec. ]`), takes the place
//!   of the rule's own space: it touches the authored text and is kept with
//!   it ("Sec. body", the `¶` left out);
//! - under a decorating rule, a paragraph of the label made only of a
//!   replacement holds no authored leaf, and is dropped;
//! - a label replaced whole by a text show rule holds no authored leaf, so
//!   its range cannot be found and it keeps the decoration.
//!
//! A label a show rule lays out inline (`show figure.caption: it => [..]`)
//! opens inside a paragraph rather than in one of its own: it is read from
//! the range its tag bounds there, and that paragraph leaves the range out
//! ([`Realized::paragraph_body`]), so each edge sits on one text.
//!
//! An inline box whose body holds a block (a list, a term list, a table)
//! or several paragraphs is not spliced: the paragraph holding it keeps
//! the body as written, its edges span-less.

use std::cell::RefCell;

use ecow::EcoString;
use rustc_hash::{FxHashMap, FxHashSet};
use typst_library::engine::Engine;
use typst_library::foundations::{
    Content, NativeElement, Packed, PlainText, SequenceElem, StyledElem,
};
use typst_library::introspection::{Introspector, Location, TagElem};
use typst_library::math::EquationElem;
use typst_library::model::{FigureCaption, ParElem};
use typst_syntax::Span;

use crate::emit::ancestry::Ancestry;
use crate::emit::convert::{self, TextRecord};
use crate::emit::extract::{self, Extracted, Reading};
use crate::model::RichText;

/// The document's realized paragraphs, inline boxes spliced in, and the
/// label texts read from them.
pub struct Realized<'a> {
    ancestry: &'a Ancestry,
    /// Each paragraph's body, every inline box it covers spliced in.
    bodies: FxHashMap<Location, Content>,
    /// The body of each paragraph that holds a label read on its own (a
    /// caption a show rule lays out inline), that label cut out (see
    /// [`Realized::paragraph_body`]).
    cut_bodies: FxHashMap<Location, Content>,
    /// The paragraphs spliced into the paragraph covering them.
    spliced: FxHashSet<Location>,
    /// Each figure's realized caption, by the figure's location: its
    /// supplement, number and separator as resolved.
    captions: FxHashMap<Location, Packed<FigureCaption>>,
    /// The paragraph each block quote's attribution is laid out in, by the
    /// quote.
    attributions: FxHashMap<Location, Location>,
    /// The document's language: a text's is written only where it differs.
    doc_lang: EcoString,
    /// The text of each paragraph kept as a node, read when it was told
    /// apart from those that are not, until its node takes it.
    extracted: RefCell<FxHashMap<Location, Extracted>>,
}

impl<'a> Realized<'a> {
    #[typst_macros::time(name = "cnd realized paragraphs")]
    pub fn new(
        introspector: &dyn Introspector,
        ancestry: &'a Ancestry,
        doc_lang: EcoString,
    ) -> Self {
        let mut pars: FxHashMap<Location, (Span, Content)> = FxHashMap::default();
        let mut covered: FxHashMap<Location, Vec<Location>> = FxHashMap::default();
        for elem in introspector.query(&ParElem::ELEM.select()) {
            let Some(location) = elem.location() else { continue };
            let Some(par) = elem.to_packed::<ParElem>() else { continue };
            if let Some(parent) = ancestry.covering_par(location)
                && ancestry.is_box_body(location)
            {
                covered.entry(parent).or_default().push(location);
            }
            pars.insert(location, (elem.span(), par.body.clone()));
        }
        let mut splicer = Splicer {
            pars: &pars,
            covered: &covered,
            bodies: FxHashMap::default(),
            spliced: FxHashSet::default(),
        };
        // Each paragraph's body is a function of the paragraphs it covers
        // alone, so the order they are spliced in does not matter.
        let locations: Vec<Location> = pars.keys().copied().collect();
        for location in locations {
            splicer.body(location);
        }
        let Splicer { bodies, spliced, .. } = splicer;

        // A label laid out inline is read from its range: the paragraph
        // holding it leaves it out, so its text and edges are on one text.
        let mut ranges: FxHashMap<Location, Vec<Location>> = FxHashMap::default();
        for (owner, par, tag) in ancestry.label_ranges() {
            if ancestry.label_pars(owner).is_empty() {
                ranges.entry(par).or_default().push(tag);
            }
        }
        let cut_bodies = ranges
            .into_iter()
            .filter_map(|(par, tags)| {
                Some((par, extract::cut_tag_ranges(bodies.get(&par)?, &tags)))
            })
            .collect();

        let mut captions = FxHashMap::default();
        for elem in introspector.query(&FigureCaption::ELEM.select()) {
            let Some(caption) = elem.to_packed::<FigureCaption>() else { continue };
            if let Some(Some(figure)) = caption.figure_location {
                captions.entry(figure).or_insert_with(|| caption.clone());
            }
        }
        Self {
            ancestry,
            bodies,
            cut_bodies,
            spliced,
            captions,
            attributions: FxHashMap::default(),
            doc_lang,
            extracted: RefCell::default(),
        }
    }

    /// Keep the text read off the paragraph at `location` for its node.
    pub fn keep_extracted(&mut self, location: Location, extracted: Extracted) {
        self.extracted.get_mut().insert(location, extracted);
    }

    /// The text kept for the paragraph at `location`, handed over once.
    pub fn take_extracted(&self, location: Location) -> Option<Extracted> {
        self.extracted.borrow_mut().remove(&location)
    }

    /// The body of the paragraph at `location` as a paragraph node reads
    /// it: every inline box it covers spliced in, any label laid out inline
    /// in it cut out, as that label's text holds it. Empty when nothing
    /// else is left.
    pub fn paragraph_body(&self, location: Location) -> Option<&Content> {
        self.cut_bodies.get(&location).or_else(|| self.bodies.get(&location))
    }

    /// Whether the paragraph at `location` was spliced into the paragraph
    /// covering it, which then carries its text and edges.
    pub fn is_spliced(&self, location: Location) -> bool {
        self.spliced.contains(&location)
    }

    /// The realized caption of the figure at `figure`.
    pub fn caption(&self, figure: Location) -> Option<&Packed<FigureCaption>> {
        self.captions.get(&figure)
    }

    /// Note the paragraph each block quote's attribution is laid out in.
    pub fn set_attributions(&mut self, attributions: &[(Location, Content)]) {
        for (quote, par) in attributions {
            if let Some(location) = par.location() {
                self.attributions.entry(*quote).or_insert(location);
            }
        }
    }

    /// The paragraph the attribution of the block quote at `quote` is laid
    /// out in.
    pub fn attribution_par(&self, quote: Location) -> Option<Location> {
        self.attributions.get(&quote).copied()
    }

    /// The item slots of the list at `owner` (see `Ancestry::item_slots`).
    pub fn item_slots(&self, owner: Location) -> &[crate::emit::ancestry::SlotKey] {
        self.ancestry.item_slots(owner)
    }

    /// The label text read from the paragraphs at `pars`, in order: its
    /// rich text, language included, and its edges (slot `Text`, for the
    /// caller to set). `prefix` is what a show rule puts before the text in
    /// the first paragraph, left out when the paragraph starts with it;
    /// `authored` is the content as written (see `Reading::authored`).
    ///
    /// `None` when no paragraph was laid out: the page shows no such text.
    pub fn label(
        &self,
        engine: &Engine,
        pars: &[Location],
        prefix: Option<&Content>,
        authored: Option<Content>,
    ) -> Option<(RichText, TextRecord)> {
        let parts: Vec<(Location, Content)> = pars
            .iter()
            .filter_map(|location| Some((*location, self.bodies.get(location)?.clone())))
            .collect();
        self.read(engine, parts, prefix, authored)
    }

    /// The label text of the node at `owner` — a heading's text, a figure's
    /// caption, an admonition's title — read from the paragraphs laid out
    /// in it, or, when a show rule lays it out inline, from the range of the
    /// paragraph its tag bounds (see [`Realized::label`]).
    pub fn owned(
        &self,
        engine: &Engine,
        owner: Location,
        prefix: Option<&Content>,
        authored: Option<Content>,
    ) -> Option<(RichText, TextRecord)> {
        let pars = self.ancestry.label_pars(owner);
        if !pars.is_empty() {
            return self.label(engine, pars, prefix, authored);
        }
        let (par, tag) = self.ancestry.label_range(owner)?;
        let range = extract::tag_range(self.bodies.get(&par)?, tag)?;
        self.read(engine, vec![(tag, range)], prefix, authored)
    }

    /// The term of the description slot at `slot`: the range of the
    /// paragraph its description opens with that the term's tag bounds.
    /// `authored` is the term as written.
    pub fn term(
        &self,
        engine: &Engine,
        slot: Location,
        authored: Content,
    ) -> Option<(RichText, TextRecord)> {
        let (par, tag) = self.ancestry.term_text(slot)?;
        let range = extract::tag_range(self.bodies.get(&par)?, tag)?;
        // Its quotes and its language are recorded under its own tag.
        self.read(engine, vec![(tag, range)], None, Some(authored))
    }

    fn read(
        &self,
        engine: &Engine,
        parts: Vec<(Location, Content)>,
        prefix: Option<&Content>,
        authored: Option<Content>,
    ) -> Option<(RichText, TextRecord)> {
        let mut parts = parts;
        // The pieces Typst's own rule puts before the text (see the module
        // docs).
        if let (Some(prefix), Some((_, first))) = (prefix, parts.first_mut()) {
            let skip = extract::prefix_len(first, prefix);
            if skip > 0 {
                *first = extract::drop_leaves(first, skip);
            }
        }
        // What a show rule on the label's element lays out around the
        // authored text: keep what the authored content gave, and drop a
        // paragraph that holds none of it. Under Typst's own rules nothing
        // is decorated, and every paragraph is kept whole.
        if let Some(authored) = &authored {
            let ranges: Vec<Option<(Content, bool)>> = parts
                .iter()
                .map(|(_, body)| extract::authored_range(body, authored))
                .collect();
            if ranges.iter().flatten().any(|(_, decorated)| *decorated) {
                parts = parts
                    .into_iter()
                    .zip(ranges)
                    .filter_map(|((scope, body), range)| match range? {
                        (range, true) => Some((scope, range)),
                        (_, false) => Some((scope, body)),
                    })
                    .collect();
            }
        }
        if parts.is_empty() {
            return None;
        }
        let reading = Reading { authored };
        let extracted = extract::extract_label(
            &parts,
            &|span| extract::source_text(engine, span),
            &reading,
        );
        let scopes: Vec<Location> = parts.iter().map(|(scope, _)| *scope).collect();
        let body = Content::sequence(parts.into_iter().map(|(_, body)| body));
        let edges = convert::extracted_record(&body, &extracted);
        let mut text = RichText::plain(extracted.value);
        text.marks = extracted.marks;
        text.lang = self
            .ancestry
            .lang_of_all(&scopes)
            .filter(|lang| *lang != self.doc_lang)
            .map(Into::into);
        Some((text, edges))
    }
}

/// Splices each covered paragraph into the paragraph covering it.
struct Splicer<'p> {
    /// Each paragraph's span and body as realized.
    pars: &'p FxHashMap<Location, (Span, Content)>,
    /// The paragraphs each paragraph covers, in layout order.
    covered: &'p FxHashMap<Location, Vec<Location>>,
    bodies: FxHashMap<Location, Content>,
    spliced: FxHashSet<Location>,
}

impl Splicer<'_> {
    /// The body of the paragraph at `location`, spliced, computed once.
    fn body(&mut self, location: Location) -> Content {
        if let Some(body) = self.bodies.get(&location) {
            return body.clone();
        }
        let Some((_, written)) = self.pars.get(&location).cloned() else {
            return Content::empty();
        };
        let candidates: Vec<(Location, Span)> = self
            .covered
            .get(&location)
            .into_iter()
            .flatten()
            .filter_map(|covered| Some((*covered, self.pars.get(covered)?.0)))
            .collect();
        let body = if candidates.is_empty() {
            written
        } else {
            let mut used = vec![false; candidates.len()];
            self.splice(&written, &candidates, &mut used)
        };
        self.bodies.insert(location, body.clone());
        body
    }

    /// `content` with each element whose written body a covered paragraph
    /// realizes replaced by that paragraph's body.
    ///
    /// A covered paragraph is matched to the element by its span, which is
    /// the span of the first element realization put in it: one of the
    /// element's own. The element is replaced only when its body realizes to
    /// one paragraph (a box holding a list or several paragraphs stays as
    /// written); the same body met twice (a box reused) takes its
    /// paragraphs in layout order.
    fn splice(
        &mut self,
        content: &Content,
        candidates: &[(Location, Span)],
        used: &mut [bool],
    ) -> Content {
        if let Some(sequence) = content.to_packed::<SequenceElem>() {
            return Content::sequence(
                sequence
                    .children
                    .iter()
                    .map(|child| self.splice(child, candidates, used)),
            );
        }
        if let Some(styled) = content.to_packed::<StyledElem>() {
            return self
                .splice(&styled.child, candidates, used)
                .styled_with_map(styled.styles.clone());
        }
        if content.is::<TagElem>()
            || content.is::<EquationElem>()
            || content.with::<dyn PlainText>().is_some()
        {
            return content.clone();
        }
        let spans = crate::emit::ancestry::body_spans(content);
        let matching: Vec<usize> = candidates
            .iter()
            .enumerate()
            .filter(|(_, (_, span))| !span.is_detached() && spans.contains(span))
            .map(|(index, _)| index)
            .collect();
        let distinct: FxHashSet<Span> =
            matching.iter().map(|index| candidates[*index].1).collect();
        if distinct.len() != 1 {
            return content.clone();
        }
        let Some(index) = matching.into_iter().find(|index| !used[*index]) else {
            return content.clone();
        };
        used[index] = true;
        let covered = candidates[index].0;
        self.spliced.insert(covered);
        self.body(covered)
    }
}
