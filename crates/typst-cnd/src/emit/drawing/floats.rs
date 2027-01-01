//! The floats of a document, by what they are written in.
//!
//! The body of a figure with a `placement` is drawn away from the figure's
//! tags, at the top or the bottom of a page: which figure it belongs to is
//! only known from where its `place` is written.

use rustc_hash::FxHashMap;
use typst_library::foundations::{Content, NativeElement, StyleChain};
use typst_library::introspection::{Location, Tag};
use typst_library::layout::{Frame, FrameItem, GroupItem, PlaceElem};
use typst_library::model::{ArtifactElem, FigureElem};

use crate::emit::parts::Parts;

/// What one float is written in.
#[derive(Debug, Clone, Default)]
pub struct Written {
    /// The figures around it, the outermost first.
    pub figures: Vec<Location>,
    pub in_artifact: bool,
}

/// Each float, by the location of its `place`.
#[derive(Debug, Default)]
pub struct Floats(FxHashMap<Location, Written>);

impl Floats {
    pub fn of(paged: &typst_layout::PagedDocument) -> Self {
        let mut floats = Self::default();
        let mut open = Vec::new();
        let mut parts = Parts::default();
        for page in paged.pages() {
            floats.scan(&page.frame, &mut open, &mut parts);
        }
        floats
    }

    /// Where `group` is written, if it is the body of a float.
    pub fn written(&self, group: &GroupItem) -> Option<&Written> {
        self.0.get(&group.parent?.location)
    }

    fn scan(
        &mut self,
        frame: &Frame,
        open: &mut Vec<(Location, bool)>,
        parts: &mut Parts<Vec<(Location, bool)>>,
    ) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(group) => {
                    let around = parts.enter(group, open);
                    self.scan(&group.frame, open, parts);
                    parts.leave(group, open, around);
                }
                FrameItem::Tag(tag @ Tag::Start(inner, _)) => {
                    parts.follow(tag, open);
                    let Some(location) = inner.location() else { continue };
                    let is_figure = inner.elem() == FigureElem::ELEM;
                    if is_figure || inner.elem() == ArtifactElem::ELEM {
                        open.push((location, is_figure));
                    } else if is_float(inner) {
                        let figures = open.iter().filter(|(_, is_figure)| *is_figure);
                        let written = Written {
                            figures: figures.map(|(figure, _)| *figure).collect(),
                            in_artifact: open.iter().any(|(_, is_figure)| !is_figure),
                        };
                        self.0.insert(location, written);
                    }
                }
                FrameItem::Tag(Tag::End(location, ..)) => {
                    open.retain(|(open, _)| open != location);
                }
                _ => {}
            }
        }
    }
}

fn is_float(inner: &Content) -> bool {
    inner
        .to_packed::<PlaceElem>()
        .is_some_and(|place| place.float.get(StyleChain::default()))
}
