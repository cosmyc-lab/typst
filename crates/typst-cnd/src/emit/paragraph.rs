use ecow::EcoString;
use typst_library::engine::Engine;
use typst_library::foundations::Packed;
use typst_library::introspection::Introspector;
use typst_library::model::ParElem;

use crate::emit::convert::{self, NodeRecord};
use crate::emit::extract::{extract_rich, source_text};
use crate::emit::realized::Realized;
use crate::location::placeholder_location;
use crate::model::{ParagraphNode, RichText};

/// Convert a realized paragraph into a CND paragraph node, every inline box
/// it covers spliced in (see `Realized::paragraph_body`). `lang` is its language when
/// it differs from the document's.
pub fn convert(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    par: &Packed<ParElem>,
    realized: &Realized,
    lang: Option<EcoString>,
) -> typst_library::diag::SourceResult<(ParagraphNode, NodeRecord)> {
    let body = par
        .location()
        .and_then(|location| realized.paragraph_body(location))
        .unwrap_or(&par.body)
        .clone();
    // Read when the paragraph was kept as a node, in the same scope.
    let extracted = par
        .location()
        .and_then(|location| realized.take_extracted(location))
        .unwrap_or_else(|| extract_rich(&body, &|span| source_text(engine, span)));
    let id = uuid::Uuid::new_v4();
    let location = placeholder_location();
    let packed = par.clone().pack();
    let mut record = convert::make_record(engine, introspector, &packed)?;
    // A citation or footnote written in a term is the term's: the
    // description paragraph the term is realized in leaves it out.
    record.add_text(convert::extracted_record(&body, &extracted));

    let mut text = RichText::plain(extracted.value);
    text.lang = lang.map(Into::into);
    text.marks = extracted.marks;
    let node = ParagraphNode::new(id, text, location);

    Ok((node, record))
}
