//! The drawings written straight in the text, outside any figure.
//!
//! A drawing package lays its picture out in a `context` or a `layout` of
//! its own. Such a scope is taken for a drawing when
//!
//! - it was written in a package, not in the document;
//! - it holds texts and shapes, and no block that is a node of its own; an
//!   SVG image counts for its shapes when texts are set over it;
//! - links or values can be read off it.
//!
//! The last test is the strict one: a callout or a theorem box a package
//! lays out in a `context` ties nothing together, and stays paragraphs.
//!
//! A figure of a kind of its own, as a theorem or an exercise, may be a text
//! with a drawing in it: what is drawn there is read as well, and the caller
//! tells whether the figure says more (see [`Loose::figure`]).
//!
//! What an author says is a graph or a chart (see [`super::authored`]) is
//! one, whoever drew it: what is laid out between its two marks is the
//! drawing. When a block there is a node of its own, it stays one, and what
//! the author says stands before it.
//!
//! One drawn in a line of text is taken out of its paragraph, where its
//! labels would run into the words, and follows it.

use typst_library::foundations::{
    Content, ContextElem, NativeElement, Smart, StyleChain,
};
use typst_library::introspection::{Location, Tag};
use typst_library::layout::{Frame, FrameItem, LayoutElem, Transform};
use typst_library::math::EquationElem;
use typst_library::model::{ArtifactElem, FigureElem, FigureKind, ParElem};
use typst_library::text::RawElem;
use typst_library::visualize::{ImageElem, ImageKind};
use typst_syntax::VirtualRoot;

use super::Reading;
use super::authored::Authored;
use super::collect::{Drawing, Formulas};
use super::declared::Quiet;
use super::floats::Floats;
use super::structure::Told;

/// A drawing outside any figure.
#[derive(Debug, Clone)]
pub struct Loose {
    /// The scope that lays it out.
    pub location: Location,
    /// The element whose end is the drawing's: the scope, or the mark that
    /// closes what an author says.
    pub end: Location,
    pub content: Content,
    /// The paragraph around it, which holds its labels among its own words.
    pub par: Option<Location>,
    /// That paragraph or the first one in the drawing, whose place in the
    /// document is the drawing's.
    pub anchor: Location,
    pub reading: Reading,
    /// The figure of a kind of its own it is laid out in, the innermost one.
    pub figure: Option<Location>,
    /// What is laid out in it, whose text is its own.
    pub inner: Vec<Location>,
}

/// The drawings of `paged` outside any figure that is one, in layout order.
pub fn read_loose(
    paged: &typst_layout::PagedDocument,
    is_block: impl Fn(&Content) -> bool,
    authored: &Authored,
) -> Vec<Loose> {
    let mut walker = Walker {
        is_block,
        authored,
        floats: Floats::of(paged),
        formulas: Formulas::default(),
        quiet: Quiet::default(),
        open: Vec::new(),
        closed: Vec::new(),
        declared: None,
    };
    for page in paged.pages() {
        walker.walk(&page.frame, Transform::identity());
        // A drawing sits on one page, though its end may be noted on the next
        // one: what draws on two is a template's.
        walker.scopes(|scope| scope.turned = !scope.drawing.is_blank());
    }
    // Closed inside out. A scope that adds lone labels to the drawing in it
    // is something around it (a callout, a page template); one that says the
    // same is the package's own, and the outermost of them holds it all.
    let mut read: Vec<(Scope, Loose)> = Vec::new();
    for mut scope in walker.closed {
        let is_authored = scope.authored.is_some();
        // An image alone is a node of its own, which says what it shows.
        if !is_authored && (scope.failed || (scope.has_image && !scope.has_text)) {
            continue;
        }
        let first = scope.par.or(scope.first_par);
        let own = is_authored.then_some(scope.location);
        let Some(anchor) = (if scope.failed { own } else { first.or(own) }) else {
            continue;
        };
        let (mut end, mut par) = (scope.location, scope.par);
        if let Some((said, closes)) = scope.authored.take() {
            end = closes;
            if scope.failed {
                par = None;
                scope.drawing.authored = said;
            }
        }
        scope.drawing.settle();
        let drawing = std::mem::take(&mut scope.drawing);
        let Some(reading) = super::read(drawing) else { continue };
        let Some(tied) = &reading.tied else { continue };
        if !is_authored && reading.is_mostly_text() {
            continue;
        }
        let held = |(_, found): &(Scope, Loose)| scope.inner.contains(&found.location);
        let around = |found: &(Scope, Loose)| {
            let inner = &found.1.reading;
            held(found) && inner.tied.as_ref() == Some(tied) && inner.text != reading.text
        };
        if !is_authored && read.iter().any(around) {
            continue;
        }
        read.retain(|found| !held(found));
        let found = Loose {
            location: scope.location,
            end,
            content: scope.content.clone(),
            par,
            anchor,
            reading,
            figure: scope.figure,
            inner: Vec::new(),
        };
        read.push((scope, found));
    }
    read.into_iter()
        .map(|(scope, loose)| Loose { inner: scope.inner, ..loose })
        .collect()
}

/// A `context` or a `layout` of a package, or what an author says is one
/// drawing.
struct Scope {
    location: Location,
    /// What the author says, and the mark that closes it.
    authored: Option<(Vec<Told>, Location)>,
    content: Content,
    /// The paragraph it is laid out in.
    par: Option<Location>,
    /// The innermost figure around it.
    figure: Option<Location>,
    first_par: Option<Location>,
    /// What is laid out in it.
    inner: Vec<Location>,
    drawing: Drawing,
    has_image: bool,
    /// It has a text out of any image.
    has_text: bool,
    /// It has drawn on a page before this one.
    turned: bool,
    failed: bool,
}

impl Scope {
    /// It holds something no drawing does.
    fn fail(&mut self) {
        self.failed = true;
        self.drawing = Drawing::default();
        self.inner = Vec::new();
    }
}

enum Kind {
    Scope(Box<Scope>),
    Par,
    /// A figure of a kind of its own.
    Figure,
    /// Any other figure, whose drawing is its own, or an artifact.
    Closed,
    Other,
}

struct Open {
    location: Location,
    kind: Kind,
}

struct Walker<'a, F> {
    is_block: F,
    authored: &'a Authored,
    floats: Floats,
    formulas: Formulas,
    quiet: Quiet,
    open: Vec<Open>,
    closed: Vec<Scope>,
    /// What was said of a drawing about to come.
    declared: Option<super::structure::Told>,
}

impl<F: Fn(&Content) -> bool> Walker<'_, F> {
    fn walk(&mut self, frame: &Frame, ts: Transform) {
        for (pos, item) in frame.items() {
            let ts = ts.pre_concat(Transform::translate(pos.x, pos.y));
            if let FrameItem::Tag(tag) = item {
                self.formulas.follow(tag);
                self.quiet.follow(tag);
            }
            match item {
                FrameItem::Group(group) => {
                    let inner = ts.pre_concat(group.transform);
                    let Some(written) = self.floats.written(group) else {
                        self.walk(&group.frame, inner);
                        continue;
                    };
                    // What is open where a float is drawn does not hold it.
                    let closed = written.figures.last().copied();
                    let closed = closed.or(group.parent.map(|parent| parent.location));
                    let is_closed = written.in_artifact || !written.figures.is_empty();
                    let around = closed
                        .filter(|_| is_closed)
                        .map(|location| Open { location, kind: Kind::Closed });
                    let open =
                        std::mem::replace(&mut self.open, around.into_iter().collect());
                    let declared = self.declared.take();
                    self.walk(&group.frame, inner);
                    self.open = open;
                    self.declared = declared;
                }
                FrameItem::Text(_) | FrameItem::Shape(..) | FrameItem::Image(..)
                    if self.quiet.is_on() =>
                {
                    self.draws(|scope| scope.has_text = true);
                }
                FrameItem::Shape(shape, span) if self.formulas.own(*span) => {
                    self.draws(|scope| scope.drawing.bar(shape, ts));
                }
                FrameItem::Tag(Tag::Start(inner, _)) => self.start(inner),
                FrameItem::Tag(Tag::End(location, ..)) => self.end(*location),
                FrameItem::Text(text) => {
                    // The drawing comes right after what is said of it.
                    self.declared = None;
                    self.draws(|scope| {
                        scope.has_text = true;
                        scope.drawing.text(text, ts);
                    });
                }
                FrameItem::Shape(shape, _) => {
                    self.draws(|scope| scope.drawing.shape(shape, ts));
                }
                FrameItem::Image(image, size, _) => {
                    let is_drawn = matches!(image.kind(), ImageKind::Svg(_));
                    self.declared = None;
                    self.draws(|scope| {
                        scope.has_image = true;
                        if is_drawn {
                            scope.drawing.image(image, *size, ts);
                        } else {
                            scope.fail();
                        }
                    });
                }
                _ => {}
            }
        }
    }

    /// Draw in each open scope.
    fn draws(&mut self, mut f: impl FnMut(&mut Scope)) {
        self.scopes(|scope| {
            if scope.turned {
                scope.fail();
            } else {
                f(scope);
            }
        });
    }

    fn scopes(&mut self, mut f: impl FnMut(&mut Scope)) {
        for open in &mut self.open {
            if let Kind::Scope(scope) = &mut open.kind
                && !scope.failed
            {
                f(scope);
            }
        }
    }

    fn start(&mut self, inner: &Content) {
        let Some(location) = inner.location() else { return };
        self.close(location);
        if let Some((said, end)) = self.authored.starts_at(location)
            && !self.is_closed()
        {
            // A package may say it of what it draws, in a scope of its own.
            self.scopes(|scope| scope.drawing.authored.extend(said.iter().cloned()));
            let mut scope = self.scope(location, inner);
            scope.drawing.authored.clone_from(&said);
            scope.authored = Some((said, end));
            self.open.push(Open { location, kind: Kind::Scope(Box::new(scope)) });
            return;
        }
        let said = super::declared::graph(inner);
        // The source of an image whose texts are set over it says it as well.
        if let Some(said) = said.or_else(|| super::declared::image(inner)) {
            let mut open = false;
            self.scopes(|scope| {
                open = true;
                scope.drawing.declared.push(said.clone());
            });
            // What a figure draws is its own.
            if !open && !self.is_closed() {
                self.declared = Some(said);
            }
            return;
        }
        if crate::emit::drawn_table::is_cell(inner) {
            self.scopes(Scope::fail);
        }
        let elem = inner.elem();
        let is_par = elem == ParElem::ELEM;
        let is_image = elem == ImageElem::ELEM;
        // Code in a line is one of the drawing's texts.
        let is_code = inner
            .to_packed::<RawElem>()
            .is_some_and(|raw| !raw.block.get(StyleChain::default()));
        let is_text = elem == EquationElem::ELEM || is_par || is_code;
        if !is_text && !is_image && !self.quiet.is_on() && (self.is_block)(inner) {
            self.scopes(Scope::fail);
        }
        self.scopes(|scope| {
            scope.inner.push(location);
            if is_par {
                scope.first_par.get_or_insert(location);
            }
        });
        let closed = self.is_closed();
        let kind = if is_of_own_kind(inner) {
            Kind::Figure
        } else if elem == FigureElem::ELEM || elem == ArtifactElem::ELEM {
            Kind::Closed
        } else if is_par {
            Kind::Par
        } else if !closed
            && (elem == ContextElem::ELEM || elem == LayoutElem::ELEM)
            && in_package(inner)
        {
            let mut scope = self.scope(location, inner);
            scope.drawing.declared.extend(self.declared.take());
            Kind::Scope(Box::new(scope))
        } else {
            Kind::Other
        };
        self.open.push(Open { location, kind });
    }

    /// A scope that starts here.
    fn scope(&self, location: Location, content: &Content) -> Scope {
        // Every paragraph open around it, the outermost first: an inline
        // `box` has a paragraph of its own inside the line's.
        let mut pars = self.open.iter().filter(|open| matches!(open.kind, Kind::Par));
        let mut figures =
            self.open.iter().filter(|open| matches!(open.kind, Kind::Figure));
        Scope {
            location,
            authored: None,
            content: content.clone(),
            par: pars.next().map(|open| open.location),
            figure: figures.next_back().map(|open| open.location),
            first_par: None,
            inner: Vec::new(),
            drawing: Drawing::default(),
            has_image: false,
            has_text: false,
            turned: false,
            failed: false,
        }
    }

    /// Whether a figure or an artifact is open.
    fn is_closed(&self) -> bool {
        self.open.iter().any(|open| matches!(open.kind, Kind::Closed))
    }

    fn end(&mut self, location: Location) {
        // The mark that opens what an author says ends right there.
        let is_mark = |open: &Open| match &open.kind {
            Kind::Scope(scope) => scope.authored.is_some(),
            _ => false,
        };
        let mut open = self.open.iter();
        let index = open.rposition(|open| open.location == location && !is_mark(open));
        self.drain(index);
    }

    /// Close what an author says, at the mark that takes it back.
    fn close(&mut self, location: Location) {
        let index = self.open.iter().rposition(|open| match &open.kind {
            Kind::Scope(scope) => {
                scope.authored.as_ref().is_some_and(|(_, end)| *end == location)
            }
            _ => false,
        });
        self.drain(index);
    }

    fn drain(&mut self, index: Option<usize>) {
        let Some(index) = index else { return };
        for open in self.open.drain(index..).rev() {
            if let Kind::Scope(scope) = open.kind {
                self.closed.push(*scope);
            }
        }
    }
}

/// Whether `content` is a figure of a kind its author named: a theorem, an
/// exercise, a scheme.
fn is_of_own_kind(content: &Content) -> bool {
    content.to_packed::<FigureElem>().is_some_and(|figure| {
        matches!(
            figure.kind.get_ref(StyleChain::default()),
            Smart::Custom(FigureKind::Name(_))
        )
    })
}

/// Whether `content` was written in a package.
fn in_package(content: &Content) -> bool {
    content
        .span()
        .id()
        .is_some_and(|id| matches!(id.root(), VirtualRoot::Package(_)))
}
