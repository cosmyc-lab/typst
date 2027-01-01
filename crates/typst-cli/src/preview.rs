//! The picture of a page, whatever is on it.
//!
//! The preview of a CND compile is drawn after the CND is written, and must
//! not take it down. A PDF says where things are; a picture holds every
//! pixel, so what a PDF carries without effort (a page of a kilometre, an
//! image a thousand pages wide, a word at the end of the universe) makes the
//! renderer allocate gigabytes, or trace a glyph for hours.

use typst::layout::{Abs, Frame, FrameItem, Point, Transform};
use typst::text::TextItem;
use typst::visualize::{Image, Paint};
use typst_layout::Page;
use typst_utils::Numeric;

/// The most pixels a picture holds: 64 MB.
const MAX_PIXELS: f64 = 16e6;
/// The most its images hold together: a background as large as the page, and
/// as much again for what is on it.
const MAX_IMAGE_PIXELS: f64 = 2.0 * MAX_PIXELS;

/// The longest side of a page there is a picture of, in points.
const MAX_SIDE: f64 = 1e7;

/// How far from the page's corner a glyph is drawn, in pixels. A glyph's
/// place is counted in `i32` pixels further on.
const FAR: f64 = 1e8;

/// A page its picture can be drawn from.
pub struct Preview {
    pub page: Page,
    /// The pixels per inch to draw it at, at most those that were asked for.
    pub ppi: f64,
    /// How many items had to be left out.
    pub left_out: usize,
}

/// What to draw for `page` at `ppi`. `None` when the page is too large.
pub fn preview(page: &Page, ppi: f64) -> Option<Preview> {
    let [x, y] = [page.frame.width(), page.frame.height()].map(Abs::to_pt);
    if !(x <= MAX_SIDE && y <= MAX_SIDE) {
        return None;
    }
    let pixels = (x * ppi / 72.0) * (y * ppi / 72.0);
    let ppi = if pixels > MAX_PIXELS { ppi * (MAX_PIXELS / pixels).sqrt() } else { ppi };
    let mut sieve = Sieve {
        scale: ppi / 72.0,
        pixels: MAX_IMAGE_PIXELS,
        is_lost: false,
        left_out: 0,
    };
    let frame = sieve.frame(&page.frame, Transform::identity());
    let mut page = page.clone();
    if sieve.left_out > 0 {
        page.frame = frame;
    }
    Some(Preview { page, ppi, left_out: sieve.left_out })
}

/// Takes the items that cannot be drawn out of a frame.
struct Sieve {
    /// Pixels per point.
    scale: f64,
    /// The pixels left for the images.
    pixels: f64,
    /// Whether the walk is at an infinite distance: transforms take one for
    /// none at all.
    is_lost: bool,
    left_out: usize,
}

impl Sieve {
    fn frame(&mut self, frame: &Frame, ts: Transform) -> Frame {
        let mut kept = Frame::new(frame.size(), frame.kind());
        for (pos, item) in frame.items() {
            let ts = ts.pre_concat(Transform::translate(pos.x, pos.y));
            let was_lost = self.is_lost;
            self.is_lost |= !pos.is_finite();
            let fits = match item {
                FrameItem::Group(group) => {
                    let Transform { tx, ty, .. } = group.transform;
                    self.is_lost |= !tx.is_finite() || !ty.is_finite();
                    let mut part = group.clone();
                    part.frame = self.frame(&group.frame, ts.pre_concat(group.transform));
                    kept.push(*pos, FrameItem::Group(part));
                    self.is_lost = was_lost;
                    continue;
                }
                FrameItem::Text(text) => {
                    self.is_near(text, ts)
                        && self.is_drawable(Some(&text.fill))
                        && self.is_drawable(text.stroke.as_ref().map(|s| &s.paint))
                }
                FrameItem::Shape(shape, _) => {
                    self.is_drawable(shape.fill.as_ref())
                        && self.is_drawable(shape.stroke.as_ref().map(|s| &s.paint))
                }
                FrameItem::Image(image, size, _) => {
                    self.has_room(image, size.x.to_pt(), size.y.to_pt(), ts)
                }
                FrameItem::Link(..) | FrameItem::Tag(_) => true,
            };
            self.is_lost = was_lost;
            if fits {
                kept.push(*pos, item.clone());
            } else {
                self.left_out += 1;
            }
        }
        kept
    }

    /// Whether a text starts and ends where glyphs can be drawn.
    fn is_near(&self, text: &TextItem, ts: Transform) -> bool {
        let ends = [Point::zero(), Point::with_x(text.width())];
        !self.is_lost
            && ends.into_iter().all(|point| {
                let Point { x, y } = point.transform(ts);
                [x, y].into_iter().all(|at| (at.to_pt() * self.scale).abs() <= FAR)
            })
    }

    /// Whether there is a pixel in the tile of a paint, and not too many.
    fn is_drawable(&self, paint: Option<&Paint>) -> bool {
        let Some(Paint::Tiling(tiling)) = paint else { return true };
        let size = tiling.size() + tiling.spacing();
        let [x, y] = [size.x, size.y].map(|side| (side.to_pt() * self.scale).round());
        x >= 1.0 && y >= 1.0 && x * y <= MAX_PIXELS
    }

    /// Takes the pixels of an image out of those that are left. The renderer
    /// scales the whole image before it cuts what the page shows of it.
    fn has_room(&mut self, image: &Image, x: f64, y: f64, ts: Transform) -> bool {
        let aspect = image.width() / image.height();
        let (sx, kx) = (ts.sx.get(), ts.kx.get());
        let scale = (sx * sx + kx * kx).sqrt() * self.scale;
        let width = scale * x.max(aspect * y);
        let pixels = width * width / aspect;
        // Not a number either: then nothing is drawn, and nothing allocated.
        if pixels > self.pixels {
            return false;
        }
        self.pixels -= pixels.max(0.0);
        true
    }
}
