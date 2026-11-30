use std::collections::BTreeMap;
use std::sync::Arc;

use comemo::Track;
use ecow::{EcoString, EcoVec, eco_vec};
use rustc_hash::FxHashSet;
use typst::World;
use typst_layout::{PagedDocument, PagedIntrospector, layout_document};
use typst_library::diag::{SourceDiagnostic, SourceResult, Warned, error};
use typst_library::engine::{Engine, Route, Sink, Traced};
use typst_library::format::DocumentFormatOptions;
use typst_library::foundations::{
    Content, Datetime, Label, Output, Selector, Smart, StyleChain, Target, TargetElem,
    Value,
};
use typst_library::introspection::Introspector;
use typst_library::model::{Document, DocumentInfo};
use typst_library::text::Locale;
use typst_syntax::Span;
use typst_utils::{PicoStr, Protected};

use crate::emit::ancestry::Ancestry;
use crate::emit::convert::{self, ConvertContext};
use crate::emit::{pools, refs, shown_quotes, spans};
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
pub fn compile(world: &dyn World) -> Warned<SourceResult<CndDocument>> {
    let Warned { output, warnings } = typst::compile::<Laid>(world);
    let laid = match output {
        Ok(laid) => laid,
        Err(errors) => return Warned { output: Err(errors), warnings },
    };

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
/// from: the output of each layout iteration of [`compile`].
struct Laid {
    paged: PagedDocument,
    content: Content,
}

impl Output for Laid {
    fn target() -> Target {
        Target::Paged
    }

    fn create(
        engine: &mut Engine,
        content: &Content,
        styles: StyleChain,
    ) -> SourceResult<Self> {
        let paged = layout_document(engine, content, styles)?;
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
fn convert_laid(
    world: &dyn World,
    laid: Laid,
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
    let lang = doc_lang(&info, styles);
    let options = paged.options().clone();

    // Containment is read off the laid-out frames: `Introspector::query`
    // returns a flat list, but the emit pipeline must know which located
    // elements sit inside a paragraph or inside page furniture.
    // Spans are resolved through an index of each file, built once.
    let _spans = spans::install();
    let mut ancestry = Ancestry::from_document(&paged, engine);
    // The extraction reads the quotation marks as the page shows them.
    let _shown_quotes = shown_quotes::install(ancestry.take_shown_quotes());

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
    convert::apply_metadata(&mut ctx);

    // Bibliography pool must precede cross-reference resolution so a
    // `@key` citation (a RefElem) is kept out of the `refs` index.
    pools::build_bibliography_pool(engine, introspector.as_ref(), &mut ctx)?;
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
    let mut nodes = ctx.roots;
    let mut assigner = LocationAssigner::new(introspector.clone(), ctx.records);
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

/// The document's language: the locale the author set for it (Typst reads
/// it from the text language set before any content), or else the text
/// locale at the document's root, which is Typst's default (`en`) when
/// nothing sets one. Every text inherits it (spec §4.1).
fn doc_lang(info: &DocumentInfo, styles: StyleChain) -> EcoString {
    match info.locale {
        Smart::Custom(locale) => locale.rfc_3066(),
        Smart::Auto => Locale::get_in(styles).rfc_3066(),
    }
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
