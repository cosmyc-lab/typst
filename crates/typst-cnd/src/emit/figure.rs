use ecow::{EcoString, eco_format};
use typst_library::World;
use typst_library::engine::Engine;
use typst_library::foundations::{
    Content, NativeElement, Packed, SequenceElem, Smart, StyleChain, Synthesize,
};
use typst_library::introspection::{Introspector, Location, StateUpdateElem};
use typst_library::loading::DataSource;
use typst_library::model::FigureCaption;
use typst_library::model::{FigureElem, FigureKind};
use typst_library::text::TextElem;
use typst_library::visualize::ImageElem;
use typst_syntax::{
    Span, SyntaxNode, VirtualRoot,
    ast::{self, AstNode},
};
use uuid::Uuid;

use crate::emit::convert::{self, NodeRecord};
use crate::emit::drawing::{Body, Structured};
use crate::emit::realized::Realized;
use crate::location::placeholder_location;
use crate::model::{
    ChartNode, CndNode, FigureNode, GraphNode, ImageNode, NodeBase, RawSource,
};
use crate::rich_text::RichText;

/// Convert a figure into its wrapper node: kind, caption and numbering. Its
/// `children` are left empty: `convert::assemble` fills them with the
/// blocks laid out in its body, each a node of its own (an image, a code
/// block, a table, a layout, paragraphs, a nested figure…).
///
/// A `drawing` (see `Ancestry::is_drawing`) keeps no children: its `raw`
/// holds the source of its body instead, and the edges written anywhere in
/// the figure go to its caption. Any other figure's caption holds the edges
/// written in the caption only: those of its body sit on the body's texts.
#[expect(clippy::too_many_arguments)]
pub fn from_figure(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    content: &Content,
    figure: &Packed<FigureElem>,
    drawing: bool,
    drawing_text: Option<EcoString>,
    realized: &Realized,
    styles: StyleChain,
) -> typst_library::diag::SourceResult<(FigureNode, NodeRecord)> {
    let mut figure = figure.clone();
    figure.synthesize(engine, styles)?;

    // The caption is read from the paragraphs laid out in it, as the page
    // shows them, without the supplement, the number and the separator
    // (cnd-sdk spec §6.7).
    let caption = content.location().and_then(|location| {
        let realized_caption = realized.caption(location)?;
        let prefix = caption_prefix(engine, realized_caption, styles);
        realized.caption_text(
            engine,
            location,
            prefix.as_ref(),
            Some(realized_caption.body.clone()),
        )
    });
    let fig_number = convert::figure_number(engine, &figure, styles);
    let mut record = convert::make_record(engine, introspector, content)?;

    let mut node = FigureNode::new(Uuid::new_v4(), placeholder_location());
    node.numbering =
        convert::numbering(fig_number, convert::figure_counter_label(&figure, styles));
    node.kind = figure_kind(&figure, styles);
    // Typst's `alt` is the text equivalent of the figure's visual, which is
    // what the description is (cnd-sdk spec §6.7). An image's own `alt`
    // stays on the image. A blank `alt` describes nothing.
    let description = figure.alt.get_cloned(styles).filter(|alt| !alt.trim().is_empty());
    node.description = with_reading(description, drawing_text).map(RichText::plain);
    if drawing {
        node.raw = drawing_source(engine, &figure).map(RawSource::typst);
    }

    if let Some((text, mut edges)) = caption {
        // A drawing has no texts in its body: what is written there is the
        // caption's.
        if drawing {
            edges.merge(convert::unrealized_edges(&figure.body));
        }
        edges.slot = crate::model::TextSlot::Caption;
        record.add_text(edges);
        node.caption = Some(text);
    }
    Ok((node, record))
}

/// An `alt` with what is read off the drawing: it often names the drawing
/// ("Architecture") and leaves out what it shows.
fn with_reading(alt: Option<EcoString>, reading: Option<EcoString>) -> Option<EcoString> {
    match (alt, reading) {
        // An image said to be empty is there for the looks.
        (Some(alt), _) if alt.trim().is_empty() => Some(alt),
        (Some(alt), Some(reading)) if !says(&alt, &reading) => {
            let alt = alt.trim();
            let stop = if alt.ends_with(['.', '!', '?', ':', '…']) { "" } else { "." };
            Some(eco_format!("{alt}{stop} {reading}"))
        }
        (alt, reading) => alt.or(reading),
    }
}

/// Whether every word of `reading` is in `alt`, which then says it all.
fn says(alt: &str, reading: &str) -> bool {
    fn words(text: &str) -> impl Iterator<Item = String> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
    }
    let known: rustc_hash::FxHashSet<String> = words(alt).collect();
    words(reading).all(|word| known.contains(&word))
}

/// What an author wrote to draw a figure's body. What a package returns is made
/// inside the package: its call is then read from the figure's own arguments.
fn drawing_source(engine: &Engine, figure: &Packed<FigureElem>) -> Option<String> {
    let is_packaged = |span: Span| {
        span.id()
            .is_some_and(|id| matches!(id.root(), VirtualRoot::Package(_)))
    };
    let body = written_body(&figure.body).map(|body| body.span());
    if let Some(body) = body
        && !is_packaged(body)
    {
        return convert::source_text(engine, body);
    }
    // A package that makes the figure too leaves no trace of its call: no
    // source rather than the package's own.
    if is_packaged(figure.span()) {
        return None;
    }
    let source = engine.world.source(figure.span().id()?).ok()?;
    let call = source.find(figure.span())?;
    let args = call.cast::<ast::FuncCall>()?.args();
    let written = args.items().find_map(|arg| match arg {
        ast::Arg::Pos(expr) => Some(expr),
        _ => None,
    })?;
    // A drawing named above the figure is written there.
    if let ast::Expr::Ident(name) = written
        && let Some(drawn) = bound(source.root(), name.as_str())
    {
        return convert::source_text(engine, drawn);
    }
    convert::source_text(engine, written.span())
}

/// The body of a figure as its author wrote it. A helper of the authoring
/// package (`cnd.graph`) sets the metadata before what it is given and after
/// it: the source of the drawing is that of what stands between, `None` when
/// that is several things, made by one call.
fn written_body(body: &Content) -> Option<&Content> {
    let Some(sequence) = body.to_packed::<SequenceElem>() else { return Some(body) };
    let is_mark = |content: &&Content| content.is::<StateUpdateElem>();
    let [first, .., last] = sequence.children.as_slice() else { return Some(body) };
    if !is_mark(&first) || !is_mark(&last) {
        return Some(body);
    }
    let mut written = sequence.children.iter().filter(|child| !is_mark(child));
    written.next().filter(|_| written.next().is_none())
}

/// Where the last expression is that a file binds to `name` with `let`.
fn bound(node: &SyntaxNode, name: &str) -> Option<Span> {
    if let Some(binding) = node.cast::<ast::LetBinding>()
        && let ast::LetBindingKind::Normal(ast::Pattern::Normal(ast::Expr::Ident(ident))) =
            binding.kind()
        && ident.as_str() == name
    {
        return Some(binding.init()?.span());
    }
    node.children().rev().find_map(|child| bound(child, name))
}

/// Convert a drawing written outside any figure into a figure without a
/// caption or a number, described by what is read off it. `anchor` is the
/// element that stands in for its place in the document.
pub fn from_loose(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    anchor: Location,
    text: Option<EcoString>,
) -> typst_library::diag::SourceResult<(FigureNode, NodeRecord)> {
    let record = NodeRecord {
        location: Some(anchor),
        label: None,
        state_metadata: convert::metadata_at(engine, introspector, anchor)?,
        texts: Vec::new(),
    };
    let mut node = FigureNode::new(Uuid::new_v4(), placeholder_location());
    node.kind = Some(ImageElem::ELEM.name().into());
    node.description = text.map(RichText::plain);
    Ok((node, record))
}

/// Give a figure what its drawing holds, as nodes: its children, beside the
/// `raw` that draws it again. An image outside any figure, of which the
/// author says what it shows, gets a figure to hold both.
pub fn holding(node: CndNode, structured: Structured) -> CndNode {
    let base = || NodeBase::new(Uuid::new_v4(), placeholder_location());
    let mut figure = match node {
        CndNode::Figure(figure) => figure,
        CndNode::Image(image) => {
            let mut figure = FigureNode::new(Uuid::new_v4(), placeholder_location());
            figure.kind = Some(ImageElem::ELEM.name().into());
            figure.children.push(CndNode::Image(image));
            figure
        }
        node => return node,
    };
    figure
        .children
        .extend(structured.bodies.into_iter().map(|body| match body {
            Body::Graph(body) => CndNode::Graph(GraphNode { base: base(), body }),
            Body::Chart(body) => CndNode::Chart(ChartNode { base: base(), body }),
        }));
    CndNode::Figure(figure)
}

/// What Typst lays out before a numbered caption's body
/// (`FigureCaption::realize`): the supplement and a no-break space, the
/// number, the separator, as the realized caption resolved them. `None` for
/// an unnumbered figure's caption, which lays out its body alone.
fn caption_prefix(
    engine: &mut Engine,
    caption: &Packed<FigureCaption>,
    styles: StyleChain,
) -> Option<Content> {
    let (
        Some(Some(supplement)),
        Some(Some(numbering)),
        Some(Some(counter)),
        Some(Some(location)),
    ) = (
        caption.supplement.clone(),
        &caption.numbering,
        &caption.counter,
        &caption.figure_location,
    )
    else {
        return None;
    };
    let numbers = counter
        .display_at(engine, *location, styles, numbering, caption.span())
        .ok()?;
    let numbers = convert::resolved(engine, numbers, *location, styles);
    let Smart::Custom(separator) = caption.separator.get_cloned(styles) else {
        return None;
    };
    let mut prefix = supplement;
    if !prefix.is_empty() {
        prefix += TextElem::packed('\u{a0}');
    }
    Some(prefix + numbers + separator)
}

/// Convert an `#image(...)` into an `ImageNode`: bare outside any figure —
/// the "bare image outside any figure is an `ImageNode` with no wrapper"
/// shape the CND model allows — or a figure's child, which
/// `convert::assemble` routes into its body. The image owns its location;
/// the figure around it owns its own. A drawing in it (an SVG) is told in its
/// `alt`: `drawing_text`, set when no figure around it says it.
pub fn bare_image(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    content: &Content,
    image: &Packed<ImageElem>,
    drawing_text: Option<EcoString>,
    styles: StyleChain,
) -> typst_library::diag::SourceResult<(ImageNode, NodeRecord)> {
    // An image carries no edges (spec §4: only texts hold them).
    let record = convert::make_record(engine, introspector, content)?;
    let id = Uuid::new_v4();
    let mut node = ImageNode::new(id, placeholder_location());
    node.alt = with_reading(image.alt.get_cloned(styles), drawing_text).map(Into::into);
    node.path = image_path(image);
    Ok((node, record))
}

/// Read the figure kind Typst itself already resolved during
/// `synthesize()` — auto-detected via the `Figurable` trait (table, raw,
/// image) or an author-supplied custom string — instead of recomputing a
/// cruder image-only guess. `kind` is always `Smart::Custom` after
/// `synthesize()`; the `None` arm only guards a future Typst change.
pub(crate) fn figure_kind(
    figure: &Packed<FigureElem>,
    styles: StyleChain,
) -> Option<String> {
    match figure.kind.get_cloned(styles) {
        Smart::Custom(FigureKind::Elem(func)) => Some(func.name().to_string()),
        Smart::Custom(FigureKind::Name(name)) => Some(name.to_string()),
        Smart::Auto => None,
    }
}

/// The image's path, relative to the root it resolved in. A package image
/// is prefixed with its package (`@namespace/name:version/file`), since a
/// bare path would read as a project file of the same name.
fn image_path(image: &Packed<ImageElem>) -> Option<String> {
    match &image.source.source {
        DataSource::Path(path) => {
            let resolved = path.resolve_if_some(image.span().id()).ok()?;
            let file = resolved.vpath().get_without_slash();
            Some(match resolved.root() {
                VirtualRoot::Project => file.to_string(),
                VirtualRoot::Package(spec) => format!("{spec}/{file}"),
            })
        }
        DataSource::Bytes(_) => None,
    }
}
