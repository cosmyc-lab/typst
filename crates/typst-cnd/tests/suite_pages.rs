//! The pages a CND is read from are those Typst makes without it: they are
//! exported as the PDF that goes with the CND.

mod common;

use common::{ExampleWorld, all_example_files};
use typst::diag::FileResult;
use typst::foundations::{Bytes, Datetime, Duration};
use typst::layout::{Frame, FrameItem, Point};
use typst::syntax::{FileId, Source};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Features, Library, World};
use typst_layout::PagedDocument;

/// The same files, with Typst's own library features.
struct PlainWorld {
    inner: ExampleWorld,
    library: LazyHash<Library>,
}

impl World for PlainWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.inner.book()
    }

    fn main(&self) -> FileId {
        self.inner.main()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.inner.source(id)
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.inner.file(id)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.inner.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.inner.today(offset)
    }
}

/// Each run of text of each page, with where it is drawn.
fn texts(document: &PagedDocument) -> Vec<String> {
    fn visit(frame: &Frame, at: Point, page: usize, out: &mut Vec<String>) {
        for (offset, item) in frame.items() {
            let at = at + *offset;
            match item {
                FrameItem::Group(group) => {
                    let at = at + Point::new(group.transform.tx, group.transform.ty);
                    visit(&group.frame, at, page, out);
                }
                FrameItem::Text(text) => out.push(format!(
                    "p{page} {:.2} {:.2} {}",
                    at.x.to_pt(),
                    at.y.to_pt(),
                    text.text
                )),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for (i, page) in document.pages().iter().enumerate() {
        visit(&page.frame, Point::zero(), i + 1, &mut out);
    }
    out
}

#[test]
fn the_pages_are_those_of_typst() {
    for path in all_example_files() {
        let inner = ExampleWorld::new(&path);
        let cnd = typst_cnd::compile(&inner)
            .output
            .unwrap_or_else(|errors| panic!("{}: {errors:?}", path.display()));
        let mut library = (**inner.library()).clone();
        library.features = Features::default();
        let world = PlainWorld { inner, library: LazyHash::new(library) };
        let plain = typst::compile::<PagedDocument>(&world)
            .output
            .unwrap_or_else(|errors| panic!("{}: {errors:?}", path.display()));
        let (ours, plain) = (texts(cnd.paged()), texts(&plain));
        let differs = ours.iter().zip(&plain).find(|(a, b)| a != b);
        assert_eq!(differs, None, "{}", path.display());
        assert_eq!(ours.len(), plain.len(), "{}", path.display());
    }
}
