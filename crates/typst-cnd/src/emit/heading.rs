use typst_library::engine::Engine;
use typst_library::foundations::{Content, NativeElement, Packed, StyleChain};
use typst_library::introspection::{Counter, Introspector};
use typst_library::layout::{Em, HElem};
use typst_library::model::HeadingElem;

use crate::emit::convert::{self, NodeRecord, TextRecord};
use crate::emit::realized::Realized;
use crate::location::placeholder_location;
use crate::model::{HeadingNode, RichText, TextSlot};

/// Convert a realized heading element into a CND heading node.
///
/// Its text is read from the paragraphs laid out in it, as the page shows
/// them, its numbering left out (see `Realized::owned`). A heading whose
/// show rule lays out nothing (`show heading: none`) has an empty text.
///
/// Its `heading_path` holds its own segment only: the path of the section
/// it sits in is prepended where it is placed (`convert::assemble`).
pub fn convert(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    heading: &Packed<HeadingElem>,
    realized: &Realized,
    styles: StyleChain,
) -> typst_library::diag::SourceResult<(HeadingNode, NodeRecord)> {
    let level = heading.resolve_level(styles).get() as i32;
    // Typst yields an empty string for an unnumbered heading; the format has
    // no such third state — `numbering` is a resolved value or absent.
    let numbering: ecow::EcoString = heading.numbers.clone().unwrap_or_default();
    let prefix = numbering_prefix(engine, heading, styles);
    let (text, edges) = heading
        .location()
        .and_then(|loc| {
            realized.owned(engine, loc, prefix.as_ref(), Some(heading.body.clone()))
        })
        .unwrap_or_else(|| (RichText::plain(""), TextRecord::new(TextSlot::Text)));
    let title = path_text(&text.value, &edges);
    let segment = match (numbering.is_empty(), title.is_empty()) {
        (true, _) => title,
        (false, true) => numbering.to_string(),
        (false, false) => format!("{numbering} {title}"),
    };

    let heading_path = vec![segment];

    let id = uuid::Uuid::new_v4();
    let location = placeholder_location();
    let packed = heading.clone().pack();
    // The heading's own record; its text's edges are those read from its
    // realized paragraphs.
    let (mut record, _) = convert::make_record(engine, introspector, &packed, &[])?;
    record.add_text(edges);

    let node = HeadingNode::new(
        id,
        level,
        convert::numbering(Some(numbering), None::<String>),
        text,
        heading_path,
        location,
    );
    Ok((node, record))
}

/// The heading's text as its `heading_path` segment holds it: the footnote
/// markers it renders left out, by their spans. A path is metadata, read
/// as a title; the text itself keeps the markers and their edges, as a
/// paragraph does.
fn path_text(value: &str, edges: &TextRecord) -> String {
    let markers: Vec<(i64, i64)> =
        edges.footnote_locs.iter().filter_map(|(_, span)| *span).collect();
    value
        .chars()
        .enumerate()
        .filter(|(index, _)| {
            let index = *index as i64;
            !markers.iter().any(|(start, end)| *start <= index && index < *end)
        })
        .map(|(_, c)| c)
        .collect::<String>()
        .trim()
        .to_string()
}

/// What Typst's heading rule lays out before a numbered heading's body: the
/// numbering, then the weak spacing that separates it from the body (the
/// rule's `SPACING_TO_NUMBERING`). `None` for an unnumbered heading.
fn numbering_prefix(
    engine: &mut Engine,
    heading: &Packed<HeadingElem>,
    styles: StyleChain,
) -> Option<Content> {
    let numbering = heading.numbering.get_ref(styles).as_ref()?;
    let location = heading.location()?;
    let numbers = Counter::of(HeadingElem::ELEM)
        .display_at(engine, location, styles, numbering, heading.span())
        .ok()?;
    Some(numbers + HElem::new(Em::new(0.3).into()).with_weak(true).pack())
}
