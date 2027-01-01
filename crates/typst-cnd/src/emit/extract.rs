use std::collections::HashMap;
use std::ops::{ControlFlow, Range};

use ecow::EcoString;
use typst_library::engine::Engine;
use typst_library::foundations::{
    Content, Element, Label, NativeElement, Packed, PlainText, SequenceElem, Style,
    StyleChain, StyledElem, Value,
};
use typst_library::introspection::{Location, MetadataElem, Tag, TagElem};
use typst_library::layout::{
    BlockElem, BoxElem, GridCell, HElem, HideElem, InlineElem, PadElem, PlaceElem,
    Spacing,
};
use typst_library::math::EquationElem;
use typst_library::model::{
    ArtifactElem, CitationForm, CiteElem, Destination, EmphElem, EnumElem, EnumItem,
    FigureElem, FootnoteElem, HeadingElem, LinkElem, LinkMarker, LinkTarget, ListElem,
    ListItem, ParbreakElem, PdfMarkerTag, PdfMarkerTagKind, QuoteElem, RefElem,
    StrongElem, TableCell, TableElem, TermItem, TermsElem,
};
use typst_library::text::{
    HighlightElem, LinebreakElem, RawElem, SmartQuoteElem, SpaceElem, StrikeElem,
    SubElem, SuperElem, TextElem, UnderlineElem,
};
use typst_library::visualize::{ImageElem, RectElem};
use typst_syntax::{FileId, Span};

use crate::emit::children;
use crate::emit::formula_contexts;
use crate::emit::latex::math_latex;
use crate::emit::linear::math_linear;
use crate::emit::shown_quotes;
use crate::rich_text::{
    CODE, EMPH, HIGHLIGHT, MATH, Mark, RawSource, STRIKE, STRONG, SUB, SUP, UNDERLINE,
    canonical_marks, trim_rebase,
};

/// Extract plain text from content without duplicating inline code.
///
/// Unlike `Content::plain_text()`, this stops at elements that implement
/// `PlainText` and does not recurse into their synthesized children. This
/// prevents `RawElem` text from appearing three times (once from `RawElem`,
/// once from the synthesized `RawLine`, once from the `TextElem` inside
/// `RawLine.body`).
///
/// An inline equation contributes its linear form ([`math_linear`]).
pub fn extract_text(content: &Content) -> EcoString {
    extract_rich(content, &no_source).value.into()
}

/// The Typst source a span covers: its file, its byte range there and the
/// text verbatim.
#[derive(Debug, Clone)]
pub struct SpanSource {
    pub file: FileId,
    pub range: Range<usize>,
    pub text: String,
}

/// How a walk reads the source of a span.
pub type SourceLookup<'a> = &'a dyn Fn(Span) -> Option<SpanSource>;

/// A source lookup that never finds anything.
pub fn no_source(_: Span) -> Option<SpanSource> {
    None
}

/// The Typst source `span` covers, read from the engine's world. `None` for
/// a detached span or a file the world cannot give back.
pub fn source_text(engine: &Engine, span: Span) -> Option<SpanSource> {
    let file = span.id()?;
    let (source, range) = crate::emit::spans::find(engine.world, span)?;
    let text = source.text().get(range.clone())?.to_owned();
    Some(SpanSource { file, range, text })
}

/// The source of this inline equation instance, without its `$` delimiters
/// and trimmed.
///
/// `None` when the source does not describe this instance: an equation
/// built in code (no `$…$`), or one whose body holds content written
/// outside its own source range. That is an equation in a function's body
/// filled with an argument (`#let sq(a) = $#a^2$`, called as `#sq[y]`):
/// its source is `#a^2`, while the page shows `y^2`.
fn instance_source(
    equation: &Content,
    body: &Content,
    lookup: SourceLookup<'_>,
) -> Option<String> {
    let own = lookup(equation.span())?;
    let inner = own.text.strip_prefix('$')?.strip_suffix('$')?.trim().to_owned();
    let foreign = children::traverse(body, &mut |element| {
        let span = element.span();
        if span.is_detached() {
            return ControlFlow::Continue(());
        }
        match lookup(span) {
            Some(src)
                if src.file == own.file
                    && own.range.start <= src.range.start
                    && src.range.end <= own.range.end =>
            {
                ControlFlow::Continue(())
            }
            _ => ControlFlow::Break(()),
        }
    });
    foreign.is_continue().then_some(inner)
}

/// The text an inline equation contributes to a text, its linear form
/// ([`math_linear`]), and the `raw` of its `math` mark: its source
/// ([`equation_source`]) when there is one, and its LaTeX ([`math_latex`]).
/// The formula never vanishes.
fn equation_text(
    equation: &Content,
    body: &Content,
    lookup: Option<SourceLookup<'_>>,
) -> (String, Option<RawSource>) {
    let source = lookup.and_then(|lookup| equation_source(equation, body, lookup));
    let _scoped = formula_contexts::within(equation.location());
    let raw = RawSource::formula(source, math_latex(body));
    (math_linear(body), raw)
}

/// The source of an inline equation: this instance's own
/// ([`instance_source`]), or, for an equation built in code around a
/// formula (`#math.equation(alt: "…", $x^2$)`), that formula's.
fn equation_source(
    equation: &Content,
    body: &Content,
    lookup: SourceLookup<'_>,
) -> Option<String> {
    instance_source(equation, body, lookup).or_else(|| {
        let formula = body.to_packed::<EquationElem>()?;
        instance_source(body, &formula.body, lookup)
    })
}

/// The rich text of a paragraph's `content` ([`extract_rich`]), and whether
/// the text realized inside it was all excluded — every word of it sits
/// inside an element emitted as its own node or inside a PDF artifact —
/// leaving nothing of its own, both from one walk.
///
/// Content that was empty to begin with is not "emptied": with no exclusion
/// at all this is `false`, so a paragraph that never held text keeps
/// whatever handling it had before exclusion existed. An inline equation
/// counts as text: its linear form ([`math_linear`]).
pub fn extract_paragraph(
    content: &Content,
    source: SourceLookup<'_>,
) -> (Extracted, bool) {
    let mut out = EcoString::new();
    let mut ctx = MarkerCtx { source: Some(source), ..MarkerCtx::default() };
    walk(content, &mut out, &mut ctx);
    let emptied = ctx.excluded_any && out.trim().is_empty();
    (finish(out, ctx, false), emptied)
}

/// The mark kind an element's realized text carries (spec §4.1), if any.
/// An inline raw is `code` and an inline equation `math`; their block forms
/// are nodes of their own.
fn mark_kind(inner: &Content) -> Option<&'static str> {
    let materialized = StyleChain::default();
    let kind = if inner.is::<StrongElem>() {
        STRONG
    } else if inner.is::<EmphElem>() {
        EMPH
    } else if inner.is::<UnderlineElem>() {
        UNDERLINE
    } else if inner.is::<StrikeElem>() {
        STRIKE
    } else if inner.is::<HighlightElem>() {
        HIGHLIGHT
    } else if inner.is::<SuperElem>() {
        SUP
    } else if inner.is::<SubElem>() {
        SUB
    } else if let Some(raw) = inner.to_packed::<RawElem>() {
        if raw.block.get(materialized) {
            return None;
        }
        CODE
    } else {
        let equation = inner.to_packed::<EquationElem>()?;
        if equation.block.get(materialized) {
            return None;
        }
        MATH
    };
    Some(kind)
}

/// Whether the text realized between this element's `Tag::Start` and
/// `Tag::End` belongs somewhere other than the enclosing node's text: to a
/// node the exporter emits on its own (heading, list, enum, terms, figure,
/// table, block quote, raw block, block equation), to a text of its own (a
/// term, which a term's description paragraph opens with), or to no node at
/// all (a PDF artifact, which Typst's accessibility model defines as
/// decoration; a term's separator is one; what `hide` keeps off the page).
///
/// Realization can wrap such an element's tags inside a paragraph — a show
/// rule that boxes a quote, or re-emits a heading's body in fresh markup —
/// and the paragraph would then repeat that element's text. Matching the
/// element itself, rather than comparing texts, leaves alone a paragraph that
/// merely starts with the same words.
///
/// The element carried by a `Tag::Start` was materialized during
/// realization: every settable field, `block` included, already holds the
/// value its style chain gave it at that point (so `#set quote(block: true)`
/// counts). Reading the field with an empty chain therefore reads that
/// realized value, not a default.
fn is_excluded_scope(inner: &Content) -> bool {
    let elem = inner.elem();
    if elem == ArtifactElem::ELEM
        || elem == HideElem::ELEM
        || elem == HeadingElem::ELEM
        || elem == ListElem::ELEM
        || elem == EnumElem::ELEM
        || elem == TermsElem::ELEM
        || elem == FigureElem::ELEM
        || elem == TableElem::ELEM
    {
        return true;
    }
    if let Some(marker) = inner.to_packed::<PdfMarkerTag>() {
        return marker.kind == PdfMarkerTagKind::TermsItemLabel;
    }
    let materialized = StyleChain::default();
    if let Some(quote) = inner.to_packed::<QuoteElem>() {
        return quote.block.get(materialized);
    }
    if let Some(raw) = inner.to_packed::<RawElem>() {
        return raw.block.get(materialized);
    }
    if let Some(equation) = inner.to_packed::<EquationElem>() {
        return equation.block.get(materialized);
    }
    false
}

/// Whether `inner` is the number a printed footnote entry starts with: a
/// `Label` marker that no footnote marker's tags hold. The marker in the
/// text renders its number inside a `Label` marker too, but inside the
/// footnote's own tags, and that number is the edge's span. A custom
/// `show footnote.entry` rule that drops the number leaves no `Label`
/// marker, and so nothing is excluded.
fn is_entry_number(inner: &Content, ctx: &MarkerCtx<'_>) -> bool {
    ctx.footnotes.is_empty()
        && inner
            .to_packed::<PdfMarkerTag>()
            .is_some_and(|marker| marker.kind == PdfMarkerTagKind::Label)
}

/// A reference/citation/footnote marker located within a node's rendered
/// text: its kind (carrying the resolution payload) and the `[start, end)`
/// Unicode code-point offsets of its rendered marker in that text.
///
/// The span is `None` when it reaches partway into a `code` or `math` mark
/// (spec §4.1 rule 4): such a span cannot be expressed on the text.
#[derive(Debug, Clone)]
pub struct ExtractedMarker {
    pub kind: MarkerKind,
    pub span: Option<(i64, i64)>,
}

/// A node's text as realized: the plain value, its canonical marks
/// (spec §4.1) and the reference/citation/footnote/link markers in it, every
/// offset in Unicode code points of `value`.
#[derive(Debug, Clone, Default)]
pub struct Extracted {
    pub value: String,
    pub marks: Vec<Mark>,
    pub markers: Vec<ExtractedMarker>,
    /// The citation and footnote markers written in a term, which a term's
    /// description paragraph opens with: they are edges of the term (see
    /// [`tag_range`]), never of the paragraph, which must leave them out of
    /// the edges it collects by location.
    pub suppressed: Vec<Location>,
}

impl Extracted {
    /// Note the link written around the whole text.
    pub fn link_whole(&mut self, dest: &LinkDest) {
        let end = self.value.chars().count() as i64;
        let known = self
            .markers
            .iter()
            .any(|marker| matches!(&marker.kind, MarkerKind::Link(link) if link == dest));
        if end > 0 && !known {
            let kind = MarkerKind::Link(dest.clone());
            self.markers.push(ExtractedMarker { kind, span: Some((0, end)) });
        }
    }

    /// Leave out the first `count` code points, and what is marked in them
    /// only.
    pub fn skip(&mut self, count: usize) {
        self.value = self.value.chars().skip(count).collect();
        let count = count as i64;
        self.marks.retain_mut(|mark| {
            mark.start = (mark.start - count).max(0);
            mark.end -= count;
            mark.end > mark.start
        });
        self.markers.retain_mut(|marker| match &mut marker.span {
            Some((start, end)) => {
                *start -= count;
                *end -= count;
                *start >= 0
            }
            None => true,
        });
    }
}

#[derive(Debug, Clone)]
pub enum MarkerKind {
    /// Cross-reference (`@label`); payload is the target label.
    Ref(Label),
    /// Citation; payload is the marker's own location. The citation's key /
    /// form / supplement are captured separately (universally, for every
    /// node) by `convert::collect_cite_markers`; this marker only carries
    /// the span, matched to that cite by location.
    Cite(Location),
    /// Footnote; payload is the marker's own location.
    Footnote(Location),
    /// Citation written inside an inline equation. The equation is realized
    /// as one opaque formula, so the citation has no tags, no location and
    /// no span: it is read from the equation's body as authored.
    MathCite(Packed<CiteElem>),
    /// `LinkElem` (ADR 0024, cnd-sdk); payload is the narrowed destination
    /// (see [`LinkDest`]). The marker's own `Tag::Start`/`Tag::End` bracket
    /// the whole link body, so this is captured like `Cite`/`Footnote`
    /// (`open_frame`) — never through the ref/`LinkMarker` pending
    /// mechanism, which is a different marker's rendered text.
    Link(LinkDest),
}

/// A `LinkElem`'s destination, narrowed to what a CND can durably point at
/// (the three-row mapping in ADR 0024): a URL (a `links` edge), or a
/// label/location naming another node in this document (a `refs` edge,
/// with a custom body). A page/point position has no label and is dropped
/// by [`link_dest`] before it ever becomes a marker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkDest {
    Url(EcoString),
    Label(Label),
    Location(Location),
}

/// Map a `LinkElem`'s raw (unresolved) `dest` field to what this fork
/// carries forward. `dest` is a `LinkTarget`, not a resolved `Destination`:
/// resolution (`LinkTarget::resolve_early`) happens inside `LinkElem`'s show
/// rule, not on the tag this reads from, so a `#link(<label>)[..]` is seen
/// here as `LinkTarget::Label` directly, not yet turned into a `Location`.
pub(crate) fn link_dest(target: &LinkTarget) -> Option<LinkDest> {
    match target {
        LinkTarget::Label(label) => Some(LinkDest::Label(*label)),
        LinkTarget::Dest(Destination::Url(url)) => {
            Some(LinkDest::Url(url.clone().into_inner()))
        }
        LinkTarget::Dest(Destination::Location(loc)) => Some(LinkDest::Location(*loc)),
        // Not durable: a page/point position carries no label to survive a
        // rebuild, and is dropped rather than emitted (design's row 3).
        LinkTarget::Dest(Destination::Position(_)) => None,
    }
}

/// Extract plain text and, in the same walk, its inline marks and the
/// code-point spans of any reference/citation/footnote/link markers it
/// contains.
///
/// The realized flow no longer carries the `RefElem`/`CiteElem`/
/// `FootnoteElem` itself, but leaves an introspection `TagElem` pair
/// (`Tag::Start(inner)` … rendered marker text … `Tag::End(loc)`) around
/// the marker's rendered text. Because those tags are interleaved in the
/// exact content tree this walk visits, offsets are computed *as the text
/// is built* — no substring search, correct by construction. Spans are
/// therefore offsets into the returned text, which is the value a flat
/// node uses verbatim for its `text` field.
///
/// Marks come from the same tags: the elements [`mark_kind`] names open a
/// mark at their `Tag::Start` and close it at their `Tag::End`. An inline
/// equation's text is its linear form ([`math_linear`]), with the realized
/// formula suppressed; its mark carries its Typst source, read through
/// `source`, as `raw` (spec §4.1). Marks and spans come back canonical.
pub fn extract_rich(content: &Content, source: SourceLookup<'_>) -> Extracted {
    let mut out = EcoString::new();
    let mut ctx = MarkerCtx { source: Some(source), ..MarkerCtx::default() };
    walk(content, &mut out, &mut ctx);
    finish(out, ctx, false)
}

/// What to read of a label text's realized paragraphs (see
/// [`extract_label`]).
#[derive(Debug, Clone, Default)]
pub struct Reading {
    /// The content as authored. A mark element whose body is all of it (or
    /// another such element) is the presentation of a show rule or a helper
    /// (the `strong` of the terms rule), never the author's mark.
    pub authored: Option<Content>,
}

/// The rich text of a label — a heading, a caption, a term, a quote's
/// attribution, an admonition's title — read from the realized paragraphs
/// laid out under it (a term: from its range of one, see [`tag_range`]),
/// each with the scope its quotes are recorded under (see
/// [`shown_quotes`]). Paragraphs are joined by a space; the value is
/// trimmed, its marks and spans re-based on it.
///
/// The text is what the page shows: a reference renders its supplement and
/// number, a `context` block its value, a footnote its marker, a text show
/// rule its replacement.
pub fn extract_label(
    parts: &[(Location, Content)],
    source: SourceLookup<'_>,
    reading: &Reading,
) -> Extracted {
    let mut out = EcoString::new();
    let mut ctx = MarkerCtx {
        source: Some(source),
        authored: reading.authored.clone(),
        ..MarkerCtx::default()
    };
    for (scope, content) in parts {
        if !out.is_empty() && !out.ends_with(char::is_whitespace) {
            out.push(' ');
            ctx.pos += 1;
        }
        // Each paragraph is a text of its own: its quotes are counted from
        // its start, under its own scope.
        ctx.quotes_met.clear();
        let _scoped = shown_quotes::within(&[*scope]);
        walk(content, &mut out, &mut ctx);
    }
    finish(out, ctx, true)
}

/// How many leading pieces of a realized paragraph's `body` are the
/// `expected` ones, in order: the numbering a heading's show rule puts
/// before its body, or a caption's supplement, number and separator. The
/// pieces are the leaves of the content tree — sequences and styles
/// entered, tags left out — matched one by one from the start, as elements
/// (a symbol by the text it is realized into, see [`shown_as`]); spacing
/// that holds no text (a hanging indent) may come between them.
///
/// Zero when the paragraph does not start with all of them: a custom show
/// rule built the paragraph, and nothing is left out.
pub fn prefix_len(body: &Content, expected: &Content) -> usize {
    let mut realized = Vec::new();
    leaves(body, &mut realized);
    let mut pieces = Vec::new();
    leaves(expected, &mut pieces);
    let same = |realized: &Content, piece: &Content| {
        realized == piece
            || (realized.is::<SpaceElem>() && piece.is::<SpaceElem>())
            || shown_as(realized, piece)
    };
    let mut index = 0;
    for piece in &pieces {
        loop {
            let Some(leaf) = realized.get(index) else { return 0 };
            index += 1;
            if same(leaf, piece) {
                break;
            }
            if !leaf.is::<HElem>() {
                return 0;
            }
        }
    }
    index
}

/// Whether the realized leaf `realized` shows the piece `piece` as written:
/// a symbol (the `---` of a separator) is realized into its text, so the
/// two are compared by the text each one lays out.
fn shown_as(realized: &Content, piece: &Content) -> bool {
    let text = |content: &Content| {
        content.with::<dyn PlainText>().map(|textable| {
            let mut text = EcoString::new();
            textable.plain_text(&mut text);
            text
        })
    };
    match (text(realized), text(piece)) {
        (Some(a), Some(b)) => !a.is_empty() && a == b,
        _ => false,
    }
}

/// The leaves of `content`, sequences and styles entered, tags left out:
/// the pieces [`walk`] counts when it leaves a prefix out.
fn leaves(content: &Content, out: &mut Vec<Content>) {
    flatten(content, &mut |leaf| {
        if !leaf.is::<TagElem>() {
            out.push(leaf.clone());
        }
    });
}

/// Visit the leaves of `content` in order, tags included, sequences and
/// styles entered. A walk reads no style, so the leaves say all it reads.
fn flatten(content: &Content, f: &mut impl FnMut(&Content)) {
    if let Some(sequence) = content.to_packed::<SequenceElem>() {
        for child in &sequence.children {
            flatten(child, f);
        }
    } else if let Some(styled) = content.to_packed::<StyledElem>() {
        flatten(&styled.child, f);
    } else {
        f(content);
    }
}

/// The kind of each leaf of `content` and where it was written, tags and
/// spaces aside: the same for a line laid out again.
pub fn written_leaves(content: &Content) -> Vec<(Element, Span)> {
    let mut leaves = Vec::new();
    flatten(content, &mut |leaf| {
        if !leaf.is::<TagElem>() && !leaf.is::<SpaceElem>() {
            leaves.push((leaf.elem(), leaf.span()));
        }
    });
    leaves
}

/// The tags `content` opens with, before anything it lays out.
pub fn first_tags(content: &Content) -> Vec<Tag> {
    let mut tags = Vec::new();
    let mut started = false;
    flatten(content, &mut |leaf| match leaf.to_packed::<TagElem>() {
        Some(tag) if !started => tags.push(tag.tag.clone()),
        _ => started = true,
    });
    tags
}

/// The first leaf of `content` that lays something out.
pub fn first_shown(content: &Content) -> Option<Content> {
    let mut first = None;
    flatten(content, &mut |leaf| {
        if first.is_none() && !leaf.is::<TagElem>() {
            first = Some(leaf.clone());
        }
    });
    first
}

/// The heading a paragraph opens with: one that a show rule prints in the
/// line of the text it titles. The last one, when only headings come before
/// the text.
pub fn run_in_heading(body: &Content) -> Option<Location> {
    let mut heading = None;
    let mut open = None;
    let mut started = false;
    flatten(body, &mut |leaf| {
        if started {
            return;
        }
        match leaf.to_packed::<TagElem>().map(|tag| &tag.tag) {
            Some(Tag::Start(inner, _)) if inner.is::<HeadingElem>() => {
                open = inner.location();
            }
            Some(Tag::End(end, ..)) if open == Some(*end) => heading = open.take(),
            None if open.is_none() => {
                started = !leaf.is::<SpaceElem>() && !leaf.is::<HElem>();
            }
            _ => {}
        }
    });
    heading
}

/// The elements that end in `body` without starting there.
pub fn ended(body: &Content) -> Vec<Location> {
    let mut started = Vec::new();
    let mut ended = Vec::new();
    flatten(body, &mut |leaf| match leaf.to_packed::<TagElem>().map(|tag| &tag.tag) {
        Some(Tag::Start(inner, _)) => started.extend(inner.location()),
        Some(Tag::End(end, ..)) if !started.contains(end) => ended.push(*end),
        _ => {}
    });
    ended
}

/// The spans of what a paragraph's `body` lays out, a reference standing for
/// the text it prints. A leaf no source gave has none.
pub fn written_spans(body: &Content) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut open = None;
    flatten(body, &mut |leaf| match leaf.to_packed::<TagElem>().map(|tag| &tag.tag) {
        Some(Tag::Start(inner, _)) if open.is_none() && inner.is::<RefElem>() => {
            open = inner.location();
            spans.push(inner.span());
        }
        Some(Tag::End(end, ..)) if open == Some(*end) => open = None,
        None if open.is_none() && !leaf.is::<SpaceElem>() => spans.push(leaf.span()),
        _ => {}
    });
    spans.retain(|span| !span.is_detached());
    spans
}

/// `body` without its first `count` leaves (see [`prefix_len`]), its tags
/// kept.
pub fn drop_leaves(body: &Content, count: usize) -> Content {
    let mut left = count;
    filter_leaves(body, &mut |leaf| {
        if left > 0 && !leaf.is::<TagElem>() {
            left -= 1;
            false
        } else {
            true
        }
    })
}

/// `content` with only the leaves `keep` accepts, in order, the sequences
/// and styles around them kept: a style says whether a leaf is a text show
/// rule's output (see [`authored_range`]).
fn filter_leaves(content: &Content, keep: &mut impl FnMut(&Content) -> bool) -> Content {
    if let Some(sequence) = content.to_packed::<SequenceElem>() {
        let children: Vec<Content> = sequence
            .children
            .iter()
            .map(|child| filter_leaves(child, keep))
            .collect();
        Content::sequence(children)
    } else if let Some(styled) = content.to_packed::<StyledElem>() {
        filter_leaves(&styled.child, keep).styled_with_map(styled.styles.clone())
    } else if keep(content) {
        content.clone()
    } else {
        Content::empty()
    }
}

/// The range of a realized paragraph's `body` that the `authored` content
/// gave, from the first leaf that comes from it to the last (see
/// `realized`'s module docs), and whether a show rule on the label's own
/// element laid out text around it. A leaf comes from the authored content
/// when its span is one of the authored content's spans, or when it is the
/// start or end tag of an element whose span is: a reference's or a
/// `context` block's rendered text, between its tags, stays. A text show
/// rule's replacement touching the range at either edge (the label's first
/// or last word replaced) is part of it. `None` when no leaf comes from it.
///
/// Under Typst's own rule (its prefix already cut out), every other leaf
/// was laid out by a text show rule replacing an authored word: realization
/// revokes that rule over its output (`Style::Revocation`), and a leaf in
/// such a revoked style is no sign of a rule on the element. A leaf left
/// out that lays out text and is in no revoked style is: only then is the
/// label to be trimmed.
///
/// With `tail`, the words laid out after the authored text are part of the
/// range: a caption's rule prints the source of its figure there.
pub fn authored_range(
    body: &Content,
    authored: &Content,
    tail: bool,
) -> Option<(Content, bool)> {
    let mut spans = rustc_hash::FxHashSet::default();
    let _ = children::traverse(authored, &mut |element| {
        if !element.span().is_detached() {
            spans.insert(element.span());
        }
        ControlFlow::<()>::Continue(())
    });
    // A package hands its show rule what to print through a `metadata` in the
    // text (a theorem's statement, in its caption, after the title): it is
    // the author's too. When only that is printed, the rule makes the whole
    // text, number included, and nothing tells what it adds.
    let prints_text = {
        let mut found = false;
        flatten(body, &mut |leaf| {
            found |= !leaf.is::<TagElem>() && spans.contains(&leaf.span());
        });
        found
    };
    if prints_text {
        let _ = children::traverse(authored, &mut |element| {
            if let Some(metadata) = element.to_packed::<MetadataElem>() {
                note_spans(&metadata.value, &mut spans);
            }
            ControlFlow::<()>::Continue(())
        });
    }
    let mut leaves = Vec::new();
    let mut revoked = Vec::new();
    flatten_revoked(body, false, &mut |leaf, in_revoked| {
        leaves.push(leaf.clone());
        revoked.push(in_revoked);
    });
    let mut opened = Vec::new();
    let mut from_authored = Vec::with_capacity(leaves.len());
    for leaf in &leaves {
        let authored = match leaf.to_packed::<TagElem>().map(|tag| &tag.tag) {
            Some(Tag::Start(inner, _)) => {
                let authored = spans.contains(&inner.span());
                if authored && let Some(location) = inner.location() {
                    opened.push(location);
                }
                authored
            }
            Some(Tag::End(location, ..)) => opened.contains(location),
            None => !leaf.span().is_detached() && spans.contains(&leaf.span()),
        };
        from_authored.push(authored);
    }
    let mut first = from_authored.iter().position(|authored| *authored)?;
    let mut last = from_authored.iter().rposition(|authored| *authored)?;
    // A text rule's replacement of the first or last authored word touches
    // the range: it is the author's word, as the page shows it.
    while first > 0 && revoked[first - 1] {
        first -= 1;
    }
    while last + 1 < leaves.len() && revoked[last + 1] {
        last += 1;
    }
    let printed = |leaf: &Content| {
        let mut text = EcoString::new();
        if let Some(textable) = leaf.with::<dyn PlainText>() {
            textable.plain_text(&mut text);
        }
        text
    };
    let lays_out_text = |leaf: &Content| !printed(leaf).trim().is_empty();
    if tail {
        let after: EcoString = leaves[last + 1..].iter().map(printed).collect();
        if says_words(&after) {
            last = leaves.len() - 1;
        }
    }
    // A bracket of the rule's before the first word stays when its pair is
    // in the range: "(Bound). Stock never exceeds…".
    if let Some(before) = leaves[..first].iter().rposition(lays_out_text)
        && printed(&leaves[before]).trim() == "("
    {
        let inside: EcoString = leaves[first..=last].iter().map(printed).collect();
        if inside.matches(')').count() > inside.matches('(').count() {
            first = before;
        }
    }
    let decorated = leaves
        .iter()
        .zip(&revoked)
        .enumerate()
        .filter(|(index, _)| *index < first || *index > last)
        .any(|(_, (leaf, revoked))| !revoked && lays_out_text(leaf));
    Some((Content::sequence(leaves[first..=last].iter().cloned()), decorated))
}

/// The text `body` prints, as its leaves write it.
pub fn printed_text(body: &Content) -> EcoString {
    let mut text = EcoString::new();
    flatten(body, &mut |leaf| {
        if let Some(textable) = leaf.with::<dyn PlainText>() {
            textable.plain_text(&mut text);
        }
    });
    text
}

/// Whether `text` holds a word, more than a number, a letter or a mark.
pub fn says_words(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic())
        .any(|word| word.chars().nth(1).is_some())
}

/// Note the spans of the content `value` holds.
fn note_spans(value: &Value, spans: &mut rustc_hash::FxHashSet<Span>) {
    match value {
        Value::Content(content) => {
            let _ = children::traverse(content, &mut |element| {
                spans.insert(element.span());
                ControlFlow::<()>::Continue(())
            });
        }
        Value::Array(array) => array.iter().for_each(|value| note_spans(value, spans)),
        Value::Dict(dict) => dict.iter().for_each(|(_, value)| note_spans(value, spans)),
        _ => {}
    }
}

/// Visit the leaves of `content` as [`flatten`] does, telling whether each
/// sits in a style that revokes a show rule: the output of a text show rule
/// (see [`authored_range`]).
fn flatten_revoked(content: &Content, revoked: bool, f: &mut impl FnMut(&Content, bool)) {
    if let Some(sequence) = content.to_packed::<SequenceElem>() {
        for child in &sequence.children {
            flatten_revoked(child, revoked, f);
        }
    } else if let Some(styled) = content.to_packed::<StyledElem>() {
        let revokes = styled
            .styles
            .iter()
            .any(|style| matches!(style, Style::Revocation(_)));
        flatten_revoked(&styled.child, revoked || revokes, f);
    } else {
        f(content, revoked);
    }
}

/// `body` without what it lays out between the tags of the elements at
/// `locations`, those tags included: the labels read from it on their own
/// (see `Realized::paragraph_body`). A heading keeps its tags: the text goes
/// on after it as after anything left out, without the space before it.
///
/// An element that started before the body is left out up to its end: only a
/// heading does (see `Ancestry::closed_heading`).
pub fn cut_tag_ranges(body: &Content, locations: &[Location]) -> Content {
    let mut open: Option<Location> =
        ended(body).into_iter().find(|location| locations.contains(location));
    let mut keeps_tags = false;
    let mut leads = open.is_some();
    filter_leaves(body, &mut |leaf| {
        let tag = leaf.to_packed::<TagElem>().map(|tag| &tag.tag);
        match (open, tag) {
            (None, Some(Tag::Start(inner, _)))
                if inner.location().is_some_and(|loc| locations.contains(&loc)) =>
            {
                open = inner.location();
                keeps_tags = inner.is::<HeadingElem>();
                keeps_tags
            }
            (Some(location), Some(Tag::End(end, ..))) if *end == location => {
                open = None;
                keeps_tags
            }
            (None, _) => {
                // The space between a title and the text it opens.
                let spacing = leaf.is::<SpaceElem>() || leaf.is::<HElem>();
                leads &= spacing || tag.is_some();
                !(leads && spacing)
            }
            _ => false,
        }
    })
}

/// What a realized paragraph lays out between the tags of the element at
/// `location`, those tags left out: a term, which opens its description's
/// paragraph. All that comes before its end tag when it started before the
/// paragraph. `None` when the paragraph does not hold the end tag.
pub fn tag_range(body: &Content, location: Location) -> Option<Content> {
    // Before the start tag, inside, after the end tag.
    let mut stage = u8::from(ended(body).contains(&location));
    let range = filter_leaves(body, &mut |leaf| {
        let tag = leaf.to_packed::<TagElem>().map(|tag| &tag.tag);
        match (stage, tag) {
            (0, Some(Tag::Start(inner, _))) if inner.location() == Some(location) => {
                stage = 1;
                false
            }
            (1, Some(Tag::End(end, ..))) if *end == location => {
                stage = 2;
                false
            }
            (1, _) => true,
            _ => false,
        }
    });
    (stage == 2).then_some(range)
}

/// The term that a description's paragraph opens with, as it is printed, and
/// the rest of the paragraph.
pub fn split_term(body: &Content) -> Option<(Content, Content)> {
    let mut label = None;
    flatten(body, &mut |leaf| {
        if let Some(Tag::Start(inner, _)) =
            leaf.to_packed::<TagElem>().map(|tag| &tag.tag)
            && inner
                .to_packed::<PdfMarkerTag>()
                .is_some_and(|marker| marker.kind == PdfMarkerTagKind::TermsItemLabel)
        {
            label = label.or(inner.location());
        }
    });
    let label = label?;
    Some((tag_range(body, label)?, cut_tag_ranges(body, &[label])))
}

/// Settle a walk: flush what is still open, trim when asked (or when an
/// excluded element left a space at either end), and make the marks and
/// spans canonical.
fn finish(out: EcoString, ctx: MarkerCtx<'_>, trim: bool) -> Extracted {
    // A `LinkElem` whose `Tag::Start` opens within this walk but whose
    // matching `Tag::End` does not — left open here — would otherwise be
    // silently discarded: the edge disappears entirely instead of getting
    // the null span the design calls for when a marker "does not close
    // inside [the] node's rendered text". Flush any still-open `Link` frame
    // with a degenerate `[start, start)` span; `refs::normalize_link_span`
    // turns that into `text_span: None`.
    //
    // This is `Link`-only on purpose: cite/footnote frames are NOT flushed
    // here. Cite/footnote already have their own universal,
    // `TagElem`-unwrapping collectors (`convert::collect_cite_markers`/
    // `collect_footnote_locs`) that capture their locations regardless of
    // node flatness — flushing them here too would duplicate that path and
    // is an unrequested behavior change beyond this task's scope.
    //
    // What this flush does and does not reach (verified against real
    // compiles, not derived from reading alone): it rescues a link whose
    // `Tag::Start` is *interior* to the enclosing paragraph group's trigger
    // range — e.g. `Leading text #link(url)[body that continues onto a
    // second paragraph.]`, where "Leading text" and the link open in the
    // same group. It does **not** reach a *paragraph-initial* link, whose
    // `Tag::Start` sits immediately before any group's trigger range: per
    // `typst-realize/src/lib.rs::finish_grouping`, `PAR` grouping keeps tags
    // (`tags: true`) and includes a tag when it is interior to the trigger
    // range, or its partner is within the range or in the immediately
    // adjacent run of tags — a paragraph-initial link's `Tag::End` (on the
    // far side of a paragraph break) satisfies neither, so both tags stay
    // in the outer flow and never enter any node's walk at all. A
    // `#block`/`#image` body is a separate case with the same visible
    // effect for a different reason: `BlockElem`/`ImageElem` are
    // `Interrupt` for `PAR`, so no paragraph group forms around the link at
    // the flow level in the first place, and the block's own inner
    // paragraph is realized without ever seeing the link's tags.
    let MarkerCtx {
        open,
        mut done,
        open_marks,
        mut marks,
        pos,
        suppressed,
        excluded_any,
        spaced_any,
        ..
    } = ctx;
    for frame in open {
        if matches!(frame.kind, MarkerKind::Link(_)) {
            done.push(ExtractedMarker {
                kind: frame.kind,
                span: Some((frame.start, frame.start)),
            });
        }
    }
    // A mark whose element does not end inside this text covers the rest of
    // it.
    for frame in open_marks {
        marks.push(Mark {
            start: frame.start,
            end: pos,
            kind: frame.kind.into(),
            raw: frame.raw,
        });
    }
    let mut spans: Vec<&mut Option<(i64, i64)>> =
        done.iter_mut().map(|marker| &mut marker.span).collect();
    // An element left out at either end of the text leaves the space that
    // separated it from the rest, and so does spacing at either end: trim
    // it (or trim when asked), re-basing marks and spans.
    let (value, marks, len) = if excluded_any || spaced_any || trim {
        let wide: Vec<bool> =
            spans.iter().map(|span| span.is_some_and(|(s, e)| s < e)).collect();
        let (value, marks) = trim_rebase(&out, marks, &mut spans);
        // A span that held only the trimmed space covers nothing now.
        for (span, wide) in spans.iter_mut().zip(wide) {
            if wide && span.is_some_and(|(s, e)| s == e) {
                **span = None;
            }
        }
        let len = value.chars().count() as i64;
        (value, marks, len)
    } else {
        (out.into(), marks, pos)
    };
    let marks = canonical_marks(len, marks, &mut spans);
    Extracted { value, marks, markers: done, suppressed }
}

#[derive(Default)]
struct MarkerCtx<'a> {
    /// Where an inline equation's source, its mark's `raw`, is read from.
    source: Option<SourceLookup<'a>>,
    /// Code-point position in `out` so far.
    pos: i64,
    /// Open mark frames, by their element's location.
    open_marks: Vec<MarkFrame>,
    /// Closed marks, in closing order.
    marks: Vec<Mark>,
    /// Open inline equations, whose linear form stands in for their realized
    /// text, which is suppressed, and open code of several lines, whose own
    /// text does.
    math: Vec<Location>,
    /// Open cite/footnote frames — those tags bracket their own rendered
    /// marker text — keyed by the marker element's own location.
    open: Vec<OpenFrame>,
    /// Zero-width `RefElem` tags awaiting the `LinkMarker` that renders the
    /// reference text. A ref tag is a point marker; its rendered supplement
    /// + number is wrapped in a following `LinkMarker` starting at the same
    ///   position (this fork's realization — cites/footnotes differ, their own
    ///   tag brackets the text).
    pending_refs: Vec<PendingRef>,
    /// `LinkMarker` frames currently bracketing a pending ref's text.
    link_for_ref: Vec<LinkFrame>,
    done: Vec<ExtractedMarker>,
    /// Open scopes (by the element's location) whose realized text is
    /// excluded, see [`is_excluded_scope`].
    excluded: Vec<Location>,
    /// Open PDF artifacts (by location). A reference, link, footnote or
    /// citation marker inside one is decorative and records no marker.
    artifacts: Vec<Location>,
    /// Open footnote markers (by location), whatever they sit in. A
    /// footnote's number is a `Label` marker inside its own marker's tags;
    /// a `Label` marker with no footnote open is the number a printed
    /// footnote entry starts with, which is not part of the note's text.
    footnotes: Vec<Location>,
    /// Open terms (by location), realized at the start of their
    /// description's first paragraph.
    term_labels: Vec<Location>,
    /// The marker elements met inside an open term (see
    /// [`Extracted::suppressed`]).
    suppressed: Vec<Location>,
    /// The content as authored (see [`Reading::authored`]).
    authored: Option<Content>,
    /// Whether any text scope was excluded during this walk.
    excluded_any: bool,
    /// Whether horizontal spacing wrote a space during this walk (see
    /// [`push_spacing`]).
    spaced_any: bool,
    /// An excluded scope just closed, or spacing wrote a space: the next
    /// text drops its leading whitespace if `out` already ends with some (or
    /// is still empty), so that `Before #pdf.artifact[x] after.` reads
    /// "Before after.".
    collapse_space: bool,
    /// How many smart quotes of each span this walk has met, to find the
    /// one the page shows for the next (see [`shown_quotes`]).
    quotes_met: HashMap<Span, usize>,
}

struct MarkFrame {
    loc: Location,
    kind: &'static str,
    start: i64,
    raw: Option<RawSource>,
}

struct OpenFrame {
    marker_loc: Location,
    kind: MarkerKind,
    start: i64,
}

struct PendingRef {
    label: Label,
    start: i64,
}

struct LinkFrame {
    marker_loc: Location,
    label: Label,
    start: i64,
}

fn walk(content: &Content, out: &mut EcoString, ctx: &mut MarkerCtx<'_>) {
    // A `TagElem`'s `tag` is `#[internal]`, so `fields()` never enters it —
    // match the tag element itself and unpack it here.
    if let Some(tag) = content.to_packed::<TagElem>() {
        match &tag.tag {
            Tag::Start(inner, _) => {
                if (is_excluded_scope(inner) || is_entry_number(inner, ctx))
                    && let Some(loc) = inner.location()
                {
                    ctx.excluded.push(loc);
                    ctx.excluded_any = true;
                }
                if inner.elem() == ArtifactElem::ELEM
                    && let Some(loc) = inner.location()
                {
                    ctx.artifacts.push(loc);
                }
                if inner.elem() == FootnoteElem::ELEM
                    && let Some(loc) = inner.location()
                {
                    ctx.footnotes.push(loc);
                }
                if inner
                    .to_packed::<PdfMarkerTag>()
                    .is_some_and(|marker| marker.kind == PdfMarkerTagKind::TermsItemLabel)
                    && let Some(loc) = inner.location()
                {
                    ctx.term_labels.push(loc);
                }
                open_tag(inner, ctx);
                open_mark(inner, out, ctx);
            }
            Tag::End(..) => {
                let loc = tag.tag.location();
                if let Some(index) = ctx.math.iter().rposition(|open| *open == loc) {
                    ctx.math.remove(index);
                }
                if let Some(index) = ctx.open_marks.iter().rposition(|f| f.loc == loc) {
                    let frame = ctx.open_marks.remove(index);
                    ctx.marks.push(Mark {
                        start: frame.start,
                        end: ctx.pos,
                        kind: frame.kind.into(),
                        raw: frame.raw,
                    });
                }
                if let Some(index) = ctx.artifacts.iter().rposition(|open| *open == loc) {
                    ctx.artifacts.remove(index);
                }
                if let Some(index) = ctx.footnotes.iter().rposition(|open| *open == loc) {
                    ctx.footnotes.remove(index);
                }
                if let Some(index) = ctx.term_labels.iter().rposition(|open| *open == loc)
                {
                    ctx.term_labels.remove(index);
                }
                if let Some(index) = ctx.excluded.iter().rposition(|open| *open == loc) {
                    ctx.excluded.remove(index);
                    if ctx.excluded.is_empty() {
                        ctx.collapse_space = true;
                    }
                }
                close_tag(ctx, loc);
            }
        }
        return;
    }

    // An artifact met unrealized (a list item's or a table cell's body) has
    // no tags to scope it: drop it whole, it is decoration.
    if content.elem() == ArtifactElem::ELEM {
        ctx.excluded_any = true;
        ctx.collapse_space = true;
        // Its quotes are laid out in this text all the same: count them.
        count_quotes(content, ctx);
        return;
    }

    // An image in a `box` is met unrealized, in the box's body. It is a node
    // of its own: a paragraph holding only such images (two side by side)
    // has nothing left.
    if content.elem() == ImageElem::ELEM {
        ctx.excluded_any = true;
        return;
    }

    // Inside an excluded scope, or an inline equation whose linear form
    // stands in for it: emit no text, but keep walking so that the tags nested in it
    // still balance.
    if !ctx.excluded.is_empty() || !ctx.math.is_empty() {
        if content.with::<dyn PlainText>().is_some()
            || content.to_packed::<LinebreakElem>().is_some()
        {
            // Its quotes are laid out in this text all the same: count them,
            // so the next one is read at its own place.
            if content.is::<SmartQuoteElem>() {
                shown_quote(content, ctx);
            }
            return;
        }
        walk_children(content, out, ctx);
        return;
    }

    // A bare (unrealized) footnote or citation — as found inside content
    // that is text-extracted without realization, e.g. list-item or
    // table-cell bodies — must not leak its note body / supplement into the
    // node's text. In realized flow these appear as tags (handled above),
    // not bare elements.
    if content.to_packed::<FootnoteElem>().is_some()
        || content.to_packed::<CiteElem>().is_some()
    {
        return;
    }

    // A hard line break (`\\`) renders as a new line but carries no text, so
    // `PlainText` yields nothing for it and the words on either side would be
    // run together ("Plateforme de calcul \\ de coût" -> "calculde coût").
    // A node's `text` is one flat string, so the break becomes a space.
    if content.is::<LinebreakElem>() || content.is::<ParbreakElem>() {
        separate(out, ctx);
        return;
    }

    // Neither are the words of two cells, two items or two placed parts, met
    // in a boxed block that stands in a line of text.
    if content.is::<TableCell>()
        || is_apart(content)
        || content.is::<GridCell>()
        || content.is::<ListItem>()
        || content.is::<EnumItem>()
        || content.is::<TermItem>()
    {
        separate(out, ctx);
        if content.is::<TermItem>() {
            let _ = children::each(content, &mut |child| {
                walk(child, out, ctx);
                separate(out, ctx);
                ControlFlow::<()>::Continue(())
            });
        } else {
            walk_children(content, out, ctx);
        }
        separate(out, ctx);
        return;
    }

    if let Some(spacing) = content.to_packed::<HElem>() {
        push_spacing(&spacing.amount, out, ctx);
        return;
    }

    if let Some(textable) = content.with::<dyn PlainText>() {
        push_plain(content, textable, out, ctx);
        return;
    }

    walk_children(content, out, ctx);
}

/// Whether `content` is a block or a placed part that stands on its own. One
/// of a single character is a piece of a word: a logo's raised letter.
fn is_apart(content: &Content) -> bool {
    (content.is::<BlockElem>() || content.is::<PlaceElem>())
        && content.plain_text().trim().chars().nth(1).is_some()
}

/// Write a space, unless nothing or a space is written just before.
fn separate(out: &mut EcoString, ctx: &mut MarkerCtx<'_>) {
    if !out.is_empty() && !out.ends_with(char::is_whitespace) {
        out.push(' ');
        ctx.pos += 1;
        ctx.collapse_space = true;
        ctx.spaced_any = true;
    }
}

/// Open a mark frame for an element that carries one ([`mark_kind`]).
///
/// No frame opens inside an excluded scope, nor while a reference,
/// citation or footnote marker is open: the superscript Typst puts on a
/// footnote number is presentation, not the author's (a link's body is the
/// author's, and keeps its marks). An inline equation also writes its
/// linear form here, and code of several lines its own text: each suppresses its realized text until it closes.
fn open_mark(inner: &Content, out: &mut EcoString, ctx: &mut MarkerCtx<'_>) {
    let Some(kind) = mark_kind(inner) else { return };
    let Some(loc) = inner.location() else { return };
    if !ctx.excluded.is_empty() || !ctx.math.is_empty() {
        return;
    }
    // A show rule's or a helper's presentation of the whole label is no
    // mark of the author's (see `Reading::authored`).
    if let Some(authored) = &ctx.authored
        && presents(inner, authored)
    {
        return;
    }
    let in_marker = !ctx.link_for_ref.is_empty()
        || ctx.open.iter().any(|frame| {
            matches!(frame.kind, MarkerKind::Cite(_) | MarkerKind::Footnote(_))
        });
    let start = ctx.pos;
    let mut raw = None;
    if let Some(equation) = inner.to_packed::<EquationElem>() {
        raw = push_equation(inner, &equation.body, out, ctx);
        math_edges(&equation.body, ctx);
        ctx.math.push(loc);
    }
    if let Some(code) = code_lines(inner) {
        // A line break is a space in a text, as anywhere else.
        out.push_str(&code.replace("\n", " "));
        ctx.pos += code.chars().count() as i64;
        ctx.collapse_space = false;
        ctx.math.push(loc);
    }
    if !in_marker {
        ctx.open_marks.push(MarkFrame { loc, kind, start, raw });
    }
}

/// The text of code written in a line of text that takes several lines: a
/// show rule can lay each of them out in a grid, beside its number.
pub fn code_lines(inner: &Content) -> Option<EcoString> {
    let raw = inner.to_packed::<RawElem>()?;
    if raw.block.get(StyleChain::default()) {
        return None;
    }
    let mut text = EcoString::new();
    raw.plain_text(&mut text);
    text.trim().contains('\n').then_some(text)
}

/// How many boxes a paragraph lays out, when it lays out nothing else. If
/// they hold more paragraphs than that, these are their content, not words of
/// a line.
pub fn only_boxes(body: &Content) -> Option<usize> {
    let mut boxes = 0;
    let mut others = false;
    flatten(body, &mut |leaf| {
        if leaf.is::<BoxElem>() {
            boxes += 1;
        } else {
            others |= !leaf.is::<TagElem>() && !leaf.is::<SpaceElem>();
        }
    });
    (boxes > 0 && !others).then_some(boxes)
}

/// Whether a box holds a frame or a padding, and not directly words.
pub fn is_card(content: &Content) -> bool {
    let Some(held) = content.to_packed::<BoxElem>() else { return false };
    let mut card = false;
    if let Some(Some(body)) = held.body.as_option() {
        flatten(body, &mut |leaf| card |= leaf.is::<RectElem>() || leaf.is::<PadElem>());
    }
    card
}

/// Whether a paragraph lays out empty formulas alone: the part that an aligned
/// number does not have, its decimals say.
pub fn is_blank_formula(body: &Content) -> bool {
    let mut formulas = 0;
    let mut others = false;
    flatten(body, &mut |leaf| {
        if let Some(tag) = leaf.to_packed::<TagElem>() {
            let Tag::Start(inner, _) = &tag.tag else { return };
            match inner.to_packed::<EquationElem>() {
                Some(formula) if math_linear(&formula.body).is_empty() => formulas += 1,
                _ => others = true,
            }
        } else {
            // What a formula lays out is in its line as an inline element.
            others |= !leaf.is::<InlineElem>() && !leaf.is::<SpaceElem>();
        }
    });
    formulas > 0 && !others
}

/// Whether the body of a paragraph has a word out of any box.
pub fn has_words(body: &Content) -> bool {
    let mut found = false;
    flatten(body, &mut |leaf| {
        found |= leaf
            .to_packed::<TextElem>()
            .is_some_and(|text| !text.text.trim().is_empty());
    });
    found
}

/// Whether the body of a paragraph holds code, out of any box: its words are
/// text of the paragraph, however a show rule lays them out.
pub fn holds_code(body: &Content) -> bool {
    !code_spans(body).is_empty()
}

/// Where each code of such a body is written.
pub fn code_spans(body: &Content) -> Vec<Span> {
    let mut spans = Vec::new();
    flatten(body, &mut |leaf| {
        if let Some(Tag::Start(inner, _)) =
            leaf.to_packed::<TagElem>().map(|tag| &tag.tag)
        {
            spans.extend(inner.is::<RawElem>().then(|| inner.span()));
        }
    });
    spans
}

/// Whether the body of a paragraph holds code of several lines.
pub fn holds_code_lines(body: &Content) -> bool {
    first_code_lines(body).is_some()
}

/// The code of several lines that is all a paragraph lays out: a listing,
/// whether or not it was written as a block.
pub fn only_code_lines(body: &Content) -> Option<Content> {
    let code = first_code_lines(body)?;
    let location = code.location()?;
    let mut inside = false;
    let mut alone = true;
    flatten(body, &mut |leaf| match leaf.to_packed::<TagElem>().map(|tag| &tag.tag) {
        Some(Tag::Start(inner, _)) => inside |= inner.location() == Some(location),
        Some(Tag::End(end, ..)) => inside &= *end != location,
        None => alone &= inside || leaf.is::<SpaceElem>() || leaf.is::<HElem>(),
    });
    alone.then_some(code)
}

fn first_code_lines(body: &Content) -> Option<Content> {
    let mut code = None;
    flatten(body, &mut |leaf| {
        if let Some(Tag::Start(inner, _)) =
            leaf.to_packed::<TagElem>().map(|tag| &tag.tag)
            && code.is_none()
            && code_lines(inner).is_some()
        {
            code = Some(inner.clone());
        }
    });
    code
}

/// Whether the mark element `inner` presents all of `authored`: its body is
/// that content, or another such element wrapping it (a show rule that
/// emphasizes the `strong` a helper lays a title out in).
fn presents(inner: &Content, authored: &Content) -> bool {
    match inner.get_by_name("body") {
        Ok(Value::Content(body)) => {
            body == *authored || (mark_kind(&body).is_some() && presents(&body, authored))
        }
        _ => false,
    }
}

/// Keep the references and citations written in an inline equation's
/// `body` as edges of the text holding it. An inline equation is realized
/// as one opaque formula, which renders their text but leaves no marker to
/// span: each edge has no span, which a span reaching into the atomic
/// `math` mark could not express anyway (spec §4.1 rule 4).
///
/// A reference is a span-less marker and a citation a
/// [`MarkerKind::MathCite`]. One written in a term is the term's, never the
/// description paragraph's.
fn math_edges(body: &Content, ctx: &mut MarkerCtx<'_>) {
    if !ctx.term_labels.is_empty() || !ctx.artifacts.is_empty() {
        return;
    }
    let mut refs = Vec::new();
    let mut cites = Vec::new();
    traverse_kept(body, &mut |element| {
        if let Some(reference) = element.to_packed::<RefElem>() {
            refs.push(reference.clone());
        } else if let Some(cite) = element.to_packed::<CiteElem>() {
            cites.push(cite.clone());
        }
    });
    for reference in refs {
        ctx.done.push(ExtractedMarker {
            kind: MarkerKind::Ref(reference.target),
            span: None,
        });
    }
    for cite in cites {
        ctx.done
            .push(ExtractedMarker { kind: MarkerKind::MathCite(cite), span: None });
    }
}

/// Append an inline equation's text ([`equation_text`]) and return the
/// `raw` of its mark.
fn push_equation(
    equation: &Content,
    body: &Content,
    out: &mut EcoString,
    ctx: &mut MarkerCtx<'_>,
) -> Option<RawSource> {
    let (text, raw) = equation_text(equation, body, ctx.source);
    out.push_str(&text);
    ctx.pos += text.chars().count() as i64;
    if !text.is_empty() {
        ctx.collapse_space = false;
    }
    raw
}

/// Write horizontal spacing (`h`) as one space: the words on either side
/// are separate (`Name:#h(1fr)Value` reads "Name: Value"). Text right after
/// it drops its leading whitespace, so `A #h(1cm) B` keeps one space, and
/// one at an end of the text is trimmed. Zero or negative spacing (kerning,
/// `L#h(-0.1em)A`) joins what it sits between, and writes nothing. A mixed
/// value (`1em - 2pt`) counts as positive when any of its parts (ratio,
/// absolute length, em) is: its sign depends on the font size and the
/// container, which this walk does not know.
fn push_spacing(amount: &Spacing, out: &mut EcoString, ctx: &mut MarkerCtx<'_>) {
    let positive = match amount {
        Spacing::Fr(fr) => fr.get() > 0.0,
        Spacing::Rel(rel) => {
            rel.rel.get() > 0.0 || rel.abs.abs.to_raw() > 0.0 || rel.abs.em.get() > 0.0
        }
    };
    if !positive {
        return;
    }
    if !out.is_empty() && !out.ends_with(char::is_whitespace) {
        out.push(' ');
        ctx.pos += 1;
    }
    ctx.spaced_any = true;
    ctx.collapse_space = true;
}

/// The soft hyphen a `-?` shorthand writes.
const SOFT_HYPHEN: char = '\u{ad}';

/// Append an element's plain text, dropping its leading whitespace after an
/// excluded scope or spacing (see [`MarkerCtx::collapse_space`]). A soft
/// hyphen (U+00AD) only marks where the word may break, and is dropped.
///
/// A smart quote is written as the page shows it ([`shown_quotes`]), its
/// straight fallback only when the layout showed nothing for it.
fn push_plain(
    content: &Content,
    textable: &dyn PlainText,
    out: &mut EcoString,
    ctx: &mut MarkerCtx<'_>,
) {
    let before = out.len();
    match shown_quote(content, ctx) {
        Some(shown) => out.push_str(&shown),
        None => textable.plain_text(out),
    }
    if out[before..].contains(SOFT_HYPHEN) {
        let added: String = out[before..].chars().filter(|c| *c != SOFT_HYPHEN).collect();
        out.truncate(before);
        out.push_str(&added);
    }
    if ctx.collapse_space && out.len() > before {
        if out[..before].chars().next_back().is_none_or(char::is_whitespace) {
            let added = out[before..].trim_start().to_string();
            out.truncate(before);
            out.push_str(&added);
        }
        if out.len() > before {
            ctx.collapse_space = false;
        }
    }
    ctx.pos += out[before..].chars().count() as i64;
}

/// Count the smart quotes in `content`, as unrealized: they are laid out
/// but not written, so the next one is read at its own place.
fn count_quotes(content: &Content, ctx: &mut MarkerCtx<'_>) {
    // A footnote's body is laid out in its entry, another text.
    if content.is::<FootnoteElem>() {
        return;
    }
    if content.is::<SmartQuoteElem>() {
        shown_quote(content, ctx);
    }
    let _ = children::each(content, &mut |child| {
        count_quotes(child, ctx);
        ControlFlow::<()>::Continue(())
    });
}

/// The text the page shows for a smart quote: the language's quote, an
/// apostrophe, a prime, or the straight quote when smart quotes are off or
/// the `quotes` are the author's. `None` for any other element.
fn shown_quote(content: &Content, ctx: &mut MarkerCtx<'_>) -> Option<EcoString> {
    if !content.is::<SmartQuoteElem>() {
        return None;
    }
    let span = content.span();
    let nth = ctx.quotes_met.entry(span).or_default();
    let shown = shown_quotes::shown(span, *nth);
    *nth += 1;
    shown
}

/// The rich text of content a citation style rendered: a bibliography
/// entry's `formatted`. The style builds it, and it is never realized as a
/// text of its own — a hidden bibliography lays out no entry, yet the pool
/// holds every cited one — so it is read as built.
///
/// It holds what a style writes and nothing else: text, the marks of the
/// mark table ([`mark_kind`]: the italics on a journal title), and links,
/// each spanning its body. No reference, citation, footnote, smart quote or
/// source is met there. The value is trimmed, its marks and spans re-based
/// on it.
pub fn rendered_text(content: &Content) -> Rendered {
    let mut rendering = Rendering::default();
    let mut out = EcoString::new();
    render(content, &mut out, &mut rendering);
    let Rendering { marks, mut links, .. } = rendering;
    let mut spans: Vec<&mut Option<(i64, i64)>> =
        links.iter_mut().map(|(_, span)| span).collect();
    let (value, marks) = trim_rebase(&out, marks, &mut spans);
    let len = value.chars().count() as i64;
    let marks = canonical_marks(len, marks, &mut spans);
    Rendered { value, marks, links }
}

/// Content a citation style rendered, as rich text (see [`rendered_text`]).
#[derive(Debug, Default)]
pub struct Rendered {
    pub value: String,
    pub marks: Vec<Mark>,
    /// Each link's destination and the span of its body.
    pub links: Vec<(LinkDest, Option<(i64, i64)>)>,
}

/// What [`render`] has gathered so far.
#[derive(Default)]
struct Rendering {
    /// Code-point position in the text so far.
    pos: i64,
    marks: Vec<Mark>,
    links: Vec<(LinkDest, Option<(i64, i64)>)>,
}

fn render(content: &Content, out: &mut EcoString, rendered: &mut Rendering) {
    let start = rendered.pos;
    if let Some(link) = content.to_packed::<LinkElem>() {
        render(&link.body, out, rendered);
        if let Some(dest) = link_dest(&link.dest) {
            rendered.links.push((dest, Some((start, rendered.pos))));
        }
        return;
    }
    if content.is::<LinebreakElem>() {
        if !out.is_empty() && !out.ends_with(char::is_whitespace) {
            out.push(' ');
            rendered.pos += 1;
        }
        return;
    }
    if let Some(textable) = content.with::<dyn PlainText>() {
        let before = out.len();
        textable.plain_text(out);
        rendered.pos += out[before..].chars().count() as i64;
    } else {
        for (_, value) in content.fields() {
            render_value(value, out, rendered);
        }
    }
    if let Some(kind) = mark_kind(content) {
        rendered.marks.push(Mark {
            start,
            end: rendered.pos,
            kind: kind.into(),
            raw: None,
        });
    }
}

fn render_value(value: Value, out: &mut EcoString, rendered: &mut Rendering) {
    match value {
        Value::Content(content) => render(&content, out, rendered),
        Value::Array(array) => {
            for value in array {
                render_value(value, out, rendered);
            }
        }
        _ => {}
    }
}

fn open_tag(inner: &Content, ctx: &mut MarkerCtx<'_>) {
    let Some(marker_loc) = inner.location() else { return };
    // Decorative content yields no edge (cnd-sdk spec §2): no marker for a
    // reference, link, footnote or citation written inside an artifact.
    if !ctx.artifacts.is_empty() {
        return;
    }
    // A marker written in a term is an edge of the term, not of the
    // description paragraph the term is realized in.
    if !ctx.term_labels.is_empty() {
        if inner.elem() == CiteElem::ELEM || inner.elem() == FootnoteElem::ELEM {
            ctx.suppressed.push(marker_loc);
        }
        return;
    }
    let pos = ctx.pos;

    if let Some(reference) = inner.to_packed::<RefElem>() {
        // Point marker — defer until its LinkMarker renders the text.
        ctx.pending_refs
            .push(PendingRef { label: reference.target, start: pos });
        return;
    }
    if inner.to_packed::<LinkMarker>().is_some() {
        // Pair with the pending ref that starts here, if any.
        if let Some(index) = ctx.pending_refs.iter().position(|r| r.start == pos) {
            let pending = ctx.pending_refs.remove(index);
            ctx.link_for_ref.push(LinkFrame {
                marker_loc,
                label: pending.label,
                start: pending.start,
            });
        }
        return;
    }
    if let Some(frame) = open_frame(inner, pos) {
        ctx.open.push(frame);
    }
}

fn close_tag(ctx: &mut MarkerCtx<'_>, loc: Location) {
    // A cite/footnote tag closes its own bracketed span.
    if let Some(index) = ctx.open.iter().position(|frame| frame.marker_loc == loc) {
        let frame = ctx.open.remove(index);
        ctx.done.push(ExtractedMarker {
            kind: frame.kind,
            span: Some((frame.start, ctx.pos)),
        });
        return;
    }
    // A LinkMarker closing finishes the pending ref it wraps.
    if let Some(index) = ctx.link_for_ref.iter().position(|frame| frame.marker_loc == loc)
    {
        let frame = ctx.link_for_ref.remove(index);
        ctx.done.push(ExtractedMarker {
            kind: MarkerKind::Ref(frame.label),
            span: Some((frame.start, ctx.pos)),
        });
    }
}

/// Visit every element of `content`, depth-first, except what sits inside
/// a PDF artifact: decorative content (cnd-sdk spec §2) contributes no
/// reference or link. For content met unrealized — a list item's or a table
/// cell's body, an absorbed paragraph, the document's own content — where an
/// artifact still nests its body. (Realized content brackets an artifact
/// with tags instead; [`extract_rich`] handles that.)
pub fn traverse_kept(content: &Content, f: &mut impl FnMut(&Content)) {
    if content.elem() == ArtifactElem::ELEM {
        return;
    }
    f(content);
    let _ = children::each(content, &mut |child| {
        traverse_kept(child, f);
        ControlFlow::<()>::Continue(())
    });
}

fn walk_children(content: &Content, out: &mut EcoString, ctx: &mut MarkerCtx<'_>) {
    let _ = children::each(content, &mut |child| {
        walk(child, out, ctx);
        ControlFlow::<()>::Continue(())
    });
}

/// Open a cite/footnote/link marker frame for a `Tag::Start`'s inner
/// element — these tags bracket their own rendered marker text. Refs and
/// (a ref's own rendering) `LinkMarker`s are handled separately in
/// [`open_tag`], since a ref is a zero-width point marker.
fn open_frame(inner: &Content, start: i64) -> Option<OpenFrame> {
    let marker_loc = inner.location()?;
    if inner.to_packed::<CiteElem>().is_some() {
        // Cite-group limitation (v1): Typst realizes a `@a @b` group under
        // the first cite's tag, so the first cite's span covers the whole
        // rendered group ("[1], [2]") and later members get a zero-width
        // span at the group's end. Typst does not expose per-member
        // sub-spans; emit what the tags give us.
        return Some(OpenFrame {
            marker_loc,
            kind: MarkerKind::Cite(marker_loc),
            start,
        });
    }
    if inner.to_packed::<FootnoteElem>().is_some() {
        return Some(OpenFrame {
            marker_loc,
            kind: MarkerKind::Footnote(marker_loc),
            start,
        });
    }
    if let Some(link) = inner.to_packed::<LinkElem>() {
        // `LinkElem` is `Locatable`, so its own `Tag::Start`/`Tag::End`
        // already bracket the realized `LinkMarker` (and, in turn, the
        // link's body) at this same location — unlike a ref, which is a
        // zero-width point marker that must wait for a *different*
        // element's `LinkMarker` to learn its rendered span. A destination
        // that carries no label (a page/point position) yields no frame at
        // all here, so it never gets a marker or a span.
        let dest = link_dest(&link.dest)?;
        return Some(OpenFrame { marker_loc, kind: MarkerKind::Link(dest), start });
    }
    None
}

/// A citation's supplement (`p. 104`) as plain text, if it has one.
pub fn cite_supplement(cite: &Packed<CiteElem>) -> Option<String> {
    cite.supplement
        .get_cloned(StyleChain::default())
        .map(|content| extract_text(&content).into())
}

/// Map a Typst citation form to its lowercase schema string. A suppressed
/// citation (`form: none`) maps to `"none"` (proposal 0004).
pub fn citation_form_str(form: Option<CitationForm>) -> Option<String> {
    Some(
        match form {
            None => "none",
            Some(CitationForm::Normal) => "normal",
            Some(CitationForm::Prose) => "prose",
            Some(CitationForm::Full) => "full",
            Some(CitationForm::Author) => "author",
            Some(CitationForm::Year) => "year",
        }
        .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use typst_library::introspection::TagFlags;
    use typst_library::text::{RawContent, TextElem};

    use super::*;

    fn text(text: &str) -> Content {
        TextElem::packed(text)
    }

    fn seq(children: Vec<Content>) -> Content {
        SequenceElem::new(children).pack()
    }

    const FLAGS: TagFlags = TagFlags { introspectable: true, tagged: false };

    /// `element` as realization lays it out: its start tag, the `body`, its
    /// end tag. Each element of a test needs its own `id`.
    fn tagged(mut element: Content, id: u128, body: Vec<Content>) -> Content {
        let location = Location::new(id);
        element.set_location(location);
        let mut children = vec![TagElem::packed(Tag::Start(element, FLAGS))];
        children.extend(body);
        children.push(TagElem::packed(Tag::End(location, 0, FLAGS)));
        seq(children)
    }

    fn strong(id: u128, body: Vec<Content>) -> Content {
        tagged(StrongElem::new(seq(vec![])).pack(), id, body)
    }

    fn emph(id: u128, body: Vec<Content>) -> Content {
        tagged(EmphElem::new(seq(vec![])).pack(), id, body)
    }

    fn code(id: u128, source: &str) -> Content {
        let raw = RawElem::new(RawContent::Text(source.into())).pack();
        tagged(raw.clone(), id, vec![raw])
    }

    fn marks(content: &Content) -> Vec<(&'static str, i64, i64)> {
        extract_rich(content, &no_source)
            .marks
            .iter()
            .map(|mark| {
                let kind = [STRONG, EMPH, CODE, SUB, SUP]
                    .into_iter()
                    .find(|kind| *kind == mark.kind)
                    .expect("a known mark kind");
                (kind, mark.start, mark.end)
            })
            .collect()
    }

    #[test]
    fn plain_text_reads_through_sequences_and_marks() {
        let content = seq(vec![text("a "), strong(1, vec![text("b")]), text(" c")]);
        assert_eq!(extract_text(&content), "a b c");
    }

    #[test]
    fn a_mark_covers_exactly_the_words_it_wraps() {
        let content =
            seq(vec![text("one "), strong(1, vec![text("two")]), text(" three")]);
        assert_eq!(marks(&content), [(STRONG, 4, 7)]);
    }

    #[test]
    fn adjacent_runs_of_one_kind_merge_into_one_mark() {
        let content = seq(vec![
            strong(1, vec![text("ab")]),
            strong(2, vec![text("cd")]),
            text("e"),
        ]);
        assert_eq!(marks(&content), [(STRONG, 0, 4)]);
    }

    #[test]
    fn marks_of_different_kinds_overlap_in_canonical_order() {
        // Ordered by start, then end, then kind.
        let content =
            seq(vec![text("a"), strong(1, vec![text("b"), emph(2, vec![text("cd")])])]);
        assert_eq!(marks(&content), [(STRONG, 1, 4), (EMPH, 2, 4)]);
        let content = seq(vec![emph(1, vec![strong(2, vec![text("ab")])]), text("c")]);
        assert_eq!(marks(&content), [(EMPH, 0, 2), (STRONG, 0, 2)]);
    }

    #[test]
    fn mark_offsets_count_code_points_not_bytes_or_utf16_units() {
        // "é" is two bytes, "😀" four bytes and two UTF-16 units: each is
        // one code point.
        let content = seq(vec![text("é😀"), strong(1, vec![text("b😀")]), text("c")]);
        let extracted = extract_rich(&content, &no_source);
        assert_eq!(extracted.value, "é😀b😀c");
        assert_eq!(marks(&content), [(STRONG, 2, 4)]);
    }

    #[test]
    fn inline_code_is_a_mark_over_its_own_text() {
        let content = seq(vec![text("x "), code(1, "ab"), text(" y")]);
        assert_eq!(extract_rich(&content, &no_source).value, "x ab y");
        assert_eq!(marks(&content), [(CODE, 2, 4)]);
    }

    #[test]
    fn a_mark_around_code_keeps_its_range_and_the_code_stays_whole() {
        // Code is atomic: the mark around it spans it whole, and the code
        // mark keeps its own range.
        let content =
            seq(vec![text("x "), strong(1, vec![text("y "), code(2, "ab"), text(" z")])]);
        assert_eq!(marks(&content), [(STRONG, 2, 8), (CODE, 4, 6)]);
        let content = seq(vec![strong(1, vec![text("ab"), code(2, "cd")])]);
        assert_eq!(marks(&content), [(STRONG, 0, 4), (CODE, 2, 4)]);
        let content = seq(vec![strong(1, vec![text("a"), code(2, "bc")]), text("d")]);
        assert_eq!(marks(&content), [(STRONG, 0, 3), (CODE, 1, 3)]);
    }

    #[test]
    fn a_mark_with_no_text_is_dropped() {
        let content = seq(vec![text("a"), strong(1, vec![]), text("b")]);
        assert!(marks(&content).is_empty());
    }

    #[test]
    fn a_mark_left_open_covers_the_rest_of_the_text() {
        let location = Location::new(1);
        let mut element = StrongElem::new(seq(vec![])).pack();
        element.set_location(location);
        let content = seq(vec![
            text("a "),
            TagElem::packed(Tag::Start(element, FLAGS)),
            text("bc"),
        ]);
        assert_eq!(marks(&content), [(STRONG, 2, 4)]);
    }

    fn math_text(text_: &str) -> Content {
        text(text_)
    }

    #[test]
    fn math_linear_reads_text_in_order() {
        let body = seq(vec![math_text("a"), math_text("+"), math_text("b")]);
        assert_eq!(math_linear(&body), "a+b");
    }

    #[test]
    fn math_linear_writes_attachments_fractions_and_roots() {
        use typst_library::math::{AttachElem, FracElem, RootElem};

        let sup = AttachElem::new(math_text("x")).with_t(Some(math_text("2"))).pack();
        assert_eq!(math_linear(&sup), "x^2");

        let sub = AttachElem::new(math_text("x")).with_b(Some(math_text("i"))).pack();
        assert_eq!(math_linear(&sub), "x_i");

        // An operand longer than one character is parenthesized.
        let long = AttachElem::new(math_text("x"))
            .with_t(Some(seq(vec![math_text("n"), math_text("+"), math_text("1")])))
            .pack();
        assert_eq!(math_linear(&long), "x^(n+1)");

        let frac = FracElem::new(
            seq(vec![math_text("a"), math_text("+"), math_text("b")]),
            math_text("2"),
        )
        .pack();
        assert_eq!(math_linear(&frac), "(a+b)/2");

        // A root is a call, as in Typst's math syntax.
        let root = RootElem::new(math_text("x")).pack();
        assert_eq!(math_linear(&root), "sqrt(x)");
        let root =
            RootElem::new(seq(vec![math_text("x"), math_text("+"), math_text("1")]))
                .pack();
        assert_eq!(math_linear(&root), "sqrt(x+1)");
    }

    #[test]
    fn math_linear_of_nothing_is_empty() {
        assert_eq!(math_linear(&seq(vec![])), "");
    }

    #[test]
    fn a_label_prefix_is_the_leaves_the_body_starts_with() {
        // A heading numbered "1." followed by its text, the numbering being
        // what the default show rule adds.
        let space = || SpaceElem::shared().clone();
        let body = seq(vec![text("1."), space(), text("Intro")]);
        let numbering = seq(vec![text("1."), space()]);
        assert_eq!(prefix_len(&body, &numbering), 2);
        let rest = drop_leaves(&body, 2);
        assert_eq!(extract_text(&rest), "Intro");
    }

    #[test]
    fn a_body_that_does_not_start_with_the_prefix_keeps_everything() {
        let space = || SpaceElem::shared().clone();
        let numbering = seq(vec![text("1."), space()]);
        // A custom rule that laid something else out first.
        let body =
            seq(vec![text("Chapter"), space(), text("1."), space(), text("Intro")]);
        assert_eq!(prefix_len(&body, &numbering), 0);
        // A body shorter than the prefix.
        assert_eq!(prefix_len(&text("1."), &numbering), 0);
        // No prefix at all.
        assert_eq!(prefix_len(&body, &seq(vec![])), 0);
    }

    #[test]
    fn spacing_between_prefix_pieces_is_skipped_but_other_leaves_are_not() {
        let numbering = seq(vec![text("1."), text("x")]);
        let indented =
            seq(vec![text("1."), HElem::hole().clone(), text("x"), text("Intro")]);
        assert_eq!(prefix_len(&indented, &numbering), 3);
        let interrupted = seq(vec![text("1."), text("y"), text("x")]);
        assert_eq!(prefix_len(&interrupted, &numbering), 0);
    }
}
