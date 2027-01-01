//! Containment relationships between laid-out elements, read off the frames.
//!
//! The emit pipeline works from `Introspector::query`, which returns a flat
//! list of located elements with no parent/child information. That is fine as
//! long as every queried element is a standalone node, but it is not: with
//! [`Feature::CndSemantics`] enabled every fully-inline fragment body becomes
//! a real `ParElem`, including the body of an inline `box` sitting *inside*
//! another paragraph. Emitting both would duplicate the box's text.
//!
//! The laid-out frames carry the missing structure. Introspection tags appear
//! in them as balanced `Tag::Start` / `Tag::End` pairs, and visiting the frame
//! tree depth-first yields them in document order, so a stack reconstructs
//! exact ancestry. Only whether a nested paragraph is part of the enclosing
//! one needs a second signal; [`covering_par`] states it.
//!
//! The same walk finds each element's *slot*: the body of the innermost
//! container it is laid out in (a list item, a term's description, a table
//! cell, a quote, a figure, a footnote entry), see [`Ancestry::slot_of`].
//! The tags that open them:
//!
//! - a list or enum item's body: `PdfMarkerTag` of kind `ListItemBody`. The
//!   item elements' own tags are no help: the first item's wraps the whole
//!   list, the others are empty. For a tight item whose body is a single
//!   paragraph the nesting is inverted (`par > ListItemBody > text`): that
//!   paragraph is the item's.
//! - a term's description: `PdfMarkerTag` of kind `TermsItemBody`, which also
//!   holds the term (`TermsItemLabel`) and the separator (an artifact);
//! - a table or grid cell: the `TableCell` / `GridCell` tag, which carries
//!   the cell's resolved `x` and `y`. A header or footer that repeats on
//!   each page is tagged again, with new locations: only the first copy of
//!   each position is the cell's slot, so the repeated copies' content has
//!   no owner and is dropped. A cell laid out across several pages is drawn
//!   differently: its tags open and close with nothing between them, and its
//!   content follows, in one frame a page, whose logical parent is the cell.
//!   The cells of the row are drawn side by side on each page, so what one
//!   leaves open there — a list, a table of its own — is open in the next
//!   frame of that cell and not in its neighbours: it is kept apart, as for
//!   a note (see [`OpenStacks`]);
//! - a block quote, a figure, a footnote entry: the element's own tag. An
//!   inline quote opens no slot: it is text of the paragraph around it. A
//!   footnote entry is printed at the bottom of the page; its number is a
//!   `Label` marker inside its first paragraph, which that paragraph's text
//!   leaves out (see `extract`). A note is drawn in a frame of its own,
//!   whose logical parent is the footnote; a note too long for its page
//!   continues in another such frame on the next page. What is open in a
//!   note's frames is the note's own, kept across pages apart from the
//!   flow (see [`OpenStacks`]);
//! - an admonition's body: no element. The authoring package brackets it
//!   between two `metadata` markers (see `emit::admonition`), whose tags
//!   open and close back to back, so the slot is a *bracket*: it opens at
//!   the start marker and stays open, across pages, until the end marker.
//!   Brackets nest like any slot, and a container that closes closes the
//!   brackets opened inside it. The printed title is absorbed: the node
//!   carries it.
//!
//! [`Feature::CndSemantics`]: typst_library::Feature::CndSemantics

use std::cell::OnceCell;
use std::num::NonZeroUsize;
use std::ops::ControlFlow;

use ecow::EcoString;
use rustc_hash::{FxHashMap, FxHashSet};
use typst_library::engine::Engine;
use typst_library::foundations::{
    Content, ContextElem, NativeElement, SequenceElem, StyleChain,
};
use typst_library::introspection::{Introspector, Location, Tag, TagElem};
use typst_library::layout::{
    AlignElem, BlockElem, BoxElem, Frame, FrameItem, GridCell, GridElem, GroupItem,
    HideElem, LayoutElem, PlaceElem, StackElem,
};
use typst_library::math::EquationElem;
use typst_library::model::{
    ArtifactElem, ArtifactKind, BibliographyElem, EnumElem, EnumItem, FigureCaption,
    FigureElem, FootnoteElem, FootnoteEntry, HeadingElem, LinkElem, ListElem, ListItem,
    ListMarker, OutlineElem, ParElem, ParbreakElem, PdfMarkerTag, PdfMarkerTagKind,
    QuoteElem, TableCell, TableElem, TermItem, TermsElem,
};
use typst_library::text::{Locale, RawElem};
use typst_library::visualize::ImageElem;
use typst_syntax::{FileId, Span};

use crate::emit::drawing::Extent;
use crate::emit::extract::LinkDest;
use crate::emit::parts::Parts;
use crate::emit::shown_output::Listing;
use crate::emit::shown_quotes::ShownQuotes;
use crate::emit::{admonition, children, extract, realized, restyled, shown_output};

/// The body of a container, which holds the nodes laid out in it. Each is
/// keyed by the location of the tag that opens it (see the module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlotKey {
    /// A list or enum item's body (`ListItemBody`).
    Item(Location),
    /// A term's description (`TermsItemBody`).
    TermDescription(Location),
    /// A table or grid cell.
    Cell(Location),
    /// A quote's body.
    QuoteBody(Location),
    /// A figure's body.
    FigureBody(Location),
    /// A footnote's entry, printed at the bottom of the page.
    FootnoteBody(Location),
    /// An admonition's body, bracketed by the start marker at this location
    /// and the end marker after it.
    AdmonitionBody(Location),
}

/// What kind of container a [`SlotKey`] is the body of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlotKind {
    Item,
    TermDescription,
    Cell,
    QuoteBody,
    FigureBody,
    FootnoteBody,
    AdmonitionBody,
}

impl SlotKey {
    pub fn kind(&self) -> SlotKind {
        match self {
            Self::Item(_) => SlotKind::Item,
            Self::TermDescription(_) => SlotKind::TermDescription,
            Self::Cell(_) => SlotKind::Cell,
            Self::QuoteBody(_) => SlotKind::QuoteBody,
            Self::FigureBody(_) => SlotKind::FigureBody,
            Self::FootnoteBody(_) => SlotKind::FootnoteBody,
            Self::AdmonitionBody(_) => SlotKind::AdmonitionBody,
        }
    }

    /// The location of the tag that opens this slot.
    pub fn location(&self) -> Location {
        match self {
            Self::Item(location)
            | Self::TermDescription(location)
            | Self::Cell(location)
            | Self::QuoteBody(location)
            | Self::FigureBody(location)
            | Self::FootnoteBody(location)
            | Self::AdmonitionBody(location) => *location,
        }
    }

    /// The slot that the tag `inner` opens, if any.
    fn opened_by(inner: &Content, location: Location) -> Option<Self> {
        let elem = inner.elem();
        if let Some(marker) = inner.to_packed::<PdfMarkerTag>() {
            match marker.kind {
                PdfMarkerTagKind::ListItemBody => Some(Self::Item(location)),
                PdfMarkerTagKind::TermsItemBody => Some(Self::TermDescription(location)),
                _ => None,
            }
        } else if elem == TableCell::ELEM || elem == GridCell::ELEM {
            Some(Self::Cell(location))
        } else if let Some(quote) = inner.to_packed::<QuoteElem>() {
            // Only a block quote is a node. An inline one is text of its
            // paragraph: what is laid out in it stays in the slot around it.
            // The element is materialized, so `block` holds its realized
            // value (see `extract::is_excluded_scope`).
            quote
                .block
                .get(StyleChain::default())
                .then_some(Self::QuoteBody(location))
        } else if elem == FigureElem::ELEM {
            Some(Self::FigureBody(location))
        } else if elem == FootnoteEntry::ELEM {
            Some(Self::FootnoteBody(location))
        } else {
            None
        }
    }
}

/// Which of a laid-out element's ancestors matter to the emit pipeline.
#[derive(Debug, Default)]
pub struct Ancestry {
    /// Every located element laid out, in layout order, for
    /// [`Ancestry::named_by`].
    laid_out: Vec<LaidOut>,
    /// The elements that carry a label, by location.
    labelled: FxHashMap<Location, Labelled>,
    /// What the page shows for each smart quote, see [`ShownQuotes`].
    shown_quotes: ShownQuotes,
    /// Paragraphs that are part of an enclosing paragraph's own content,
    /// mapped to that paragraph. Emitting both would duplicate the text; the
    /// enclosing one absorbs the nested one's footnote/citation/reference
    /// edges instead.
    covered_by_par: FxHashMap<Location, Location>,
    /// The covered paragraphs that are an inline `box`'s body itself (see
    /// [`Ancestry::is_box_body`]).
    box_bodies: FxHashSet<Location>,
    /// For such a body made by a `context` or `layout` block, that block
    /// (see [`Ancestry::box_maker`]).
    box_makers: FxHashMap<Location, (Location, Span)>,
    /// For each paragraph laid out while block quotes' tags are open, those
    /// quotes, innermost first (see [`Ancestry::quotes_around`]).
    quotes_around: FxHashMap<Location, Vec<Location>>,
    /// Elements that sit inside an `ArtifactElem` — page furniture (headers,
    /// footers, page decorations), which Typst's accessibility model already
    /// marks as "not document content".
    in_artifact: FxHashSet<Location>,
    /// The headings written in the text, printed there or not. One that a
    /// page's header prints again is still the title of what follows (see
    /// [`Ancestry::keep_written_headings`]).
    written_headings: FxHashSet<Location>,
    /// The notes whose marks are drawn, in frame order (see
    /// [`Ancestry::drawn_notes`]).
    drawn_notes: Vec<Content>,
    /// The paragraphs of the pages' headers, footers, backgrounds and
    /// foregrounds (see `page_content`).
    margin_pars: FxHashMap<Location, MarginPar>,
    /// Each element's innermost slot, see [`Ancestry::slot_of`].
    slots: FxHashMap<Location, SlotKey>,
    /// Each list's, enum's or term list's item slots, in order.
    item_slots: FxHashMap<Location, Vec<SlotKey>>,
    /// Each table's or grid's cell slots, by the cell's `(x, y)` position.
    cell_slots: FxHashMap<Location, FxHashMap<(usize, usize), SlotKey>>,
    /// While walking: each cell whose tags closed with nothing between them,
    /// itself first, with what is open in its frames (see [`OpenStacks`]).
    cell_stacks: OpenStacks,
    /// Elements laid out inside something that already carries their text,
    /// see [`Ancestry::is_absorbed`].
    absorbed: FxHashSet<Location>,
    /// The figures with a caption that stand in a box of a line, each with
    /// its paragraph (see [`Ancestry::free_boxed_figures`]).
    figures_in_par: Vec<(Location, Location)>,
    /// See [`Ancestry::remade`].
    remade: FxHashMap<Location, Location>,
    /// The equations a show rule makes again, outermost first, each with the
    /// new one.
    remade_equations: Vec<(Location, Location)>,
    /// The figures a show rule makes again, each with the new one.
    remade_figures: Vec<(Location, Location)>,
    /// See [`Ancestry::is_freed`].
    freed_figures: FxHashSet<Span>,
    /// See [`Ancestry::link_around`].
    links_around: FxHashMap<Location, LinkDest>,
    /// See [`Ancestry::is_listing_line`].
    listing_lines: FxHashSet<Location>,
    /// The paragraphs a heading ends in without having started there, with
    /// that heading: see [`Ancestry::closed_heading`].
    closed_headings: FxHashMap<Location, Location>,
    /// Every grid, in layout order (see [`Ancestry::grids`]).
    grids: Vec<(Location, Content)>,
    /// The locations in `grids`.
    grid_locations: FxHashSet<Location>,
    /// Each grid's anchor (see [`Ancestry::grids`]).
    grid_anchors: FxHashMap<Location, Location>,
    /// The figures whose body has an element laid out in it that may become
    /// a node (see [`Ancestry::is_drawing`]).
    figures_with_nodes: FxHashSet<Location>,
    /// The figures whose body has such an element other than a paragraph, a
    /// grid or an equation: a list, a table, an image. Their body is never
    /// read as a drawing for the texts it shows.
    figures_with_blocks: FxHashSet<Location>,
    /// The figures whose body has an image: one made of shapes and texts (an
    /// SVG) is described by what is read off it, and stays an image.
    figures_with_images: FxHashSet<Location>,
    /// Whether the walk is in a chart its package said all of.
    quiet: super::drawing::Quiet,
    /// See [`Ancestry::drawn_tables`].
    drawn_tables: super::drawn_table::DrawnTables,
    /// Whether the source of the image to come was understood.
    is_image_said: bool,
    /// The figures that hold others with a caption: a panel of subfigures,
    /// each read on its own.
    panels: FxHashSet<Location>,
    /// The figures whose body has such an element inside a `place` that
    /// does not float, written in the body: a positioned drawing.
    figures_with_placed_nodes: FxHashSet<Location>,
    /// The figures whose body holds decorative content (an artifact): such
    /// a body is never kept as `raw`, which would carry its words.
    figures_with_artifacts: FxHashSet<Location>,
    /// While walking: the grids laid out in a figure's body that have no
    /// anchor yet, with that figure and whether they sit in a `place`.
    grids_in_figures: FxHashMap<Location, (Location, bool)>,
    /// The footnotes that have a printed entry, by the footnote's location.
    printed_notes: FxHashSet<Location>,
    /// What is open in each note's frames (see [`OpenStacks`]).
    note_stacks: OpenStacks,
    /// For each element made of text (see [`is_text_node`]), the locales
    /// its glyphs are set in, with how many glyphs each, in the order met.
    locales: FxHashMap<Location, Vec<(Locale, usize)>>,
    /// The locales of every glyph laid out outside an artifact, counted once
    /// per glyph run, with how many glyphs each, in the order met (see
    /// [`Ancestry::majority_lang`]).
    doc_locales: Vec<(Locale, usize)>,
    /// The text element holding the document's first glyph laid out outside
    /// an artifact, in frame order (see [`Ancestry::first_text_lang`]).
    first_text: Option<Location>,
    /// The paragraphs a label text is laid out in, in layout order, by the
    /// node that owns it: a heading's by the heading, a figure's caption by
    /// the figure, an admonition's printed title by its start marker (see
    /// [`Ancestry::label_pars`]).
    label_pars: FxHashMap<Location, Vec<Location>>,
    /// The covered paragraphs a caption is laid out in, in layout order, by the
    /// figure that owns it: the caption of a figure in a box is its own once
    /// the line of the box is known to be a shell (see
    /// [`Ancestry::open_shell`]).
    covered_labels: FxHashMap<Location, Vec<Location>>,
    /// Where each term is laid out, by its description's slot: the
    /// paragraph that opens the description, and the term's own tag in it
    /// (see [`Ancestry::term_text`]).
    term_texts: FxHashMap<Location, (Location, Location)>,
    /// The label texts laid out inside a paragraph rather than in
    /// paragraphs of their own, by their owner: that paragraph and the
    /// label's own tag in it (see [`Ancestry::label_range`]).
    label_ranges: FxHashMap<Location, (Location, Location)>,
    /// The start markers that an end marker closed: the admonitions.
    admonitions: FxHashSet<Location>,
    /// The start markers laid out inside a paragraph, with that paragraph.
    admonitions_in_par: FxHashMap<Location, Location>,
    /// The start markers whose printed title an enclosing paragraph
    /// renders.
    covered_titles: FxHashSet<Location>,
    /// The page each element that only wraps floats is drawn on, see
    /// [`Ancestry::into_drawn_pages`].
    drawn_pages: FxHashMap<Location, NonZeroUsize>,
    /// The headings the outline or the bibliography prints as its title
    /// (see [`Ancestry::is_generated_title`]).
    generated_titles: FxHashSet<Location>,
    /// What each drawing says (see [`Ancestry::drawing_text`]).
    drawing_texts: FxHashMap<Location, EcoString>,
    /// The same as nodes (see [`Ancestry::structured`]).
    structured: FxHashMap<Location, super::drawing::Structured>,
    /// The drawings outside any figure (see [`Ancestry::loose_drawings`]).
    loose_drawings: Vec<super::drawing::Loose>,
    /// The elements whose text is such a drawing's.
    in_loose_drawing: FxHashSet<Location>,
    /// Where the text of each cell starts, see [`Ancestry::cell_start`].
    cell_starts: FxHashMap<Location, f64>,
    /// See [`Ancestry::is_shell`].
    shells: FxHashSet<Location>,
    /// The paragraphs that are one if the paragraph covering them is, with
    /// what their boxes hold.
    boxed_shells: FxHashMap<Location, Vec<Boxed>>,
    /// See [`Ancestry::restyled_around`].
    restyled_around: FxHashMap<Location, Vec<Location>>,
    /// The lists and tables whose tags a paragraph holds.
    in_par: FxHashSet<Location>,
    /// The page being walked, from 0.
    page: usize,
}

/// Where a located element is laid out.
#[derive(Debug, Clone, Copy)]
struct LaidOut {
    location: Location,
    page: usize,
    /// The innermost body around it: an item's, a cell's, a note's…
    slot: Option<SlotKey>,
    in_note: bool,
}

/// An element that carries a label.
#[derive(Debug)]
struct Labelled {
    at: LaidOut,
    /// What is open around it, innermost first, and how many of these are in
    /// the same body as it.
    around: Vec<Location>,
    near: usize,
    /// The paragraph open when it starts and over before it ends: the first
    /// one in it, when it starts on a line that something else began.
    first_par: Option<Location>,
    /// Whether it is an item of a list, which Typst places after the list.
    is_item: bool,
    /// The place in [`Ancestry::laid_out`] of the first element in it, and of
    /// the first one after it, once it is over.
    start: usize,
    end: Option<usize>,
}

impl Ancestry {
    /// What the label on the element at `location` may name when the element
    /// is no node itself, best first: what is laid out in it (`#[…] <a>` around
    /// blocks), what it is laid out in (words of a paragraph), then, for an
    /// empty anchor, what comes next in the same body, or before.
    ///
    /// `node` gives the node of a location, and the first one it gives is it.
    pub fn named_by<T>(
        &self,
        location: Location,
        node: impl Fn(Location) -> Option<T>,
    ) -> Option<T> {
        let labelled = self.labelled.get(&location)?;
        let at = labelled.at;
        let end = labelled.end.unwrap_or(self.laid_out.len());
        let (near, far) = labelled.around.split_at(labelled.near);
        let inside = &self.laid_out[labelled.start..end];

        let first = |found: &[Location]| found.iter().find_map(|it| node(*it));
        let after = |is_fit: &dyn Fn(&LaidOut) -> bool| {
            let mut rest = self.laid_out[end..].iter().filter(|it| is_fit(it));
            rest.find_map(|it| node(it.location))
        };
        let before = |is_fit: &dyn Fn(&LaidOut) -> bool| {
            let past = self.laid_out[..labelled.start - 1].iter().rev();
            past.filter(|it| is_fit(it)).find_map(|it| node(it.location))
        };
        let beside = |other: &LaidOut| other.slot == at.slot;
        let on_page = |other: &LaidOut| beside(other) && other.page == at.page;
        // A page draws its notes after its text: they do not come next.
        let in_text = |other: &LaidOut| !other.in_note;

        labelled
            .first_par
            .and_then(&node)
            .or_else(|| inside.iter().find_map(|it| node(it.location)))
            .or_else(|| first(near))
            .or_else(|| labelled.is_item.then(|| before(&beside)).flatten())
            .or_else(|| after(&on_page))
            .or_else(|| before(&on_page))
            .or_else(|| after(&beside))
            .or_else(|| before(&beside))
            .or_else(|| first(far))
            .or_else(|| after(&in_text))
            .or_else(|| before(&in_text))
    }

    /// Reconstruct ancestry from a laid-out document's frames.
    #[typst_macros::time(name = "cnd ancestry")]
    pub fn from_document(
        paged: &typst_layout::PagedDocument,
        engine: &mut Engine,
    ) -> Self {
        let mut ancestry = Self::default();
        let mut found = Vec::new();
        // Tags stay open across pages, as in `walk`.
        let mut open = Vec::new();
        let mut parts = Parts::default();
        for page in paged.pages() {
            floats(&page.frame, engine, &mut open, &mut parts, &mut found);
        }
        let floats = Floats::new(found);
        let places = FloatPlaces::of(paged);
        let frames: Vec<&Frame> = paged.pages().iter().map(|page| &page.frame).collect();
        ancestry.drawn_pages = places.wrapper_pages(&frames);
        for elem in paged.introspector().query(&FootnoteEntry::ELEM.select()) {
            let Some(entry) = elem.to_packed::<FootnoteEntry>() else { continue };
            if let Some(note) = entry.note.location() {
                ancestry.printed_notes.insert(note);
            }
        }
        let mut stack: Vec<Open> = Vec::new();
        for (index, page) in paged.pages().iter().enumerate() {
            ancestry.page = index;
            walk(
                &page.frame,
                engine,
                &floats,
                &places,
                DrawScope::FLOW,
                &mut stack,
                &mut ancestry,
            );
        }
        if !ancestry.cell_slots.is_empty() {
            ancestry.cell_starts = super::program::cell_starts(&frames);
        }
        ancestry.keep_written_headings();
        ancestry.settle_brackets();
        ancestry.free_boxed_figures();
        ancestry.settle_remade_equations();
        ancestry.settle_remade_figures();
        let authored = super::drawing::Authored::of(paged, engine);
        let mut owned = authored.owned();
        let extent = |figure| {
            if ancestry.is_image(figure) {
                Some(Extent::Images)
            } else {
                (ancestry.is_drawing(figure) || ancestry.may_be_drawing(figure))
                    .then_some(Extent::All)
            }
        };
        let [figures, images] = super::drawing::read_all(paged, extent, &owned);
        #[expect(clippy::iter_over_hash_type, reason = "kept by image, in no order")]
        for (image, reading) in images {
            if owned.remove(&image).is_some() {
                ancestry.structured.insert(image, reading.structured);
            }
            ancestry.drawing_texts.insert(image, reading.text);
        }
        let mut loose = super::drawing::read_loose(paged, is_node_kind, &authored);
        #[expect(clippy::iter_over_hash_type, reason = "kept by figure, in no order")]
        for (figure, reading) in figures {
            // A theorem with a diagram in it is a text: the diagram is a node
            // of its own among its paragraphs.
            let held = loose.iter().filter(|drawing| drawing.figure == Some(figure));
            let drawn: Vec<usize> =
                held.map(|drawing| words(&drawing.reading.text).count()).collect();
            if !drawn.is_empty()
                && words(&reading.text).count() >= drawn.iter().sum::<usize>() + 5
            {
                ancestry.figures_with_placed_nodes.remove(&figure);
                continue;
            }
            let is_authored = owned.contains_key(&figure);
            if ancestry.is_image(figure) {
                if is_authored {
                    ancestry.structured.insert(figure, reading.structured);
                }
                ancestry.drawing_texts.insert(figure, reading.text);
                continue;
            }
            // Texts in boxes that links or axes tie together are one
            // drawing: apart, as paragraphs, they say less than it does.
            if !ancestry.is_drawing(figure) {
                let is_prose = reading.is_prose && reading.tied.is_none();
                let is_text = !reading.understood
                    || is_prose
                    || reading.is_mostly_text()
                    || reading.is_of_cards();
                if is_text && !is_authored {
                    continue;
                }
                ancestry.figures_with_placed_nodes.insert(figure);
            }
            ancestry.structured.insert(figure, reading.structured);
            ancestry.drawing_texts.insert(figure, reading.text);
        }
        loose.retain(|drawing| {
            drawing.figure.is_none_or(|figure| !ancestry.is_drawing(figure))
        });
        // A figure of texts or tables stays one, next to what its author says
        // of it.
        #[expect(clippy::iter_over_hash_type, reason = "kept by figure, in no order")]
        for (figure, said) in owned {
            if loose.iter().any(|drawing| drawing.figure == Some(figure)) {
                continue;
            }
            ancestry.structured.entry(figure).or_insert_with(|| {
                let mut structured = super::drawing::Structured::default();
                for told in said {
                    structured.add(told.body, told.beside);
                }
                structured
            });
        }
        ancestry.in_loose_drawing =
            loose.iter().flat_map(|drawing| &drawing.inner).copied().collect();
        ancestry.loose_drawings = loose;
        ancestry
    }

    /// The drawings a package lays out outside any figure, in layout order.
    pub fn loose_drawings(&self) -> &[super::drawing::Loose] {
        &self.loose_drawings
    }

    /// The element whose end closes the drawing at `location`.
    pub fn drawing_end(&self, location: Location) -> Location {
        let mut loose = self.loose_drawings.iter();
        loose
            .find(|drawing| drawing.location == location)
            .map_or(location, |drawing| drawing.end)
    }

    /// Whether the text of the element at `location` is that of a drawing
    /// outside any figure.
    pub fn in_loose_drawing(&self, location: Location) -> bool {
        self.in_loose_drawing.contains(&location)
    }

    /// Whether the paragraph at `location` is only the line that boxed
    /// blocks stand on: `#box(table(..))` alone, or two boxes side by side
    /// that hold lists. It has no word of its own, and what is in the boxes
    /// is a node as it would be out of them. Next to words, a boxed table is
    /// text of their paragraph.
    ///
    /// So is one that a show rule makes again, with its number before it: the
    /// new paragraph, laid out in it, is the node.
    pub fn is_shell(&self, location: Location) -> bool {
        self.shells.contains(&location)
    }

    /// Free the blocks and paragraphs that the paragraph `par` covers, once
    /// it is known to be a shell (see [`Ancestry::is_shell`]).
    fn open_shell(&mut self, par: Location, boxed: &[Boxed]) {
        self.shells.insert(par);
        for inner in boxed {
            if self.covered_by_par.get(&inner.location) != Some(&par) {
                continue;
            }
            self.covered_by_par.remove(&inner.location);
            self.box_bodies.remove(&inner.location);
            self.box_makers.remove(&inner.location);
            if let Some(owner) = inner.label_of {
                self.label_pars.entry(owner).or_default().push(inner.location);
            }
            if let Some(boxed) = self.boxed_shells.remove(&inner.location) {
                self.open_shell(inner.location, &boxed);
            }
            if let Some((figure, placed)) = inner.figure {
                if inner.is_block && !inner.is_grid {
                    self.figures_with_blocks.insert(figure);
                }
                self.note_figure_node(figure, placed);
            }
        }
    }

    /// The lists and tables the element at `location` is laid out in without
    /// being in one of their items or cells, innermost first: a show rule
    /// lays them out its own way (see [`crate::emit::restyled`]).
    pub fn restyled_around(&self, location: Location) -> &[Location] {
        self.restyled_around.get(&location).map_or(&[], Vec::as_slice)
    }

    /// Whether what is laid out now is in a cell or an item of a table or list
    /// that the paragraph `parent` lays out but does not cover: the one a show
    /// rule boxes (`show table: box`) is a node, and its text is in it.
    ///
    /// The tags of a table may also be around the paragraph (`show table: it =>
    /// align(center, box(it))`). Those of a list are always around the
    /// paragraph of a tight item, which covers the boxes in it.
    fn is_in_free_block(&self, stack: &[Open], parent: Location) -> bool {
        let Some(index) = stack.iter().rposition(|open| open.location == parent) else {
            return false;
        };
        // The margin of a page comes between the words of a paragraph that goes
        // on to the next, and is no part of it.
        let is_apart = |open: &Open| open.is_margin || open.is_artifact;
        if stack[index + 1..].iter().any(is_apart) {
            return false;
        }
        (index + 1..stack.len()).any(|part| {
            let owner = match stack[part].slot {
                Some(SlotKey::Cell(_)) => {
                    stack[..part].iter().rev().find(|open| open.owns_cells)
                }
                Some(SlotKey::Item(_)) => {
                    stack[index..part].iter().rev().find(|open| open.owns_items)
                }
                _ => None,
            };
            owner.is_some_and(|owner| {
                owner.may_be_restyled
                    && !self.covered_by_par.contains_key(&owner.location)
            })
        })
    }

    /// Whether the list or table at `location` is laid out in a paragraph.
    pub fn is_in_par(&self, location: Location) -> bool {
        self.in_par.contains(&location)
    }

    /// Whether the figure at `figure`, which is not a drawing by the nodes
    /// laid out in it, holds nothing but texts: it is one when its shapes
    /// tie them together.
    fn may_be_drawing(&self, figure: Location) -> bool {
        self.figures_with_nodes.contains(&figure)
            && !self.panels.contains(&figure)
            && !self.figures_with_blocks.contains(&figure)
            && !self.figures_with_images.contains(&figure)
            && !self.figures_with_artifacts.contains(&figure)
    }

    /// Whether the figure at `figure` holds images and no other block.
    fn is_image(&self, figure: Location) -> bool {
        self.figures_with_images.contains(&figure)
            && !self.is_drawing(figure)
            && !self.figures_with_blocks.contains(&figure)
            && !self.figures_with_artifacts.contains(&figure)
    }

    /// What the drawing in the figure at `figure` says, read off its shapes
    /// and texts (see [`crate::emit::drawing`]).
    pub fn drawing_text(&self, figure: Location) -> Option<&EcoString> {
        self.drawing_texts.get(&figure)
    }

    /// The same as [`Ancestry::drawing_text`], as nodes and the words they
    /// leave out; `None` when no reader gave a node.
    pub fn structured(&self, figure: Location) -> Option<&super::drawing::Structured> {
        let mut loose = self.loose_drawings.iter();
        let found = self.structured.get(&figure).or_else(|| {
            Some(&loose.find(|drawing| drawing.location == figure)?.reading.structured)
        });
        found.filter(|structured| !structured.bodies.is_empty())
    }

    /// The tables a package lays out by itself, by the marks of its adapter.
    pub fn drawn_tables(&self) -> &super::drawn_table::DrawnTables {
        &self.drawn_tables
    }

    /// The realized paragraphs the label text of the node at `owner` is laid
    /// out in, in layout order: a heading's text, a figure's caption, an
    /// admonition's printed title. A paragraph that an enclosing one renders
    /// (an inline `box`) is not among them: that one holds its text.
    ///
    /// Each paragraph is the innermost absorbed one of its owner, so the
    /// copy of a heading an outline lays out, absorbed by the outline, is
    /// not the heading's.
    pub fn label_pars(&self, owner: Location) -> &[Location] {
        self.label_pars.get(&owner).map_or(&[], Vec::as_slice)
    }

    /// The paragraphs that hold a caption and are in a line of words that
    /// renders them too: a figure in a box in a sentence.
    pub fn covered_label_pars(&self, owner: Location) -> &[Location] {
        self.covered_labels.get(&owner).map_or(&[], Vec::as_slice)
    }

    /// Where the term of the description slot at `slot` is laid out: the
    /// paragraph its description opens with, and the location of the term's
    /// own tag in it, which bounds the term's text.
    pub fn term_text(&self, slot: Location) -> Option<(Location, Location)> {
        self.term_texts.get(&slot).copied()
    }

    /// Where the label text of the node at `owner` is laid out when a show
    /// rule lays it out inline (`show figure.caption: it => [-- #it.body]`):
    /// the paragraph holding the label's tags, and the location of the
    /// label's own tag, which bounds its text there.
    pub fn label_range(&self, owner: Location) -> Option<(Location, Location)> {
        self.label_ranges.get(&owner).copied()
    }

    /// Every label laid out inline (see [`Ancestry::label_range`]): its
    /// owner, the paragraph holding it and the label's own tag.
    pub fn label_ranges(&self) -> impl Iterator<Item = (Location, Location, Location)> {
        self.label_ranges
            .iter()
            .map(|(owner, (par, tag))| (*owner, *par, *tag))
    }

    /// What the page shows for each smart quote, handed over to the
    /// extraction (see [`crate::emit::shown_quotes::install`]).
    pub fn take_shown_quotes(&mut self) -> ShownQuotes {
        std::mem::take(&mut self.shown_quotes)
    }

    /// Give what was laid out after a start marker that no end marker
    /// closed — one written by hand, or cut off by the container it was
    /// written in — the slot that marker itself sits in: such a marker
    /// brackets nothing (see [`Ancestry::is_admonition`]).
    fn settle_brackets(&mut self) {
        let unpaired = |slot: &SlotKey| {
            slot.kind() == SlotKind::AdmonitionBody
                && !self.admonitions.contains(&slot.location())
        };
        let stray: Vec<(Location, SlotKey)> = self
            .slots
            .iter()
            .filter(|(_, slot)| unpaired(slot))
            .map(|(location, slot)| (*location, *slot))
            .collect();
        // Each is settled against the slots as the walk left them, so the
        // order they come in does not matter.
        let mut settled = Vec::with_capacity(stray.len());
        for (location, mut slot) in stray {
            // Up through every unpaired marker it sits in; markers are
            // finitely nested, the bound only guards a cycle.
            let mut outer = None;
            for _ in 0..64 {
                match self.slots.get(&slot.location()) {
                    Some(next) if unpaired(next) => slot = *next,
                    found => {
                        outer = found.copied();
                        break;
                    }
                }
            }
            settled.push((location, outer));
        }
        for (location, outer) in settled {
            match outer {
                Some(slot) => self.slots.insert(location, slot),
                None => self.slots.remove(&location),
            };
        }
    }

    /// Whether the start marker at `location` opens an admonition: an end
    /// marker closed it.
    pub fn is_admonition(&self, location: Location) -> bool {
        self.admonitions.contains(&location)
    }

    /// Whether the admonition at `location` is laid out in an inline `box`
    /// whose paragraph renders it, title included: its start marker sits
    /// in a paragraph, and its printed title, if any, is part of one. Its
    /// body then routes nothing (see `convert`).
    pub fn is_boxed_admonition(&self, location: Location, has_title: bool) -> bool {
        self.admonitions_in_par.contains_key(&location)
            && (!has_title || self.covered_titles.contains(&location))
    }

    /// The notes whose marks are on the pages, whether or not the introspector
    /// knows them. One drawn twice is there twice.
    pub fn drawn_notes(&self) -> &[Content] {
        &self.drawn_notes
    }

    /// Keep the headings that a page's header prints by giving the heading
    /// itself back (`query(heading).last()`): the copy shares the location of
    /// the one written in the text, which a theme for slides leaves silent.
    /// It is a title, whatever the margin that prints it.
    fn keep_written_headings(&mut self) {
        let written = std::mem::take(&mut self.written_headings);
        self.in_artifact.retain(|location| !written.contains(location));
    }

    /// Whether the figure written at `span`, in a box of a line, is a node with
    /// its caption and all it holds: the line then says nothing of it.
    pub fn is_freed(&self, span: Span) -> bool {
        self.freed_figures.contains(&span)
    }

    /// The equations and figures that a show rule makes again, with another
    /// number or label, each with the one the page shows: that one is the node.
    pub fn remade(&self) -> impl Iterator<Item = (Location, Location)> {
        self.remade.iter().map(|(written, mut shown)| {
            while let Some(again) = self.remade.get(shown) {
                shown = again;
            }
            (*written, *shown)
        })
    }

    /// The equations and figures a show rule made of another.
    pub fn made_again(&self) -> FxHashSet<Location> {
        self.remade.values().copied().collect()
    }

    /// Whether a show rule makes the element at `location` again.
    pub fn is_remade(&self, location: Location) -> bool {
        self.remade.contains_key(&location)
    }

    /// Put each equation made again where the first one is: what its rule lays
    /// it out in is no node.
    fn settle_remade_equations(&mut self) {
        for (equation, again) in std::mem::take(&mut self.remade_equations) {
            self.take_slot(equation, again);
        }
    }

    /// Give the element at `again` the slot of the one at `location`.
    fn take_slot(&mut self, location: Location, again: Location) {
        match self.slots.get(&location).copied() {
            Some(slot) => self.slots.insert(again, slot),
            None => self.slots.remove(&again),
        };
    }

    /// Keep one node for a figure made again, unless its rule prints more in
    /// it than the new one.
    fn settle_remade_figures(&mut self) {
        for (figure, again) in std::mem::take(&mut self.remade_figures) {
            let body = SlotKey::FigureBody(figure);
            let is_alone = self.slots.iter().all(|(location, slot)| {
                *slot != body || *location == again || self.is_absorbed(*location)
            });
            if !is_alone || self.remade.contains_key(&figure) {
                continue;
            }
            self.remade.insert(figure, again);
            self.take_slot(figure, again);
        }
    }

    /// Whether there is any such figure.
    pub fn frees_figures(&self) -> bool {
        !self.freed_figures.is_empty()
    }

    /// Put each figure that stands in a box of a line beside that line: the
    /// list or the grid of the box that holds it is text of the paragraph,
    /// and no node.
    fn free_boxed_figures(&mut self) {
        for (figure, par) in std::mem::take(&mut self.figures_in_par) {
            let mut par = par;
            while let Some(outer) = self.covered_by_par.get(&par) {
                par = *outer;
            }
            if self.shells.contains(&par) {
                continue;
            }
            match self.slots.get(&par).copied() {
                Some(slot) => self.slots.insert(figure, slot),
                None => self.slots.remove(&figure),
            };
        }
    }

    /// The paragraph this one is part of, if any.
    ///
    /// The free function of the same name below states the rule.
    pub fn covering_par(&self, location: Location) -> Option<Location> {
        self.covered_by_par.get(&location).copied()
    }

    /// Whether the covered paragraph at `location` is the body of an inline
    /// `box` itself, laid out directly in the line of the paragraph covering
    /// it — not a paragraph of a list, a table or another block laid out in
    /// the box.
    pub fn is_box_body(&self, location: Location) -> bool {
        self.box_bodies.contains(&location)
    }

    /// The `context` or `layout` block that made the box body at `location`,
    /// with its span. The paragraph covering the box holds the block as
    /// written, before it runs: it shares no span with what the block
    /// returned, only the block's own.
    pub fn box_maker(&self, location: Location) -> Option<(Location, Span)> {
        self.box_makers.get(&location).copied()
    }

    /// The block quotes whose start and end tags the paragraph at `location`
    /// is laid out between, in frame order, innermost first — whatever slot
    /// the paragraph is given. A show rule that lays a quote out in a boxed
    /// grid gives its paragraphs the grid's cells as slots, never the
    /// quote's body; its attribution is still laid out between its tags.
    pub fn quotes_around(&self, location: Location) -> &[Location] {
        self.quotes_around.get(&location).map_or(&[], Vec::as_slice)
    }

    /// The paragraphs drawn in the pages' margins.
    pub fn margin_pars(&self) -> &FxHashMap<Location, MarginPar> {
        &self.margin_pars
    }

    /// Read the paragraphs at `locations`, drawn in the pages' margins, as
    /// the document's own.
    pub fn admit(&mut self, locations: &[Location]) {
        for location in locations {
            self.in_artifact.remove(location);
            self.absorbed.remove(location);
            self.slots.remove(location);
        }
        self.margin_pars.retain(|location, _| locations.contains(location));
    }

    /// Whether `location` sits inside page furniture marked as a PDF artifact.
    pub fn is_artifact(&self, location: Location) -> bool {
        self.in_artifact.contains(&location)
    }

    /// The page each element that only wraps floats is drawn on, when it
    /// differs from where its tags sit.
    ///
    /// A floating figure is a `place` wrapped in the figure's tags: both
    /// sit where the figure is written, while the body is drawn at the top
    /// or bottom of a page that may be another one. The element begins on
    /// the earliest page one of its floats' bodies is drawn on. What is
    /// laid out in a float's body already has the page it is drawn on.
    pub fn into_drawn_pages(self) -> FxHashMap<Location, NonZeroUsize> {
        self.drawn_pages
    }

    /// Every location inside a PDF artifact.
    pub fn artifact_locations(&self) -> &FxHashSet<Location> {
        &self.in_artifact
    }

    /// The innermost slot enclosing the element at `location`: the body of
    /// the container whose node holds it.
    ///
    /// Only a container the element is written in counts (see
    /// [`Open::encloses`]): a float drawn inside a container it is not
    /// written in does not join it. A float's body drawn before the slot it
    /// is written in opens — on an earlier page, while the list is open
    /// around it — takes the slot open where its `place` is written.
    pub fn slot_of(&self, location: Location) -> Option<SlotKey> {
        self.slots.get(&location).copied()
    }

    /// The item slots of the list, enum or term list at `location`, in the
    /// order its items are laid out.
    pub fn item_slots(&self, location: Location) -> &[SlotKey] {
        self.item_slots.get(&location).map_or(&[], Vec::as_slice)
    }

    /// The slot of the cell at column `x`, row `y` of the table or grid at
    /// `owner`: the first laid-out copy of that cell.
    pub fn cell_slot(&self, owner: Location, x: usize, y: usize) -> Option<SlotKey> {
        self.cell_slots.get(&owner)?.get(&(x, y)).copied()
    }

    /// Where the text of that cell starts, in points from the page's left.
    pub fn cell_start(&self, owner: Location, x: usize, y: usize) -> Option<f64> {
        let slot = self.cell_slot(owner, x, y)?;
        self.cell_starts.get(&slot.location()).copied()
    }

    /// How many distinct cells of the table or grid at `owner` were laid
    /// out.
    pub fn cell_slot_count(&self, owner: Location) -> usize {
        self.cell_slots.get(&owner).map_or(0, FxHashMap::len)
    }

    /// Every grid of the document, in layout order, with its anchor: the
    /// first element laid out inside it that the introspector knows and
    /// that may become a node (see [`is_node_kind`]).
    ///
    /// A grid is not `Locatable`, so unless it is labelled the introspector
    /// does not know it: it gives the grid no page, no state and no place
    /// in reading order. Its anchor stands in for it there. A grid whose
    /// anchor is `None` holds nothing that becomes a node.
    pub fn grids(&self) -> impl Iterator<Item = (Location, &Content, Option<Location>)> {
        self.grids.iter().map(|(location, grid)| {
            (*location, grid, self.grid_anchors.get(location).copied())
        })
    }

    /// Whether the element at `location` is laid out inside something that
    /// carries its text already, or that carries none: a list item's marker
    /// (`ListItemLabel`), a term (`TermsItemLabel`), a footnote's number (a
    /// `Label` marker), a heading, a code block, an equation, the outline,
    /// the bibliography, or an artifact. A paragraph found there is never a
    /// node.
    pub fn is_absorbed(&self, location: Location) -> bool {
        self.absorbed.contains(&location) || self.is_artifact(location)
    }

    /// Where a link leads that is written around the paragraph at `location`,
    /// not in it: around a block, a list, a grid.
    pub fn link_around(&self, location: Location) -> Option<&LinkDest> {
        self.links_around.get(&location)
    }

    /// Whether the figure at `location` is a line of a listing, which a
    /// package draws as a figure to give it a label.
    pub fn is_listing_line(&self, location: Location) -> bool {
        self.listing_lines.contains(&location)
    }

    /// The heading that ends in the paragraph at `location`, having started
    /// before it: a show rule prints a block, then the title in the line of
    /// the text it titles. The rest of the paragraph is that text.
    pub fn closed_heading(&self, location: Location) -> Option<Location> {
        self.closed_headings.get(&location).copied()
    }

    /// Whether the heading at `location` is the title the outline or the
    /// bibliography prints: it is no node unless body content follows it in
    /// its section (see `convert::drop_empty_generated_titles`).
    pub fn is_generated_title(&self, location: Location) -> bool {
        self.generated_titles.contains(&location)
    }

    /// Note that an element that may become a node is laid out in the body
    /// of the figure at `figure`, inside a `place` that does not float,
    /// written in the body, when `placed`.
    fn note_figure_node(&mut self, figure: Location, placed: bool) {
        self.figures_with_nodes.insert(figure);
        if placed {
            self.figures_with_placed_nodes.insert(figure);
        }
    }

    /// The language of the text the element at `location` lays out: the
    /// locale most of its glyphs are set in, the first met on a tie. `None`
    /// for an element that lays out no glyph, or that is not made of text.
    ///
    /// Realization keeps no style chain with a paragraph, so the locale is
    /// read where layout recorded it, on each run of glyphs.
    ///
    /// This differs on purpose from the PDF export's tagging, where a
    /// group takes the language of its first child. A CND text has one
    /// `lang` for the whole of it, and a foreign phrase inside it is not
    /// modeled (spec §4.1): the language most of the text is in describes
    /// it, where the first run would let a paragraph opening on a quoted
    /// foreign word take that word's language. The tie-break keeps the
    /// result deterministic.
    pub fn lang_of(&self, location: Location) -> Option<EcoString> {
        self.lang_of_all(&[location])
    }

    /// The language of the text laid out in all of `locations` together
    /// (see [`Ancestry::lang_of`]): a label text laid out in several
    /// paragraphs.
    pub fn lang_of_all(&self, locations: &[Location]) -> Option<EcoString> {
        let mut counts: Vec<(Locale, usize)> = Vec::new();
        for location in locations {
            for &(locale, count) in self.locales.get(location).into_iter().flatten() {
                match counts.iter_mut().find(|(known, _)| *known == locale) {
                    Some((_, total)) => *total += count,
                    None => counts.push((locale, count)),
                }
            }
        }
        majority(&counts)
    }

    /// The language most of the document's glyphs are set in, page
    /// furniture and other artifacts left out, the first one met on a tie
    /// (as in [`Ancestry::lang_of`]). `None` when the document lays out no
    /// glyph.
    pub fn majority_lang(&self) -> Option<EcoString> {
        majority(&self.doc_locales)
    }

    /// The language of the document's first text (see
    /// [`Ancestry::lang_of`]): the innermost element whose locales are
    /// counted around the first glyph laid out outside an artifact, in frame
    /// order. `None` when there is no such glyph.
    pub fn first_text_lang(&self) -> Option<EcoString> {
        self.lang_of(self.first_text?)
    }

    /// Whether the figure at `figure` is a drawing (cnd-sdk spec §6.7): its
    /// body lays out no element that may become a node (a `rect`, a line, a
    /// canvas of shapes; an empty paragraph does not count), or an element
    /// laid out in it sits inside a `place` that does not float, written in
    /// the body — a diagram, or a helper that positions labels. Its content
    /// is then its source, not the scattered pieces lifted out of it.
    ///
    /// A body holding decorative content and no node is not a drawing: its
    /// source would carry the decoration's words. Nor is one holding figures
    /// with captions of their own.
    pub fn is_drawing(&self, figure: Location) -> bool {
        if self.panels.contains(&figure) {
            return false;
        }
        self.figures_with_placed_nodes.contains(&figure)
            || (!self.figures_with_nodes.contains(&figure)
                && !self.figures_with_artifacts.contains(&figure))
    }
}

/// The locale counted most often in `counts`, the first one met on a tie.
fn majority(counts: &[(Locale, usize)]) -> Option<EcoString> {
    let mut best: Option<(Locale, usize)> = None;
    for &(locale, count) in counts {
        if best.is_none_or(|(_, most)| count > most) {
            best = Some((locale, count));
        }
    }
    best.map(|(locale, _)| locale.rfc_3066())
}

/// Whether a paragraph laid out inside `inner` is absorbed (see
/// [`Ancestry::is_absorbed`]). Artifacts are left to [`DrawScope`]: what is
/// open around a float's body has nothing to do with it.
fn absorbs(inner: &Content) -> bool {
    if let Some(marker) = inner.to_packed::<PdfMarkerTag>() {
        return matches!(
            marker.kind,
            PdfMarkerTagKind::ListItemLabel
                | PdfMarkerTagKind::TermsItemLabel
                | PdfMarkerTagKind::Label
        );
    }
    let elem = inner.elem();
    // An admonition's printed title, which its node carries.
    admonition::is_title(inner)
        || elem == HeadingElem::ELEM
        || elem == RawElem::ELEM
        || elem == EquationElem::ELEM
        || elem == OutlineElem::ELEM
        || elem == BibliographyElem::ELEM
        // A figure's caption, which the figure node carries.
        || elem == FigureCaption::ELEM
}

/// Whether `inner` owns item slots: a list, an enum or a term list.
fn owns_items(inner: &Content) -> bool {
    let elem = inner.elem();
    elem == ListElem::ELEM || elem == EnumElem::ELEM || elem == TermsElem::ELEM
}

/// Whether `inner` is of a kind that the emit pipeline may turn into a node
/// (the elements `convert` queries, and an admonition's start marker).
fn is_node_kind(inner: &Content) -> bool {
    let elem = inner.elem();
    admonition::marker(inner) == Some(admonition::Marker::Start)
        || elem == ParElem::ELEM
        || elem == HeadingElem::ELEM
        || elem == TableElem::ELEM
        || elem == FigureElem::ELEM
        || elem == QuoteElem::ELEM
        || elem == RawElem::ELEM
        || elem == EquationElem::ELEM
        || elem == ListElem::ELEM
        || elem == EnumElem::ELEM
        || elem == TermsElem::ELEM
        || elem == ImageElem::ELEM
}

/// Whether `inner` is a block raw or a block equation: a node of its own,
/// with no slot.
fn is_block_leaf(inner: &Content) -> bool {
    if let Some(raw) = inner.to_packed::<RawElem>() {
        return raw.block.get(StyleChain::default());
    }
    inner
        .to_packed::<EquationElem>()
        .is_some_and(|equation| equation.block.get(StyleChain::default()))
}

/// Whether `inner` owns cell slots: a table or a grid.
fn owns_cells(inner: &Content) -> bool {
    let elem = inner.elem();
    elem == TableElem::ELEM || elem == GridElem::ELEM
}

/// The resolved `(x, y)` position of a table or grid cell. The tag holds the
/// materialized cell, whose position the grid resolved.
fn cell_position(inner: &Content) -> Option<(usize, usize)> {
    let styles = StyleChain::default();
    if let Some(cell) = inner.to_packed::<TableCell>() {
        Some((cell.x.get(styles).custom()?, cell.y.get(styles).custom()?))
    } else if let Some(cell) = inner.to_packed::<GridCell>() {
        Some((cell.x.get(styles).custom()?, cell.y.get(styles).custom()?))
    } else {
        None
    }
}

/// Whether `inner` is a `place` that floats. Materialized, so `float` holds
/// its realized value (see `extract::is_excluded_scope`).
fn is_float(inner: &Content) -> bool {
    inner
        .to_packed::<PlaceElem>()
        .is_some_and(|place| place.float.get(StyleChain::default()))
}

/// Whether `inner` is a `place` that does not float: content positioned at
/// a fixed point of its container.
fn is_placed(inner: &Content) -> bool {
    inner
        .to_packed::<PlaceElem>()
        .is_some_and(|place| !place.float.get(StyleChain::default()))
}

/// Whether a `place` that does not float, written in the body of the
/// figure at `figure`, is open deeper on `stack` than the figure itself. A
/// `place` written around the figure — by a show rule
/// (`show figure: it => place(center, it)`), say — is laid out inside it
/// too, but is not written in its body, so it does not count. When the
/// body's source range is unknown, any such `place` counts.
fn is_placed_in(stack: &[Open], figure: Location) -> bool {
    let Some(index) = stack.iter().rposition(|open| open.location == figure) else {
        return false;
    };
    let body = stack[index].body_range;
    stack[index + 1..].iter().any(|open| {
        open.is_placed
            && match (body, open.range) {
                (Some(body), Some(place)) => contains(body, place),
                (Some(_), None) => false,
                (None, _) => true,
            }
    })
}

/// What identifies a float's body once it is drawn away from its tags.
struct Float {
    /// Where the `place` is written (see [`float_range`]). A paragraph whose
    /// own range lies inside it is that float's content, whatever text it
    /// realizes to.
    range: Option<SourceRange>,
    /// What the body is made of (see [`body_spans`]): a paragraph built from
    /// any of it is part of the body, not merely a paragraph that the call
    /// reaches across in the source.
    body: FxHashSet<Span>,
    /// The body's text, for a paragraph whose range says nothing about the
    /// float (a string passed through `upper`, `text`…, a body built from an
    /// earlier `#let`), which only its words can identify.
    text: String,
    /// The elements open where the `place` is written: what it really sits
    /// in, unlike what is open where its body is drawn.
    ancestors: FxHashSet<Location>,
    /// The innermost slot open where the `place` is written.
    slot: Option<SlotKey>,
    /// The `place` itself: the logical parent of the group its body is
    /// drawn in.
    location: Option<Location>,
}

impl Float {
    /// Whether `par` lies inside this float in the source.
    fn holds_by_range(&self, par: &OpenPar) -> bool {
        par.range
            .zip(self.range)
            .is_some_and(|(inner, outer)| contains(outer, inner))
    }

    /// Whether some of what `par` is made of may lie inside this float.
    fn meets(&self, par: &OpenPar) -> bool {
        par.range.zip(self.range).is_some_and(|(inner, outer)| {
            inner.file == outer.file && inner.start < outer.end && outer.start < inner.end
        })
    }

    /// Whether `par` is built from some of this float's body.
    fn holds_in_body(&self, par: &OpenPar) -> bool {
        children::traverse(&par.content, &mut |element| {
            if self.body.contains(&element.span()) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .is_break()
    }

    /// Whether `par` says nothing the float's body does not say.
    fn holds_by_text(&self, par: &OpenPar) -> bool {
        // Most paragraphs are longer than any float's text; skipping them
        // here spares setting up a search for each one.
        let text = par.text();
        text.len() <= self.text.len() && occurs_as_words(&self.text, text)
    }
}

/// Collect every float of the document.
///
/// A separate pass, because a float is drawn away from its tags: they open
/// and close where it is written, and its body lands wherever it fits —
/// possibly before them, at the top of the page.
fn floats(
    frame: &Frame,
    engine: &Engine,
    open: &mut Vec<(Location, Option<SlotKey>)>,
    parts: &mut Parts<Vec<(Location, Option<SlotKey>)>>,
    out: &mut Vec<Float>,
) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => {
                let around = parts.enter(group, open);
                floats(&group.frame, engine, open, parts, out);
                parts.leave(group, open, around);
            }
            FrameItem::Tag(tag @ Tag::Start(inner, _)) => {
                if is_float(inner)
                    && let Some(place) = inner.to_packed::<PlaceElem>()
                {
                    out.push(Float {
                        range: float_range(engine, inner),
                        body: body_spans(&place.body),
                        text: paragraphs_text(&place.body),
                        ancestors: open.iter().map(|(location, _)| *location).collect(),
                        slot: open.iter().rev().find_map(|(_, slot)| *slot),
                        location: inner.location(),
                    });
                }
                let Some(location) = inner.location() else { continue };
                // An admonition's bracket, as in `walk`.
                match admonition::marker(inner) {
                    Some(admonition::Marker::Start) => {
                        open.push((location, Some(SlotKey::AdmonitionBody(location))));
                    }
                    Some(admonition::Marker::End) => {
                        if let Some(index) =
                            open.iter().rposition(|(_, slot)| is_bracket(*slot))
                        {
                            open.remove(index);
                        }
                    }
                    None => open.push((location, SlotKey::opened_by(inner, location))),
                }
                parts.follow(tag, open);
            }
            // As in `walk`, pop to the matching start; a bracket is closed by
            // its end marker only.
            FrameItem::Tag(Tag::End(location, ..)) => {
                if let Some(index) = open
                    .iter()
                    .rposition(|(open, slot)| open == location && !is_bracket(*slot))
                {
                    open.truncate(index);
                }
            }
            _ => {}
        }
    }
}

/// Whether `slot` is an admonition's bracket.
fn is_bracket(slot: Option<SlotKey>) -> bool {
    slot.is_some_and(|slot| slot.kind() == SlotKind::AdmonitionBody)
}

/// The document's floats, indexed so that a paragraph or a tag is only
/// tested against the few floats that can hold it: a long document has
/// thousands of each.
struct Floats {
    all: Vec<Float>,
    /// The floats with a source range, per file, sorted by where it starts.
    by_start: FxHashMap<FileId, Vec<RangeEntry>>,
    /// The floats whose text has each word (a maximal run of letters and
    /// digits) in it.
    by_word: FxHashMap<String, Vec<usize>>,
    /// Each float, by its `place`'s location.
    by_location: FxHashMap<Location, usize>,
}

/// A float's source range in [`Floats::by_start`].
struct RangeEntry {
    start: usize,
    end: usize,
    /// The furthest end of this range and of every one sorted before it.
    reach: usize,
    index: usize,
}

impl Floats {
    fn new(all: Vec<Float>) -> Self {
        let mut by_start: FxHashMap<FileId, Vec<RangeEntry>> = FxHashMap::default();
        let mut by_word: FxHashMap<String, Vec<usize>> = FxHashMap::default();
        for (index, float) in all.iter().enumerate() {
            if let Some(range) = float.range {
                by_start.entry(range.file).or_default().push(RangeEntry {
                    start: range.start,
                    end: range.end,
                    reach: range.end,
                    index,
                });
            }
            for word in words(&float.text) {
                let floats = by_word.entry(word.to_owned()).or_default();
                if floats.last() != Some(&index) {
                    floats.push(index);
                }
            }
        }
        // Each file's list is sorted on its own, whatever order they come in.
        #[allow(clippy::iter_over_hash_type)]
        for entries in by_start.values_mut() {
            entries.sort_by_key(|entry| entry.start);
            let mut reach = 0;
            for entry in entries.iter_mut() {
                reach = reach.max(entry.end);
                entry.reach = reach;
            }
        }
        let by_location = all
            .iter()
            .enumerate()
            .filter_map(|(index, float)| Some((float.location?, index)))
            .collect();
        Self { all, by_start, by_word, by_location }
    }

    /// The floats that may hold `par` by its range or by its words (see
    /// [`Float::holds_by_range`], [`Float::holds_by_text`]), sorted; a
    /// superset, which those two tests narrow down.
    fn candidates(&self, par: &OpenPar) -> Vec<usize> {
        let mut out = Vec::new();
        if self.all.is_empty() {
            return out;
        }
        // A float holding the paragraph's range starts at or before it, and
        // one sorted earlier still can only if some range that far back
        // reaches the paragraph's end.
        if let Some(range) = par.range
            && let Some(entries) = self.by_start.get(&range.file)
        {
            let after = entries.partition_point(|entry| entry.start <= range.start);
            for entry in entries[..after].iter().rev() {
                if entry.reach < range.end {
                    break;
                }
                if entry.end >= range.end {
                    out.push(entry.index);
                }
            }
        }
        // Text that occurs as words in a float's text has each of its own
        // words there whole (see `occurs_as_words`), so the floats having
        // its rarest word are enough. Text with no word at all (punctuation
        // alone) can be anywhere.
        let rarest = words(par.text())
            .map(|word| self.by_word.get(word).map_or(&[][..], Vec::as_slice))
            .min_by_key(|floats| floats.len());
        match rarest {
            Some(floats) => out.extend(floats),
            None if !par.text().is_empty() => out.extend(0..self.all.len()),
            None => {}
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// The maximal runs of letters and digits in `text`.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

/// How far a floating `place` reaches in the source: the call itself and
/// whatever its body writes from there on.
///
/// Unlike [`content_range`], this ignores body spans that start before the
/// call — content defined earlier by a `#let` and only used here. Their hull
/// would stretch from that definition to the call and take in every
/// paragraph written in between.
///
/// It does not settle every case. A helper defined in the preamble,
/// `#let aside(x) = place(…)[#x]`, has its `place` span there and its body at
/// the call site, so the range still reaches across the paragraphs written in
/// between, and they count as surely held by this float. That is why a
/// range never makes a paragraph a float's *body* on its own: that also
/// takes its words and its spans (see `OpenPar::body_of`).
fn float_range(engine: &Engine, place: &Content) -> Option<SourceRange> {
    let call = source_range(engine, place.span())?;
    let mut range = call;
    let _ = children::traverse(place, &mut |element| {
        if let Some(found) = source_range(engine, element.span())
            && found.file == call.file
            && found.start >= call.start
        {
            range.end = range.end.max(found.end);
        }
        ControlFlow::<()>::Continue(())
    });
    Some(range)
}

/// The spans of everything a float's body holds. Unlike a source range,
/// this does not reach across the text written between two of them: a
/// helper defined in the preamble, `#let aside(x) = place(…)[Aside: #x]`,
/// holds spans both there and at its call, and a paragraph written in between
/// shares none of them.
pub(crate) fn body_spans(body: &Content) -> FxHashSet<Span> {
    let mut spans = FxHashSet::default();
    let _ = children::traverse(body, &mut |element| {
        let span = element.span();
        if !span.is_detached() {
            spans.insert(span);
        }
        ControlFlow::<()>::Continue(())
    });
    spans
}

/// The normalized text of `body`, with a space where a paragraph break
/// separates two of its paragraphs — `extract_text` yields nothing for the
/// break, which would glue the last word of one to the first of the next.
fn paragraphs_text(body: &Content) -> String {
    let Some(sequence) = body.to_packed::<SequenceElem>() else {
        return normalized_text(body);
    };
    sequence
        .children
        .split(|child| child.is::<ParbreakElem>())
        .map(|run| normalized_text(&Content::sequence(run.iter().cloned())))
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// What is open in the frames of each printed note, by the footnote's
/// location, or of each cell laid out across pages, by the cell's.
///
/// A note is drawn in a frame of its own at the bottom of the page, while
/// the paragraph holding its marker — and whatever else of the flow — is
/// still open. A note too long for its page continues in another frame on
/// the next page, with no entry tag: its entry, and a list broken with it,
/// opened on the first page. So each note's frames are walked with a stack
/// of their own, kept from one frame to the next: the flow's tags neither
/// enclose the note's content nor close what the note left open, and the
/// rest of a note continues inside its entry.
///
/// The cells of a row that breaks are drawn the same way, with one
/// difference: what is open around their table encloses them too.
#[derive(Default)]
struct OpenStacks(FxHashMap<Location, Vec<Open>>);

impl OpenStacks {
    fn take(&mut self, parent: Location) -> Vec<Open> {
        self.0.remove(&parent).unwrap_or_default()
    }

    fn keep(&mut self, parent: Location, stack: Vec<Open>) {
        if !stack.is_empty() {
            self.0.insert(parent, stack);
        }
    }

    fn has(&self, parent: Location) -> bool {
        self.0.contains_key(&parent)
    }
}

impl std::fmt::Debug for OpenStacks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenStacks").field("open", &self.0.len()).finish()
    }
}

/// An element that an open paragraph covers.
#[derive(Debug, Clone)]
struct Boxed {
    location: Location,
    is_block: bool,
    is_grid: bool,
    /// The figure it is laid out in the body of, and whether in a `place`.
    figure: Option<(Location, bool)>,
    /// The figure whose caption it is.
    label_of: Option<Location>,
}

/// A tag that is currently open while walking the frames.
struct Open {
    location: Location,
    /// For a `context` or `layout` block, whose content exists only once it
    /// has run, its span.
    late: Option<Span>,
    /// The float this element is drawn in the body of, if any.
    floats: Vec<usize>,
    /// What a nested paragraph is tested against for being part of this one.
    /// `None` for non-paragraphs.
    par: Option<OpenPar>,
    /// The elements that end in this paragraph, having started before it:
    /// their end leaves it open.
    ends: Vec<Location>,
    is_artifact: bool,
    /// What `hide` lays out: room on the page, and nothing to read.
    is_hidden: bool,
    is_heading: bool,
    /// Whether this is a page's header, footer, background or foreground.
    is_margin: bool,
    /// The slot this element opens, if any.
    slot: Option<SlotKey>,
    /// Whether this is an admonition's bracket (see the module docs): no
    /// end tag of its own closes it, its end marker does.
    bracket: bool,
    /// For an admonition's printed title, the admonition's start marker.
    title_of: Option<Location>,
    /// The title it prints, for a heading.
    title: Option<Title>,
    /// Whether a paragraph inside it is absorbed (see [`absorbs`]).
    absorbs: bool,
    /// Where it leads, for a link.
    link: Option<LinkDest>,
    /// For a block of code, the listing it prints (see [`shown_output`]).
    listing: Option<Listing>,
    /// Whether this is what a show rule prints beside the code around it, so
    /// that nothing in it is part of the listing.
    is_output: bool,
    /// Whether this is a figure with a caption.
    is_captioned: bool,
    /// Whether it is one that a line of text leaves to its own node (see
    /// [`Ancestry::is_freed`]).
    leaves_line: bool,
    /// The formula of a block equation.
    formula: Option<Content>,
    /// For a figure, where its body is written.
    figure_body: Option<Span>,
    /// Whether this only lays the listing and the output out: its slots hold
    /// nothing of the document.
    lays_code_out: bool,
    /// For a label text's element — a heading, a figure's caption, an
    /// admonition's printed title — the node that owns the text (see
    /// [`Ancestry::label_pars`]).
    label_of: Option<Location>,
    /// Whether it is the outline or the bibliography, whose heading is
    /// printed by it (see [`Ancestry::is_generated_title`]).
    prints_title: bool,
    /// Whether it owns item slots (see [`owns_items`]).
    owns_items: bool,
    /// Whether it owns cell slots (see [`owns_cells`]).
    owns_cells: bool,
    /// See [`restyled::may_be_restyled`].
    may_be_restyled: bool,
    /// Whether it is a grid, which needs an anchor (see [`Ancestry::grids`]).
    is_grid: bool,
    /// Whether it is a block that may become a node of its own, or a grid
    /// (see [`Ancestry::is_box_body`]).
    is_block: bool,
    /// Whether it is a `place` that does not float (see [`is_placed`]).
    is_placed: bool,
    /// For such a `place`, where it is written.
    range: Option<SourceRange>,
    /// For a figure, where its body is written (see [`is_placed_in`]).
    body_range: Option<SourceRange>,
    /// For a paragraph laid out in a figure's body, that figure: whether
    /// the paragraph routes a node is settled once its glyphs are counted.
    figure_par: Option<Location>,
    /// For a cell, the table or grid it is a cell of.
    cell_owner: Option<Location>,
    /// Whether some element opened inside it.
    had_child: bool,
    /// Whether it is a block with a place of its own in the text: a list, a
    /// table, a grid, a heading, a block quote, code or formula.
    stands_alone: bool,
    /// For a paragraph, what it covers, and whether it has a glyph that is
    /// in none of it (see [`Ancestry::is_shell`]).
    boxed: Vec<Boxed>,
    has_words: bool,
    /// For a paragraph, whether what is laid out in it says all it does,
    /// unless it has words of its own.
    is_remade: bool,
    /// Glyph runs drawn for this paragraph inside / outside artifact-marked
    /// content. A paragraph all of whose glyphs are drawn inside an artifact
    /// is page furniture, whichever way the two tags happen to nest.
    glyphs_in_artifact: u32,
    glyphs_outside_artifact: u32,
    /// Whether this element becomes a node made of text alone — a paragraph,
    /// a heading, a list, a term list, a quote — so that drawing all of its
    /// text inside artifacts makes it decorative (see [`is_text_node`]).
    is_text_node: bool,
    /// Whether the locales of the glyphs laid out in it are counted (see
    /// [`Ancestry::lang_of`]): an element made of text, or a label that
    /// may be read on its own from the paragraph it opens in (a term, a
    /// caption laid out inline).
    counts_locale: bool,
    /// Whether the smart quotes laid out inside it are recorded under it
    /// (see [`ShownQuotes`]): a text a walk is made of.
    holds_quotes: bool,
}

/// An open paragraph, as [`covering_par`] needs it.
struct OpenPar {
    /// The paragraph's own source range. `None` when it has no usable span.
    range: Option<SourceRange>,
    /// The paragraph itself, whose text is only extracted when the source
    /// cannot settle the question.
    content: Content,
    /// Its normalized text, extracted at most once.
    text: OnceCell<String>,
    /// The spans of all it holds, collected at most once.
    spans: OnceCell<FxHashSet<Span>>,
    /// What its boxes hold (see [`is_in_box`]), collected at most once.
    boxes: OnceCell<BoxedLines>,
    /// The letters and digits of its text, when boxes are all it lays out
    /// (see [`is_in_cards`]), extracted at most once.
    card_letters: OnceCell<Option<String>>,
    /// The floats it may be (part of) the body of, as indices into the
    /// document's floats: by its range, or by its words. This is what
    /// shelters it from the paragraph it lands in. Usually empty.
    floats: Vec<usize>,
    /// The floats it is surely part of: by its range when it has one, by its
    /// words only when it has none. A paragraph written elsewhere — in
    /// another file, say — is not a float's body merely because the float
    /// repeats its words.
    floats_by_source: Vec<usize>,
    /// The floats whose body it is, as far as a paragraph laid out inside it
    /// is concerned. A paragraph with a range of its own must lie in the
    /// float's range, be built from some of the body's own content (see
    /// [`body_spans`]), and say nothing the body does not say; one without a
    /// range, only the last. The range alone is not enough: a helper defined
    /// in the preamble reaches across the paragraphs written before its call
    /// (see [`float_range`]), and may well quote one of them.
    body_of: Vec<usize>,
}

impl Open {
    /// Whether this open element can be what an element held by `floats`
    /// was written in.
    ///
    /// A float's tags open and close where it is written, and its body is
    /// drawn wherever it fits — possibly while a list, a quote or a table
    /// written elsewhere spans the page and is still open around it in the
    /// frames. Taking that for nesting would lose the float's list (taken
    /// for nested items) or its paragraphs (taken for the container's own
    /// text). So an element its own span puts in some float's body is only
    /// enclosed by elements of that same body, or by an element the float
    /// itself is written in — a list item holding the `place` renders its
    /// text.
    ///
    /// The test is one-sided. An element whose span says nothing (a body
    /// built by a show rule, detached text) keeps whatever is open around
    /// it, as does everything in the flow: flow content is never drawn
    /// inside a float's body. Content reused both in the flow and in a
    /// float maps to that float, so its flow copy may be emitted on its own
    /// as well — a duplicate, not a loss.
    fn encloses(&self, floats: &Floats, held_by: &[usize]) -> bool {
        held_by.is_empty()
            || held_by.iter().any(|index| {
                self.floats.contains(index)
                    || floats.all[*index].ancestors.contains(&self.location)
            })
    }
}

/// What a heading prints, to tell its own paragraphs from others.
///
/// A heading moved to the next page with what follows it can leave its start
/// tag at the end of the page before. The end of the table row it is in, the
/// other cells of the row and the page's header then come before its end tag.
struct Title {
    /// The page it opens on.
    page: usize,
    numbers: String,
    words: String,
}

impl Title {
    fn of(inner: &Content, page: usize) -> Option<Self> {
        let heading = inner.to_packed::<HeadingElem>()?;
        Some(Self {
            page,
            numbers: heading.numbers.as_deref().unwrap_or_default().trim().into(),
            words: normalized_text(&heading.body),
        })
    }

    /// Whether `body` is the title, its number or a piece of it.
    fn is_part(&self, body: &Content) -> bool {
        let text = normalized_text(body);
        let words = text.strip_prefix(&self.numbers).unwrap_or(&text).trim();
        words.is_empty() || self.words.contains(words)
    }
}

impl OpenPar {
    fn text(&self) -> &str {
        self.text.get_or_init(|| normalized_text(&self.content))
    }

    fn spans(&self) -> &FxHashSet<Span> {
        self.spans.get_or_init(|| body_spans(&self.content))
    }

    fn boxes(&self) -> &BoxedLines {
        self.boxes.get_or_init(|| BoxedLines::of(&self.content))
    }

    fn body(&self) -> Option<&Content> {
        self.content.to_packed::<ParElem>().map(|par| &par.body)
    }

    fn card_letters(&self) -> Option<&str> {
        self.card_letters
            .get_or_init(|| {
                extract::only_boxes(self.body()?)?;
                Some(letters(self.text()))
            })
            .as_deref()
    }
}

/// What the boxes of a paragraph hold, for those that hold the words of a
/// line. A plot can place thousands of boxes in one paragraph, so they are
/// gone through once, not once for each.
struct BoxedLines {
    /// What each box holds.
    bodies: Vec<Content>,
    /// The spans of all they hold.
    spans: FxHashSet<Span>,
    /// The words of each, extracted at most once.
    texts: OnceCell<FxHashSet<String>>,
}

impl BoxedLines {
    fn of(content: &Content) -> Self {
        let mut bodies = Vec::new();
        let mut spans = FxHashSet::default();
        let _ = children::traverse(content, &mut |element| {
            if let Some(boxed) = element.to_packed::<BoxElem>()
                && let Some(body) = boxed.body.get_ref(StyleChain::default()).as_ref()
                && is_inline(body)
            {
                spans.extend(body_spans(body));
                bodies.push(body.clone());
            }
            ControlFlow::<()>::Continue(())
        });
        Self { bodies, spans, texts: OnceCell::new() }
    }

    fn texts(&self) -> &FxHashSet<String> {
        self.texts
            .get_or_init(|| self.bodies.iter().map(normalized_text).collect())
    }
}

/// The container owning the label text `inner` opens, if it opens one: a
/// figure's caption is owned by the figure, a term by its description's
/// slot, which also holds it, an admonition's printed title by its start
/// marker.
fn label_owner(inner: &Content, stack: &[Open]) -> Option<Location> {
    let owner = |kind: SlotKind| {
        stack
            .iter()
            .rev()
            .find(|open| open.slot.is_some_and(|slot| slot.kind() == kind))
            .map(|open| open.location)
    };
    if let Some(caption) = inner.to_packed::<FigureCaption>() {
        // The caption names its figure. The figure open around it is only a
        // fallback: a floating figure's tags are not in the float's frame,
        // where another figure (a long table broken across the page) may
        // still be open.
        return caption
            .figure_location
            .flatten()
            .or_else(|| owner(SlotKind::FigureBody));
    }
    if admonition::is_title(inner) {
        return owner(SlotKind::AdmonitionBody);
    }
    is_term_label(inner)
        .then(|| owner(SlotKind::TermDescription))
        .flatten()
}

/// Whether `inner` is a term's tag (`TermsItemLabel`).
fn is_term_label(inner: &Content) -> bool {
    inner
        .to_packed::<PdfMarkerTag>()
        .is_some_and(|marker| marker.kind == PdfMarkerTagKind::TermsItemLabel)
}

/// Whether `inner` says something even inside `hide`: a heading, which titles
/// what follows and which slides print in their header, or a bibliography,
/// hidden to give the citations their entries without printing them.
fn may_stay_hidden(inner: &Content) -> bool {
    inner.elem() == HeadingElem::ELEM || inner.elem() == BibliographyElem::ELEM
}

/// Whether `inner` becomes a node made of text alone. When every glyph such
/// an element draws lies inside artifacts — a show rule that wraps a heading
/// in `pdf.artifact`, whose own tags then sit outside the artifact — it is
/// decorative. A figure or a table is left out: it may hold an image whose
/// meaning no glyph count sees.
fn is_text_node(inner: &Content) -> bool {
    let elem = inner.elem();
    elem == HeadingElem::ELEM
        || elem == ListElem::ELEM
        || elem == EnumElem::ELEM
        || elem == TermsElem::ELEM
        || elem == QuoteElem::ELEM
}

/// The document's floating `place`s, by location, and which of them are
/// decorative: written inside a PDF artifact, or inside the body of a
/// decorative float.
struct FloatPlaces {
    all: FxHashSet<Location>,
    decorative: FxHashSet<Location>,
}

impl FloatPlaces {
    fn of(paged: &typst_layout::PagedDocument) -> Self {
        let all: FxHashSet<Location> = paged
            .introspector()
            .query(&PlaceElem::ELEM.select())
            .iter()
            .filter(|place| is_float(place))
            .filter_map(|place| place.location())
            .collect();
        if all.is_empty() {
            return Self { all, decorative: FxHashSet::default() };
        }

        // Where each float is written: inside an artifact opened in its own
        // body scope, and inside which float's body, if any.
        let mut written: FxHashMap<Location, (bool, Option<Location>)> =
            FxHashMap::default();
        let mut open: Vec<(Location, bool)> = Vec::new();
        for page in paged.pages() {
            Self::scan(&page.frame, &all, 0, None, &mut open, &mut written);
        }

        fn decorative_place(
            place: Location,
            written: &FxHashMap<Location, (bool, Option<Location>)>,
            depth: usize,
        ) -> bool {
            match written.get(&place) {
                Some((true, _)) => true,
                Some((false, Some(outer))) if depth < 64 => {
                    decorative_place(*outer, written, depth + 1)
                }
                _ => false,
            }
        }
        let decorative = all
            .iter()
            .copied()
            .filter(|place| decorative_place(*place, &written, 0))
            .collect();
        Self { all, decorative }
    }

    fn scan(
        frame: &Frame,
        all: &FxHashSet<Location>,
        base: usize,
        body_of: Option<Location>,
        open: &mut Vec<(Location, bool)>,
        written: &mut FxHashMap<Location, (bool, Option<Location>)>,
    ) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(group) => match group.parent {
                    Some(parent) if all.contains(&parent.location) => Self::scan(
                        &group.frame,
                        all,
                        open.len(),
                        Some(parent.location),
                        open,
                        written,
                    ),
                    _ => Self::scan(&group.frame, all, base, body_of, open, written),
                },
                FrameItem::Tag(Tag::Start(inner, _)) => {
                    let Some(location) = inner.location() else { continue };
                    if all.contains(&location) {
                        let in_artifact = open
                            .get(base.min(open.len())..)
                            .is_some_and(|open| open.iter().any(|(_, art)| *art));
                        written.insert(location, (in_artifact, body_of));
                    }
                    open.push((location, inner.elem() == ArtifactElem::ELEM));
                }
                FrameItem::Tag(Tag::End(location, ..)) => {
                    if let Some(index) =
                        open.iter().rposition(|(open, _)| open == location)
                    {
                        open.truncate(index);
                    }
                }
                _ => {}
            }
        }
    }
}

impl FloatPlaces {
    /// The page each element whose tags hold floats and nothing drawn
    /// begins on: the earliest page its floats' bodies are drawn on (see
    /// [`Ancestry::into_drawn_pages`]).
    fn wrapper_pages(&self, pages: &[&Frame]) -> FxHashMap<Location, NonZeroUsize> {
        let mut found = FxHashMap::default();
        if self.all.is_empty() {
            return found;
        }
        let mut bodies = FxHashMap::default();
        for (index, frame) in pages.iter().enumerate() {
            let number = NonZeroUsize::new(index + 1).unwrap();
            self.bodies(frame, number, &mut bodies);
        }
        // Tags stay open across pages, as in `walk`.
        let mut open = Vec::new();
        for frame in pages {
            self.wrappers(frame, &bodies, &mut open, &mut found);
        }
        found
    }

    /// The page each float's body is first drawn on.
    fn bodies(
        &self,
        frame: &Frame,
        page: NonZeroUsize,
        bodies: &mut FxHashMap<Location, NonZeroUsize>,
    ) {
        for (_, item) in frame.items() {
            if let FrameItem::Group(group) = item {
                if let Some(parent) = group.parent
                    && self.all.contains(&parent.location)
                {
                    bodies.entry(parent.location).or_insert(page);
                }
                self.bodies(&group.frame, page, bodies);
            }
        }
    }

    /// Walk the tags of `frame`, settling each element that closes with
    /// floats in it and nothing drawn. A float's body is drawn apart from
    /// where it is written, so it is walked on a stack of its own: neither
    /// does it draw into what is open around it, nor does what opens in it
    /// wrap the float. Anything else drawn while an element is open counts,
    /// page furniture and footnote entries included: an element whose tags
    /// straddle a page break with such content between them keeps the
    /// introspector's page.
    fn wrappers(
        &self,
        frame: &Frame,
        bodies: &FxHashMap<Location, NonZeroUsize>,
        open: &mut Vec<Wrapper>,
        pages: &mut FxHashMap<Location, NonZeroUsize>,
    ) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(group) => match group.parent {
                    Some(parent) if self.all.contains(&parent.location) => {
                        let mut own = Vec::new();
                        self.wrappers(&group.frame, bodies, &mut own, pages);
                    }
                    _ => self.wrappers(&group.frame, bodies, open, pages),
                },
                FrameItem::Tag(Tag::Start(inner, _)) => {
                    let Some(location) = inner.location() else { continue };
                    open.push(Wrapper { location, floats: Vec::new(), draws: false });
                }
                FrameItem::Tag(Tag::End(location, ..)) => {
                    let Some(index) =
                        open.iter().rposition(|open| open.location == *location)
                    else {
                        continue;
                    };
                    // What opened inside and never closed closes with it.
                    while open.len() > index {
                        let closed = open.pop().unwrap();
                        // The float written first is not always drawn first:
                        // a float spanning the columns can be drawn on the
                        // page before its tags.
                        if !closed.draws
                            && let Some(page) = closed
                                .floats
                                .iter()
                                .filter_map(|float| bodies.get(float))
                                .min()
                        {
                            pages.insert(closed.location, *page);
                        }
                        if let Some(outer) = open.last_mut() {
                            outer.draws |= closed.draws;
                            if self.all.contains(&closed.location) {
                                outer.floats.push(closed.location);
                            }
                            outer.floats.extend(closed.floats);
                        }
                    }
                }
                _ => {
                    if let Some(innermost) = open.last_mut() {
                        innermost.draws = true;
                    }
                }
            }
        }
    }
}

/// An element open while [`FloatPlaces::wrappers`] walks the tags.
struct Wrapper {
    location: Location,
    /// The floats written inside it so far, in order.
    floats: Vec<Location>,
    /// Whether anything is drawn inside it, its floats' bodies aside.
    draws: bool,
}

/// Where frame content is drawn, as far as decoration goes (cnd-sdk spec §2,
/// "Decorative content").
///
/// A float's body is not drawn between its `place` tags but in a group of its
/// own, at the top or bottom of the page, which layout marks with the float
/// as its logical parent (`FrameParent`). Inside that group, what is open
/// on the stack from the page's flow — a long artifact still open across the
/// page break, say — has nothing to do with the body: the body is decorative
/// exactly when its `place` was written inside an artifact (see
/// [`FloatPlaces`]), or when an artifact opens inside the body itself.
#[derive(Debug, Clone, Copy)]
struct DrawScope {
    /// Inside the body of a float written inside an artifact.
    decorative: bool,
    /// The stack depth where the current float body starts; `0` in the flow.
    base: usize,
    /// The float whose body this is, as an index into the document's
    /// floats; `None` in the flow.
    float: Option<usize>,
}

impl DrawScope {
    const FLOW: Self = Self { decorative: false, base: 0, float: None };

    /// The scope of a group's content: a float's body starts afresh.
    fn enter(
        self,
        group: &GroupItem,
        places: &FloatPlaces,
        floats: &Floats,
        depth: usize,
    ) -> Self {
        match group.parent {
            Some(parent) if places.all.contains(&parent.location) => Self {
                decorative: places.decorative.contains(&parent.location),
                base: depth,
                float: floats.by_location.get(&parent.location).copied(),
            },
            _ => self,
        }
    }

    /// Whether what is drawn here, with `stack` open, is decorative.
    fn in_artifact(self, stack: &[Open]) -> bool {
        self.decorative
            || stack
                .get(self.base.min(stack.len())..)
                .is_some_and(|open| open.iter().any(|open| open.is_artifact))
    }
}
/// A paragraph drawn in a page's margin.
#[derive(Debug, Clone, Copy)]
pub struct MarginPar {
    /// The page it is drawn on.
    pub page: usize,
    /// The margin itself, when the paragraph is around it: a margin of one
    /// line.
    pub artifact: Option<Location>,
}

impl MarginPar {
    /// What the paragraph says, `body` being all it holds. `None` when it does
    /// not hold the margin: a paragraph of the text, still open where the page
    /// ends.
    pub fn body(&self, body: &Content) -> Option<Content> {
        match self.artifact {
            Some(artifact) => extract::tag_range(body, artifact),
            None => Some(body.clone()),
        }
    }
}

/// Whether `inner` is a page's header, footer, background or foreground.
pub(super) fn is_margin(inner: &Content) -> bool {
    inner.to_packed::<ArtifactElem>().is_some_and(|artifact| {
        matches!(
            artifact.kind.get(StyleChain::default()),
            ArtifactKind::Header
                | ArtifactKind::Footer
                | ArtifactKind::Background
                | ArtifactKind::Watermark
        )
    })
}

/// Whether a page's margin is the only artifact open in `stack`.
fn in_margin(stack: &[Open]) -> bool {
    let mut artifacts = stack.iter().filter(|open| open.is_artifact);
    artifacts.next().is_some_and(|open| open.is_margin) && artifacts.next().is_none()
}

/// Whether a page's margin is open in `stack`, deeper than the element at
/// `location`: the margin is drawn while that element goes on, and is no part
/// of it.
fn is_in_margin_after(stack: &[Open], location: Location) -> bool {
    stack
        .iter()
        .rposition(|open| open.location == location)
        .is_some_and(|index| stack[index + 1..].iter().any(|open| open.is_margin))
}

fn walk(
    frame: &Frame,
    engine: &Engine,
    floats: &Floats,
    places: &FloatPlaces,
    scope: DrawScope,
    stack: &mut Vec<Open>,
    ancestry: &mut Ancestry,
) {
    for (_, item) in frame.items() {
        match item {
            // Depth-first keeps the tag stream in document order.
            FrameItem::Group(group) => {
                let scope = scope.enter(group, places, floats, stack.len());
                match group.parent {
                    // A note's frame: what is open around it is the flow's,
                    // not the note's (see `OpenStacks`).
                    Some(parent) if ancestry.printed_notes.contains(&parent.location) => {
                        let mut own = ancestry.note_stacks.take(parent.location);
                        let scope = DrawScope {
                            decorative: scope.decorative,
                            base: 0,
                            float: None,
                        };
                        walk(
                            &group.frame,
                            engine,
                            floats,
                            places,
                            scope,
                            &mut own,
                            ancestry,
                        );
                        ancestry.note_stacks.keep(parent.location, own);
                    }
                    // A page's part of a cell: it is in the cell and in what
                    // is around its table, whatever a neighbour left open.
                    Some(parent) if ancestry.cell_stacks.has(parent.location) => {
                        let mut own = ancestry.cell_stacks.take(parent.location);
                        let owner = own.first().and_then(|cell| cell.cell_owner);
                        let depth = stack
                            .iter()
                            .rposition(|open| Some(open.location) == owner)
                            .map_or(stack.len(), |index| index + 1);
                        let mut rest = stack.split_off(depth);
                        stack.append(&mut own);
                        walk(
                            &group.frame,
                            engine,
                            floats,
                            places,
                            scope,
                            stack,
                            ancestry,
                        );
                        let own = stack.split_off(depth.min(stack.len()));
                        ancestry.cell_stacks.keep(parent.location, own);
                        stack.append(&mut rest);
                    }
                    _ => {
                        walk(
                            &group.frame,
                            engine,
                            floats,
                            places,
                            scope,
                            stack,
                            ancestry,
                        );
                    }
                }
            }
            FrameItem::Tag(tag @ Tag::Start(inner, flags)) => {
                if inner.is::<FootnoteElem>() {
                    ancestry.drawn_notes.push(inner.clone());
                }
                // A note that does not fit can leave the start of a list on
                // one page and draw the list again, from its first item: it
                // starts over, it is not in itself.
                if let Some(index) =
                    stack.iter().position(|open| Some(open.location) == inner.location())
                    && index >= scope.base
                {
                    stack.truncate(index);
                }
                ancestry.quiet.follow(tag);
                ancestry.drawn_tables.follow(tag);
                if let Tag::Start(inner, _) = tag {
                    ancestry.is_image_said |= super::drawing::says_image(inner);
                }
                let Some(location) = inner.location() else { continue };
                let body = stack.iter().rposition(|open| open.slot.is_some());
                let at = LaidOut {
                    location,
                    page: ancestry.page,
                    slot: body.and_then(|index| stack[index].slot),
                    in_note: stack
                        .iter()
                        .any(|open| matches!(open.slot, Some(SlotKey::FootnoteBody(_)))),
                };
                ancestry.laid_out.push(at);
                if inner.label().is_some() {
                    let start = ancestry.laid_out.len();
                    ancestry.labelled.entry(location).or_insert_with(|| Labelled {
                        at,
                        around: stack.iter().rev().map(|open| open.location).collect(),
                        near: stack.len() - body.map_or(0, |index| index + 1),
                        first_par: None,
                        is_item: inner.is::<ListItem>()
                            || inner.is::<EnumItem>()
                            || inner.is::<TermItem>(),
                        start,
                        end: None,
                    });
                }
                let is_par = inner.elem() == ParElem::ELEM;
                // A margin of one line is a paragraph around the artifact.
                if is_margin(inner)
                    && !scope.in_artifact(stack)
                    && let Some(par) = stack.last().filter(|open| open.par.is_some())
                {
                    let margin =
                        MarginPar { page: ancestry.page, artifact: Some(location) };
                    ancestry.margin_pars.insert(par.location, margin);
                }
                if inner.elem() == HeadingElem::ELEM
                    && stack.iter().any(|open| open.prints_title)
                {
                    ancestry.generated_titles.insert(location);
                }
                if inner.elem() == GridElem::ELEM
                    && ancestry.grid_locations.insert(location)
                {
                    ancestry.grids.push((location, inner.clone()));
                }
                if flags.introspectable && is_node_kind(inner) {
                    for open in stack.iter().filter(|open| open.is_grid) {
                        ancestry.grid_anchors.entry(open.location).or_insert(location);
                        // A grid becomes a node once it has an anchor.
                        if let Some((figure, placed)) =
                            ancestry.grids_in_figures.remove(&open.location)
                        {
                            ancestry.note_figure_node(figure, placed);
                        }
                    }
                }
                if is_node_kind(inner) || restyled::is_grid(inner) {
                    let around: Vec<Location> = stack
                        .iter()
                        .rev()
                        .take_while(|open| open.slot.is_none())
                        .filter(|open| open.may_be_restyled)
                        .map(|open| open.location)
                        .collect();
                    if !around.is_empty() {
                        ancestry.restyled_around.insert(location, around);
                    }
                }
                let may_be_restyled = restyled::may_be_restyled(inner);
                if may_be_restyled
                    && stack
                        .iter()
                        .rev()
                        .take_while(|open| open.slot.is_none())
                        .any(|open| open.par.is_some())
                {
                    ancestry.in_par.insert(location);
                }
                let bracket = admonition::marker(inner);
                if bracket == Some(admonition::Marker::End)
                    && let Some(start) = close_bracket(stack)
                {
                    ancestry.admonitions.insert(start);
                }
                // An admonition laid out inside a paragraph: in an inline
                // `box`, whose paragraph may render all of it.
                if bracket == Some(admonition::Marker::Start)
                    && let Some(par) = stack.get(scope.base..).and_then(|open| {
                        // One a `context` block returned is not in the text
                        // of the paragraph holding the box.
                        open.iter()
                            .rev()
                            .find(|open| open.par.is_some() || open.late.is_some())
                    })
                    && par.late.is_none()
                {
                    ancestry.admonitions_in_par.insert(location, par.location);
                }
                let opens = match bracket {
                    Some(admonition::Marker::Start) => {
                        Some(SlotKey::AdmonitionBody(location))
                    }
                    _ => SlotKey::opened_by(inner, location),
                };
                // A float's body is drawn in a group of its own, away from
                // its tags: everything in it, and nothing else, is the
                // float's.
                let in_floats: Vec<usize> = scope.float.into_iter().collect();

                if is_par
                    && let Some(link) = stack.iter().rev().find_map(|open| {
                        open.link.as_ref().filter(|_| open.encloses(floats, &in_floats))
                    })
                {
                    ancestry.links_around.insert(location, link.clone());
                }
                if is_par {
                    let quotes: Vec<Location> = stack
                        .iter()
                        .rev()
                        .filter_map(|open| match open.slot {
                            Some(SlotKey::QuoteBody(quote)) => Some(quote),
                            _ => None,
                        })
                        .collect();
                    if !quotes.is_empty() {
                        ancestry.quotes_around.insert(location, quotes);
                    }
                }
                let ends = inner
                    .to_packed::<ParElem>()
                    .map(|par| extract::ended(&par.body))
                    .unwrap_or_default();
                let par = is_par.then(|| open_par(engine, floats, inner));
                let covering = par
                    .as_ref()
                    .and_then(|par| covering_par(stack, par))
                    .filter(|parent| !ancestry.is_in_free_block(stack, *parent));
                // The lines that a table of its own stands on have no word.
                if par.is_some() && covering.is_none() {
                    for line in 0..stack.len() {
                        if stack[line].par.is_some()
                            && ancestry.is_in_free_block(stack, stack[line].location)
                        {
                            stack[line].is_remade = true;
                        }
                    }
                }
                // A show rule makes the paragraph again with more in it: its
                // number, a mark.
                if let Some(par) = &par
                    && covering.is_none()
                    && let Some(outer) =
                        stack.iter_mut().rev().find(|open| open.par.is_some())
                    && let Some(text) = outer.par.as_ref().map(OpenPar::text)
                    && !text.is_empty()
                    && occurs_as_words(par.text(), text)
                {
                    outer.is_remade = true;
                }
                if let Some(parent) = covering {
                    ancestry.covered_by_par.insert(location, parent);
                    // The body of an inline `box` itself: no block (a list,
                    // a table, a grid…) laid out in the box holds it. A
                    // heading printed in the paragraph's line is no block.
                    let in_box = stack
                        .iter()
                        .rposition(|open| open.location == parent)
                        .is_some_and(|index| {
                            stack[index + 1..].iter().all(|open| {
                                !open.is_block
                                    || open.title.is_some()
                                        && holds_tag_of(stack, parent, open.location)
                            })
                        });
                    if in_box {
                        ancestry.box_bodies.insert(location);
                    }
                    if let Some(maker) = late_maker(stack, inner) {
                        ancestry.box_makers.insert(location, maker);
                    }
                    // An admonition's printed title that an enclosing
                    // paragraph renders.
                    if let Some(admonition) =
                        stack.iter().rev().find_map(|open| open.title_of)
                    {
                        ancestry.covered_titles.insert(admonition);
                    }
                }
                // A list, a table, a grid, a block quote, a block raw or a
                // block equation in an inline `box` is laid out inside the
                // line of the paragraph that holds it, which renders its
                // text: the same test as for a box's paragraph. A block
                // quote whose own show rule boxes it (`show quote: it =>
                // box(it.body)`) is not: the paragraph holds the quote's
                // tags, and its text leaves the quote out (see
                // `extract::is_excluded_scope`). Nor is a list whose show
                // rule makes it words of the paragraph.
                let is_quote = matches!(opens, Some(SlotKey::QuoteBody(_)));
                if (owns_items(inner)
                    || owns_cells(inner)
                    || is_quote
                    || is_block_leaf(inner))
                    && stack.iter().any(|open| open.par.is_some())
                    && let Some(parent) =
                        covering_par(stack, &open_par(engine, floats, inner))
                    && !((is_quote || may_be_restyled)
                        && holds_tag_of(stack, parent, location))
                    && !ancestry.is_in_free_block(stack, parent)
                {
                    ancestry.covered_by_par.insert(location, parent);
                }
                let is_silent =
                    !may_stay_hidden(inner) && stack.iter().any(|open| open.is_hidden);
                if is_silent || scope.in_artifact(stack) {
                    ancestry.in_artifact.insert(location);
                    if is_par && in_margin(stack) {
                        let margin = MarginPar { page: ancestry.page, artifact: None };
                        ancestry.margin_pars.insert(location, margin);
                    }
                }
                // A heading printed again in a margin is where it is written,
                // whichever of the two is met first.
                let is_copy =
                    inner.elem() == HeadingElem::ELEM && scope.in_artifact(stack);
                let written = is_copy.then(|| {
                    let absorbed = ancestry.absorbed.contains(&location);
                    (absorbed, ancestry.slots.get(&location).copied())
                });
                let code = around_listing(stack);
                let is_output = code.is_some_and(|code| code.is_output(inner));
                let lays_code_out = code.is_some() && !is_output;
                if lays_code_out && shown_output::is_line(inner) {
                    ancestry.listing_lines.insert(location);
                }
                let mut in_output = is_output;
                let absorber = stack.iter().rev().find(|open| {
                    let is_apart = in_output && open.listing.is_some();
                    in_output |= open.is_output;
                    open.absorbs
                        && !is_apart
                        && open.encloses(floats, &in_floats)
                        && open.title.as_ref().is_none_or(|title| {
                            title.page == ancestry.page
                                || inner
                                    .to_packed::<ParElem>()
                                    .is_some_and(|par| title.is_part(&par.body))
                        })
                });
                let closed = absorber
                    .filter(|open| open.title.is_some())
                    .map(|open| open.location)
                    .filter(|heading| ends.contains(heading));
                let mut covered_label = None;
                if let Some(heading) = closed {
                    ancestry.closed_headings.insert(location, heading);
                    ancestry.label_ranges.entry(heading).or_insert((location, heading));
                } else if let Some(absorber) = absorber
                    && let Some(formula) = &absorber.formula
                    && is_block_leaf(inner)
                    && inner.to_packed::<EquationElem>().is_some_and(|again| {
                        again.numbering.get_ref(StyleChain::default()).is_some()
                            && (again.body == *formula
                                || again
                                    .body
                                    .to_packed::<EquationElem>()
                                    .is_some_and(|inside| inside.body == *formula))
                    })
                    && !ancestry.remade.contains_key(&absorber.location)
                    && !ancestry.is_absorbed(absorber.location)
                    && !ancestry.in_artifact.contains(&location)
                {
                    // A show rule prints it with a number of its own.
                    ancestry.remade.insert(absorber.location, location);
                    ancestry.remade_equations.push((absorber.location, location));
                } else if let Some(absorber) = absorber {
                    ancestry.absorbed.insert(location);
                    // A paragraph of a label text, unless an enclosing
                    // paragraph renders it (an inline `box`), or a block
                    // equation between two.
                    let is_equation =
                        inner.elem() == EquationElem::ELEM && is_block_leaf(inner);
                    if (is_par || is_equation)
                        && let Some(owner) = absorber.label_of
                        // The page's header or footer, drawn before the end
                        // of the text or printing the title again.
                        && !scope.in_artifact(stack)
                    {
                        if !ancestry.covered_by_par.contains_key(&location) {
                            ancestry.label_pars.entry(owner).or_default().push(location);
                        // A title in a box is read where its tags are.
                        } else if !absorber.is_heading && absorber.title_of.is_none() {
                            covered_label = Some(owner);
                            ancestry
                                .covered_labels
                                .entry(owner)
                                .or_default()
                                .push(location);
                        }
                    }
                }
                // A term opens its description's first paragraph, which holds
                // its tag: the term is read from that paragraph, bounded by
                // the tag.
                let is_term_label = is_term_label(inner);
                if is_term_label
                    && let Some(slot) = label_owner(inner, stack)
                    && let Some(par) = stack.get(scope.base..).and_then(|open| {
                        open.iter().rev().find(|open| open.par.is_some())
                    })
                {
                    ancestry.term_texts.entry(slot).or_insert((par.location, location));
                }
                let is_captioned = inner.to_packed::<FigureElem>().is_some_and(|inner| {
                    inner.caption.get_ref(StyleChain::default()).is_some()
                });
                if is_captioned {
                    let outer = stack.iter().filter_map(|open| match open.slot {
                        Some(SlotKey::FigureBody(figure))
                            if !is_placed_in(stack, figure) =>
                        {
                            Some(figure)
                        }
                        _ => None,
                    });
                    ancestry.panels.extend(outer);
                }
                let mut leaves_line = false;
                if let Some(figure) = inner.to_packed::<FigureElem>()
                    && !figure.body.span().is_detached()
                    && let Some(open) =
                        stack.iter().rev().find(|open| open.figure_body.is_some())
                    && open.figure_body == Some(figure.body.span())
                {
                    ancestry.remade_figures.push((open.location, location));
                }
                if shown_output::has_caption(inner)
                    && let Some(open) = stack.iter().rev().find(|open| {
                        // One in another figure is a part of that figure.
                        open.par.is_some() || open.is_captioned
                    })
                    && let Some(par) = &open.par
                    // A title, a term or a caption is read with all it holds;
                    // what is printed beside a code is not of the code.
                    && !stack
                        .iter()
                        .rev()
                        .take_while(|open| !open.is_output)
                        .any(|open| open.absorbs)
                    && !realized::keeps_figure(&par.content, inner.span())
                {
                    leaves_line = true;
                    ancestry.figures_in_par.push((location, open.location));
                    ancestry.freed_figures.insert(inner.span());
                }
                let mut figure_par = None;
                match innermost_slot(stack, floats, &in_floats, location) {
                    Some(slot) => {
                        ancestry.slots.insert(location, slot);
                        // Tables side by side, set in a grid, are the content
                        // of their figure: its rules tie no texts together.
                        if inner.elem() == TableElem::ELEM
                            && let Some(figure) = figure_of_cells(stack)
                            && !is_placed_in(stack, figure)
                        {
                            ancestry.figures_with_blocks.insert(figure);
                        }
                        if let SlotKey::FigureBody(figure) = slot {
                            if ancestry.in_artifact.contains(&location) {
                                // A figure that ends the page is still open
                                // where the page's footer is drawn.
                                if !is_in_margin_after(stack, figure) {
                                    ancestry.figures_with_artifacts.insert(figure);
                                }
                            } else if !ancestry.absorbed.contains(&location) {
                                // The picture of a chart whose package said
                                // its data is a piece of it.
                                // So is an image whose source is read, and
                                // the labels laid over it.
                                let is_said = inner.elem() == ImageElem::ELEM
                                    && std::mem::take(&mut ancestry.is_image_said);
                                let placed = is_said
                                    || is_placed_in(stack, figure)
                                    || ancestry.quiet.is_on();
                                let node = flags.introspectable && is_node_kind(inner);
                                let covered =
                                    ancestry.covered_by_par.contains_key(&location);
                                // A label placed in a box is part of the
                                // box's paragraph, yet still a positioned
                                // piece of a drawing.
                                if node && placed {
                                    ancestry.figures_with_placed_nodes.insert(figure);
                                }
                                if covered {
                                    // Its text is the covering paragraph's.
                                } else if is_par {
                                    // Settled when it ends: an empty one
                                    // routes nothing.
                                    figure_par = Some(figure);
                                } else if node {
                                    if inner.elem() == ImageElem::ELEM {
                                        ancestry.figures_with_images.insert(figure);
                                    } else if inner.elem() != EquationElem::ELEM {
                                        ancestry.figures_with_blocks.insert(figure);
                                    }
                                    ancestry.note_figure_node(figure, placed);
                                } else if inner.elem() == GridElem::ELEM {
                                    // Settled when the grid finds its anchor.
                                    ancestry
                                        .grids_in_figures
                                        .insert(location, (figure, placed));
                                }
                            }
                        }
                    }
                    None => {}
                }
                if let Some((absorbed, slot)) = written {
                    if !absorbed {
                        ancestry.absorbed.remove(&location);
                    }
                    match slot {
                        Some(slot) => ancestry.slots.insert(location, slot),
                        None => ancestry.slots.remove(&location),
                    };
                }

                let stands_alone = owns_items(inner)
                    || owns_cells(inner)
                    || is_quote
                    || is_block_leaf(inner)
                    || inner.elem() == HeadingElem::ELEM;
                if let Some(parent) = ancestry.covered_by_par.get(&location).copied() {
                    let figure = match ancestry.slots.get(&location) {
                        Some(SlotKey::FigureBody(figure))
                            if !ancestry.absorbed.contains(&location) =>
                        {
                            Some((*figure, is_placed_in(stack, *figure)))
                        }
                        _ => None,
                    };
                    let boxed = Boxed {
                        location,
                        is_block: stands_alone,
                        is_grid: inner.elem() == GridElem::ELEM,
                        figure,
                        label_of: covered_label,
                    };
                    if let Some(open) =
                        stack.iter_mut().rev().find(|open| open.location == parent)
                    {
                        open.boxed.push(boxed);
                    }
                }

                let slot = opens;
                let cell_owner = match slot {
                    Some(SlotKey::Cell(_)) => stack
                        .iter()
                        .rev()
                        .find(|open| open.owns_cells)
                        .map(|open| open.location),
                    _ => None,
                };
                if let Some(slot) = slot
                    && let Some(owner) = cell_owner
                    && let Some(position) = cell_position(inner)
                {
                    // The first copy of a position is the cell; a repeated
                    // header's or footer's copies are not.
                    ancestry
                        .cell_slots
                        .entry(owner)
                        .or_default()
                        .entry(position)
                        .or_insert(slot);
                }
                if let Some(slot) = slot
                    && matches!(slot, SlotKey::Item(_) | SlotKey::TermDescription(_))
                {
                    // An item's body belongs to the innermost list around it:
                    // the list's own layout makes the tag, so no float can be
                    // drawn in between.
                    if let Some(owner) = stack.iter().rev().find(|open| open.owns_items) {
                        ancestry.item_slots.entry(owner.location).or_default().push(slot);
                    }
                    // A tight item's single paragraph opens around its body:
                    // that paragraph is the item's.
                    if let Some(parent) = stack.last()
                        && parent.par.is_some()
                    {
                        ancestry.slots.insert(parent.location, slot);
                    }
                }

                if let Some(parent) = stack.last_mut() {
                    parent.had_child = true;
                }
                let label_owner = label_owner(inner, stack);
                let label_of = if inner.elem() == HeadingElem::ELEM {
                    Some(location)
                } else {
                    label_owner.filter(|_| !is_term_label)
                };
                // A label laid out inline opens inside the paragraph that
                // holds its text.
                if let Some(owner) = label_of
                    && let Some(par) = stack.get(scope.base..).and_then(|open| {
                        open.iter().rev().find(|open| open.par.is_some())
                    })
                {
                    ancestry
                        .label_ranges
                        .entry(owner)
                        .or_insert((par.location, location));
                }
                stack.push(Open {
                    location,
                    ends,
                    late: late_span(inner),
                    floats: in_floats,
                    par,
                    is_artifact: inner.elem() == ArtifactElem::ELEM,
                    is_margin: is_margin(inner),
                    is_hidden: inner.elem() == HideElem::ELEM,
                    is_heading: inner.elem() == HeadingElem::ELEM,
                    slot,
                    bracket: bracket == Some(admonition::Marker::Start),
                    title_of: label_owner.filter(|_| admonition::is_title(inner)),
                    absorbs: absorbs(inner),
                    link: inner
                        .to_packed::<LinkElem>()
                        .and_then(|link| extract::link_dest(&link.dest)),
                    listing: Listing::of(inner),
                    is_output,
                    is_captioned: shown_output::has_caption(inner),
                    leaves_line,
                    formula: inner
                        .to_packed::<EquationElem>()
                        .filter(|_| is_block_leaf(inner))
                        .map(|equation| equation.body.clone()),
                    figure_body: inner
                        .to_packed::<FigureElem>()
                        .map(|figure| figure.body.span()),
                    lays_code_out,
                    title: Title::of(inner, ancestry.page),
                    label_of,
                    prints_title: inner.elem() == OutlineElem::ELEM
                        || inner.elem() == BibliographyElem::ELEM,
                    owns_items: owns_items(inner),
                    owns_cells: owns_cells(inner),
                    may_be_restyled,
                    is_grid: inner.elem() == GridElem::ELEM,
                    is_block: (is_node_kind(inner) && !is_par)
                        || inner.elem() == GridElem::ELEM,
                    is_placed: is_placed(inner),
                    range: is_placed(inner)
                        .then(|| source_range(engine, inner.span()))
                        .flatten(),
                    body_range: inner
                        .to_packed::<FigureElem>()
                        .and_then(|figure| source_range(engine, figure.body.span())),
                    figure_par,
                    cell_owner,
                    had_child: false,
                    stands_alone,
                    boxed: Vec::new(),
                    has_words: false,
                    is_remade: false,
                    glyphs_in_artifact: 0,
                    glyphs_outside_artifact: 0,
                    is_text_node: is_par || is_text_node(inner),
                    counts_locale: is_par
                        || is_text_node(inner)
                        || is_term_label
                        || label_of.is_some(),
                    holds_quotes: is_par
                        || is_text_node(inner)
                        || is_term_label
                        || label_of.is_some()
                        || inner.elem() == FootnoteEntry::ELEM,
                });
            }
            FrameItem::Tag(tag @ Tag::End(location, ..)) => {
                let end = ancestry.laid_out.len();
                if let Some(labelled) = ancestry.labelled.get_mut(location) {
                    if labelled.end.is_none() {
                        labelled.end = Some(end);
                        let is_over = |par: &&Location| {
                            stack.iter().all(|open| open.location != **par)
                        };
                        labelled.first_par =
                            labelled.around.first().filter(is_over).copied();
                    }
                }
                ancestry.drawn_tables.follow(tag);
                // Pop to the matching frame. Tags are balanced in practice;
                // popping by search rather than blindly keeps a stray end tag
                // from unwinding unrelated ancestors.
                // A bracket is closed by its end marker, not by the end tag
                // of its start marker, which shares its location.
                if let Some(index) = stack
                    .iter()
                    .rposition(|open| open.location == *location && !open.bracket)
                {
                    let placed = stack[..index].iter().any(|open| open.is_placed);
                    // An element that ends in a paragraph leaves it open.
                    let end = stack
                        .iter()
                        .position(|open| open.ends.contains(location))
                        .unwrap_or(stack.len());
                    let in_artifact = scope.in_artifact(&stack[..index]);
                    for open in stack.drain(index..end) {
                        if open.is_heading
                            && !in_artifact
                            && (open.glyphs_in_artifact == 0
                                || open.glyphs_outside_artifact > 0)
                        {
                            ancestry.written_headings.insert(open.location);
                        }
                        if let Some(figure) = open.figure_par {
                            if open.glyphs_outside_artifact > 0 {
                                ancestry.figures_with_nodes.insert(figure);
                            } else if open.glyphs_in_artifact > 0
                                && !ancestry.margin_pars.contains_key(&open.location)
                            {
                                ancestry.figures_with_artifacts.insert(figure);
                            }
                        }
                        // A show rule that boxes a quote and lays it out in a
                        // grid leaves its text one paragraph.
                        let quoted = |inner: &Boxed| {
                            let slot = ancestry.slots.get(&inner.location);
                            matches!(slot, Some(SlotKey::QuoteBody(_)))
                        };
                        // A box set at a point of a figure is a piece of its
                        // drawing: the legend of a chart, laid out in a grid.
                        let drawn = placed
                            && open.boxed.iter().any(|inner| inner.figure.is_some());
                        let own = |inner: &Boxed| {
                            ancestry.covered_by_par.get(&inner.location)
                                == Some(&open.location)
                        };
                        let holds_blocks = open.boxed.iter().any(|inner| {
                            inner.is_block && !(inner.is_grid && quoted(inner))
                        });
                        let par = open.par.as_ref().and_then(|par| {
                            Some(&par.content.to_packed::<ParElem>()?.body)
                        });
                        if open.is_remade && !open.has_words {
                            ancestry.open_shell(open.location, &open.boxed);
                        } else if let Some(body) = par
                            && !open.has_words
                            && !drawn
                            && !extract::holds_code_lines(body)
                            // In a line, code says its words there.
                            && (!extract::holds_code(body)
                                || ancestry
                                    .covered_by_par
                                    .contains_key(&open.location))
                            // Words it has, that are laid out in a block of
                            // it: a show rule sets the paragraph in a grid.
                            && !extract::has_words(body)
                            && (holds_blocks
                                || !open.boxed.iter().any(|inner| inner.is_grid)
                                    && extract::only_boxes(body).is_some_and(|boxes| {
                                        // Or a box in its box is one.
                                        let own = || open.boxed.iter().filter(|b| own(b));
                                        own().count() > boxes
                                            || own().any(|b| {
                                                ancestry.boxed_shells.contains_key(&b.location)
                                            })
                                    }))
                        {
                            // In a paragraph that has words, it is text of it.
                            if ancestry.covered_by_par.contains_key(&open.location) {
                                ancestry
                                    .boxed_shells
                                    .insert(open.location, open.boxed.clone());
                            } else {
                                ancestry.open_shell(open.location, &open.boxed);
                            }
                        }
                        if open.is_text_node
                            && open.glyphs_outside_artifact == 0
                            && open.glyphs_in_artifact > 0
                        {
                            ancestry.in_artifact.insert(open.location);
                        }
                        // Its content may follow it, a page at a time.
                        if matches!(open.slot, Some(SlotKey::Cell(_))) && !open.had_child
                        {
                            ancestry.cell_stacks.keep(open.location, vec![open]);
                        }
                    }
                }
            }
            FrameItem::Text(text) => {
                let scopes: Vec<Location> = stack
                    .iter()
                    .filter(|open| open.holds_quotes)
                    .map(|open| open.location)
                    .collect();
                ancestry.shown_quotes.record(text, &scopes);
                let in_artifact = scope.in_artifact(stack);
                let locale = Locale::new(text.lang, text.region);
                if !in_artifact {
                    if ancestry.first_text.is_none() {
                        ancestry.first_text = stack
                            .iter()
                            .rev()
                            .find(|open| open.counts_locale)
                            .map(|open| open.location);
                    }
                    let counts = &mut ancestry.doc_locales;
                    match counts.iter_mut().find(|(known, _)| *known == locale) {
                        Some((_, count)) => *count += text.glyphs.len(),
                        None => counts.push((locale, text.glyphs.len())),
                    }
                }
                // The space between two boxes is no word.
                if !text.text.trim().is_empty()
                    && let Some(index) = stack.iter().rposition(|open| open.par.is_some())
                    && !stack[index + 1..].iter().any(|open| open.stands_alone)
                {
                    stack[index].has_words = true;
                }
                for open in stack.iter_mut() {
                    if open.is_text_node {
                        if in_artifact {
                            open.glyphs_in_artifact += 1;
                        } else {
                            open.glyphs_outside_artifact += 1;
                        }
                    }
                    if in_artifact || !open.counts_locale {
                        continue;
                    }
                    let counts = ancestry.locales.entry(open.location).or_default();
                    match counts.iter_mut().find(|(known, _)| *known == locale) {
                        Some((_, count)) => *count += text.glyphs.len(),
                        None => counts.push((locale, text.glyphs.len())),
                    }
                }
            }
            _ => {}
        }
    }
}

/// Close the innermost open admonition bracket, if any, and return its start
/// marker: an end marker with no bracket open closes nothing.
fn close_bracket(stack: &mut Vec<Open>) -> Option<Location> {
    let index = stack.iter().rposition(|open| open.bracket)?;
    Some(stack.remove(index).location)
}

/// Whether the open paragraph `par` holds the tags of the element at
/// `location` in its own content, realized: then its text leaves that
/// element out when it is an excluded scope.
fn holds_tag_of(stack: &[Open], par: Location, location: Location) -> bool {
    stack
        .iter()
        .rev()
        .find(|open| open.location == par)
        .and_then(|open| open.par.as_ref())
        .is_some_and(|par| holds_tag(&par.content, location))
}

/// Whether `content` holds a tag of the element at `location`.
fn holds_tag(content: &Content, location: Location) -> bool {
    children::traverse(content, &mut |element| match element.to_packed::<TagElem>() {
        Some(tag) if tag.tag.location() == location => ControlFlow::Break(()),
        _ => ControlFlow::Continue(()),
    })
    .is_break()
}

/// The innermost slot enclosing an element drawn in the float `held_by`, if
/// any: the innermost open slot that encloses it (see
/// [`Open::encloses`]) or, for a float's body, the slot open where the float
/// is written. A float's body can be drawn before that slot opens — on an
/// earlier page, while its list is already open — and then only the
/// float's own record says where it belongs.
///
/// A slot that `own`, the element itself, opens is never its slot. A figure
/// with a `placement` floats through a `place` that its own show rule
/// writes inside it: that float is written in the figure's body, and the
/// figure is held by it, since they share their span.
fn innermost_slot(
    stack: &[Open],
    floats: &Floats,
    held_by: &[usize],
    own: Location,
) -> Option<SlotKey> {
    let written_in = held_by
        .iter()
        .filter_map(|index| floats.all[*index].slot)
        .find(|slot| slot.location() != own);
    let around = stack.iter().rev().filter(|open| !open.lays_code_out);
    for open in around.filter(|open| open.encloses(floats, held_by)) {
        if open.owns_cells {
            return None;
        }
        let Some(slot) = open.slot else { continue };
        // A slot inside the float's body is the element's own. One the
        // float is written in may have a deeper one that is not open yet.
        let in_body =
            held_by.is_empty() || held_by.iter().any(|index| open.floats.contains(index));
        return Some(if in_body { slot } else { written_in.unwrap_or(slot) });
    }
    written_in
}

/// The listing whose code block is open around what comes next, unless an
/// output of its show rule is open in it.
fn around_listing(stack: &[Open]) -> Option<&Listing> {
    for open in stack.iter().rev() {
        // An output may be a block of code of its own, with its own listing.
        if open.listing.is_some() || open.is_output {
            return open.listing.as_ref();
        }
    }
    None
}

/// The figure in whose body the innermost cells of `stack` are laid out, when
/// nothing but cells stands between.
fn figure_of_cells(stack: &[Open]) -> Option<Location> {
    let mut slots = stack.iter().rev().filter_map(|open| open.slot);
    match slots.find(|slot| !matches!(slot, SlotKey::Cell(_)))? {
        SlotKey::FigureBody(figure) => Some(figure),
        _ => None,
    }
}

/// A half-open byte range in one source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SourceRange {
    file: FileId,
    start: usize,
    end: usize,
}

fn source_range(engine: &Engine, span: Span) -> Option<SourceRange> {
    let file = span.id()?;
    let range = crate::emit::spans::range(engine.world, span)?;
    Some(SourceRange { file, start: range.start, end: range.end })
}

/// How far `content` reaches in the source.
///
/// A `ParElem`'s own span covers only what it starts with — for
/// `Look at #box[…] please.` it is the seven bytes of `Look at` — so it
/// cannot be asked whether something is written inside the paragraph. The
/// union of the spans of everything the paragraph holds can.
///
/// Spans from other files are ignored: content pulled in from a template or
/// a `#let` defined elsewhere would otherwise stretch the range across a file
/// it says nothing about. So are the markers of a list and the separator of a
/// term list: a rule at the top of the document may have set them.
fn content_range(engine: &Engine, content: &Content) -> Option<SourceRange> {
    let mut range = source_range(engine, content.span());
    let file = range.map(|r| r.file).or_else(|| content.span().id())?;
    let mut set_by_rule = FxHashSet::default();
    let _ = children::traverse(content, &mut |element| {
        if set_by_rule.contains(&element.span()) {
            return ControlFlow::Continue(());
        }
        let styles = StyleChain::default();
        if let Some(list) = element.to_packed::<ListElem>()
            && let ListMarker::Content(markers) = &list.marker.get_ref(styles).v
        {
            markers
                .iter()
                .for_each(|marker| set_by_rule.extend(body_spans(marker)));
        } else if let Some(terms) = element.to_packed::<TermsElem>() {
            set_by_rule.extend(body_spans(terms.separator.get_ref(styles)));
        }
        if let Some(found) = source_range(engine, element.span())
            && found.file == file
        {
            range = Some(match range {
                Some(cur) => SourceRange {
                    file,
                    start: cur.start.min(found.start),
                    end: cur.end.max(found.end),
                },
                None => found,
            });
        }
        ControlFlow::<()>::Continue(())
    });
    range
}

/// An element laid out as (part of) a paragraph, as [`covering_par`] tests
/// it: its source range, and the floats that may hold it.
fn open_par(engine: &Engine, floats: &Floats, inner: &Content) -> OpenPar {
    let mut par = OpenPar {
        range: content_range(engine, inner),
        content: inner.clone(),
        text: OnceCell::new(),
        spans: OnceCell::new(),
        boxes: OnceCell::new(),
        card_letters: OnceCell::new(),
        floats: Vec::new(),
        floats_by_source: Vec::new(),
        body_of: Vec::new(),
    };
    for index in floats.candidates(&par) {
        let float = &floats.all[index];
        let by_range = float.holds_by_range(&par);
        let by_text = float.holds_by_text(&par);
        if by_range || by_text {
            par.floats.push(index);
        }
        // A show rule written in the same file gives the paragraph a range
        // that goes from the rule to the body of the float.
        let from_rule =
            || by_text && !by_range && float.meets(&par) && float.holds_in_body(&par);
        let sure = by_range || (by_text && par.range.is_none()) || from_rule();
        if sure {
            par.floats_by_source.push(index);
        }
        // Traversing the paragraph is the costly test, and
        // rarely needed: last.
        if sure && by_text && (par.range.is_none() || float.holds_in_body(&par)) {
            par.body_of.push(index);
        }
    }
    par
}

/// The paragraph `par` is part of, if any.
///
/// *Nesting in the laid-out frames* — the nearest enclosing open paragraph —
/// is what identifies an inline `box`: its body is realized into a paragraph
/// of its own, drawn inside the line of the paragraph that contains it.
/// Nesting alone is not enough, though: `#place(float: true)[…]` written
/// inside a paragraph is deferred to wherever it fits, and its tags can land
/// inside a *later* paragraph that is still open — taking that for nesting
/// would delete the float, which is content loss rather than duplication.
/// So a second signal must confirm it, and which one depends on where the
/// nested paragraph's spans come from.
///
/// *Source containment*, when both paragraphs have a range in the same file.
/// It is deliberately preferred over a text comparison: the box body is
/// realized and the enclosing paragraph's copy of it is not, so anything
/// that only acquires text when realized — a `@reference`'s "Section 1", a
/// citation's marker, a footnote's ordinal — appears in one and not the
/// other. A float body's range is never inside the range of the paragraph it
/// lands in: a block-level `place` ends the paragraph it was written in, so
/// the paragraph that ends up enclosing it in the frames always begins after
/// it.
///
/// *Text occurrence* otherwise — when the nested body's spans are detached
/// (a string passed through `text`, `upper`, `strong`…) or come from another
/// file (a helper imported from a template). The source says nothing about
/// such a body, so it counts as part of the enclosing paragraph only if its
/// text occurs in that one paragraph's text. A body that does not — a
/// reference resolved inside a helper, a package's drawing whose labels are
/// not in any paragraph of the author's — is kept as a paragraph of its own:
/// a duplicate costs less than a loss. The text must occur as words in the
/// enclosing paragraph's, so that a floated "Draft" is not found inside
/// "Drafting".
///
/// A float settles it first. Its tags open and close where it is written,
/// but its body is drawn wherever it fits — possibly inside a later
/// paragraph that spans the page, and that may well repeat the float's
/// sentence. Nothing in the frames around the body says it is a float, so a
/// paragraph that any float may hold (`OpenPar::floats`: by its range, or
/// by its words) is never covered, whichever signal would otherwise apply,
/// unless both of these hold:
///
/// - some float surely holds the nested paragraph
///   (`OpenPar::floats_by_source` is not empty), and
/// - the enclosing paragraph is the body (`OpenPar::body_of`) of every float
///   that surely holds it.
///
/// The first condition is not implied by the second: an empty set is a
/// subset of anything, so without it a paragraph that floats hold only by
/// its words — none surely — would be absorbed by any float body repeating
/// those words, including content shown both in the flow and through a
/// float helper. An empty sure set therefore never permits absorption.
/// Together they make the enclosing paragraph the body of a float that may
/// hold the nested one, since a float that surely holds it also may.
///
/// Then the nested paragraph is a box inside that body, and the usual
/// signals decide. A paragraph no float may hold follows the usual signals
/// alone.
///
/// A float's body is a frame of its own, so no other float lands inside one
/// of its paragraphs: requiring the enclosing paragraph to *be* a float's
/// body, not merely to be reached by the float's range or repeated by its
/// words, is what keeps a float from being taken for a box. Requiring it of
/// *every* float that surely holds the nested paragraph keeps a paragraph of
/// some other float from being taken for a box of this body. Only an
/// enclosing paragraph with no range of its own is taken for a body on its
/// words alone. The cost is
/// duplication, not loss: a box inside a float body that the float holds
/// only by words — a body built from an earlier `#let` — is kept twice, and
/// so is a box inside a float whose body realizes to other words than it is
/// written with.
fn covering_par(stack: &[Open], par: &OpenPar) -> Option<Location> {
    let around = stack.iter().rposition(|open| open.par.is_some())?;
    let nearest = &stack[around];
    let parent = nearest.par.as_ref()?;
    // What such a figure holds is its own.
    if stack[around + 1..].iter().any(|open| open.leaves_line) {
        return None;
    }
    // A paragraph any float may hold is never covered, unless some float
    // surely holds it and the parent is the body of every float that surely
    // holds it: then it is a box in that body. An empty sure set never
    // permits absorption.
    // The words of a part of a number are likely found in some float too.
    let is_word_of_float = || par.floats_by_source.is_empty() && is_in_cards(parent, par);
    if !par.floats.is_empty()
        && !is_word_of_float()
        && (par.floats_by_source.is_empty()
            || !par
                .floats_by_source
                .iter()
                .all(|index| parent.body_of.contains(index)))
    {
        return None;
    }
    // What a `context` or `layout` block in the enclosing paragraph returned:
    // that paragraph holds the block itself, not its text. A paragraph takes
    // the block's place there (see `Realized::paragraph_body`); a list, a
    // table or a callout cannot, and is a node of its own.
    if let Some((_, span)) = late_maker(stack, &par.content)
        && parent.spans().contains(&span)
    {
        let nearest_index = stack.iter().rposition(|open| open.par.is_some())?;
        // A cell or an item that holds the block is in the enclosing
        // paragraph too.
        let in_block = stack[nearest_index + 1..]
            .iter()
            .skip_while(|open| open.late.is_none())
            .any(|open| open.is_block || open.bracket);
        return (par.content.is::<ParElem>() && !in_block).then_some(nearest.location);
    }
    let covered = match (parent.range, par.range) {
        (Some(outer), Some(inner)) if outer.file == inner.file => contains(outer, inner),
        _ => occurs_as_words(parent.text(), par.text()),
    } || is_in_box(parent, par)
        || is_code_of(parent, par);
    covered.then_some(nearest.location)
}

/// Whether `par` lays out code that `parent` holds, as a show rule draws it.
fn is_code_of(parent: &OpenPar, par: &OpenPar) -> bool {
    let Some(par) = par.content.to_packed::<ParElem>() else { return false };
    let spans = extract::code_spans(&par.body);
    spans
        .iter()
        .any(|span| !span.is_detached() && parent.spans().contains(span))
}

/// Whether `par` is what a box in `parent` holds, in the words of a line: a
/// box that a function of another file returns shows it by neither its range
/// nor, for a piece of a word, its text.
fn is_in_box(parent: &OpenPar, par: &OpenPar) -> bool {
    let span = par.content.span();
    if span.is_detached() {
        !par.text().is_empty() && parent.boxes().texts().contains(par.text())
    } else {
        parent.boxes().spans.contains(&span) || is_in_cards(parent, par)
    }
}

/// Whether `par` is in one of the boxes that are all `parent` lays out: a
/// card that a package lays out around the author's words, the parts of a
/// number aligned on its point.
fn is_in_cards(parent: &OpenPar, par: &OpenPar) -> bool {
    parent.spans().contains(&par.content.span())
        && parent.card_letters().is_some_and(|text| {
            // By its letters and digits alone: a formula is written `10^2`
            // where its line reads "102", and boxes that follow each other
            // leave no space between their words.
            let part = letters(par.text());
            !part.is_empty() && text.contains(&part)
                || par.body().is_some_and(extract::is_blank_formula)
        })
}

/// The letters and digits of a text.
fn letters(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Whether `body` holds nothing but the words of a line, boxes included.
fn is_inline(body: &Content) -> bool {
    children::traverse(body, &mut |element| {
        let elem = element.elem();
        if elem == BlockElem::ELEM
            || elem == StackElem::ELEM
            || elem == AlignElem::ELEM
            || elem == PlaceElem::ELEM
            || elem == ParbreakElem::ELEM
            || elem == GridElem::ELEM
            || (is_node_kind(element) && elem != EquationElem::ELEM)
        {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })
    .is_continue()
}

/// The outermost `context` or `layout` block that made the paragraph `par`,
/// laid out inside the nearest open paragraph, with its span: one opened
/// between the two, or one whose tag opens `par` itself (realization groups
/// a block's tags into the paragraph its content makes).
fn late_maker(stack: &[Open], par: &Content) -> Option<(Location, Span)> {
    let nearest = stack.iter().rposition(|open| open.par.is_some())?;
    if let Some(open) = stack[nearest + 1..]
        .iter()
        .find_map(|open| Some((open.location, open.late?)))
    {
        return Some(open);
    }
    let tags = extract::first_tags(&par.to_packed::<ParElem>()?.body);
    tags.iter().find_map(|tag| match tag {
        Tag::Start(inner, _) => Some((inner.location()?, late_span(inner)?)),
        Tag::End(..) => None,
    })
}

/// The span of a `context` or `layout` block, whose content exists only
/// once it has run.
fn late_span(inner: &Content) -> Option<Span> {
    (inner.is::<ContextElem>() || inner.is::<LayoutElem>())
        .then(|| inner.span())
        .filter(|span| !span.is_detached())
}

/// Whether `needle` occurs in `haystack` with no letter or digit glued to
/// either end — at whitespace, punctuation, or the ends of the text.
fn occurs_as_words(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    haystack.match_indices(needle).any(|(start, _)| {
        let end = start + needle.len();
        let before = haystack[..start].chars().next_back();
        let after = haystack[end..].chars().next();
        !before.is_some_and(char::is_alphanumeric)
            && !after.is_some_and(char::is_alphanumeric)
    })
}

fn contains(outer: SourceRange, inner: SourceRange) -> bool {
    outer.file == inner.file && inner.start >= outer.start && inner.end <= outer.end
}

/// A paragraph's text with its whitespace runs collapsed, so that a line
/// break inside the box and a space in the enclosing line compare equal.
fn normalized_text(content: &Content) -> String {
    extract::extract_text(content)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use rustc_hash::FxHashSet;
    use std::num::NonZeroUsize;
    use typst_library::foundations::Content;
    use typst_library::introspection::{Location, Tag, TagFlags};
    use typst_library::layout::{
        Frame, FrameItem, FrameParent, GroupItem, Inherit, Point, Size,
    };

    use super::{FloatPlaces, occurs_as_words, words};

    const FLAGS: TagFlags = TagFlags { introspectable: true, tagged: false };

    fn start(frame: &mut Frame, location: Location) {
        let content = Content::empty().located(location);
        frame.push(Point::zero(), FrameItem::Tag(Tag::Start(content, FLAGS)));
    }

    fn end(frame: &mut Frame, location: Location) {
        frame.push(Point::zero(), FrameItem::Tag(Tag::End(location, 0, FLAGS)));
    }

    /// A float's body, drawn in a group whose logical parent is its place.
    fn body(frame: &mut Frame, place: Location) {
        let mut group = GroupItem::new(Frame::soft(Size::zero()));
        group.parent = Some(FrameParent::new(place, Inherit::Yes));
        frame.push(Point::zero(), FrameItem::Group(group));
    }

    /// An element that holds two floats and nothing else begins on the
    /// earliest page one of them is drawn on, even when that is the float
    /// written second.
    #[test]
    fn an_element_holding_floats_begins_where_the_earliest_is_drawn() {
        let [wrapper, first, second] = [1, 2, 3].map(Location::new);
        let places = FloatPlaces {
            all: FxHashSet::from_iter([first, second]),
            decorative: FxHashSet::default(),
        };
        // Page 1: the element and both places are written here; the second
        // float's body is drawn here too. Page 2: the first float's body.
        let mut one = Frame::soft(Size::zero());
        start(&mut one, wrapper);
        start(&mut one, first);
        end(&mut one, first);
        start(&mut one, second);
        end(&mut one, second);
        end(&mut one, wrapper);
        body(&mut one, second);
        let mut two = Frame::soft(Size::zero());
        body(&mut two, first);

        let pages = places.wrapper_pages(&[&one, &two]);
        let page = |n| NonZeroUsize::new(n).unwrap();
        assert_eq!(pages.get(&wrapper), Some(&page(1)));
        // A place holds no float of its own: the introspector's page stands.
        assert_eq!(pages.len(), 1, "{pages:?}");
    }

    /// `Floats::candidates` looks a float up by one word of the text it
    /// searches for: wherever that text occurs as words, each of its words
    /// must be one of the float's own.
    #[test]
    fn text_occurring_as_words_has_its_words_whole() {
        for (haystack, needle) in [
            ("Float 10 body with a few words.", "body with"),
            ("He said “Yes indeed” twice.", "“Yes indeed”"),
            ("(see note) and more", "(see note)"),
            ("état-major, à l’ouest", "major, à"),
            ("x1 y2", "y2"),
        ] {
            assert!(occurs_as_words(haystack, needle), "{needle:?} in {haystack:?}");
            for word in words(needle) {
                assert!(
                    words(haystack).any(|own| own == word),
                    "{word:?} must be a word of {haystack:?}"
                );
            }
        }
        assert!(!occurs_as_words("Drafting", "Draft"));
    }
}
