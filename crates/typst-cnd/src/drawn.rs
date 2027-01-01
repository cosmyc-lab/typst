//! The pictures of the drawings, cut out of the pages.
//!
//! A drawing is made by code: no image file holds it. For a reader who wants
//! to see it, what the page shows between the start and the end of its figure
//! becomes a page of its own, its caption left out.

use rustc_hash::FxHashMap;
use typst_layout::Page;
use typst_library::foundations::NativeElement;
use typst_library::introspection::{Location, Tag};
use typst_library::layout::{Abs, Frame, FrameItem, Point, Rect, Size, Transform};
use typst_library::model::FigureCaption;
use typst_library::text::TextItem;
use typst_utils::Numeric;
use uuid::Uuid;

use crate::CndDocument;
use crate::emit::drawing::Floats;

/// What is left around a picture, in points.
const MARGIN: f64 = 4.0;

/// The picture of each drawing of `document` as a page cut to it, by the id
/// of its figure in the CND, in the order they are laid out. One that goes
/// over several pages is shown by the page that holds the most of it; one
/// that shows nothing is left out.
pub fn drawing_pages(document: &CndDocument) -> Vec<(Uuid, Page)> {
    let ids: FxHashMap<_, _> = document
        .drawings()
        .iter()
        .map(|drawn| (drawn.start, drawn.id))
        .collect();
    let ends = document.drawings().iter().map(|drawn| (drawn.start, drawn.end));
    cut_out(document, ends.collect())
        .into_iter()
        .map(|(location, page)| (ids[&location], page))
        .collect()
}

/// The pictures of [`CndDocument::header`], in the order they are laid out.
/// One that covers much of the page is its background, no header.
pub fn header_pages(document: &CndDocument) -> Vec<Page> {
    let Some(first) = document.paged().pages().first() else { return Vec::new() };
    let area = |size: Size| size.x.to_pt() * size.y.to_pt();
    let most = area(first.frame.size()) / 3.0;
    let ends = document.header().iter().map(|image| (*image, *image)).collect();
    cut_out(document, ends)
        .into_iter()
        .map(|(_, page)| page)
        .filter(|page| area(page.frame.size()) < most)
        .collect()
}

/// What the pages show from the start of each element of `ids` to the end of
/// the one it is given with.
fn cut_out(
    document: &CndDocument,
    ids: FxHashMap<Location, Location>,
) -> Vec<(Location, Page)> {
    let floats = Floats::of(document.paged());
    let mut order = Vec::new();
    let mut found: FxHashMap<Location, (Abs, Page)> = FxHashMap::default();
    // A drawing the page before left open.
    let mut open: Option<Location> = None;
    for page in document.paged().pages() {
        let before = open.take();
        let mut starts: Vec<Location> = before.into_iter().collect();
        find_starts(&page.frame, &ids, &floats, &mut starts);
        for location in starts {
            let mut cut = Cut {
                of: location,
                until: ids[&location],
                floats: &floats,
                // It starts above this page's first item.
                is_open: before == Some(location),
                caption: None,
            };
            let mut frame = Frame::soft(page.frame.size());
            cut.take(&page.frame, &mut frame);
            if !order.contains(&location) {
                order.push(location);
            }
            if cut.is_open {
                open = Some(location);
            }
            let Some(ink) = ink(&frame) else { continue };
            let height = ink.size().y;
            if found.get(&location).is_some_and(|(held, _)| *held >= height) {
                continue;
            }
            let margin = Abs::pt(MARGIN);
            let mut picture = Frame::soft(ink.size() + Size::splat(2.0 * margin));
            picture.push_frame(Point::splat(margin) - ink.min, frame);
            let mut page = page.clone();
            page.frame = picture;
            page.bleed = Default::default();
            // Never see-through: a reader may show it on a dark background.
            page.fill = typst_library::foundations::Smart::Custom(page.fill_or_white());
            found.insert(location, (height, page));
        }
    }
    order
        .into_iter()
        .filter_map(|location| Some((location, found.remove(&location)?.1)))
        .collect()
}

/// The drawings that start in `frame`, or that a float draws there.
fn find_starts(
    frame: &Frame,
    ids: &FxHashMap<Location, Location>,
    floats: &Floats,
    starts: &mut Vec<Location>,
) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => {
                let written = floats.written(group).into_iter();
                for figure in written.flat_map(|written| &written.figures) {
                    if ids.contains_key(figure) && !starts.contains(figure) {
                        starts.push(*figure);
                    }
                }
                find_starts(&group.frame, ids, floats, starts);
            }
            FrameItem::Tag(Tag::Start(content, _)) => {
                if let Some(location) = content.location()
                    && ids.contains_key(&location)
                    && !starts.contains(&location)
                {
                    starts.push(location);
                }
            }
            _ => {}
        }
    }
}

/// The items of one drawing, taken out of the frames they are in.
struct Cut<'a> {
    of: Location,
    /// The element whose end closes it.
    until: Location,
    floats: &'a Floats,
    is_open: bool,
    /// The caption the walk is in.
    caption: Option<Location>,
}

impl Cut<'_> {
    /// Copy to `into` what `frame` holds of the drawing, in the same groups:
    /// they clip and turn what is in them.
    fn take(&mut self, frame: &Frame, into: &mut Frame) {
        for (pos, item) in frame.items() {
            match item {
                FrameItem::Tag(Tag::Start(content, _)) => {
                    let Some(location) = content.location() else { continue };
                    if location == self.of {
                        self.is_open = true;
                    } else if self.is_open
                        && self.caption.is_none()
                        && content.elem() == FigureCaption::ELEM
                    {
                        self.caption = Some(location);
                    }
                }
                FrameItem::Tag(Tag::End(location, ..)) => {
                    self.is_open &= *location != self.until;
                    self.caption = self.caption.filter(|caption| caption != location);
                }
                FrameItem::Group(group) => {
                    let mut part = group.clone();
                    part.frame = Frame::new(group.frame.size(), group.frame.kind());
                    let open = (self.is_open, self.caption);
                    let written = self.floats.written(group);
                    if let Some(written) = written {
                        // A float is in the figure it is written in, not in
                        // what is open where it is drawn.
                        self.is_open = written.figures.contains(&self.of);
                        self.caption = None;
                    }
                    self.take(&group.frame, &mut part.frame);
                    if written.is_some() {
                        (self.is_open, self.caption) = open;
                    }
                    if !part.frame.is_empty() {
                        into.push(*pos, FrameItem::Group(part));
                    }
                }
                // A link needs the document around it.
                FrameItem::Link(..) => {}
                item if self.is_open && self.caption.is_none() => {
                    into.push(*pos, item.clone());
                }
                _ => {}
            }
        }
    }
}

/// The part of `frame` that shows something.
fn ink(frame: &Frame) -> Option<Rect> {
    let mut found = None;
    spread(frame, Transform::identity(), None, &mut found);
    found.filter(|ink| {
        let size = ink.size();
        size.is_finite() && size.x > Abs::zero() && size.y > Abs::zero()
    })
}

fn spread(frame: &Frame, ts: Transform, clip: Option<Rect>, found: &mut Option<Rect>) {
    for (pos, item) in frame.items() {
        let ts = ts.pre_concat(Transform::translate(pos.x, pos.y));
        let shown = match item {
            FrameItem::Group(group) => {
                let ts = ts.pre_concat(group.transform);
                let inner = match &group.clip {
                    Some(curve) => Some(meet(clip, turned(curve.bbox(None), ts))),
                    None => clip,
                };
                // Nothing shows in a clip out of the one around it.
                if inner.is_none_or(|clip| {
                    clip.min.x <= clip.max.x && clip.min.y <= clip.max.y
                }) {
                    spread(&group.frame, ts, inner, found);
                }
                continue;
            }
            FrameItem::Text(text) => text_box(text),
            FrameItem::Shape(shape, _) => shape.bbox(true),
            FrameItem::Image(_, size, _) => Rect::from_pos_size(Point::zero(), *size),
            FrameItem::Link(..) | FrameItem::Tag(_) => continue,
        };
        if !shown.size().is_finite() {
            continue;
        }
        let shown = turned(shown, ts);
        let shown = match clip {
            Some(_) => meet(clip, shown),
            None => shown,
        };
        if shown.min.x > shown.max.x || shown.min.y > shown.max.y {
            continue;
        }
        *found = Some(match *found {
            Some(all) => Rect::new(all.min.min(shown.min), all.max.max(shown.max)),
            None => shown,
        });
    }
}

/// A line of text, from its ascenders to its descenders.
fn text_box(text: &TextItem) -> Rect {
    let line = Rect::new(
        Point::with_y(-0.75 * text.size),
        Point::new(text.width(), 0.25 * text.size),
    );
    let glyphs = text.bbox();
    if !glyphs.size().is_finite() {
        return line;
    }
    Rect::new(line.min.min(glyphs.min), line.max.max(glyphs.max))
}

/// The box around `rect` once moved and turned.
fn turned(rect: Rect, ts: Transform) -> Rect {
    let Rect { min, max } = rect;
    let corners = [min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)]
        .map(|corner| corner.transform(ts));
    Rect::new(
        corners.into_iter().reduce(Point::min).unwrap_or(min),
        corners.into_iter().reduce(Point::max).unwrap_or(max),
    )
}

/// What two boxes share.
fn meet(a: Option<Rect>, b: Rect) -> Rect {
    match a {
        Some(a) => Rect::new(a.min.max(b.min), a.max.min(b.max)),
        None => b,
    }
}
