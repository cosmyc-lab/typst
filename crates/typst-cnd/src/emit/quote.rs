use ecow::EcoString;
use typst_library::engine::Engine;
use typst_library::foundations::{Content, NativeElement, Packed, StyleChain};
use typst_library::introspection::Introspector;
use typst_library::model::{Attribution, CitationForm, CiteElem, QuoteElem};
use typst_library::text::{SpaceElem, TextElem};

use crate::emit::convert::{self, Records, Synthetic};
use crate::emit::extract::extract_text;
use crate::emit::realized::Realized;
use crate::location::placeholder_location;
use crate::model::{QuoteNode, RichText, TextSlot};

/// Convert a block quote into a `QuoteNode`.
///
/// Its children are the blocks laid out in its body, which `assemble`
/// routes into it. Until then it holds one paragraph built from the body's
/// text, which stays only when nothing is routed: a show rule that boxes
/// the body (`show quote: it => box(it.body)`) lays it out inside a
/// paragraph of the flow, whose text leaves the quote out, so the quote
/// must carry it itself.
///
/// The attribution is a text of the quote's own, read from the paragraph
/// it is laid out in (see `convert`), as the page shows it, without the dash
/// before it: a label attribution reads as its rendered citation. The edges
/// of the body belong to the body's paragraphs, never to the quote.
///
/// `lang` is the quote's language when it differs from the document's.
pub fn convert(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    quote: &Packed<QuoteElem>,
    realized: &Realized,
    lang: Option<EcoString>,
) -> typst_library::diag::SourceResult<(QuoteNode, Records)> {
    let attribution = quote
        .location()
        .and_then(|location| realized.attribution_par(location))
        .and_then(|par| {
            // A label attribution is realized as a prose citation, spanned
            // at the quote (`Attribution::realize`).
            let authored = match quote.attribution.get_ref(StyleChain::default()) {
                Some(Attribution::Content(content)) => Some(content.clone()),
                Some(Attribution::Label(label)) => Some(
                    CiteElem::new(*label)
                        .with_form(Some(CitationForm::Prose))
                        .pack()
                        .spanned(quote.span()),
                ),
                None => None,
            };
            realized.label(engine, &[par], Some(&attribution_prefix()), authored)
        });

    let id = uuid::Uuid::new_v4();
    let packed = quote.clone().pack();
    // The quote's own record: its location, label and state. The edges of
    // its unrealized content are not the quote's.
    let (mut record, _) = convert::make_record(engine, introspector, &packed, &[])?;

    let mut node = QuoteNode::new(id, placeholder_location());
    if let Some((text, mut edges)) = attribution {
        edges.slot = TextSlot::Attribution;
        record.add_text(edges);
        node.attribution = Some(text);
    }

    // The fallback paragraph: the body's text, with the edges its
    // unrealized content shows. A body with no text (a shape) has none: an
    // empty paragraph is never a node.
    let mut synthetic = Synthetic::new(record.location);
    let text = extract_text(&quote.body);
    if !text.trim().is_empty() {
        let mut body = RichText::plain(text);
        body.lang = lang.map(Into::into);
        node.children
            .push(synthetic.paragraph_with(body, convert::unrealized_edges(&quote.body)));
    }

    Ok((
        node,
        Records {
            own: vec![(id, record)],
            synthetic: synthetic.records,
        },
    ))
}

/// What `Attribution::realize` lays out before the attribution: an em dash
/// and a space.
fn attribution_prefix() -> Content {
    TextElem::packed('—') + SpaceElem::shared().clone()
}
