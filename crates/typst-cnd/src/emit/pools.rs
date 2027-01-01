//! Out-of-tree pool collection and typed-edge resolution (proposal 0004).
//!
//! Footnotes and bibliography entries are referenced *from* the reading
//! flow but sit outside it, so they are top-level pool entries reached
//! through the `cites`/`footnotes` link families rather than nodes. This
//! module builds the footnote pool and resolves each node's footnote
//! markers (captured as introspection tag locations during conversion) to
//! `FootnoteRef` edges pointing at the pool.
//!
//! Text spans (ADR 0013): `FootnoteRef`/`CiteRef` carry the marker's
//! `[start, end)` codepoint offsets in the node's rendered text, computed
//! during extraction (see `extract::extract_rich`). Spans are
//! populated for flat-text nodes (paragraph/heading); on other node
//! types, and for a suppressed `form: "none"` citation, `text_span` is
//! `None` (the schema allows null spans).

use rustc_hash::FxHashMap;
use typst_library::engine::Engine;
use typst_library::foundations::{Content, NativeElement, StyleChain};
use typst_library::introspection::{Counter, Introspector, Location};
use typst_library::model::{
    BibliographyElem, FootnoteElem, FootnoteEntry, RenderedEntry, Works,
};
use typst_library::text::TextElem;
use uuid::Uuid;

use crate::emit::ancestry::Ancestry;
use crate::emit::convert::{ConvertContext, Synthetic};
use crate::emit::extract::{LinkDest, extract_text, rendered_text};
use crate::model::{
    BibEntry, CiteRef, Footnote, FootnoteRef, LinkRef, RichText, TextSlot,
};

/// Build the footnote pool into `ctx.footnotes`, the declaration-marker →
/// pool-id map into `ctx.footnote_loc_to_id`, and the printed-entry →
/// pool-id map into `ctx.footnote_entry_to_pool`.
///
/// Only declaration footnotes become pool entries. Pool order is the
/// introspector's document order; each entry's `label` is the rendered
/// footnote ordinal, made unique later (see
/// [`disambiguate_footnote_labels`]). Its `children` are the blocks laid out in its printed
/// entry, which `convert::assemble` routes there, on the page where the
/// entry is printed. Until then, and for good if no entry was printed for
/// it, it holds one paragraph built from the note's body, on the page of
/// its marker: text is never lost.
///
/// A footnote declared inside a PDF artifact is decorative (cnd-sdk spec §2):
/// it gets no pool entry, so its printed entry has no owner and its content
/// is dropped.
pub fn build_footnote_pool(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    styles: StyleChain,
    ancestry: &Ancestry,
    ctx: &mut ConvertContext,
) -> typst_library::diag::SourceResult<()> {
    let counter = Counter::of(FootnoteElem::ELEM);
    let entries: FxHashMap<Location, Location> = introspector
        .query(&FootnoteEntry::ELEM.select())
        .iter()
        .filter_map(|elem| {
            let entry = elem.to_packed::<FootnoteEntry>()?;
            Some((entry.note.location()?, elem.location()?))
        })
        .collect();
    // A show rule that draws the note's mark again in its entry can make Typst
    // lose track of the note (and number it 0): the pages still hold it.
    let drawn = ancestry.drawn_notes().iter().cloned();
    let notes = introspector.query(&FootnoteElem::ELEM.select());
    for elem in notes.into_iter().chain(drawn) {
        let Some(footnote) = elem.to_packed::<FootnoteElem>() else { continue };
        if footnote.is_ref() {
            continue;
        }
        let Some(own_loc) = footnote.location() else {
            continue;
        };
        if ancestry.is_artifact(own_loc) {
            continue;
        }
        let id = *ctx.footnote_loc_to_id.entry(own_loc).or_insert_with(Uuid::new_v4);
        if ctx.footnotes.iter().any(|f| f.id == id) {
            continue;
        }
        // The note's quotes are read in the entry that prints it.
        let scopes: Vec<Location> = entries.get(&own_loc).copied().into_iter().collect();
        let _scoped = crate::emit::shown_quotes::within(&scopes);
        let text = footnote.body_content().map(extract_text).unwrap_or_default();
        let numbering = footnote.numbering.get_ref(styles);
        let label = counter
            .display_at(engine, own_loc, styles, numbering, footnote.span())
            .ok()
            .map(|num| {
                let num = super::convert::resolved(engine, num, own_loc, styles);
                extract_text(&num).into()
            })
            .unwrap_or_default();
        // An empty paragraph is never a node.
        let mut synthetic = Synthetic::new(Some(own_loc));
        let children = if text.trim().is_empty() {
            Vec::new()
        } else {
            vec![synthetic.paragraph(RichText::plain(text))]
        };
        ctx.records.extend(synthetic.records);
        ctx.footnotes.push(Footnote { id, label, children });
    }

    // Each printed entry names the footnote it prints.
    for elem in introspector.query(&FootnoteEntry::ELEM.select()) {
        let Some(entry) = elem.to_packed::<FootnoteEntry>() else { continue };
        let Some(entry_loc) = elem.location() else { continue };
        let Some(note_loc) = entry.note.location() else { continue };
        if let Some(id) = ctx.footnote_loc_to_id.get(&note_loc).copied() {
            ctx.footnote_entry_to_pool.insert(entry_loc, id);
        }
    }
    Ok(())
}

/// Map every footnote marker to its pool entry, then attach a `FootnoteRef`
/// to every text that carries one (the pool exists already, see
/// [`build_footnote_pool`]).
///
/// A `#footnote(<label>)` re-reference reuses the original's pool id, so
/// several markers point at one entry. A footnote declared inside a PDF
/// artifact has no pool entry, so neither its own marker nor a kept
/// re-reference to it resolves to an edge. A re-reference written inside an
/// artifact resolves to nothing either, even to a kept footnote.
pub fn resolve_footnotes(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    ancestry: &Ancestry,
    ctx: &mut ConvertContext,
) -> typst_library::diag::SourceResult<()> {
    let footnotes: Vec<_> = introspector
        .query(&FootnoteElem::ELEM.select())
        .into_iter()
        .filter_map(|elem| elem.to_packed::<FootnoteElem>().cloned())
        .collect();

    // Every marker (declaration or re-reference) maps its own location to a
    // pool id. A node records the marker location it holds (a tag), so both
    // marker kinds resolve to the same entry.
    for footnote in &footnotes {
        let Some(own_loc) = footnote.location() else {
            continue;
        };
        if ancestry.is_artifact(own_loc) {
            continue;
        }
        let Ok(decl_loc) = footnote.declaration_location(engine) else {
            continue;
        };
        if let Some(id) = ctx.footnote_loc_to_id.get(&decl_loc).copied() {
            ctx.footnote_loc_to_id.insert(own_loc, id);
        }
    }

    disambiguate_footnote_labels(ctx);
    resolve_footnote_edges(ctx);
    Ok(())
}

/// The separator between a footnote's shown label and the occurrence
/// number that makes it unique (see [`disambiguate_footnote_labels`]).
/// Label markup (`<...>`) cannot write it, so a suffixed label is unlikely
/// to be a node's; a clash is skipped anyway.
const LABEL_SUFFIX: char = '~';

/// Make every footnote label unique across the CND (cnd-sdk spec §2).
///
/// A footnote's label is the number the built document shows for it, and
/// that number repeats when the author restarts the footnote counter. In
/// pool (document) order, the first footnote showing a number keeps it as
/// is; each later one showing the same number takes it with `~n` appended,
/// `n` counting the notes that show it from 2 on: three notes all showing
/// `1` are labelled `1`, `1~2` and `1~3`. A label some node or bibliography
/// entry already carries counts as shown before, and a candidate already
/// taken moves on to the next `n`. Edges find their entry by its id (see
/// [`resolve_footnote_edges`]), so each marker keeps naming its own note.
fn disambiguate_footnote_labels(ctx: &mut ConvertContext) {
    let mut taken: rustc_hash::FxHashSet<String> =
        ctx.node_labels().into_values().collect();
    taken.extend(ctx.bibliography.iter().map(|entry| entry.label.clone()));
    let mut shown: rustc_hash::FxHashMap<String, usize> =
        rustc_hash::FxHashMap::default();
    for note in &mut ctx.footnotes {
        let count = shown.entry(note.label.clone()).or_insert(0);
        *count += 1;
        if *count == 1 && taken.insert(note.label.clone()) {
            continue;
        }
        note.label = numbered_label(&note.label, count, &mut taken);
    }
}

/// `label` with `~n` appended, `n` counting the times it is shown from 2 on,
/// or the next number no label has yet.
pub(crate) fn numbered_label(
    label: &str,
    count: &mut usize,
    taken: &mut rustc_hash::FxHashSet<String>,
) -> String {
    let mut n = (*count).max(2);
    loop {
        let candidate = format!("{label}{LABEL_SUFFIX}{n}");
        if taken.insert(candidate.clone()) {
            *count = n;
            return candidate;
        }
        n += 1;
    }
}

/// Build the bibliography pool into `ctx.bibliography` and the `@key` →
/// pool-id map into `ctx.bib_key_to_id` (proposal 0004).
///
/// Only cited entries appear (matching the displayed bibliography, unless
/// the author set `full: true`). Each entry carries the rendered reference
/// string, a curated typed subset, and the full hayagriva source entry as
/// structured JSON (`raw`). Must run before cross-reference resolution so
/// citation keys can be kept out of the `refs` index.
pub fn build_bibliography_pool(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    ctx: &mut ConvertContext,
) -> typst_library::diag::SourceResult<()> {
    let bib_elems: Vec<_> = introspector
        .query(&BibliographyElem::ELEM.select())
        .into_iter()
        .filter_map(|elem| elem.to_packed::<BibliographyElem>().cloned())
        .collect();

    for bib_elem in &bib_elems {
        let Some(loc) = bib_elem.location() else {
            continue;
        };
        let span = bib_elem.span();
        let works = Works::generate(engine, span)?;
        // On an intermediate (not-yet-converged) introspection pass the
        // bibliography may not be stably locatable; skip and let a later
        // pass fill the pool. A genuinely broken bibliography would already
        // have errored during layout, before this runs.
        let Ok(rendered) = works.bibliography(loc, span) else {
            continue;
        };
        let database = &bib_elem.sources.derived;

        for entry in &rendered.entries {
            // Recover the source key and hayagriva entry (rendered order may
            // differ from source order — match by the key we retained).
            let key_str = entry.key.as_str();
            let Some((label, source)) =
                database.iter().find(|(label, _)| label.resolve().as_str() == key_str)
            else {
                continue;
            };
            // First bibliography wins if a key appears in several.
            if ctx.bib_key_to_id.contains_key(&label) {
                continue;
            }

            let id = Uuid::new_v4();
            let raw = serde_json::to_value(source).unwrap_or_default();
            let bib_entry = BibEntry {
                id,
                label: label.resolve().to_string(),
                formatted: Some(formatted(entry)),
                type_: raw.get("type").and_then(|v| v.as_str()).map(str::to_string),
                authors: source
                    .authors()
                    .map(|persons| {
                        persons.iter().map(|p| p.name_first(false, true)).collect()
                    })
                    .unwrap_or_default(),
                title: source.title().map(|t| t.value.to_str().to_string()),
                year: source.date_any().map(|d| d.year),
                container: source
                    .parents()
                    .first()
                    .and_then(|parent| parent.title())
                    .map(|t| t.value.to_str().to_string()),
                doi: source.doi().map(str::to_string),
                url: source.url_any().map(|u| u.value.to_string()),
                fields: raw,
            };
            ctx.bib_key_to_id.insert(label, id);
            ctx.bibliography.push(bib_entry);
        }
    }
    Ok(())
}

/// The reference as displayed for a bibliography entry, as rich text: the
/// optional prefix (e.g. the `[1]` label) joined with the entry body by a
/// space. The rendered entry is content the style built, read as built
/// (`extract::rendered_text`): the italics a style puts on a journal title
/// are an `emph` mark.
///
/// Its links to a URL are its `links` (spec §5.1: an edge in `formatted` is
/// owned by the entry). Any other edge would resolve from a text that is no
/// node's, which this producer does not resolve: it is dropped.
fn formatted(entry: &RenderedEntry) -> RichText {
    let content = match &entry.prefix {
        Some(prefix) if !extract_text(prefix).is_empty() => {
            Content::sequence([prefix.clone(), TextElem::packed(" "), entry.body.clone()])
        }
        _ => entry.body.clone(),
    };
    let rendered = rendered_text(&content);
    let mut text = RichText::plain(rendered.value);
    text.marks = rendered.marks;
    for (dest, span) in rendered.links {
        if let LinkDest::Url(href) = dest {
            let text_span = span.filter(|(s, e)| s != e).map(|(s, e)| vec![s, e]);
            text.links.push(LinkRef { href: href.into(), text_span });
        }
    }
    text
}

/// `(source node, source text, footnote pool entry, the marker's text span)`.
type FootnoteEdge = (Uuid, TextSlot, Uuid, Option<(i64, i64)>);

/// Resolve every node's citation markers to `CiteRef` edges pointing at the
/// bibliography pool. A key with no pool entry is dropped silently. The
/// marker's text span is carried through, except for a suppressed
/// (`form: "none"`) citation, which renders no text and so has no span
/// (ADR 0013 / proposal 0004).
///
/// A citation written inside a PDF artifact is decorative (cnd-sdk spec §2)
/// and yields no edge.
pub fn resolve_cite_edges(ctx: &mut ConvertContext, ancestry: &Ancestry) {
    let mut edges: Vec<(Uuid, TextSlot, CiteRef)> = Vec::new();
    for (node_id, record) in ctx.records_sorted() {
        for text in &record.texts {
            for marker in &text.cite_markers {
                if marker.loc.is_some_and(|loc| ancestry.is_artifact(loc)) {
                    continue;
                }
                // The edge names its target by label now, but the lookup
                // still gates it: a `@key` with no bibliography entry must
                // not produce an unresolvable `cites` edge.
                if ctx.bib_key_to_id.contains_key(&marker.key) {
                    let suppressed = marker.form.as_deref() == Some("none");
                    let text_span = if suppressed {
                        None
                    } else {
                        marker.span.map(|(s, e)| vec![s, e])
                    };
                    edges.push((
                        node_id,
                        text.slot,
                        CiteRef {
                            label: marker.key.resolve().to_string(),
                            text_span,
                            form: marker.form.clone(),
                            supplement: marker.supplement.clone(),
                        },
                    ));
                }
            }
        }
    }

    ctx.edit_texts(edges, |text, cite| {
        let cites = &mut text.cites;
        // Keep meaningful variants (same work, different supplement/form/
        // position) but drop exact duplicates.
        if !cites.contains(&cite) {
            cites.push(cite);
        }
    });
}

/// Attach a `FootnoteRef` to each text for every footnote marker captured
/// in its record, carrying the marker's text span. A miss (location not a
/// footnote) is dropped. Dedup is by the full edge (id + span), so two
/// markers of the same note in one node become two positioned entries.
fn resolve_footnote_edges(ctx: &mut ConvertContext) {
    let labels: rustc_hash::FxHashMap<Uuid, String> =
        ctx.footnotes.iter().map(|f| (f.id, f.label.clone())).collect();

    let mut edges: Vec<FootnoteEdge> = Vec::new();
    for (node_id, record) in ctx.records_sorted() {
        for text in &record.texts {
            for (marker_loc, span) in &text.footnote_locs {
                if let Some(pool_id) = ctx.footnote_loc_to_id.get(marker_loc).copied() {
                    edges.push((node_id, text.slot, pool_id, *span));
                }
            }
        }
    }

    // A footnote pool entry always carries a label (its rendered ordinal),
    // so this lookup cannot fail; skipping rather than unwrapping keeps an
    // unresolvable edge from ever being emitted.
    let references: Vec<(Uuid, TextSlot, FootnoteRef)> = edges
        .into_iter()
        .filter_map(|(node_id, slot, pool_id, span)| {
            let label = labels.get(&pool_id).cloned()?;
            let text_span = span.map(|(s, e)| vec![s, e]);
            Some((node_id, slot, FootnoteRef { label, text_span }))
        })
        .collect();
    ctx.edit_texts(references, |text, reference| {
        let footnotes = &mut text.footnotes;
        if !footnotes.contains(&reference) {
            footnotes.push(reference);
        }
    });
}
