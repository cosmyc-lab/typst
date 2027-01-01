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
//! label holding none of it is dropped. Words a rule prints after a caption
//! are kept: they tell the source of the figure. A paragraph that only
//! repeats the number ("Chapter 1" above a title) is dropped in any case. A
//! leaf comes from it when its span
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
//! or several paragraphs is spliced a piece at a time, each run of text
//! between two blocks taken from the paragraph it was realized into. The
//! blocks stay as written, their edges span-less.

use std::cell::RefCell;
use std::ops::ControlFlow;

use ecow::EcoString;
use rustc_hash::{FxHashMap, FxHashSet};
use typst_library::engine::Engine;
use typst_library::foundations::{
    Content, ContextElem, NativeElement, Packed, PlainText, SequenceElem, StyleChain,
    StyledElem,
};
use typst_library::introspection::{Introspector, Location, Tag, TagElem, TagFlags};
use typst_library::layout::{
    AlignElem, BlockBody, BlockElem, BoxElem, GridChild, GridElem, GridItem, HElem,
    LayoutElem, PadElem, StackChild, StackElem,
};
use typst_library::math::EquationElem;
use typst_library::model::{
    Attribution, CiteElem, EnumElem, EnumItem, FigureCaption, FigureElem, FootnoteBody,
    FootnoteElem, ListElem, ListItem, ParElem, ParbreakElem, QuoteElem, RefElem,
    TableChild, TableElem, TableItem, TermItem, TermsElem,
};
use typst_library::text::{RawElem, SpaceElem};
use typst_syntax::Span;

use crate::emit::ancestry::Ancestry;
use crate::emit::children;
use crate::emit::convert::{self, TextRecord};
use crate::emit::extract::{self, Extracted, Reading};
use crate::emit::shown_output;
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
                // The labels of a drawing in a line of text are not its words.
                && !ancestry.in_loose_drawing(location)
            {
                covered.entry(parent).or_default().push(location);
            }
            pars.insert(location, (elem.span(), par.body.clone()));
        }
        let mut splicer = Splicer {
            ancestry,
            pars: &pars,
            covered: &covered,
            bodies: FxHashMap::default(),
            spliced: FxHashSet::default(),
            open: Vec::new(),
            boxes_alone: false,
            in_block: false,
            term: None,
        };
        // Each paragraph's body is a function of the paragraphs it covers
        // alone, so the order they are spliced in does not matter.
        let locations: Vec<Location> = pars.keys().copied().collect();
        for location in locations {
            splicer.body(location);
        }
        let Splicer { mut bodies, spliced, .. } = splicer;
        #[expect(clippy::iter_over_hash_type, reason = "each body is its own")]
        for (location, margin) in ancestry.margin_pars() {
            if let Some(body) = bodies.get_mut(location)
                && let Some(said) = margin.body(body)
            {
                *body = said;
            }
        }

        const FLAGS: TagFlags = TagFlags { introspectable: true, tagged: false };
        // A block equation in a label is no node: its formula is words of the
        // label's, as one written in the line would be.
        for elem in introspector.query(&EquationElem::ELEM.select()) {
            let Some(mut equation) = elem.to_packed::<EquationElem>().cloned() else {
                continue;
            };
            let Some(location) = elem.location() else { continue };
            if !ancestry.is_absorbed(location) {
                continue;
            }
            equation.block.set(false);
            bodies.entry(location).or_insert_with(|| {
                Content::sequence([
                    TagElem::packed(Tag::Start(equation.pack(), FLAGS)),
                    TagElem::packed(Tag::End(location, 0, FLAGS)),
                ])
            });
        }

        // A label laid out inline is read from its range: the paragraph
        // holding it leaves it out, so its text and edges are on one text.
        let mut ranges: FxHashMap<Location, Vec<Location>> = FxHashMap::default();
        for (owner, par, tag) in ancestry.label_ranges() {
            if ancestry.label_pars(owner).is_empty() {
                // A show rule that blocks a paragraph lays it out in one that
                // holds the same words.
                let mut holder = Some(par);
                while let Some(par) = holder {
                    ranges.entry(par).or_default().push(tag);
                    holder = ancestry.covering_par(par);
                }
            }
        }
        // So does a drawing in a line of text: its node says what its labels
        // do not.
        for drawing in ancestry.loose_drawings() {
            if let Some(par) = drawing.par {
                ranges.entry(par).or_default().push(drawing.location);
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
        self.read(engine, self.parts(pars), prefix, authored, false)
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
        self.owned_with(engine, owner, prefix, authored, false)
    }

    /// The caption of the figure at `figure`, read as [`Realized::owned`]
    /// reads it, with the words a show rule prints after it: the source of
    /// the figure, its note.
    pub fn caption_text(
        &self,
        engine: &Engine,
        figure: Location,
        prefix: Option<&Content>,
        authored: Option<Content>,
    ) -> Option<(RichText, TextRecord)> {
        self.owned_with(engine, figure, prefix, authored, true)
    }

    fn owned_with(
        &self,
        engine: &Engine,
        owner: Location,
        prefix: Option<&Content>,
        authored: Option<Content>,
        tail: bool,
    ) -> Option<(RichText, TextRecord)> {
        let pars = self.ancestry.label_pars(owner);
        if !pars.is_empty() {
            let parts = self.parts(pars);
            return self.read(engine, parts, prefix, authored, tail);
        }
        let (par, tag) = self.ancestry.label_range(owner)?;
        let parts = match extract::tag_range(self.bodies.get(&par)?, tag) {
            Some(range) => vec![(tag, range)],
            None => self.parts(self.ancestry.covered_label_pars(owner)),
        };
        if parts.is_empty() {
            return None;
        }
        self.read(engine, parts, prefix, authored, tail)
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
        self.read(engine, vec![(tag, range)], None, Some(authored), false)
    }

    /// The paragraphs at `pars` with their bodies.
    fn parts(&self, pars: &[Location]) -> Vec<(Location, Content)> {
        pars.iter()
            .filter_map(|location| Some((*location, self.bodies.get(location)?.clone())))
            .collect()
    }

    /// Read a label's text from `parts` (see [`Realized::label`]); `tail`
    /// keeps the words laid out after the authored text.
    fn read(
        &self,
        engine: &Engine,
        parts: Vec<(Location, Content)>,
        prefix: Option<&Content>,
        authored: Option<Content>,
        tail: bool,
    ) -> Option<(RichText, TextRecord)> {
        let mut parts = parts;
        // The pieces Typst's own rule puts before the text (see the module
        // docs).
        // A number a `context` block computes is not known here.
        let number = prefix
            .filter(|prefix| !holds_context(prefix))
            .map(extract::printed_text)
            .unwrap_or_default();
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
            let mut ranges: Vec<Option<(Content, bool)>> = parts
                .iter()
                .map(|(_, body)| extract::authored_range(body, authored, tail))
                .collect();
            // A paragraph that only repeats the number, above the text or
            // below it: "Chapter 1" over a title.
            let mut told = ranges.iter().map(Option::is_some).collect::<Vec<_>>();
            if told.contains(&true) {
                told.iter_mut().zip(&parts).for_each(|(told, (_, body))| {
                    *told |= !repeats_number(&extract::printed_text(body), &number);
                });
                let mut kept = told.iter();
                parts.retain(|_| kept.next().copied().unwrap_or(true));
                let mut kept = told.iter();
                ranges.retain(|_| kept.next().copied().unwrap_or(true));
            }
            let last = ranges.iter().rposition(Option::is_some);
            if ranges.iter().flatten().any(|(_, decorated)| *decorated) {
                parts = parts
                    .into_iter()
                    .zip(ranges)
                    .enumerate()
                    .filter_map(|(index, ((scope, body), range))| match range {
                        Some((range, true)) => Some((scope, range)),
                        Some((_, false)) => Some((scope, body)),
                        None => (tail
                            && last.is_some_and(|last| index > last)
                            && extract::says_words(&extract::printed_text(&body)))
                        .then_some((scope, body)),
                    })
                    .collect();
            }
        }
        if parts.is_empty() {
            return None;
        }
        let written = authored.as_ref().map(extract::printed_text);
        let reading = Reading { authored };
        let mut extracted = extract::extract_label(
            &parts,
            &|span| extract::source_text(engine, span),
            &reading,
        );
        // A number set in one box with the text ("1 Introduction") is not
        // told apart by its leaves, but by what it says.
        if let Some(count) = leading_number(&extracted.value, &number)
            && written.is_some_and(|text| leading_number(&text, &number).is_none())
        {
            extracted.skip(count);
        }
        let scopes: Vec<Location> = parts.iter().map(|(scope, _)| *scope).collect();
        if let [first, ..] = scopes[..]
            && let Some(link) = self.ancestry.link_around(first)
        {
            extracted.link_whole(link);
        }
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

/// Whether a `context` block is in `content`.
fn holds_context(content: &Content) -> bool {
    children::traverse(content, &mut |element| {
        if element.is::<ContextElem>() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })
    .is_break()
}

/// Whether `text` only repeats the `number` read apart from a label:
/// "Chapter 1" for "1.", "Fig. 2" for "Figure 2: ".
fn repeats_number(text: &str, number: &str) -> bool {
    let last = |text: &str| {
        text.split_whitespace()
            .next_back()
            .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()).to_owned())
            .filter(|word| !word.is_empty())
    };
    text.split_whitespace().count() <= 2
        && last(text).is_some_and(|word| last(number) == Some(word))
}

/// How many code points of `text` are the `number` read apart from it, with
/// the space after it. `None` when it does not start with it, or says
/// nothing else.
fn leading_number(text: &str, number: &str) -> Option<usize> {
    let bare = number.trim().trim_end_matches(|c: char| !c.is_alphanumeric());
    let rest = text.strip_prefix(bare).filter(|_| !bare.is_empty())?;
    let title = rest.trim_start_matches(['.', ')', ':', '、']);
    let words = title.trim_start();
    (words.len() < title.len() && !words.is_empty())
        .then(|| text[..text.len() - words.len()].chars().count())
}

/// A covered paragraph that may take the place of a box's body.
struct Candidate {
    location: Location,
    /// Its own span, which finds it in the box's body as written.
    span: Span,
    /// The `context` or `layout` block that made it, if any, with its span,
    /// which finds it in a box holding the block before it runs.
    maker: Option<(Location, Span)>,
    /// Whether it is laid out in a block of the box: a cell, an item.
    in_block: bool,
}

impl Candidate {
    /// Whether it realizes the body of `content`, whose spans are `spans`,
    /// met while the blocks at `open` are open: the span that tells, and
    /// the block when all it returned takes the place.
    fn realizes(
        &self,
        content: &Content,
        spans: &FxHashSet<Span>,
        open: &[Location],
    ) -> Option<(Span, Option<Location>)> {
        let found = |span: Span| !span.is_detached() && spans.contains(&span);
        match self.maker {
            Some((location, span)) if found(span) => Some((span, Some(location))),
            _ if found(self.span) => Some((self.span, None)),
            // Made of strings only, which have no span: a box that the block
            // returned, met where the block ran.
            Some((location, span))
                if self.span.is_detached()
                    && content.is::<BoxElem>()
                    && open.contains(&location) =>
            {
                Some((span, None))
            }
            _ => None,
        }
    }
}

/// The candidates of one paragraph.
///
/// What tells whether one takes the place of a box is the same for all that
/// were written at one place: a loop puts thousands of boxes in a line, and
/// each of these is compared with what was written, not with all the others.
struct Candidates {
    /// All of them, in layout order.
    all: Vec<Candidate>,
    /// Which have taken a place.
    used: Vec<bool>,
    /// Those written at one place, in layout order.
    alike: Vec<Vec<usize>>,
    /// How many of each `alike` are known to be used.
    passed: Vec<usize>,
    /// Those each block made, in layout order, and which `alike` they are.
    by_maker: FxHashMap<Location, (Vec<usize>, Vec<usize>)>,
}

impl Candidates {
    fn new(all: Vec<Candidate>) -> Self {
        let mut kinds = FxHashMap::default();
        let mut alike: Vec<Vec<usize>> = Vec::new();
        let mut by_maker: FxHashMap<_, (Vec<usize>, Vec<usize>)> = FxHashMap::default();
        for (index, candidate) in all.iter().enumerate() {
            let kind = *kinds
                .entry((candidate.span, candidate.maker, candidate.in_block))
                .or_insert_with(|| {
                    alike.push(Vec::new());
                    alike.len() - 1
                });
            alike[kind].push(index);
            if let Some((maker, _)) = candidate.maker {
                let (made, kinds) = by_maker.entry(maker).or_default();
                made.push(index);
                // A kind is of one block, and its first is met first.
                if alike[kind].len() == 1 {
                    kinds.push(kind);
                }
            }
        }
        Self {
            used: vec![false; all.len()],
            passed: vec![0; alike.len()],
            all,
            alike,
            by_maker,
        }
    }

    /// Any of a kind.
    fn one(&self, kind: usize) -> &Candidate {
        &self.all[self.alike[kind][0]]
    }

    /// The first of a kind that has not taken a place.
    fn next(&mut self, kind: usize) -> Option<usize> {
        let passed = &mut self.passed[kind];
        while self.used[*self.alike[kind].get(*passed)?] {
            *passed += 1;
        }
        Some(self.alike[kind][*passed])
    }
}

/// Splices each covered paragraph into the paragraph covering it.
struct Splicer<'p> {
    ancestry: &'p Ancestry,
    /// Each paragraph's span and body as realized.
    pars: &'p FxHashMap<Location, (Span, Content)>,
    /// The paragraphs each paragraph covers, in layout order.
    covered: &'p FxHashMap<Location, Vec<Location>>,
    bodies: FxHashMap<Location, Content>,
    spliced: FxHashSet<Location>,
    /// The `context` and `layout` blocks around the content being spliced,
    /// met by their tags.
    open: Vec<Location>,
    /// Whether the paragraph being spliced lays out boxes alone.
    boxes_alone: bool,
    /// Whether what is spliced is in a block of a box.
    in_block: bool,
    /// The term of the description last read, as realized.
    term: Option<Content>,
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
        let candidates: Vec<Candidate> = self
            .covered
            .get(&location)
            .into_iter()
            .flatten()
            .filter_map(|covered| {
                Some(Candidate {
                    location: *covered,
                    span: self.pars.get(covered)?.0,
                    maker: self.ancestry.box_maker(*covered),
                    in_block: !self.ancestry.is_box_body(*covered),
                })
            })
            .collect();
        let body = if candidates.is_empty() && !self.holds_freed(&written) {
            written
        } else if let [line] = &candidates[..]
            && !line.in_block
            && self.is_whole_line(&written, line.location)
        {
            self.spliced.insert(line.location);
            self.body(line.location)
        } else {
            let mut candidates = Candidates::new(candidates);
            let boxes_alone = extract::only_boxes(&written).is_some();
            let outer = std::mem::replace(&mut self.boxes_alone, boxes_alone);
            // Each paragraph starts out of any block, whichever asked for it.
            let in_block = std::mem::replace(&mut self.in_block, false);
            let body = self.splice(&written, &mut candidates);
            self.in_block = in_block;
            self.boxes_alone = outer;
            body
        };
        self.bodies.insert(location, body.clone());
        body
    }

    /// Whether a figure that is a node of its own stands in `content`.
    fn holds_freed(&self, content: &Content) -> bool {
        self.ancestry.frees_figures()
            && content
                .traverse(&mut |element: Content| {
                    if self.ancestry.is_freed(element.span())
                        && shown_output::has_caption(&element)
                    {
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    }
                })
                .is_break()
    }

    /// Whether the paragraph at `covered` is all of the line `written`, laid
    /// out again by a show rule (`show par: it => block(it.body)`), and not
    /// what a box in it holds: its span is that of its first box all the same.
    fn is_whole_line(&self, written: &Content, covered: Location) -> bool {
        self.pars.get(&covered).is_some_and(|(_, body)| {
            extract::written_leaves(body) == extract::written_leaves(written)
        })
    }

    /// `content` with each element whose written body a covered paragraph
    /// realizes replaced by that paragraph's body.
    ///
    /// A covered paragraph is matched to the element by its span, which is
    /// the span of the first element realization put in it: one of the
    /// element's own. The element is replaced only when its body realizes to
    /// one paragraph, or piece by piece (see [`Splicer::pieces`]); the same
    /// body met twice (a box reused) takes its paragraphs in layout order.
    fn splice(&mut self, content: &Content, candidates: &mut Candidates) -> Content {
        if let Some(sequence) = content.to_packed::<SequenceElem>() {
            let mut spliced = Vec::with_capacity(sequence.children.len());
            // The room around the words of a card sets them apart from those
            // of the box that touches it.
            let mut after_card = false;
            for child in &sequence.children {
                let first = extract::first_shown(child);
                if after_card && first.as_ref().is_some_and(Content::is::<BoxElem>) {
                    spliced.push(SpaceElem::shared().clone());
                }
                if let Some(first) = &first {
                    after_card = self.boxes_alone && extract::is_card(first);
                }
                spliced.push(self.splice(child, candidates));
            }
            return Content::sequence(spliced);
        }
        if let Some(styled) = content.to_packed::<StyledElem>() {
            return self
                .splice(&styled.child, candidates)
                .styled_with_map(styled.styles.clone());
        }
        if let Some(tag) = content.to_packed::<TagElem>() {
            match &tag.tag {
                Tag::Start(inner, _)
                    if inner.is::<ContextElem>() || inner.is::<LayoutElem>() =>
                {
                    self.open.extend(inner.location());
                }
                Tag::Start(..) => {}
                Tag::End(location, ..) => self.open.retain(|open| open != location),
            }
            return content.clone();
        }
        if content.is::<EquationElem>()
            || content.is::<HElem>()
            || content.with::<dyn PlainText>().is_some()
        {
            return content.clone();
        }
        if let Some(held) = content.to_packed::<BoxElem>()
            && let Some(body) = held.body.get_cloned(StyleChain::default())
            && holds_blocks(&body)
        {
            // A show rule may lay the blocks out as words of one line.
            let line = (!holds_late(&body))
                .then(|| self.realized_whole(&body, candidates))
                .flatten();
            return line.unwrap_or_else(|| self.pieces(&body, candidates));
        }
        self.realized(content, candidates).unwrap_or_else(|| content.clone())
    }

    /// The body of a box that holds blocks, each run of text between them
    /// taken from the paragraph it was realized into. One paragraph is not
    /// all such a box says.
    fn pieces(&mut self, body: &Content, candidates: &mut Candidates) -> Content {
        let apart = |piece: Content| {
            let around = ParbreakElem::shared();
            Content::sequence([around.clone(), piece, around.clone()])
        };
        let mut children = Vec::new();
        flatten_blocks(body, &mut children);
        let mut pieces = Vec::new();
        let mut run: Vec<Content> = Vec::new();
        for child in children {
            if !holds_blocks(&child) {
                run.push(child);
                continue;
            }
            self.flush(&mut run, &mut pieces, candidates);
            if captioned(&child).is_some_and(|span| self.ancestry.is_freed(span)) {
                // A node of its own.
                pieces.push(ParbreakElem::shared().clone());
            } else if let Some(inner) = block_body(&child) {
                pieces.push(apart(self.pieces(&inner, candidates)));
            } else if let Some(parts) = block_parts(&child) {
                // The parts of a stack are laid out in the box itself.
                let in_block = self.in_block || !is_styled::<StackElem>(&child);
                let outer = std::mem::replace(&mut self.in_block, in_block);
                self.term = None;
                for part in parts {
                    match part {
                        Part::Body(body) => {
                            let body = self.pieces(&body, candidates);
                            // The term as printed, with the mark of its note.
                            if let Some(term) = self.term.take()
                                && let Some(last) = pieces.last_mut()
                            {
                                *last = apart(term);
                            }
                            pieces.push(apart(body));
                        }
                        Part::Term(term) => pieces.push(apart(term)),
                    }
                }
                self.in_block = outer;
            } else {
                pieces.push(apart(child));
            }
        }
        self.flush(&mut run, &mut pieces, candidates);
        Content::sequence(pieces)
    }

    /// Splice a run of text of a box that holds blocks.
    fn flush(
        &mut self,
        run: &mut Vec<Content>,
        pieces: &mut Vec<Content>,
        candidates: &mut Candidates,
    ) {
        let mut run = std::mem::take(run);
        // The spaces next to a block say nothing.
        while run.last().is_some_and(is_styled::<SpaceElem>) {
            run.pop();
        }
        let start = run.iter().position(|child| !is_styled::<SpaceElem>(child));
        let Some(start) = start else { return };
        let run = Content::sequence(run.split_off(start));
        // In a cell or an item, the text as written says it all, unless a
        // block that runs makes some of it.
        if self.in_block && !holds_late(&run) && !self.holds_freed(&run) {
            pieces.push(run);
            return;
        }
        let mut realized = self.realized_whole(&run, candidates);
        if realized.is_none() && self.in_block {
            realized = self.description(&run, candidates);
        }
        pieces.push(realized.unwrap_or(run));
    }

    /// The paragraph that `content` opens a description with. Its span is
    /// that of the whole list of terms: what it lays out tells it is the one.
    fn description(
        &mut self,
        content: &Content,
        candidates: &mut Candidates,
    ) -> Option<Content> {
        let spans = |content: &Content| {
            let leaves = extract::written_leaves(content).into_iter();
            leaves.map(|(_, span)| span).filter(|span| !span.is_detached())
        };
        let written: FxHashSet<Span> = spans(content).collect();
        let index =
            candidates.all.iter().enumerate().position(|(index, candidate)| {
                candidate.in_block
                    && !candidates.used[index]
                    && self.pars.get(&candidate.location).is_some_and(|(_, body)| {
                        spans(body).any(|span| written.contains(&span))
                            && says_all_of(body, content)
                    })
            })?;
        candidates.used[index] = true;
        let location = candidates.all[index].location;
        self.spliced.insert(location);
        let body = self.body(location);
        let Some((term, rest)) = extract::split_term(&body) else { return Some(body) };
        self.term = Some(term);
        Some(rest)
    }

    /// What realization made of `content`, when one covered paragraph is all
    /// its text: it may hold more than its first one, or a heading in a box.
    fn realized_whole(
        &mut self,
        content: &Content,
        candidates: &mut Candidates,
    ) -> Option<Content> {
        let before = (candidates.used.clone(), candidates.passed.clone());
        let realized = self.realized(content, candidates)?;
        if says_all_of(&realized, content) {
            return Some(realized);
        }
        for (index, candidate) in candidates.all.iter().enumerate() {
            if candidates.used[index] && !before.0[index] {
                self.spliced.remove(&candidate.location);
            }
        }
        (candidates.used, candidates.passed) = before;
        None
    }

    /// What realization made of `content`, when a covered paragraph is its
    /// text.
    fn realized(
        &mut self,
        content: &Content,
        candidates: &mut Candidates,
    ) -> Option<Content> {
        let spans = crate::emit::ancestry::body_spans(content);
        let realizing = |kind: usize| {
            let candidate = candidates.one(kind);
            if candidate.in_block != self.in_block {
                return None;
            }
            let (span, maker) = candidate.realizes(content, &spans, &self.open)?;
            Some((kind, span, maker))
        };
        // What a block returned stands between its tags: one that ran
        // elsewhere, or that this one holds, is not it.
        let mut matching: Vec<(usize, Span, Option<Location>)> = Vec::new();
        if let Some((_, kinds)) =
            self.open.last().and_then(|block| candidates.by_maker.get(block))
        {
            matching.extend(kinds.iter().copied().filter_map(realizing));
        }
        if matching.is_empty() {
            matching.extend((0..candidates.alike.len()).filter_map(realizing));
        }
        let distinct: FxHashSet<Span> =
            matching.iter().map(|(_, span, _)| *span).collect();
        if distinct.len() != 1 {
            return None;
        }
        // The paragraphs one `context` block returned all take its place.
        let (index, maker) = matching
            .into_iter()
            .filter_map(|(kind, _, maker)| Some((candidates.next(kind)?, maker)))
            .min_by_key(|(index, _)| *index)?;
        let alone = [index];
        let together = match maker {
            Some(maker) => &candidates.by_maker[&maker].0[..],
            None => &alone,
        };
        let mut bodies = Vec::new();
        for &index in together.iter().filter(|made| **made >= index) {
            if std::mem::replace(&mut candidates.used[index], true) {
                continue;
            }
            let location = candidates.all[index].location;
            self.spliced.insert(location);
            if !bodies.is_empty() {
                bodies.push(SpaceElem::shared().clone());
            }
            bodies.push(self.body(location));
        }
        Some(Content::sequence(bodies))
    }
}

/// The children of `content`, those of the sequences in it that hold blocks
/// included: one paragraph may start in a sequence and end in the next.
fn flatten_blocks(content: &Content, out: &mut Vec<Content>) {
    if let Some(sequence) = content.to_packed::<SequenceElem>() {
        if sequence.children.iter().any(holds_blocks) {
            sequence.children.iter().for_each(|child| flatten_blocks(child, out));
            return;
        }
    } else if let Some(styled) = content.to_packed::<StyledElem>() {
        let mut inner = Vec::new();
        flatten_blocks(&styled.child, &mut inner);
        let styled = |child: Content| child.styled_with_map(styled.styles.clone());
        out.extend(inner.into_iter().map(styled));
        return;
    }
    out.push(content.clone());
}

/// Whether `content`, as written, is a block that says more than the text of
/// a paragraph, or is laid out as a paragraph of its own: an item of a list, a
/// table, a block of code, a formula set apart.
fn is_block(content: &Content) -> bool {
    let styles = StyleChain::default();
    content.is::<ListItem>()
        || content.is::<EnumItem>()
        || content.is::<TermItem>()
        || content.is::<ListElem>()
        || content.is::<EnumElem>()
        || content.is::<TermsElem>()
        || content.is::<TableElem>()
        || content.is::<GridElem>()
        || content
            .to_packed::<StackElem>()
            .is_some_and(|stack| !is_spread_word(stack))
        || content.is::<ParbreakElem>()
        || content.is::<BlockElem>()
        || content.is::<PadElem>()
        || content.is::<AlignElem>()
        || content.is::<FigureElem>()
        || content
            .to_packed::<QuoteElem>()
            .is_some_and(|quote| quote.block.get(styles))
        || content
            .to_packed::<RawElem>()
            .is_some_and(|raw| raw.block.get(styles))
        || content
            .to_packed::<EquationElem>()
            .is_some_and(|equation| equation.block.get(styles))
}

/// The figure with a caption that `content` is, whatever its style.
fn captioned(content: &Content) -> Option<Span> {
    match content.to_packed::<StyledElem>() {
        Some(styled) => captioned(&styled.child),
        None => shown_output::has_caption(content).then(|| content.span()),
    }
}

/// Whether the text of the paragraph `par` cannot leave out the figure
/// written at `figure` in one of its boxes: it stands in an element that is
/// read as a whole, not in a block that [`Splicer::pieces`] takes apart.
pub fn keeps_figure(par: &Content, figure: Span) -> bool {
    let Some(par) = par.to_packed::<ParElem>() else { return false };
    let is_there = par
        .body
        .traverse(&mut |element: Content| {
            if element.span() == figure && shown_output::has_caption(&element) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .is_break();
    is_there && !reaches_figure(&par.body, figure)
}

/// Whether [`Splicer::splice`] comes to the figure written at `figure`.
fn reaches_figure(content: &Content, figure: Span) -> bool {
    fn in_pieces(body: &Content, figure: Span) -> bool {
        let mut children = Vec::new();
        flatten_blocks(body, &mut children);
        children.iter().any(|child| {
            if !holds_blocks(child) {
                reaches_figure(child, figure)
            } else if let Some(span) = captioned(child) {
                span == figure
            } else if let Some(inner) = block_body(child) {
                in_pieces(&inner, figure)
            } else {
                block_parts(child).into_iter().flatten().any(|part| match part {
                    Part::Body(body) => in_pieces(&body, figure),
                    Part::Term(_) => false,
                })
            }
        })
    }
    if let Some(sequence) = content.to_packed::<SequenceElem>() {
        sequence.children.iter().any(|child| reaches_figure(child, figure))
    } else if let Some(styled) = content.to_packed::<StyledElem>() {
        reaches_figure(&styled.child, figure)
    } else {
        content
            .to_packed::<BoxElem>()
            .and_then(|held| held.body.get_cloned(StyleChain::default()))
            .is_some_and(|body| holds_blocks(&body) && in_pieces(&body, figure))
    }
}

/// Whether `content` is a `T`, whatever its style.
fn is_styled<T: NativeElement>(content: &Content) -> bool {
    match content.to_packed::<StyledElem>() {
        Some(styled) => is_styled::<T>(&styled.child),
        None => content.is::<T>(),
    }
}

/// Whether `content` holds what only realization words: a `context` or
/// `layout` block, a reference, a citation, a note.
fn holds_late(content: &Content) -> bool {
    content
        .traverse(&mut |element: Content| {
            let late = element.is::<ContextElem>()
                || element.is::<LayoutElem>()
                || element.is::<RefElem>()
                || element.is::<CiteElem>()
                || element.is::<FootnoteElem>();
            if late { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
        })
        .is_break()
}

/// Whether `realized` has each text that `written` has.
fn says_all_of(realized: &Content, written: &Content) -> bool {
    let letters = |text: &str| -> String {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let mut said = letters(&extract::extract_text(realized));
    // A note is laid out elsewhere: its mark stands here.
    let _ = written.traverse(&mut |element: Content| -> ControlFlow<()> {
        if let Some(note) = element.to_packed::<FootnoteElem>()
            && let FootnoteBody::Content(body) = &note.body
        {
            said.push('\n');
            said.push_str(&letters(&extract::extract_text(body)));
        }
        ControlFlow::Continue(())
    });
    // Where the last text was found: the next one follows it, as a rule.
    let mut reached = 0;
    written
        .traverse(&mut |element: Content| {
            let mut text = EcoString::new();
            if let Some(plain) = element.with::<dyn PlainText>() {
                plain.plain_text(&mut text);
            }
            let text = letters(&text);
            if let Some(at) = said[reached..].find(&text) {
                reached += at + text.len();
                ControlFlow::Continue(())
            } else if said.contains(&text) {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(())
            }
        })
        .is_continue()
}

/// Whether a stack only spreads the characters of a word over a width.
fn is_spread_word(stack: &Packed<StackElem>) -> bool {
    stack.children.iter().all(|child| match child {
        StackChild::Block(body) => extract::extract_text(body).chars().count() <= 1,
        StackChild::Spacing(_) => true,
    })
}

/// The body of an element that only sets it apart from the text around.
fn block_body(content: &Content) -> Option<Content> {
    if let Some(styled) = content.to_packed::<StyledElem>() {
        let body = block_body(&styled.child)?;
        return Some(body.styled_with_map(styled.styles.clone()));
    }
    if let Some(block) = content.to_packed::<BlockElem>() {
        return match block.body.get_cloned(StyleChain::default()) {
            Some(BlockBody::Content(body)) => Some(body),
            _ => None,
        };
    }
    if let Some(pad) = content.to_packed::<PadElem>() {
        return Some(pad.body.clone());
    }
    content.to_packed::<AlignElem>().map(|align| align.body.clone())
}

/// A part of a block.
enum Part {
    /// What a cell or an item holds.
    Body(Content),
    /// A term: the first paragraph of its description holds it, and starts
    /// where it does, so that paragraph is not the term's text.
    Term(Content),
}

/// What each cell or item of a block holds, in order. `None` for a block that
/// is not made of such parts.
fn block_parts(content: &Content) -> Option<Vec<Part>> {
    if let Some(styled) = content.to_packed::<StyledElem>() {
        let parts = block_parts(&styled.child)?;
        let styled = |part: Part| match part {
            Part::Body(body) => Part::Body(body.styled_with_map(styled.styles.clone())),
            Part::Term(term) => Part::Term(term.styled_with_map(styled.styles.clone())),
        };
        return Some(parts.into_iter().map(styled).collect());
    }
    let term = |item: &Packed<TermItem>| {
        [Part::Term(item.term.clone()), Part::Body(item.description.clone())]
    };
    let mut parts = Vec::new();
    if let Some(item) = content.to_packed::<ListItem>() {
        parts.push(Part::Body(item.body.clone()));
    } else if let Some(item) = content.to_packed::<EnumItem>() {
        parts.push(Part::Body(item.body.clone()));
    } else if let Some(item) = content.to_packed::<TermItem>() {
        parts.extend(term(item));
    } else if let Some(list) = content.to_packed::<ListElem>() {
        parts.extend(list.children.iter().map(|item| Part::Body(item.body.clone())));
    } else if let Some(list) = content.to_packed::<EnumElem>() {
        parts.extend(list.children.iter().map(|item| Part::Body(item.body.clone())));
    } else if let Some(terms) = content.to_packed::<TermsElem>() {
        parts.extend(terms.children.iter().flat_map(term));
    } else if let Some(quote) = content.to_packed::<QuoteElem>()
        && quote.block.get(StyleChain::default())
    {
        parts.push(Part::Body(quote.body.clone()));
        match quote.attribution.get_cloned(StyleChain::default()) {
            Some(Attribution::Content(name)) => parts.push(Part::Term(name)),
            Some(Attribution::Label(_)) => return None,
            None => {}
        }
    } else if let Some(figure) = content.to_packed::<FigureElem>()
        && figure.caption.get_ref(StyleChain::default()).is_none()
    {
        parts.push(Part::Body(figure.body.clone()));
    } else if let Some(stack) = content.to_packed::<StackElem>() {
        parts.extend(stack.children.iter().filter_map(|child| match child {
            StackChild::Block(body) => Some(Part::Body(body.clone())),
            StackChild::Spacing(_) => None,
        }));
    } else if let Some(grid) = content.to_packed::<GridElem>() {
        let mut cells = |item: &GridItem| {
            if let GridItem::Cell(cell) = item {
                parts.push(Part::Body(cell.body.clone()));
            }
        };
        for child in &grid.children {
            match child {
                GridChild::Header(header) => header.children.iter().for_each(&mut cells),
                GridChild::Footer(footer) => footer.children.iter().for_each(&mut cells),
                GridChild::Item(item) => cells(item),
            }
        }
    } else if let Some(table) = content.to_packed::<TableElem>() {
        let mut cells = |item: &TableItem| {
            if let TableItem::Cell(cell) = item {
                parts.push(Part::Body(cell.body.clone()));
            }
        };
        for child in &table.children {
            match child {
                TableChild::Header(header) => header.children.iter().for_each(&mut cells),
                TableChild::Footer(footer) => footer.children.iter().for_each(&mut cells),
                TableChild::Item(item) => cells(item),
            }
        }
    } else {
        return None;
    }
    Some(parts)
}

/// Whether a block (see [`is_block`]) stands in `content`, as written, out
/// of any box in it.
fn holds_blocks(content: &Content) -> bool {
    if let Some(sequence) = content.to_packed::<SequenceElem>() {
        return sequence.children.iter().any(holds_blocks);
    }
    if let Some(styled) = content.to_packed::<StyledElem>() {
        return holds_blocks(&styled.child);
    }
    is_block(content) || block_body(content).is_some_and(|body| holds_blocks(&body))
}
