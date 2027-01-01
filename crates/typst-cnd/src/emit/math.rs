use ecow::EcoString;
use typst_library::engine::Engine;
use typst_library::foundations::{Packed, StyleChain, Synthesize};
use typst_library::introspection::Introspector;
use typst_library::math::EquationElem;
use typst_library::model::Refable;
use typst_syntax::Span;

use crate::emit::convert::{self, NodeRecord};
use crate::emit::extract::extract_text;
use crate::emit::formula_contexts;
use crate::emit::latex::math_latex;
use crate::emit::linear::math_linear;
use crate::location::placeholder_location;
use crate::model::{MathNode, RawSource};

pub fn convert(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    equation: &Packed<EquationElem>,
    styles: StyleChain,
) -> typst_library::diag::SourceResult<(MathNode, NodeRecord)> {
    let mut equation = equation.clone();
    equation.synthesize(engine, styles)?;

    let (text, latex) = {
        let _scoped = formula_contexts::within(equation.location());
        (math_linear(&equation.body), math_latex(&equation.body))
    };
    let numbering: Option<EcoString> = equation.numbering().and_then(|numbering| {
        let location = equation.location()?;
        equation
            .counter()
            .display_at(engine, location, styles, numbering, equation.span())
            .ok()
            .map(|display| {
                extract_text(&convert::resolved(engine, display, location, styles))
            })
    });

    let id = uuid::Uuid::new_v4();
    let location = placeholder_location();
    let packed = equation.clone().pack();
    // An equation carries no edges (spec §4: only texts hold them).
    let record = convert::make_record(engine, introspector, &packed)?;

    let mut node = MathNode::new(id, text, location);
    node.numbering = convert::numbering(numbering, None::<String>);
    let source = convert::source_text(engine, source_span(&equation));
    node.raw = RawSource::formula(source, latex);

    Ok((node, record))
}

/// Where the formula of an equation is written. One built in code around it
/// (`#math.equation(block: true, alt: "…", $ x^2 $)`) has that formula's
/// source, as inline math.
pub fn source_span(equation: &Packed<EquationElem>) -> Span {
    if equation.body.is::<EquationElem>() {
        equation.body.span()
    } else {
        equation.span()
    }
}
