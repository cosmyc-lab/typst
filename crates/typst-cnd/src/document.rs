use std::collections::BTreeMap;
use std::sync::Arc;

use comemo::Track;
use ecow::{EcoString, EcoVec, eco_vec};
use rustc_hash::FxHashSet;
use typst::{Feature, Library, World};
use typst_layout::{PagedDocument, PagedIntrospector, layout_document};
use typst_library::diag::{FileResult, SourceDiagnostic, SourceResult, Warned, error};
use typst_library::engine::{Engine, Route, Sink, Traced};
use typst_library::format::DocumentFormatOptions;
use typst_library::foundations::{
    Bytes, Content, Datetime, Duration, Label, Output, Selector, SequenceElem, Smart,
    StyleChain, StyledElem, Target, TargetElem, Value,
};
use typst_library::introspection::{
    CounterUpdateElem, Introspector, Location, MetadataElem, StateUpdateElem,
};
use typst_library::model::{Document, DocumentInfo, ParbreakElem};
use typst_library::text::{Font, FontBook, Locale, SpaceElem, TextElem};
use typst_syntax::{FileId, Source, Span, VirtualRoot};
use typst_utils::{LazyHash, PicoStr, Protected};
use uuid::Uuid;

use crate::emit::ancestry::Ancestry;
use crate::emit::convert::{self, ConvertContext};
use crate::emit::{formula_contexts, page_content, pools, refs, shown_quotes, spans};
use crate::location::LocationAssigner;
use crate::model::{
    BibEntry, CND_VERSION, Cnd, DocDate, DocMetadata, Footnote, SourceInfo,
};

/// A compiled CND document before JSON serialization.
#[derive(Debug, Clone)]
pub struct CndDocument {
    info: DocumentInfo,
    /// The document's language (see [`doc_lang`]).
    lang: EcoString,
    nodes: Vec<crate::model::CndNode>,
    bibliography: Vec<BibEntry>,
    footnotes: Vec<Footnote>,
    introspector: Arc<PagedIntrospector>,
    /// Format options set by the document (upstream #8496). CND exports none
    /// of these formats, but `Document` requires them and they are carried
    /// through unchanged from the paged layout this document is built on.
    options: DocumentFormatOptions,
    /// The paged layout the document was read from, kept so the same pages
    /// can be exported (a PDF, a page image) without a second layout.
    paged: PagedDocument,
    /// See [`CndDocument::drawings`].
    drawings: Vec<Drawn>,
    /// See [`CndDocument::header`].
    header: Vec<Location>,
}

/// A node that shows something no file holds, and where it is laid out.
#[derive(Debug, Clone, Copy)]
pub struct Drawn {
    pub id: Uuid,
    /// The element whose start opens it.
    pub start: Location,
    /// The element whose end closes it, most often the same one.
    pub end: Location,
}

impl CndDocument {
    pub fn info(&self) -> &DocumentInfo {
        &self.info
    }

    /// The document's language, as an RFC 3066 tag (`doc.lang`).
    pub fn lang(&self) -> &str {
        &self.lang
    }

    pub fn nodes(&self) -> &[crate::model::CndNode] {
        &self.nodes
    }

    /// Bibliography pool (proposal 0004).
    pub fn bibliography(&self) -> &[BibEntry] {
        &self.bibliography
    }

    /// Footnote pool (proposal 0004).
    pub fn footnotes(&self) -> &[Footnote] {
        &self.footnotes
    }

    pub fn introspector(&self) -> &Arc<PagedIntrospector> {
        &self.introspector
    }

    /// The paged layout this document was read from.
    pub fn paged(&self) -> &PagedDocument {
        &self.paged
    }

    /// The nodes that show something no file holds, a drawing or an image
    /// made from bytes.
    pub fn drawings(&self) -> &[Drawn] {
        &self.drawings
    }

    /// The decorative images the first page shows above everything the CND
    /// holds, a logo most often. No node has them.
    pub fn header(&self) -> &[Location] {
        &self.header
    }
}

impl Document for CndDocument {
    fn info(&self) -> &DocumentInfo {
        &self.info
    }

    fn options(&self) -> &DocumentFormatOptions {
        &self.options
    }
}

/// Compile the world's main source into a CND document.
///
/// Typst lays the document out again until its introspections stabilize
/// (see [`typst::compile`]); the layouts before the last one are discarded.
/// The CND is read once, from the last one, as a PDF is written once from
/// the pages the compilation ends with. The conversion queries the
/// introspector of those pages through its engine as it does directly: the
/// layout converged when the previous introspector answered every query
/// of the last layout as the last one does.
///
/// Warnings are those of the compilation and of the conversion, each once.
///
/// A document whose layout does not converge within Typst's iteration limit
/// is read from its last layout. The conversion's own introspections are
/// not part of the convergence analysis, and its warnings come after the
/// ones that analysis gives.
///
/// When it fails elsewhere than in the project's own files, or in a function
/// of the project that a package called, the adapters of the drawing packages
/// may be why: the document is compiled again without them, and that result
/// stands.
pub fn compile(world: &dyn World) -> Warned<SourceResult<CndDocument>> {
    compile_as::<false>(world)
}

/// [`compile`], for a process that compiles nothing after: what the layout
/// memoized is let go as soon as it serves no more, and its memory goes to
/// the conversion and to the exports.
///
/// It clears comemo's cache, which the whole process shares.
pub fn compile_last(world: &dyn World) -> Warned<SourceResult<CndDocument>> {
    compile_as::<true>(world)
}

fn compile_as<const LAST: bool>(world: &dyn World) -> Warned<SourceResult<CndDocument>> {
    let compiled = compile_once::<LAST>(world);
    let in_project = |id: Option<FileId>| {
        id.is_some_and(|id| matches!(id.root(), VirtualRoot::Project))
    };
    let own = |error: &SourceDiagnostic| {
        in_project(error.span.id())
            && error.trace.iter().all(|point| in_project(point.span.id()))
    };
    if world.library().features.is_enabled(Feature::CndAdapters)
        && let Err(errors) = &compiled.output
        && !errors.iter().all(own)
    {
        return compile_once::<LAST>(&Unadapted::new(world));
    }
    compiled
}

/// A world whose library runs no adapter.
struct Unadapted<'a> {
    world: &'a dyn World,
    library: LazyHash<Library>,
}

impl<'a> Unadapted<'a> {
    fn new(world: &'a dyn World) -> Self {
        let mut library = Library::clone(world.library());
        library.features = library.features.without(Feature::CndAdapters);
        Self { world, library: LazyHash::new(library) }
    }
}

impl World for Unadapted<'_> {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.world.book()
    }

    fn main(&self) -> FileId {
        self.world.main()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.world.source(id)
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.world.file(id)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.world.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.world.today(offset)
    }
}

fn compile_once<const LAST: bool>(
    world: &dyn World,
) -> Warned<SourceResult<CndDocument>> {
    let Warned { output, warnings } = typst::compile::<Laid<LAST>>(world);
    let laid = match output {
        Ok(laid) => laid,
        Err(errors) => return Warned { output: Err(errors), warnings },
    };
    if LAST {
        comemo::evict(0);
    }

    // One sink for both, so that a warning the conversion repeats is kept
    // once, as within a compilation.
    let mut sink = Sink::new();
    for warning in warnings {
        sink.warn(warning);
    }
    let output = convert_laid(world, laid, &mut sink).map_err(deduplicate);
    let delayed = sink.delayed();
    let output = match output {
        Ok(_) if !delayed.is_empty() => Err(deduplicate(delayed)),
        output => output,
    };
    Warned { output, warnings: sink.warnings() }
}

/// The paged layout a CND is read from, and the content it was laid out
/// from: the output of each layout iteration of [`compile`], or of
/// [`compile_last`].
struct Laid<const LAST: bool> {
    paged: PagedDocument,
    content: Content,
}

impl<const LAST: bool> Output for Laid<LAST> {
    fn target() -> Target {
        Target::Paged
    }

    fn create(
        engine: &mut Engine,
        content: &Content,
        styles: StyleChain,
    ) -> SourceResult<Self> {
        let paged = layout_document(engine, content, styles)?;
        if LAST {
            // What this iteration did not use was laid out by one before the
            // last: the next would not either.
            comemo::evict(1);
        }
        Ok(Self { paged, content: content.clone() })
    }

    fn introspector(&self) -> &dyn Introspector {
        self.paged.introspector().as_ref()
    }
}

/// Read the CND of a converged layout, with an engine set up as
/// [`typst::compile`] sets up the one of its last iteration, the layout's
/// own introspector standing in for the previous one.
///
/// Keep in sync with `compile_impl` in `crates/typst/src/lib.rs`: the
/// styles, the tracers and the route it gives its engine.
fn convert_laid<const LAST: bool>(
    world: &dyn World,
    laid: Laid<LAST>,
    sink: &mut Sink,
) -> SourceResult<CndDocument> {
    let library = world.library();
    let base = StyleChain::new(&library.styles);
    let target = TargetElem::target.set(Target::Paged).wrap();
    let styles = base.chain(&target);
    let introspector = laid.paged.introspector().clone();
    let traced = Traced::default();
    let mut engine = Engine {
        library,
        world: world.track(),
        introspector: Protected::new(
            (introspector.as_ref() as &dyn Introspector).track(),
        ),
        traced: traced.track(),
        sink: sink.track_mut(),
        route: Route::default(),
    };
    convert_paged(&mut engine, laid.paged, &laid.content, styles)
}

/// Deduplicate diagnostics, as [`typst::compile`] does (a copy of its
/// private `deduplicate`, in `crates/typst/src/lib.rs`; keep in sync).
fn deduplicate(mut diags: EcoVec<SourceDiagnostic>) -> EcoVec<SourceDiagnostic> {
    let mut unique = FxHashSet::default();
    diags
        .retain(|diag| unique.insert(typst_utils::hash128(&(&diag.span, &diag.message))));
    diags
}

/// Read the CND of the laid-out `paged`.
#[typst_macros::time(name = "cnd conversion")]
fn convert_paged(
    engine: &mut Engine,
    paged: PagedDocument,
    content: &Content,
    styles: StyleChain,
) -> SourceResult<CndDocument> {
    let introspector = paged.introspector().clone();
    let info = paged.info().clone();
    let options = paged.options().clone();

    // Containment is read off the laid-out frames: `Introspector::query`
    // returns a flat list, but the emit pipeline must know which located
    // elements sit inside a paragraph or inside page furniture.
    // Spans are resolved through an index of each file, built once.
    let _spans = spans::install();
    let mut ancestry = Ancestry::from_document(&paged, engine);
    page_content::admit(engine, &mut ancestry, &paged);
    // The extraction reads the quotation marks as the page shows them.
    let _shown_quotes = shown_quotes::install(ancestry.take_shown_quotes());
    let _formula_contexts =
        formula_contexts::install(engine, introspector.as_ref(), styles);
    let lang = doc_lang(&info, content, styles, &ancestry);

    let mut ctx = realize_and_convert(
        engine,
        introspector.as_ref(),
        content,
        styles,
        lang.clone(),
        &ancestry,
    )?;
    ctx.artifact_locations = ancestry.artifact_locations().clone();
    refs::rebuild_label_index(&mut ctx, introspector.as_ref());
    // Bibliography pool must precede cross-reference resolution so a
    // `@key` citation (a RefElem) is kept out of the `refs` index.
    pools::build_bibliography_pool(engine, introspector.as_ref(), &mut ctx)?;
    refs::name_anchors(&mut ctx, introspector.as_ref(), &ancestry);
    convert::apply_metadata(&mut ctx);

    refs::disambiguate_node_labels(&mut ctx);
    refs::resolve_refs(&mut ctx, introspector.as_ref());

    // `links` (ADR 0024, cnd-sdk): a label/location `LinkElem` folds
    // into the same `refs` edges above; needs `ctx.label_to_id`/
    // `ctx.location_to_id`, already built by `rebuild_label_index`.
    refs::resolve_links(&mut ctx, introspector.as_ref());

    // Out-of-tree typed edges (proposal 0004): footnote + citation
    // markers were captured per node during conversion (as introspection
    // tags, since the realized flow keeps only rendered markers); resolve
    // them to FootnoteRef/CiteRef edges against the pools.
    pools::resolve_footnotes(engine, introspector.as_ref(), &ancestry, &mut ctx)?;
    pools::resolve_cite_edges(&mut ctx, &ancestry);

    let mut footnotes = ctx.footnotes;
    let bibliography = ctx.bibliography;
    let drawings = ctx.drawings;
    let header = ctx.header;
    let mut nodes = ctx.roots;
    let mut assigner = LocationAssigner::new(
        introspector.clone(),
        ctx.records,
        ancestry.into_drawn_pages(),
    );
    assigner.assign_all(&mut nodes, &mut footnotes);

    Ok(CndDocument {
        info,
        lang,
        nodes,
        bibliography,
        footnotes,
        introspector,
        options,
        paged,
        drawings,
        header,
    })
}

fn realize_and_convert(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    _content: &Content,
    styles: StyleChain,
    doc_lang: EcoString,
    ancestry: &Ancestry,
) -> SourceResult<ConvertContext> {
    let mut ctx = ConvertContext::default();
    crate::emit::convert::convert_from_introspector(
        engine,
        introspector,
        styles,
        doc_lang,
        ancestry,
        &mut ctx,
    )?;
    Ok(ctx)
}

/// The document's language, which every text inherits (spec §4.1): the
/// locale the author set for the whole document (see [`author_locale`]),
/// else the language most of its glyphs are set in (see
/// `Ancestry::majority_lang`), else the text locale at the document's root,
/// Typst's default (`en`).
fn doc_lang(
    info: &DocumentInfo,
    content: &Content,
    styles: StyleChain,
    ancestry: &Ancestry,
) -> EcoString {
    author_locale(info, content, styles, ancestry)
        .map(|locale| locale.rfc_3066())
        .or_else(|| ancestry.majority_lang())
        .unwrap_or_else(|| Locale::get_in(styles).rfc_3066())
}

/// The locale the author set for the whole document, before any content.
///
/// Typst's `DocumentInfo::locale` is the first text language set at the
/// top level, but that may as well be an inline `text(lang:)` on a single
/// foreign word in the middle of the document. It is the author's when the
/// set rules at the top of the document set it (see [`leading_locale`]), or
/// when the document's first text is mostly set in it: a template applied
/// with `show:` sets it before the content it lays out, inside a function
/// the walk of the authored content cannot look into. A document opening on
/// a foreign phrase inside an otherwise English paragraph is not in that
/// phrase's language.
fn author_locale(
    info: &DocumentInfo,
    content: &Content,
    styles: StyleChain,
    ancestry: &Ancestry,
) -> Option<Locale> {
    leading_locale(content, styles).or_else(|| match info.locale {
        Smart::Custom(locale)
            if ancestry.first_text_lang().as_deref() == Some(&*locale.rfc_3066()) =>
        {
            Some(locale)
        }
        _ => None,
    })
}

/// The text language the outer styles set, or that set rules set before
/// any content.
///
/// A set rule styles everything after it in its scope, so at the top of a
/// document it is a styled element that is the only visible part of its
/// sequence; an inline `text(lang:)` styles its body alone, which has
/// siblings. The walk descends through such sole children, gathering their
/// styles, and stops at the first content: the text language set by then,
/// if any, is the author's. A show rule is not applied here: what a
/// template sets is not found.
fn leading_locale(content: &Content, styles: StyleChain) -> Option<Locale> {
    if let Some(styled) = content.to_packed::<StyledElem>() {
        return leading_locale(&styled.child, styles.chain(&styled.styles));
    }
    if let Some(sequence) = content.to_packed::<SequenceElem>() {
        let mut visible = sequence.children.iter().filter(|child| !is_invisible(child));
        if let (Some(only), None) = (visible.next(), visible.next()) {
            return leading_locale(only, styles);
        }
    }
    styles.has(TextElem::lang).then(|| Locale::get_in(styles))
}

/// Whether `content` lays out nothing that reads as document content:
/// white space between set rules, or an element that only records
/// something (metadata, a counter or state update).
fn is_invisible(content: &Content) -> bool {
    content.is::<SpaceElem>()
        || content.is::<ParbreakElem>()
        || content.is::<MetadataElem>()
        || content.is::<CounterUpdateElem>()
        || content.is::<StateUpdateElem>()
}

/// Lay `content` out and read its CND, under an engine of the caller's.
///
/// For a caller driving its own compilation: [`compile`] runs the layout
/// until its introspections stabilize, and reads the CND once.
pub fn cnd_document(
    engine: &mut Engine,
    content: &Content,
    styles: StyleChain,
) -> SourceResult<CndDocument> {
    let paged = layout_document(engine, content, styles)?;
    convert_paged(engine, paged, content, styles)
}

/// Build a CND from a compiled document.
pub fn cnd_from_document(
    document: &CndDocument,
    source: SourceInfo,
    built_at: String,
) -> Cnd {
    Cnd {
        id: None,
        cnd_version: CND_VERSION.into(),
        built_at,
        source: Some(source),
        doc: doc_metadata_from_info(
            document.info(),
            document.lang(),
            doc_markers(document.introspector().as_ref()),
        ),
        nodes: document.nodes().to_vec(),
        bibliography: document.bibliography().to_vec(),
        footnotes: document.footnotes().to_vec(),
    }
}

/// The label of the marker `cnd.document` writes.
const DOCUMENT_MARKER: &str = "cnd-document";

/// The `DocMetadata` fields an `extra` key may not repeat (spec §3).
const RESERVED_KEYS: [&str; 9] = [
    "title",
    "authors",
    "date",
    "keywords",
    "description",
    "lang",
    "status",
    "version",
    "extra",
];

/// What the author declared with `cnd.document`: `status`, `version` and
/// `extra`, read off the `<cnd-document>` markers in document order.
///
/// A later marker overrides an earlier one key by key. A non-string
/// `extra` value is dropped, and so is a key naming a `DocMetadata` field
/// (spec §3: the field, not `extra`, holds it).
pub fn doc_markers(
    introspector: &dyn Introspector,
) -> (Option<String>, Option<String>, BTreeMap<String, String>) {
    let mut status = None;
    let mut version = None;
    let mut extra = BTreeMap::new();
    let Some(label) = Label::new(PicoStr::intern(DOCUMENT_MARKER)) else {
        return (status, version, extra);
    };
    for elem in introspector.query(&Selector::Label(label)) {
        let Ok(Value::Dict(marker)) = elem.get_by_name("value") else { continue };
        if let Some(Value::Str(value)) = marker.get("status").ok().cloned() {
            status = Some(value.to_string());
        }
        if let Some(Value::Str(value)) = marker.get("version").ok().cloned() {
            version = Some(value.to_string());
        }
        if let Some(Value::Dict(pairs)) = marker.get("extra").ok().cloned() {
            for (key, value) in &pairs {
                if let Value::Str(value) = value
                    && !RESERVED_KEYS.contains(&key.as_str())
                {
                    extra.insert(key.to_string(), value.to_string());
                }
            }
        }
    }
    (status, version, extra)
}

fn doc_metadata_from_info(
    info: &DocumentInfo,
    lang: &str,
    (status, version, extra): (Option<String>, Option<String>, BTreeMap<String, String>),
) -> DocMetadata {
    DocMetadata {
        title: info
            .title
            .clone()
            .unwrap_or_else(|| EcoString::from("Untitled"))
            .into(),
        authors: info.author.iter().map(|a| a.clone().into()).collect(),
        date: doc_date_from_info(info),
        keywords: info.keywords.iter().map(|k| k.clone().into()).collect(),
        description: info.description.clone().map(Into::into),
        lang: Some(lang.into()),
        status,
        version,
        extra,
    }
}

fn doc_date_from_info(info: &DocumentInfo) -> Option<DocDate> {
    match info.date {
        Smart::Custom(Some(dt)) => Some(datetime_to_doc_date(dt)),
        Smart::Auto | Smart::Custom(None) => None,
    }
}

fn datetime_to_doc_date(dt: Datetime) -> DocDate {
    DocDate {
        year: dt.year().unwrap_or(1970),
        month: dt.month().map(i32::from),
        day: dt.day().map(i32::from),
    }
}

/// Serialize a CND to pretty JSON.
pub fn cnd_to_json(cnd: &Cnd) -> SourceResult<String> {
    serde_json::to_string_pretty(cnd).map_err(|err| {
        eco_vec![error!(Span::detached(), "failed to serialize CND: {err}")]
    })
}
