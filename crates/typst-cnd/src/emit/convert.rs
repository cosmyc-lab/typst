use std::ops::ControlFlow;

use ecow::{EcoString, eco_vec};
use typst_library::World;
use typst_library::engine::Engine;
use typst_library::foundations::{
    CONTEXT_RULE, Content, ContextElem, Label, NativeElement, Packed, Selector,
    SequenceElem, StyleChain, StyledElem,
};
use typst_library::introspection::{Introspector, Location, Tag, TagElem};
use typst_library::layout::GridElem;
use typst_library::math::EquationElem;
use typst_library::model::{
    Attribution, CiteElem, EnumElem, FigureElem, FootnoteElem, HeadingElem, LinkElem,
    ListElem, ParElem, QuoteElem, RefElem, Supplement, TableElem, TermsElem,
};
use typst_library::text::RawElem;
use typst_library::visualize::ImageElem;
use typst_syntax::{FileId, Span};
use uuid::Uuid;

use crate::document::Drawn;
use crate::emit::ancestry::{Ancestry, SlotKey, SlotKind};
use crate::emit::extract::{ExtractedMarker, LinkDest, MarkerKind};
use crate::emit::realized::Realized;
use crate::emit::restyled::Restyled;
use crate::emit::{
    admonition, children, code, drawing, drawn_table, extract, figure, heading, list,
    math, paragraph, printed, program, quote, reading_order, restyled, table,
};
use crate::location::placeholder_location;
use crate::model::{
    Cell, CndNode, HeadingNode, Numbering, ParagraphNode, RichText, TextSlot,
};

/// A citation marker occurring in a node's content, captured for
/// resolution into a `CiteRef` once the bibliography pool exists. `span`
/// is the marker's `[start, end)` codepoint offsets in the node's rendered
/// text — `Some` only for flat-text nodes (paragraph/heading), where
/// the text is a single string; `None` elsewhere (ADR 0013).
#[derive(Debug, Clone)]
pub struct CiteMarker {
    pub key: Label,
    /// The marker's own location; `None` for a citation written in an
    /// inline equation, which has none (see `extract::math_edges`).
    pub loc: Option<Location>,
    pub form: Option<String>,
    pub supplement: Option<String>,
    pub span: Option<(i64, i64)>,
}

/// The edges captured for one text of a node, before they are resolved
/// into the `refs`/`cites`/`footnotes`/`links` of the `RichText` in `slot`.
#[derive(Debug, Clone)]
pub struct TextRecord {
    pub slot: TextSlot,
    /// The labels the references in this text's content name, found by a
    /// traverse of it, with no span: an edge only for a label no marker of
    /// `ref_markers` names (see `refs::set_refs`).
    pub ref_targets: Vec<Label>,
    /// Footnote markers occurring in this text: each marker's own location
    /// (resolved to a footnote-pool id in `pools::resolve_footnotes`) paired
    /// with its text span (`Some` only for flat-text nodes).
    pub footnote_locs: Vec<(Location, Option<(i64, i64)>)>,
    /// Citation markers occurring in this text, resolved to `CiteRef` edges
    /// in `pools::resolve_cite_edges`.
    pub cite_markers: Vec<CiteMarker>,
    /// Cross-reference markers with their text spans — only from flat-text
    /// nodes. Each one is an edge of its own in `refs::resolve_refs`.
    /// The span is `None` when it reached partway into a `code` or `math`
    /// mark.
    pub ref_markers: Vec<(Label, Option<(i64, i64)>)>,
    /// `LinkElem` destinations found universally (any node, via a bare
    /// content traverse — mirrors `ref_targets`): always `text_span: None`,
    /// since it never sees the flat-text walk's spans (ADR 0013's rule,
    /// generalised to `links` in ADR 0024).
    pub link_targets: Vec<LinkDest>,
    /// `LinkElem` destinations with their text spans — only from flat-text
    /// nodes (mirrors `ref_markers`). Resolved in `refs::resolve_links` and
    /// `refs::resolve_refs` (a label/location destination is a
    /// cross-reference with a custom body).
    pub link_markers: Vec<(LinkDest, Option<(i64, i64)>)>,
}

impl TextRecord {
    pub fn new(slot: TextSlot) -> Self {
        Self {
            slot,
            ref_targets: Vec::new(),
            footnote_locs: Vec::new(),
            cite_markers: Vec::new(),
            ref_markers: Vec::new(),
            link_targets: Vec::new(),
            link_markers: Vec::new(),
        }
    }

    /// Add `other`'s edges to this record, skipping any it already has, so
    /// that one text never receives the same marker twice.
    pub fn merge(&mut self, other: TextRecord) {
        for (loc, span) in other.footnote_locs {
            if self.footnote_locs.iter().all(|(known, _)| *known != loc) {
                self.footnote_locs.push((loc, span));
            }
        }
        for marker in other.cite_markers {
            let known = |known: &CiteMarker| match (known.loc, marker.loc) {
                (Some(a), Some(b)) => a == b,
                _ => {
                    known.key == marker.key
                        && known.form == marker.form
                        && known.supplement == marker.supplement
                }
            };
            if !self.cite_markers.iter().any(known) {
                self.cite_markers.push(marker);
            }
        }
        for label in other.ref_targets {
            if !self.ref_targets.contains(&label) {
                self.ref_targets.push(label);
            }
        }
        for marker in other.ref_markers {
            if !self.ref_markers.contains(&marker) {
                self.ref_markers.push(marker);
            }
        }
        for dest in other.link_targets {
            if !self.link_targets.contains(&dest) {
                self.link_targets.push(dest);
            }
        }
        for marker in other.link_markers {
            if !self.link_markers.contains(&marker) {
                self.link_markers.push(marker);
            }
        }
    }
}

/// Metadata captured for each emitted node.
#[derive(Debug, Clone)]
pub struct NodeRecord {
    pub location: Option<Location>,
    pub label: Option<Label>,
    pub state_metadata: serde_json::Map<String, serde_json::Value>,
    /// At most one record per text slot of the node.
    pub texts: Vec<TextRecord>,
}

impl NodeRecord {
    /// The record of a node the emitter builds itself (a container's
    /// paragraph, a nested list): it carries its container's `location`, so
    /// it gets the container's page, and nothing else.
    pub fn synthetic(location: Option<Location>) -> Self {
        Self {
            location,
            label: None,
            state_metadata: serde_json::Map::new(),
            texts: Vec::new(),
        }
    }

    /// Add `text`'s edges to the record of its slot.
    pub fn add_text(&mut self, text: TextRecord) {
        match self.texts.iter_mut().find(|known| known.slot == text.slot) {
            Some(known) => known.merge(text),
            None => self.texts.push(text),
        }
    }
}

/// The records an emitter produced. `own` are the records of the nodes the
/// Typst elements map to, and go through [`ConvertContext::register`].
/// `synthetic` are those of the nodes an emitter builds to fill a container
/// slot: they share their container's location and must not take over its
/// entry in `location_to_id`, so they are inserted as they are.
#[derive(Debug, Default)]
pub struct Records {
    pub own: Vec<(Uuid, NodeRecord)>,
    pub synthetic: Vec<(Uuid, NodeRecord)>,
}

/// Builds the paragraphs a container falls back to when nothing is routed
/// into its body (a footnote with no printed entry, a quote whose body a
/// show rule boxes): each gets its own id and a record with the location
/// it is given, so it gets that page.
#[derive(Debug)]
pub struct Synthetic {
    location: Option<Location>,
    pub records: Vec<(Uuid, NodeRecord)>,
}

impl Synthetic {
    pub fn new(location: Option<Location>) -> Self {
        Self { location, records: Vec::new() }
    }

    fn record(&mut self) -> Uuid {
        let id = Uuid::new_v4();
        self.records.push((id, NodeRecord::synthetic(self.location)));
        id
    }

    pub fn paragraph(&mut self, text: RichText) -> CndNode {
        let id = self.record();
        CndNode::Paragraph(ParagraphNode::new(id, text, placeholder_location()))
    }

    /// A paragraph holding `text`, whose edges are `edges`.
    pub fn paragraph_with(&mut self, text: RichText, edges: TextRecord) -> CndNode {
        let node = self.paragraph(text);
        if let Some((_, record)) = self.records.last_mut() {
            let mut edges = edges;
            edges.slot = TextSlot::Text;
            record.add_text(edges);
        }
        node
    }
}

/// Conversion context shared across the document walk.
#[derive(Debug, Default)]
pub struct ConvertContext {
    pub roots: Vec<CndNode>,
    pub records: rustc_hash::FxHashMap<Uuid, NodeRecord>,
    pub location_to_id: rustc_hash::FxHashMap<Location, Uuid>,
    pub label_to_id: rustc_hash::FxHashMap<Label, Uuid>,
    /// Footnote pool (proposal 0004), populated by `pools::resolve_footnotes`.
    pub footnotes: Vec<crate::model::Footnote>,
    /// Map from a footnote marker's own location (declaration *or*
    /// re-reference) to its pool-entry id. A node's `footnote_locs` are
    /// resolved through this map; both marker kinds land on the same entry.
    pub footnote_loc_to_id: rustc_hash::FxHashMap<Location, Uuid>,
    /// Map from a printed footnote entry's location to its pool-entry id:
    /// the content laid out in that entry is the entry's `children`.
    pub footnote_entry_to_pool: rustc_hash::FxHashMap<Location, Uuid>,
    /// Bibliography pool (proposal 0004), populated by
    /// `pools::resolve_citations`.
    pub bibliography: Vec<crate::model::BibEntry>,
    /// Map from a bibliography `@key` to its pool-entry id. Also used to
    /// keep citation keys out of the cross-reference index (a `@key`
    /// citation is a `RefElem` but resolves in the bibliography, not nodes).
    pub bib_key_to_id: rustc_hash::FxHashMap<Label, Uuid>,
    /// Locations inside a PDF artifact (see `Ancestry::is_artifact`). A
    /// label on decorative content names nothing in the CND (cnd-sdk spec
    /// §2), so `refs::resolve_label` must not fall back to another node.
    pub artifact_locations: rustc_hash::FxHashSet<Location>,
    /// The nodes a show rule makes again, which the label written in the
    /// source names as well as the one the rule gives.
    pub made_again: rustc_hash::FxHashSet<Uuid>,
    /// The labels of elements that are no node themselves, which lead to the
    /// node of `label_to_id` (see `refs::name_anchors`).
    pub anchors: rustc_hash::FxHashSet<Label>,
    /// The nodes that show something no file holds, a drawing or an image
    /// made from bytes, with where it is laid out.
    pub drawings: Vec<Drawn>,
    /// See [`crate::CndDocument::header`].
    pub header: Vec<Location>,
}

impl ConvertContext {
    /// The records, ordered by node id.
    ///
    /// `records` is a hash map, whose iteration order is unspecified. Every
    /// pass that builds edges out of it pushes them in the order it visits
    /// the nodes, and those edges are then deduplicated first-wins — so the
    /// result must not depend on the map's internal layout.
    ///
    /// This does *not* make a CND reproducible across runs: node ids are
    /// `Uuid::new_v4()`, so the order is freshly arbitrary every time. It
    /// buys one thing only — the order is a function of the ids, so two
    /// passes over the same map agree, and an unrelated insertion cannot
    /// silently reshuffle which edge wins.
    pub fn records_sorted(&self) -> Vec<(Uuid, &NodeRecord)> {
        let mut records: Vec<(Uuid, &NodeRecord)> =
            self.records.iter().map(|(id, record)| (*id, record)).collect();
        records.sort_unstable_by_key(|(id, _)| *id);
        records
    }

    /// Apply each edit to the text `slot` of the node with that id, in the
    /// body or in a footnote's content, in one walk of the tree. The edits
    /// of one text are applied in the order given; an edit whose node or
    /// text is missing is dropped.
    pub fn edit_texts<E>(
        &mut self,
        edits: Vec<(Uuid, TextSlot, E)>,
        mut apply: impl FnMut(&mut RichText, E),
    ) {
        if edits.is_empty() {
            return;
        }
        let mut by_node: rustc_hash::FxHashMap<Uuid, Vec<(TextSlot, E)>> =
            rustc_hash::FxHashMap::default();
        for (id, slot, edit) in edits {
            by_node.entry(id).or_default().push((slot, edit));
        }
        let mut visit = |node: &mut CndNode| {
            let Some(edits) = by_node.remove(&node.id()) else { return };
            for (slot, edit) in edits {
                if let Some(text) = node.text_mut(slot) {
                    apply(text, edit);
                }
            }
        };
        crate::model::walk_mut(&mut self.roots, &mut visit);
        for note in &mut self.footnotes {
            crate::model::walk_mut(&mut note.children, &mut visit);
        }
    }

    /// The label of every labelled node, by id, footnote content included.
    pub fn node_labels(&self) -> rustc_hash::FxHashMap<Uuid, String> {
        let mut labels = rustc_hash::FxHashMap::default();
        self.walk_all(&mut |node| {
            if let Some(label) = &node.base().label {
                labels.insert(node.id(), label.clone());
            }
        });
        labels
    }

    /// Visit every node: the body, then each footnote's content.
    pub fn walk_all(&self, f: &mut impl FnMut(&CndNode)) {
        crate::model::walk(&self.roots, f);
        for note in &self.footnotes {
            crate::model::walk(&note.children, f);
        }
    }

    pub fn register_records(&mut self, records: Records) {
        for (id, record) in records.own {
            self.register(id, record);
        }
        for (id, record) in records.synthetic {
            if let Some(label) = record.label {
                self.label_to_id.insert(label, id);
            }
            self.records.insert(id, record);
        }
    }

    pub fn register(&mut self, id: Uuid, record: NodeRecord) {
        if let Some(label) = record.label {
            self.label_to_id.insert(label, id);
        }
        if let Some(location) = record.location {
            self.location_to_id.insert(location, id);
        }
        self.records.insert(id, record);
    }
}

/// The slot kinds whose content is routed into its container's node by
/// [`assemble`]: every container's body is.
const ROUTED: &[SlotKind] = &[
    SlotKind::Item,
    SlotKind::TermDescription,
    SlotKind::Cell,
    SlotKind::QuoteBody,
    SlotKind::FigureBody,
    SlotKind::FootnoteBody,
    SlotKind::AdmonitionBody,
];

/// Active heading container while assembling a list of nodes.
struct HeadingFrame {
    level: i32,
    path: Vec<String>,
    node: HeadingNode,
}

fn doc_selector() -> Selector {
    let mut selectors = eco_vec![
        HeadingElem::ELEM.select(),
        ParElem::ELEM.select(),
        TableElem::ELEM.select(),
        FigureElem::ELEM.select(),
        QuoteElem::ELEM.select(),
        RawElem::ELEM.select(),
        EquationElem::ELEM.select(),
        ListElem::ELEM.select(),
        EnumElem::ELEM.select(),
        TermsElem::ELEM.select(),
        ImageElem::ELEM.select(),
    ];
    // An admonition's start marker, so that it is ordered before its body
    // by document position, not by where it is drawn.
    selectors.extend(admonition::start_selector());
    Selector::Or(selectors)
}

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

fn range_contains(outer: SourceRange, inner: SourceRange) -> bool {
    outer.file == inner.file && inner.start >= outer.start && inner.end <= outer.end
}

/// The source ranges whose paragraphs are not nodes: those of the
/// figures, which carry their caption themselves, and those of the headings.
struct SkipRanges {
    /// Figures. A figure body's paragraphs are routed into its slot, so
    /// this only catches what is written in a figure outside its body.
    containers: Vec<SourceRange>,
    /// A heading show rule that re-emits `it.body` inside fresh markup
    /// (`it => [ … #text(…, it.body) … ]`) realizes an extra `ParElem` whose
    /// span is the heading's own body — inside the heading's source range,
    /// so this catches it the same way a quote's body paragraph is caught by
    /// the quote's range. It applies inside a slot too.
    headings: Vec<SourceRange>,
}

impl SkipRanges {
    fn all(&self) -> impl Iterator<Item = &SourceRange> + Clone {
        self.containers.iter().chain(&self.headings)
    }
}

fn build_skip_ranges(engine: &Engine, introspector: &dyn Introspector) -> SkipRanges {
    let ranges = |selectors: &[Selector]| {
        let mut ranges = Vec::new();
        for selector in selectors {
            for elem in introspector.query(selector) {
                if let Some(range) = source_range(engine, elem.span()) {
                    ranges.push(range);
                }
            }
        }
        ranges
    };
    SkipRanges {
        containers: ranges(&[FigureElem::ELEM.select()]),
        headings: ranges(&[HeadingElem::ELEM.select()]),
    }
}

/// What a block quote's body and attribution are made of, to tell the
/// paragraph its attribution is laid out in from those of its body.
///
/// Membership is by the spans of the elements themselves, never by a hull
/// of their source ranges: a body that uses content defined earlier by a
/// `#let` has a hull reaching across everything written in between, the
/// attribution included.
struct QuoteSource {
    /// The spans of everything the body holds.
    body: rustc_hash::FxHashSet<Span>,
    /// What the attribution's paragraph holds.
    attribution: Option<AttributionSource>,
}

enum AttributionSource {
    /// The spans of everything the attribution content holds.
    Content(rustc_hash::FxHashSet<Span>),
    /// A label, realized as a citation spanned at the quote itself.
    Label(Span),
}

/// Each block quote's [`QuoteSource`], by its location.
fn quote_sources(
    introspector: &dyn Introspector,
) -> rustc_hash::FxHashMap<Location, QuoteSource> {
    let mut out = rustc_hash::FxHashMap::default();
    for elem in introspector.query(&QuoteElem::ELEM.select()) {
        let Some(quote) = elem.to_packed::<QuoteElem>() else { continue };
        let Some(location) = elem.location() else { continue };
        let materialized = StyleChain::default();
        let attribution = match quote.attribution.get_ref(materialized) {
            Some(Attribution::Content(content)) => Some(AttributionSource::Content(
                crate::emit::ancestry::body_spans(content),
            )),
            Some(Attribution::Label(_)) => Some(AttributionSource::Label(elem.span())),
            None => None,
        };
        out.insert(
            location,
            QuoteSource {
                body: crate::emit::ancestry::body_spans(&quote.body),
                attribution,
            },
        );
    }
    out
}

/// Whether the paragraph `par`, laid out in the body of a block quote, is
/// the one its attribution is laid out in: something in it is part of the
/// attribution, and nothing in it is part of the body only. Decided by the
/// elements' spans, never by comparing texts.
fn is_attribution(quote: &QuoteSource, par: &Content) -> bool {
    let Some(attribution) = &quote.attribution else { return false };
    let mut in_body = false;
    let mut in_attribution = false;
    let _ = children::traverse(par, &mut |element| {
        let span = element.span();
        if span.is_detached() {
            return ControlFlow::Continue(());
        }
        let of_attribution = match attribution {
            AttributionSource::Content(spans) => spans.contains(&span),
            AttributionSource::Label(at) => *at == span,
        };
        if of_attribution {
            in_attribution = true;
        } else if quote.body.contains(&span) {
            in_body = true;
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    });
    !in_body && in_attribution
}

/// The innermost block quote whose body the element at `location` is laid
/// out in, through any container in between (a table or a list in the
/// quote).
fn enclosing_quote(ancestry: &Ancestry, location: Location) -> Option<Location> {
    let mut slot = ancestry.slot_of(location)?;
    // Slots are finitely nested; the bound only guards a cycle.
    for _ in 0..64 {
        match slot {
            SlotKey::QuoteBody(quote) => return Some(quote),
            other => slot = ancestry.slot_of(other.location())?,
        }
    }
    None
}

/// Whether all a paragraph lays out was written in one of `skip_ranges`, the
/// sources of the nodes that hold it already.
///
/// Its own span is that of its first piece. When that piece was written
/// elsewhere, the others tell: `@fig` opens a sentence with the supplement
/// of the figure, written there, when a show rule prints it.
fn should_skip_paragraph<'a>(
    engine: &Engine,
    par: &Packed<ParElem>,
    skip_ranges: impl Iterator<Item = &'a SourceRange> + Clone,
) -> bool {
    let within = |span| {
        source_range(engine, span).is_some_and(|range| {
            skip_ranges.clone().any(|outer| range_contains(*outer, range))
        })
    };
    within(par.span()) && extract::written_spans(&par.body).into_iter().all(within)
}

/// Whether a list, a table, a grid or a block quote laid out at `location`
/// becomes a node: not when a node already carries its text — an inline `box`'s
/// paragraph, a heading — or when it is decorative (an artifact), and so
/// is never its owner.
fn admits_block(ancestry: &Ancestry, location: Location) -> bool {
    ancestry.covering_par(location).is_none() && !ancestry.is_absorbed(location)
}

/// Whether the element at `location` is in a slot that [`assemble`] routes.
fn is_routed(ancestry: &Ancestry, location: Location) -> bool {
    ancestry
        .slot_of(location)
        .is_some_and(|slot| ROUTED.contains(&slot.kind()))
}

/// Build CND nodes from introspector queries (post-layout, stable locations).
#[typst_macros::time(name = "cnd nodes")]
pub fn convert_from_introspector(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    styles: StyleChain,
    doc_lang: EcoString,
    ancestry: &Ancestry,
    ctx: &mut ConvertContext,
) -> typst_library::diag::SourceResult<()> {
    let skip_ranges = build_skip_ranges(engine, introspector);
    let quote_sources = quote_sources(introspector);
    let mut realized = Realized::new(introspector, ancestry, doc_lang.clone());
    let doc_selector = doc_selector();
    let mut items: Vec<(Location, Content)> = Vec::new();

    for elem in introspector.query(&FigureElem::ELEM.select()) {
        let Some(loc) = elem.location() else { continue };
        if ancestry.is_listing_line(loc) {
            continue;
        }
        items.push((loc, elem));
    }

    // A table in a figure is routed into the figure's body.
    for elem in introspector.query(&TableElem::ELEM.select()) {
        let Some(loc) = elem.location() else { continue };
        if !admits_block(ancestry, loc) {
            continue;
        }
        items.push((loc, elem));
    }

    // Every grid is a `layout`, those of templates, show rules and figures
    // included. The introspector does not know a grid: its anchor stands in
    // for it (see `Ancestry::grids`).
    let mut anchors: rustc_hash::FxHashMap<Location, Location> =
        rustc_hash::FxHashMap::default();
    for (loc, elem, anchor) in ancestry.grids() {
        let Some(anchor) = anchor else { continue };
        if !admits_block(ancestry, loc) {
            continue;
        }
        anchors.insert(loc, anchor);
        items.push((loc, elem.clone()));
    }

    // A drawing written straight in the text stands where its paragraph, or
    // the first one in it, does.
    for drawing in ancestry.loose_drawings() {
        if ancestry.is_absorbed(drawing.location)
            || ancestry.is_artifact(drawing.location)
        {
            continue;
        }
        anchors.insert(drawing.location, drawing.anchor);
        items.push((drawing.location, drawing.content.clone()));
    }

    // An image is a node of its own: bare in the flow ("a bare image
    // outside any figure is an ImageNode with no wrapper"), or routed into
    // the figure, cell, item, quote or footnote it is laid out in. One
    // inside a heading belongs to its text, one inside a caption to its
    // figure.
    for elem in introspector.query(&ImageElem::ELEM.select()) {
        let Some(loc) = elem.location() else { continue };
        if ancestry.is_absorbed(loc) {
            continue;
        }
        if !is_routed(ancestry, loc)
            && let Some(range) = source_range(engine, elem.span())
            && skip_ranges.all().any(|outer| range_contains(*outer, range))
        {
            continue;
        }
        items.push((loc, elem));
    }

    for elem in introspector.query(&HeadingElem::ELEM.select()) {
        let Some(loc) = elem.location() else { continue };
        items.push((loc, elem));
    }

    // Only a block quote is a node (cnd-sdk spec §6.4). An inline quote is
    // text of its paragraph, quotation marks included. The element is
    // materialized, so `block` holds its realized value.
    for elem in introspector.query(&QuoteElem::ELEM.select()) {
        let Some(quote) = elem.to_packed::<QuoteElem>() else { continue };
        if !quote.block.get(StyleChain::default()) {
            continue;
        }
        let Some(loc) = elem.location() else { continue };
        if !admits_block(ancestry, loc) {
            continue;
        }
        items.push((loc, elem));
    }

    // A list in a list item, a term's description, a cell, a quote, a
    // figure or a footnote entry is routed into it by `assemble`.
    for selector in [ListElem::ELEM.select(), EnumElem::ELEM.select()] {
        for elem in introspector.query(&selector) {
            let Some(loc) = elem.location() else { continue };
            if !admits_block(ancestry, loc) {
                continue;
            }
            items.push((loc, elem));
        }
    }

    for elem in introspector.query(&TermsElem::ELEM.select()) {
        let Some(loc) = elem.location() else { continue };
        if !admits_block(ancestry, loc) {
            continue;
        }
        items.push((loc, elem));
    }

    // An admonition is built from its start marker. One in a heading, a
    // caption or an artifact is none, and so is a start marker that no end
    // marker closes, which brackets nothing.
    if let Some(selector) = admonition::start_selector() {
        for elem in introspector.query(&selector) {
            let Some(loc) = elem.location() else { continue };
            if ancestry.is_absorbed(loc) || !ancestry.is_admonition(loc) {
                continue;
            }
            items.push((loc, elem));
        }
    }

    for elem in introspector.query(&RawElem::ELEM.select()) {
        let Some(raw) = elem.to_packed::<RawElem>() else { continue };
        if !raw.block.get(styles) {
            continue;
        }
        let Some(loc) = elem.location() else { continue };
        // One in an inline `box` is text of the box's paragraph.
        if !admits_block(ancestry, loc) {
            continue;
        }
        items.push((loc, elem));
    }

    for elem in introspector.query(&EquationElem::ELEM.select()) {
        let Some(equation) = elem.to_packed::<EquationElem>() else { continue };
        if !equation.block.get(styles) {
            continue;
        }
        let Some(loc) = elem.location() else { continue };
        // One in an inline `box` is text of the box's paragraph.
        if !admits_block(ancestry, loc) {
            continue;
        }
        items.push((loc, elem));
    }
    // Paragraphs skipped as part of an enclosing one, kept so that enclosing
    // paragraph can absorb their edges.
    let mut absorbed: Vec<(Location, Content)> = Vec::new();
    // The paragraphs block quotes' attributions are laid out in, by quote:
    // the attribution is a text of the quote's own, and these paragraphs
    // carry its edges.
    let mut attributions: Vec<(Location, Content)> = Vec::new();
    // The paragraphs that open with a heading, whose tags thus come after
    // their own: they are text of its section.
    let mut titled: rustc_hash::FxHashMap<Location, Location> =
        rustc_hash::FxHashMap::default();

    for elem in introspector.query(&ParElem::ELEM.select()) {
        let Some(par) = elem.to_packed::<ParElem>() else { continue };
        let Some(loc) = elem.location() else { continue };
        // The labels of a drawing outside any figure are its description,
        // and the line boxed blocks stand on says nothing of its own.
        if ancestry.in_loose_drawing(loc) || ancestry.is_shell(loc) {
            continue;
        }
        // A block quote's attribution is a text of the quote's own, read
        // from this paragraph, wherever it is laid out in the quote's body:
        // a show rule that boxes the quote makes it a covered paragraph.
        // When its slots lead to no quote (a show rule lays the quote out in
        // a grid), the quotes whose tags it is laid out between are asked,
        // innermost first; never a quote it is not laid out in.
        let quote = enclosing_quote(ancestry, loc)
            .into_iter()
            .chain(ancestry.quotes_around(loc).iter().copied())
            .find(|quote| {
                quote_sources
                    .get(quote)
                    .is_some_and(|source| is_attribution(source, &elem))
            });
        if let Some(quote) = quote {
            attributions.push((quote, elem.clone()));
            continue;
        }
        // The body of an inline `box`, realized into a paragraph of its own.
        // The paragraph containing the box renders that text itself, so this
        // one is a duplicate — but it is the only copy that carries the
        // box's footnote and citation tags, which are absorbed below.
        if let Some(parent) = ancestry.covering_par(loc) {
            // Spliced into it, the box's text and edges are its own.
            if !realized.is_spliced(loc) {
                absorbed.push((parent, elem.clone()));
            }
            continue;
        }
        // A list item's marker, a footnote's number, a heading's body…
        if ancestry.is_absorbed(loc) {
            continue;
        }
        // Its span is that of the heading it opens with, whose words its text
        // leaves out.
        let run_in =
            extract::run_in_heading(&par.body).or_else(|| ancestry.closed_heading(loc));
        if let Some(heading) = run_in {
            titled.insert(loc, heading);
        } else if is_routed(ancestry, loc) {
            // A paragraph of a list item, a term's description, a cell, a
            // quote, a figure's body or a footnote entry is a node of that
            // slot, whatever container is around it.
            if should_skip_paragraph(engine, par, skip_ranges.headings.iter()) {
                continue;
            }
        } else if !ancestry.margin_pars().contains_key(&loc)
            && should_skip_paragraph(engine, par, skip_ranges.all())
        {
            continue;
        }
        // A paragraph made only of text that belongs to another node (a
        // heading body re-emitted by a show rule, a boxed block quote) or to
        // no node (a PDF artifact) has nothing of its own left.
        // An inline equation's text is its source, so a paragraph holding
        // only `$z$` is kept.
        //
        // The text is read once, where the page laid it out (its own scope,
        // as when it is converted), and kept for the paragraph's node. The
        // two tests below thus read the quotation marks as the page shows
        // them, deliberately: they agree with the node's text.
        let source = |span| extract::source_text(engine, span);
        let body = realized.paragraph_body(loc).unwrap_or(&par.body);
        let (mut extracted, emptied) = {
            let _scoped = crate::emit::shown_quotes::within(&[loc]);
            extract::extract_paragraph(body, &source)
        };
        if emptied {
            continue;
        }
        // A paragraph with no text at all — a `box` holding a shape, say —
        // says nothing.
        if extracted.value.trim().is_empty() {
            continue;
        }
        if let Some(code) = extract::only_code_lines(body)
            && let Some(loc) = code.location()
        {
            items.push((loc, code));
            continue;
        }
        if let Some(link) = ancestry.link_around(loc) {
            extracted.link_whole(link);
        }
        realized.keep_extracted(loc, extracted);
        items.push((loc, elem));
    }

    // Page furniture (running headers and footers, page decorations) is
    // marked as a PDF artifact by Typst's accessibility model, which defines
    // it as not being document content. It is repeated on every page, so
    // emitting it would add one copy of the footer — and one page number —
    // per page.
    items.retain(|(loc, _)| !ancestry.is_artifact(*loc));

    // The labels of a drawing outside any figure are its description.
    items.retain(|(loc, _)| !ancestry.in_loose_drawing(*loc));

    // An admonition in an inline `box` is rendered whole by the paragraph
    // holding the box, as a list or a table there is: when nothing of its
    // body is routed into it and that paragraph renders its title, it is
    // no node. Its title would be a second copy.
    let routed: rustc_hash::FxHashSet<SlotKey> =
        items.iter().filter_map(|(loc, _)| ancestry.slot_of(*loc)).collect();
    items.retain(|(loc, content)| {
        admonition::marker(content) != Some(admonition::Marker::Start)
            || routed.contains(&SlotKey::AdmonitionBody(*loc))
            || !ancestry.is_boxed_admonition(*loc, admonition::has_title(content))
    });

    let after = ancestry
        .loose_drawings()
        .iter()
        .map(|drawing| drawing.location)
        .chain(titled.keys().copied())
        .collect();
    anchors.extend(titled);
    reading_order::sort_by_reading_order(
        &mut items,
        introspector,
        &doc_selector,
        &anchors,
        &after,
    );

    realized.set_attributions(&attributions);

    keep_as_written(&mut items, ancestry, styles);
    let restyled = restyled::settle(&items, ancestry);
    items.retain(|(loc, _)| !restyled.dropped.contains(loc) && !ancestry.is_remade(*loc));

    ctx.header = header_images(introspector, ancestry, &items);

    let features = &engine.library.features;
    let writes_structures = features.is_enabled(typst_library::Feature::CndStructures);
    let mut nodes = Vec::with_capacity(items.len());
    for (location, content) in items {
        let site = Site {
            anchor: anchors.get(&location).copied(),
            drawing: content.is::<FigureElem>() && ancestry.is_drawing(location),
            drawing_text: ancestry
                .drawing_text(location)
                .or_else(|| {
                    let mut loose = ancestry.loose_drawings().iter();
                    Some(
                        &loose.find(|drawing| drawing.location == location)?.reading.text,
                    )
                })
                .cloned(),
            structured: writes_structures
                .then(|| ancestry.structured(location).cloned())
                .flatten(),
            // A text's language is written only where it differs from the
            // document's, which every text inherits (spec §4.1). A label
            // text reads its own (see `Realized::label`).
            lang: ancestry.lang_of(location).filter(|lang| *lang != doc_lang),
        };
        // The texts it extracts are read where the page laid them out: its
        // own scope. A label text names the paragraphs it is read from.
        let _scoped = crate::emit::shown_quotes::within(&[location]);
        let is_drawing = site.drawing || !content.is::<FigureElem>();
        let structured = site.structured.clone();
        if let Some(mut node) =
            dispatch(engine, introspector, &content, site, &realized, styles, ctx)?
        {
            let start = location;
            let end = ancestry.drawing_end(location);
            match &node {
                CndNode::Figure(figure) if is_drawing => {
                    ctx.drawings.push(Drawn { id: figure.base.id, start, end });
                }
                CndNode::Image(image) if image.path.is_none() => {
                    ctx.drawings.push(Drawn { id: image.base.id, start, end });
                }
                _ => {}
            }
            if let Some(structured) = structured {
                let shown = node.id();
                node = figure::holding(node, structured);
                if node.id() != shown {
                    // A figure made around an image is laid out where it is.
                    let record = NodeRecord {
                        location: Some(location),
                        label: None,
                        state_metadata: serde_json::Map::new(),
                        texts: Vec::new(),
                    };
                    ctx.register_records(Records {
                        own: Vec::new(),
                        synthetic: vec![(node.id(), record)],
                    });
                }
            }
            if restyled.written.contains(&location) {
                ctx.register_records(restyled::write_items(&content, &mut node));
            }
            nodes.push((location, node));
        }
    }
    // The footnote pool exists before its content is routed into it.
    crate::emit::pools::build_footnote_pool(engine, introspector, styles, ancestry, ctx)?;
    let (roots, programs) = assemble(
        nodes,
        ancestry,
        &restyled,
        ROUTED,
        &mut ctx.footnotes,
        &ctx.footnote_entry_to_pool,
    );
    ctx.roots = roots;
    programs.settle(ctx);
    drawn_table::settle(ctx, ancestry.drawn_tables());
    drop_empty_generated_titles(ctx, ancestry);
    printed::settle_numbers(&mut ctx.roots);
    printed::drop_package_pictures(&mut ctx.roots);
    forget_dropped_nodes(ctx);
    // What names the element as written names the one its rule made of it.
    for (written, shown) in ancestry.remade() {
        if let Some(id) = ctx.location_to_id.get(&shown).copied() {
            ctx.location_to_id.insert(written, id);
            ctx.made_again.insert(id);
            // One label the rule gives to all it makes names none of them.
            if let Some(record) = ctx.records.get_mut(&id)
                && record
                    .label
                    .is_some_and(|label| introspector.query_label(label).is_err())
            {
                record.label = None;
            }
        }
    }
    absorb_covered_paragraphs(ctx, &absorbed);
    Ok(())
}

/// Give what a show rule makes again what it says no more of the element as
/// written: where the formula of an equation is written, the `alt` of a
/// figure.
fn keep_as_written(
    items: &mut [(Location, Content)],
    ancestry: &Ancestry,
    styles: StyleChain,
) {
    let made_again = ancestry.made_again();
    if made_again.is_empty() {
        return;
    }
    let originals: rustc_hash::FxHashMap<Location, Content> = {
        let written: rustc_hash::FxHashMap<Location, &Content> = items
            .iter()
            .filter(|(loc, _)| !made_again.contains(loc))
            .map(|(loc, elem)| (*loc, elem))
            .collect();
        ancestry
            .remade()
            .filter_map(|(first, shown)| Some((shown, (*written.get(&first)?).clone())))
            .collect()
    };
    for (loc, elem) in items {
        let Some(original) = originals.get(loc) else { continue };
        if let Some(equation) = original.to_packed::<EquationElem>()
            && let Some(again) = elem.to_packed::<EquationElem>()
        {
            let span = math::source_span(equation);
            let mut again = again.clone().unpack().pack().spanned(span);
            again.set_location(*loc);
            if let Some(label) = elem.label() {
                again.set_label(label);
            }
            *elem = again;
        } else if let Some(figure) = original.to_packed::<FigureElem>()
            && let Some(alt) = figure.alt.get_cloned(styles)
            && let Some(mut again) = elem.to_packed::<FigureElem>().cloned()
            && again.alt.get_ref(styles).is_none()
        {
            again.alt.set(Some(alt));
            *elem = again.pack();
        }
    }
}

/// Drop each heading the outline or the bibliography prints (see
/// `Ancestry::is_generated_title`) that gathered no children: it titles
/// nothing the CND holds as nodes, since the outline's entries are absorbed
/// and the bibliography is its pool. One that body content follows before
/// the next heading of its level or above keeps that content in its
/// section, as the built document shows it, and stays.
fn drop_empty_generated_titles(ctx: &mut ConvertContext, ancestry: &Ancestry) {
    let generated: rustc_hash::FxHashSet<Uuid> = ctx
        .location_to_id
        .iter()
        .filter(|(location, _)| ancestry.is_generated_title(**location))
        .map(|(_, id)| *id)
        .collect();
    if !generated.is_empty() {
        retain_titled(&mut ctx.roots, &generated);
    }
}

/// Remove from `nodes`, and from the sections they hold, every heading of
/// `generated` with no children.
fn retain_titled(nodes: &mut Vec<CndNode>, generated: &rustc_hash::FxHashSet<Uuid>) {
    nodes.retain_mut(|node| match node {
        CndNode::Heading(heading) => {
            retain_titled(&mut heading.children, generated);
            !heading.children.is_empty() || !generated.contains(&heading.base.id)
        }
        _ => true,
    });
}

/// Forget the records of the nodes `assemble` dropped, so that no label,
/// location or edge resolves to a node the document does not hold.
fn forget_dropped_nodes(ctx: &mut ConvertContext) {
    let mut kept = rustc_hash::FxHashSet::default();
    ctx.walk_all(&mut |node| {
        kept.insert(node.id());
    });
    ctx.records.retain(|id, _| kept.contains(id));
    ctx.location_to_id.retain(|_, id| kept.contains(id));
    ctx.label_to_id.retain(|_, id| kept.contains(id));
}

/// The decorative images of the first page above every item of the document
/// (see [`crate::CndDocument::header`]).
fn header_images(
    introspector: &dyn Introspector,
    ancestry: &Ancestry,
    items: &[(Location, Content)],
) -> Vec<Location> {
    // How far down the first page an element is.
    let height = |location: Location| {
        let position = introspector.position(location)?.as_paged()?;
        (position.page.get() == 1).then_some(position.point.y)
    };
    let content = items.iter().filter_map(|(location, _)| height(*location)).min();
    introspector
        .query(&ImageElem::ELEM.select())
        .iter()
        .filter_map(|image| image.location())
        .filter(|location| ancestry.is_artifact(*location))
        .filter(|location| {
            height(*location).is_some_and(|y| content.is_none_or(|content| y < content))
        })
        .collect()
}

/// Place each node into the list that holds it, in reading order.
///
/// A node in a slot of a kind in `routed` goes to its slot's owner: a list
/// item's children, a term's description. Every other node takes the
/// heading-stack path: it is a child of the heading it follows, or a root.
/// Each slot's list runs a heading stack of its own, seeded with the path
/// of the headings around its owner, so that a heading in a list item
/// gathers the nodes after it in that item only, and its `heading_path`
/// continues the section it sits in.
///
/// The content of each printed footnote entry in `entry_to_pool` becomes the
/// `children` of its pool entry in `footnotes`. A footnote with no routed
/// content keeps the children it has.
///
/// A node whose slot's owner yields no node — an artifact's list, the entry
/// of a decorative footnote — is dropped with its slot, never re-parented.
fn assemble(
    items: Vec<(Location, CndNode)>,
    ancestry: &Ancestry,
    restyled: &Restyled,
    routed: &[SlotKind],
    footnotes: &mut [crate::model::Footnote],
    entry_to_pool: &rustc_hash::FxHashMap<Location, Uuid>,
) -> (Vec<CndNode>, Programs) {
    let own_items: rustc_hash::FxHashSet<Location> =
        restyled.items.values().flatten().copied().collect();
    let mut flow = Vec::new();
    let mut slots: rustc_hash::FxHashMap<SlotKey, Vec<(Location, CndNode)>> =
        rustc_hash::FxHashMap::default();
    for (location, node) in items {
        let slot = if own_items.contains(&location) {
            Some(SlotKey::Item(location))
        } else {
            ancestry.slot_of(location)
        };
        match slot {
            Some(slot) if routed.contains(&slot.kind()) => {
                slots.entry(slot).or_default().push((location, node));
            }
            _ => flow.push((location, node)),
        }
    }
    let mut assembler = Assembler {
        ancestry,
        restyled,
        slots,
        programs: Programs::default(),
    };
    let roots = assembler.nodes(flow, &[]);
    let pool_to_entry: rustc_hash::FxHashMap<Uuid, Location> =
        entry_to_pool.iter().map(|(entry, pool)| (*pool, *entry)).collect();
    for note in footnotes {
        let Some(entry) = pool_to_entry.get(&note.id) else { continue };
        if let Some(items) = assembler.slots.remove(&SlotKey::FootnoteBody(*entry)) {
            note.children = assembler.nodes(items, &[]);
        }
    }
    // Whatever is left in `slots` afterwards belongs to an owner that was
    // never placed: it is dropped.
    (roots, assembler.programs)
}

struct Assembler<'a> {
    ancestry: &'a Ancestry,
    restyled: &'a Restyled,
    slots: rustc_hash::FxHashMap<SlotKey, Vec<(Location, CndNode)>>,
    programs: Programs,
}

/// What the programs read ask of the records (see [`program::Program`]).
#[derive(Default)]
struct Programs {
    lists: Vec<(Uuid, Uuid)>,
    targets: Vec<(Uuid, Uuid)>,
}

impl Programs {
    fn settle(self, ctx: &mut ConvertContext) {
        let lists = self
            .lists
            .into_iter()
            .map(|(list, line)| {
                let location = ctx.records.get(&line).and_then(|record| record.location);
                (list, NodeRecord::synthetic(location))
            })
            .collect();
        // The location is the line's: never the list's entry in
        // `location_to_id`.
        ctx.register_records(Records { own: Vec::new(), synthetic: lists });
        for (number, line) in self.targets {
            let Some(from) = ctx.records.get_mut(&number) else { continue };
            let (label, location) = (from.label.take(), from.location);
            if let Some(label) = label {
                ctx.label_to_id.insert(label, line);
                if let Some(to) = ctx.records.get_mut(&line) {
                    to.label.get_or_insert(label);
                }
            }
            if let Some(location) = location {
                ctx.location_to_id.insert(location, line);
            }
        }
    }
}

impl Assembler<'_> {
    /// Nest `items` under their headings, below the section `seed`.
    fn nodes(
        &mut self,
        items: Vec<(Location, CndNode)>,
        seed: &[String],
    ) -> Vec<CndNode> {
        let mut out = Vec::new();
        let mut stack: Vec<HeadingFrame> = Vec::new();
        for (location, node) in items {
            match node {
                CndNode::Heading(mut heading) => {
                    while stack.last().is_some_and(|frame| frame.level >= heading.level) {
                        let finished = stack.pop().unwrap();
                        attach_heading(finished, &mut stack, &mut out);
                    }
                    let segment = heading.heading_path.pop().unwrap_or_default();
                    let mut path = stack
                        .last()
                        .map_or_else(|| seed.to_vec(), |frame| frame.path.clone());
                    path.push(segment);
                    heading.heading_path = path.clone();
                    stack.push(HeadingFrame {
                        level: heading.level,
                        path,
                        node: heading,
                    });
                }
                mut node => {
                    let path = stack.last().map_or(seed, |frame| frame.path.as_slice());
                    self.fill(location, &mut node, path);
                    let list = match stack.last_mut() {
                        Some(parent) => &mut parent.node.children,
                        None => &mut out,
                    };
                    let start = |cell: &Cell| {
                        self.ancestry.cell_start(
                            location,
                            cell.col as usize,
                            cell.row as usize,
                        )
                    };
                    match program::read(node, start) {
                        Ok(program) => {
                            list.extend(program.nodes);
                            self.programs.lists.extend(program.lists);
                            self.programs.targets.extend(program.targets);
                        }
                        Err(node) => list.push(node),
                    }
                }
            }
        }
        while let Some(frame) = stack.pop() {
            attach_heading(frame, &mut stack, &mut out);
        }
        out
    }

    /// Fill the slots of `node`, laid out at `location` in the section
    /// `path`, with the nodes routed into them.
    fn fill(&mut self, location: Location, node: &mut CndNode, path: &[String]) {
        let slots: Vec<(&mut Vec<CndNode>, SlotKey)> = match node {
            CndNode::List(list) => {
                let mut items: Vec<&mut Vec<CndNode>> =
                    list.items.iter_mut().map(|item| &mut item.children).collect();
                self.fill_items(location, &mut items, path);
                return;
            }
            CndNode::Terms(terms) => {
                let mut items: Vec<&mut Vec<CndNode>> =
                    terms.items.iter_mut().map(|item| &mut item.children).collect();
                self.fill_items(location, &mut items, path);
                return;
            }
            CndNode::Table(table) => self.cell_slots(location, &mut table.cells),
            CndNode::Layout(layout) => self.cell_slots(location, &mut layout.cells),
            // A drawing keeps no children: what is laid out in its body is
            // left in its slot, and dropped (its `raw` holds the source).
            CndNode::Figure(figure) if !self.ancestry.is_drawing(location) => {
                vec![(&mut figure.children, SlotKey::FigureBody(location))]
            }
            // With nothing routed, a quote keeps its fallback paragraph (see
            // `quote::convert`).
            CndNode::Quote(quote) => {
                vec![(&mut quote.children, SlotKey::QuoteBody(location))]
            }
            CndNode::Admonition(admonition) => {
                vec![(&mut admonition.children, SlotKey::AdmonitionBody(location))]
            }
            _ => return,
        };
        for (children, key) in slots {
            if let Some(items) = self.slots.remove(&key) {
                let before = std::mem::replace(children, self.nodes(items, path));
                // What a figure shows as data stays beside its body.
                children.extend(before.into_iter().filter(|node| {
                    matches!(node, CndNode::Graph(_) | CndNode::Chart(_))
                }));
            }
        }
    }

    /// Fill the items of the list, enum or term list at `location`: item k
    /// takes the k-th body laid out for it.
    ///
    /// Typst lays out one body per item, so the counts agree. Should they
    /// differ, no text is dropped: bodies beyond the last item go to the
    /// last item, and items beyond the last body stay empty. A list a show
    /// rule lays out may have a block for each item in their place (see
    /// `emit::restyled`).
    fn fill_items(
        &mut self,
        location: Location,
        items: &mut [&mut Vec<CndNode>],
        path: &[String],
    ) {
        let keys = self.ancestry.item_slots(location).to_vec();
        let Some(last) = items.len().checked_sub(1) else { return };
        for (index, block) in
            self.restyled.items.get(&location).into_iter().flatten().enumerate()
        {
            if let Some(routed) = self.slots.remove(&SlotKey::Item(*block)) {
                let nodes = self.nodes(routed, path);
                items[index.min(last)].extend(restyled::without_marker(nodes));
            }
        }
        for (index, key) in keys.into_iter().enumerate() {
            if let Some(routed) = self.slots.remove(&key) {
                let nodes = self.nodes(routed, path);
                items[index.min(last)].extend(nodes);
            }
        }
    }

    /// Pair each cell of the table or grid at `location` with its slot, by
    /// its position.
    fn cell_slots<'c>(
        &self,
        location: Location,
        cells: &'c mut [Cell],
    ) -> Vec<(&'c mut Vec<CndNode>, SlotKey)> {
        let slots: Vec<_> = cells
            .iter_mut()
            .filter_map(|cell| {
                let key = self.ancestry.cell_slot(
                    location,
                    cell.col as usize,
                    cell.row as usize,
                )?;
                Some((&mut cell.children, key))
            })
            .collect();
        debug_assert_eq!(
            slots.len(),
            self.ancestry.cell_slot_count(location),
            "every laid-out cell is a cell of its table"
        );
        slots
    }
}

/// Move the footnote and citation edges of a paragraph that was skipped as
/// part of an enclosing one onto that enclosing paragraph, when it could
/// not be spliced into it (see `Realized`): a box whose body realizes to
/// several paragraphs, or whose paragraph carries no span of its own.
///
/// The enclosing paragraph's own content holds the box body *unrealized*, so
/// a footnote or citation written inside the box is a bare element there —
/// which `collect_footnote_locs` and `collect_cite_markers` deliberately
/// ignore, since they read the introspection tags that only realized content
/// carries. Skipping the realized paragraph without this would take the edge
/// with it.
///
/// The absorbed markers carry no text span: their offsets index the skipped
/// paragraph's text, not the text the surviving node exposes. A span-less
/// edge is what a list item or a table cell already produces.
fn absorb_covered_paragraphs(ctx: &mut ConvertContext, absorbed: &[(Location, Content)]) {
    for (parent, nested) in absorbed {
        let Some(id) = ctx.location_to_id.get(parent).copied() else { continue };
        let text = unrealized_edges(nested);
        let Some(record) = ctx.records.get_mut(&id) else { continue };
        record.add_text(text);
    }
}

/// The edges `content` shows without a text walk, all without a span: its
/// footnote and citation tags, and its bare references and links (content
/// met unrealized holds those as elements, not tags).
pub fn unrealized_edges(content: &Content) -> TextRecord {
    let mut text = TextRecord::new(TextSlot::Text);
    text.footnote_locs = collect_footnote_locs(content)
        .into_iter()
        .map(|loc| (loc, None))
        .collect();
    text.cite_markers = collect_cite_markers(content);
    text.ref_targets = collect_ref_targets(content);
    text.link_targets = collect_link_targets(content);
    text
}

/// What the frames say about an element that its content does not.
#[derive(Debug, Clone)]
struct Site {
    /// For a grid or a drawing outside any figure, the element that stands
    /// in for its location (see `Ancestry::grids`).
    anchor: Option<Location>,
    /// For a figure, whether it is a drawing (see `Ancestry::is_drawing`).
    drawing: bool,
    /// What the drawing says (see `Ancestry::drawing_text`).
    drawing_text: Option<EcoString>,
    /// The same as nodes, under `Feature::CndStructures`.
    structured: Option<drawing::Structured>,
    /// The language of the element's text, when it differs from the
    /// document's (see `Ancestry::lang_of`).
    lang: Option<EcoString>,
}

/// Convert one element into its node, registering the records.
fn dispatch(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    content: &Content,
    site: Site,
    realized: &Realized,
    styles: StyleChain,
    ctx: &mut ConvertContext,
) -> typst_library::diag::SourceResult<Option<CndNode>> {
    let node = if let Some(heading) = content.to_packed::<HeadingElem>() {
        let (node, record) =
            heading::convert(engine, introspector, heading, realized, styles)?;
        ctx.register(node.base.id, record);
        CndNode::Heading(node)
    } else if let Some(par) = content.to_packed::<ParElem>() {
        let (node, record) =
            paragraph::convert(engine, introspector, par, realized, site.lang)?;
        ctx.register(node.base.id, record);
        CndNode::Paragraph(node)
    } else if let Some(quote) = content.to_packed::<QuoteElem>() {
        let (node, records) =
            quote::convert(engine, introspector, quote, realized, site.lang)?;
        ctx.register_records(records);
        CndNode::Quote(node)
    } else if let Some(list) = content.to_packed::<ListElem>() {
        let (node, record) = list::from_list(engine, introspector, list)?;
        ctx.register(node.base.id, record);
        CndNode::List(node)
    } else if let Some(enum_) = content.to_packed::<EnumElem>() {
        let (node, record) = list::from_enum(engine, introspector, enum_, styles)?;
        ctx.register(node.base.id, record);
        CndNode::List(node)
    } else if let Some(terms) = content.to_packed::<TermsElem>() {
        let (node, record) = list::from_terms(engine, introspector, terms, realized)?;
        ctx.register(node.base.id, record);
        CndNode::Terms(node)
    } else if let Some(raw) = content.to_packed::<RawElem>() {
        let (node, record) = code::convert(engine, introspector, raw, styles)?;
        ctx.register(node.base.id, record);
        CndNode::Code(node)
    } else if let Some(equation) = content.to_packed::<EquationElem>() {
        let (node, record) = math::convert(engine, introspector, equation, styles)?;
        ctx.register(node.base.id, record);
        CndNode::Math(node)
    } else if let Some(image) = content.to_packed::<ImageElem>() {
        let (node, record) = figure::bare_image(
            engine,
            introspector,
            content,
            image,
            match &site.structured {
                Some(structured) => structured.words().map(Into::into),
                None => site.drawing_text,
            },
            styles,
        )?;
        ctx.register(node.base.id, record);
        CndNode::Image(node)
    } else if let Some(figure) = content.to_packed::<FigureElem>() {
        let (node, record) = figure::from_figure(
            engine,
            introspector,
            content,
            figure,
            site.drawing,
            match &site.structured {
                Some(structured) => structured.words().map(Into::into),
                None => site.drawing_text,
            },
            realized,
            styles,
        )?;
        ctx.register(node.base.id, record);
        CndNode::Figure(node)
    } else if let Some(table_elem) = content.to_packed::<TableElem>() {
        let (node, record) = table::convert(engine, introspector, table_elem, styles)?;
        ctx.register(node.base.id, record);
        CndNode::Table(node)
    } else if admonition::marker(content) == Some(admonition::Marker::Start) {
        let (node, record) =
            admonition::convert(engine, introspector, content, realized)?;
        ctx.register(node.base.id, record);
        CndNode::Admonition(node)
    } else if let Some(grid) = content.to_packed::<GridElem>() {
        let Some(anchor) = site.anchor else { return Ok(None) };
        let (node, record) =
            table::from_grid(engine, introspector, grid, anchor, styles)?;
        // The anchor is another element's location: it gives the layout a
        // page and state, never its own entry in `location_to_id`.
        ctx.register_records(Records {
            own: Vec::new(),
            synthetic: vec![(node.base.id, record)],
        });
        CndNode::Layout(node)
    } else if let (Some(anchor), Some(text)) = (site.anchor, site.drawing_text) {
        let (node, record) = {
            let words = match &site.structured {
                Some(structured) => structured.words().map(Into::into),
                None => Some(text),
            };
            figure::from_loose(engine, introspector, anchor, words)?
        };
        // As for a grid, the anchor is another element's location.
        ctx.register_records(Records {
            own: Vec::new(),
            synthetic: vec![(node.base.id, record)],
        });
        CndNode::Figure(node)
    } else {
        return Ok(None);
    };
    Ok(Some(node))
}

fn attach_heading(
    frame: HeadingFrame,
    stack: &mut [HeadingFrame],
    out: &mut Vec<CndNode>,
) {
    let node = CndNode::Heading(frame.node);
    match stack.last_mut() {
        Some(parent) => parent.node.children.push(node),
        None => out.push(node),
    }
}

pub fn collect_ref_targets(content: &Content) -> Vec<Label> {
    let mut labels = Vec::new();
    extract::traverse_kept(content, &mut |element| {
        if let Some(reference) = element.to_packed::<RefElem>() {
            labels.push(reference.target);
        }
    });
    labels.sort_by_key(|label| label.resolve().to_string());
    labels.dedup_by_key(|label| label.resolve());
    labels
}

/// Collect `LinkElem` destinations occurring anywhere in `content`,
/// universally (mirrors `collect_ref_targets` exactly, bare-match only) —
/// always paired with `text_span: None` in `refs::resolve_links`/
/// `refs::resolve_refs`, since a span requires the flat-text walk
/// (`ExtractedMarker`, ADR 0013).
///
/// Deliberately bare-only, not `TagElem`-unwrapping like
/// `collect_cite_markers`/`collect_footnote_locs`: a realized (flat) node's
/// `LinkElem` is *only* reachable under a `TagElem` (`fields()` skips the
/// tag's `#[internal]` payload, so a bare traverse cannot see it there),
/// while a non-flat node's content (a list item, a table cell) is captured
/// bare, exactly as authored. Matching both shapes here — as cite/footnote
/// do — would double-count a flat node's links: they are already carried,
/// spanned, in `link_markers`, and `refs::resolve_links` combines both
/// lists additively (unlike cite/footnote's single, location-keyed list).
fn collect_link_targets(content: &Content) -> Vec<LinkDest> {
    let mut out = Vec::new();
    extract::traverse_kept(content, &mut |element| {
        if let Some(link) = element.to_packed::<LinkElem>()
            && let Some(dest) = extract::link_dest(&link.dest)
        {
            out.push(dest);
        }
    });
    out
}

pub fn metadata_at(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    location: Location,
) -> typst_library::diag::SourceResult<serde_json::Map<String, serde_json::Value>> {
    crate::metadata::metadata_at(engine, introspector, location)
}

/// Build a node's record: its location, label and the metadata in force
/// there. The edges of its content are read with the text that holds them
/// (see [`text_record`]); the record comes with no texts.
pub fn make_record(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    content: &Content,
) -> typst_library::diag::SourceResult<NodeRecord> {
    let location = content.location();
    let label = content.label();
    let state_metadata = match location {
        Some(loc) => metadata_at(engine, introspector, loc)?,
        None => serde_json::Map::new(),
    };
    Ok(NodeRecord { location, label, state_metadata, texts: Vec::new() })
}

/// The edges of a text read from realized content, `extracted` by a walk:
/// those of [`text_record`], less the citations and footnotes written in a
/// term the content opens with (see `Extracted::suppressed`).
pub fn extracted_record(content: &Content, extracted: &extract::Extracted) -> TextRecord {
    let mut edges = text_record(content, &extracted.markers);
    let suppressed = &extracted.suppressed;
    edges.footnote_locs.retain(|(loc, _)| !suppressed.contains(loc));
    edges
        .cite_markers
        .retain(|cite| cite.loc.is_none_or(|loc| !suppressed.contains(&loc)));
    edges
}

/// The edges of `content` in a `TextRecord` for the `Text` slot: every
/// footnote, citation, reference and link it holds, with the spans
/// `markers` gives them. `markers` carries the text-span markers of the
/// flat-text walk of the content (paragraph/heading); it is empty for
/// non-flat nodes, whose marker *locations* are still captured (so their
/// footnote/cite edges resolve) but whose `text_span`s stay `None`
/// (ADR 0013).
pub fn text_record(content: &Content, markers: &[ExtractedMarker]) -> TextRecord {
    let mut ref_targets = collect_ref_targets(content);
    ref_targets.dedup_by_key(|label| label.resolve());

    // Span lookups from the flat-text walk (empty for non-flat nodes).
    let mut cite_span: rustc_hash::FxHashMap<Location, (i64, i64)> =
        rustc_hash::FxHashMap::default();
    let mut footnote_span: rustc_hash::FxHashMap<Location, (i64, i64)> =
        rustc_hash::FxHashMap::default();
    let mut ref_markers: Vec<(Label, Option<(i64, i64)>)> = Vec::new();
    let mut link_markers: Vec<(LinkDest, Option<(i64, i64)>)> = Vec::new();
    for marker in markers {
        match &marker.kind {
            MarkerKind::Cite(loc) => {
                if let Some(span) = marker.span {
                    cite_span.entry(*loc).or_insert(span);
                }
            }
            MarkerKind::Footnote(loc) => {
                if let Some(span) = marker.span {
                    footnote_span.entry(*loc).or_insert(span);
                }
            }
            MarkerKind::Ref(label) => {
                ref_markers.push((*label, marker.span));
            }
            MarkerKind::Link(dest) => {
                link_markers.push((dest.clone(), marker.span));
            }
            MarkerKind::MathCite(_) => {}
        }
    }

    let link_targets = collect_link_targets(content);

    // Universal marker-location capture (all node types) + span layering.
    let footnote_locs = collect_footnote_locs(content)
        .into_iter()
        .map(|loc| (loc, footnote_span.get(&loc).copied()))
        .collect();
    let mut cite_markers = collect_cite_markers(content);
    for cite in &mut cite_markers {
        cite.span = cite.loc.and_then(|loc| cite_span.get(&loc).copied());
    }
    // A citation in an inline equation has no tags: the walk reads it from
    // the equation's body (`extract::math_edges`).
    for marker in markers {
        if let MarkerKind::MathCite(cite) = &marker.kind {
            cite_markers.push(math_cite_marker(cite));
        }
    }

    TextRecord {
        slot: TextSlot::Text,
        ref_targets,
        footnote_locs,
        cite_markers,
        ref_markers,
        link_targets,
        link_markers,
    }
}

/// The marker of a citation written in an inline equation: no location, no
/// span (see `extract::math_edges`).
fn math_cite_marker(cite: &Packed<CiteElem>) -> CiteMarker {
    CiteMarker {
        key: cite.key,
        loc: None,
        form: extract::citation_form_str(cite.form.get(StyleChain::default())),
        supplement: extract::cite_supplement(cite),
        span: None,
    }
}

/// Collect citation markers (location + form/supplement) occurring in
/// `content`, in reading order — universally, from a full element traverse,
/// so cites inside any node (including list items and table cells) produce
/// an edge. Text spans are layered on separately in `text_record`.
fn collect_cite_markers(content: &Content) -> Vec<CiteMarker> {
    let mut markers = Vec::new();
    let _ = children::traverse(content, &mut |element| {
        if let Some(tag) = element.to_packed::<TagElem>()
            && let Tag::Start(inner, _) = &tag.tag
            && let Some(cite) = inner.to_packed::<CiteElem>()
            && let Some(loc) = inner.location()
        {
            let form = extract::citation_form_str(cite.form.get(StyleChain::default()));
            let supplement = extract::cite_supplement(cite);
            markers.push(CiteMarker {
                key: cite.key,
                loc: Some(loc),
                form,
                supplement,
                span: None,
            });
        }
        ControlFlow::<()>::Continue(())
    });
    markers
}

/// Collect the locations of footnote markers occurring in `content`.
///
/// The realized tree no longer carries the `FootnoteElem` in the flow (the
/// note body is pulled to the page bottom), but it leaves an introspection
/// `TagElem` at the marker position whose `Tag::Start` holds the original
/// footnote element. That is the reliable per-node signal: a node whose
/// content holds such a tag references that footnote (proposal 0004).
fn collect_footnote_locs(content: &Content) -> Vec<Location> {
    let mut locs = Vec::new();
    let _ = children::traverse(content, &mut |element| {
        if let Some(tag) = element.to_packed::<TagElem>()
            && let Tag::Start(inner, _) = &tag.tag
            && inner.to_packed::<FootnoteElem>().is_some()
            && let Some(loc) = inner.location()
            && !locs.contains(&loc)
        {
            locs.push(loc);
        }
        ControlFlow::<()>::Continue(())
    });
    locs
}

pub fn apply_metadata(ctx: &mut ConvertContext) {
    let records = &ctx.records;
    let mut apply = |node: &mut CndNode| {
        if let Some(record) = records.get(&node.id()) {
            if let Some(label) = &record.label {
                set_label(node, label.resolve().as_str());
            }
            if !record.state_metadata.is_empty() {
                set_metadata(node, record.state_metadata.clone());
            }
        }
        promote_hints(node);
    };
    crate::model::walk_mut(&mut ctx.roots, &mut apply);
    for note in &mut ctx.footnotes {
        crate::model::walk_mut(&mut note.children, &mut apply);
    }
}

/// The state key under which the authoring package's `cnd.table` holds the
/// author's table kind, around the table it wraps.
const TABLE_KIND_HINT: &str = "table-kind";

/// The state key under which `cnd.code` holds a listing's title, around the
/// code it wraps. A string on a code node becomes its `title` (spec §6.5).
const CODE_TITLE_HINT: &str = "code-title";

/// Turn the authoring hints a node's metadata holds into the fields they
/// stand for, and take them out of the metadata.
///
/// A string under `table-kind` on a table becomes its `kind` (cnd-sdk spec
/// §6.3): the kind comes from the author only, never from a guess. Any
/// other value says nothing. Everything laid out inside the bracketed
/// table sees the hint too (its cells' paragraphs, a figure around it), so
/// the key leaves every node's metadata. So do `graph` and `chart`, which
/// are nodes already (see [`drawing::Authored`]).
fn promote_hints(node: &mut CndNode) {
    for key in drawing::AUTHORED_KEYS {
        node.base_mut().state_metadata.remove(key);
    }
    let table_kind = node.base_mut().state_metadata.remove(TABLE_KIND_HINT);
    let code_title = node.base_mut().state_metadata.remove(CODE_TITLE_HINT);
    match node {
        CndNode::Table(table) => {
            if let Some(serde_json::Value::String(kind)) = table_kind {
                table.kind = Some(kind);
            }
        }
        CndNode::Code(code) => {
            if let Some(serde_json::Value::String(title)) = code_title {
                code.title = Some(title);
            }
        }
        _ => {}
    }
}

fn set_label(node: &mut CndNode, label: &str) {
    node.base_mut().label = Some(label.into());
}

fn set_metadata(
    node: &mut CndNode,
    metadata: serde_json::Map<String, serde_json::Value>,
) {
    node.base_mut().state_metadata = metadata;
}

/// A displayed counter value and its word, as a `Numbering`; `None` when
/// nothing is displayed.
pub fn numbering(
    value: Option<impl Into<String>>,
    name: Option<impl Into<String>>,
) -> Option<Numbering> {
    let value: String = value?.into();
    if value.is_empty() {
        return None;
    }
    Some(Numbering { value, name: name.map(Into::into) })
}

/// The figure's counter value **as resolved and displayed** — `"3"`,
/// `"2.1"` — and nothing else.
///
/// The supplement ("Figure", "Table", "Abbildung") is deliberately not
/// prepended: it goes to `Numbering.name`. It is a localized rendering word, and baking it into data
/// makes the field unusable in any other locale; composing the prefix is a
/// consumer's decision, and `FigureNode::kind` already carries the counter
/// selector it composes from (spec §6).
///
/// The word itself is captured separately by `figure_counter_label`.
pub fn figure_number(
    engine: &mut Engine,
    figure: &Packed<FigureElem>,
    styles: StyleChain,
) -> Option<EcoString> {
    let numbering = figure.numbering.get_ref(styles).as_ref()?;
    let location = figure.location()?;
    let counter = figure.counter.as_ref()?.as_ref()?;
    let display = counter
        .display_at(engine, location, styles, numbering, figure.span())
        .ok()?;
    let display = resolved(engine, display, location, styles);
    Some(extract::extract_text(&display))
}

/// A displayed counter whose `context` blocks are what they return at
/// `location`: a numbering may read another counter in one.
pub fn resolved(
    engine: &mut Engine,
    display: Content,
    location: Location,
    styles: StyleChain,
) -> Content {
    resolved_to(engine, display, location, styles, 0)
}

/// See [`resolved`]; `depth` is how many blocks return this one.
fn resolved_to(
    engine: &mut Engine,
    display: Content,
    location: Location,
    styles: StyleChain,
    depth: usize,
) -> Content {
    /// Blocks that return blocks without end are left as they are.
    const MAX_DEPTH: usize = 8;
    if let Some(sequence) = display.to_packed::<SequenceElem>() {
        let children = sequence.children.clone();
        return Content::sequence(
            children
                .into_iter()
                .map(|child| resolved_to(engine, child, location, styles, depth)),
        );
    }
    if let Some(styled) = display.to_packed::<StyledElem>() {
        let child = styled.child.clone();
        return resolved_to(engine, child, location, styles.chain(&styled.styles), depth)
            .styled_with_map(styled.styles.clone());
    }
    let Some(mut block) = display.to_packed::<ContextElem>().cloned() else {
        return display;
    };
    if depth == MAX_DEPTH {
        return display;
    }
    block.set_location(location);
    match CONTEXT_RULE(&block, engine, styles) {
        Ok(content) => resolved_to(engine, content, location, styles, depth + 1),
        Err(_) => display,
    }
}

/// The figure's supplement — the word displayed in front of the number
/// ("Figure", "Tabelle", "Atom"), emitted as `Numbering.name` (spec §6).
///
/// Typst has already resolved this during `synthesize()`: either from the
/// element kind and the document language, or from the author for a custom
/// `kind`, where no localized name exists and Typst requires one. The
/// second case is why this cannot be derived downstream — nothing else in
/// the CND encodes the author's word.
pub fn figure_counter_label(
    figure: &Packed<FigureElem>,
    styles: StyleChain,
) -> Option<EcoString> {
    // Only meaningful next to a number; an unnumbered figure displays no
    // counter at all, so a label for it would be a word nothing precedes.
    figure.numbering.get_ref(styles).as_ref()?;
    match &figure.supplement.get_ref(styles).v {
        typst_library::foundations::Smart::Custom(Some(Supplement::Content(
            supplement,
        ))) => {
            let text = extract::extract_text(supplement);
            (!text.is_empty()).then_some(text)
        }
        _ => None,
    }
}

/// The source text `span` covers, trimmed: what an author wrote for an
/// element, kept as its `raw` when the model cannot express it.
pub fn source_text(engine: &Engine, span: Span) -> Option<String> {
    let id = span.id()?;
    let range = crate::emit::spans::range(engine.world, span)?;
    let source = engine.world.source(id).ok()?;
    let text = source.text();
    let start = range.start.min(text.len());
    let end = range.end.min(text.len());
    if start >= end {
        return None;
    }
    Some(text[start..end].trim().to_string())
}
