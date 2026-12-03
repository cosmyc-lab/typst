//! The source ranges of spans, read from an index of each file's syntax
//! tree.
//!
//! Resolving a numbered span walks the syntax tree down from its root
//! (`Source::find`), past every child of each node on the way: in a file of
//! thousands of paragraphs written side by side in one markup node, a lookup
//! costs as much as the file is long. The conversion resolves the span of
//! every element of every paragraph, so it indexes the spans of each file
//! it meets once, in pre-order, where span numbers increase, and looks them
//! up by binary search.
//!
//! The index is handed to the lookups through a thread-local ([`install`]),
//! as they are made from many places with no shared context; without one,
//! or for a file whose numbering is not in order, they walk the tree.
//!
//! A lookup through the index makes no tracked call to the world once its
//! file is indexed: functions that resolve spans must never be
//! `#[comemo::memoize]`d, a cached result would not know the source it read.

use std::cell::RefCell;
use std::ops::Range;

use comemo::Tracked;
use rustc_hash::FxHashMap;
use typst_library::World;
use typst_syntax::{FileId, LinkedNode, Source, Span, SpanKind};

/// The spans of the files met so far, each indexed on first use.
#[derive(Default)]
pub struct SpanIndex {
    files: FxHashMap<FileId, Option<FileSpans>>,
}

/// One file's source and the range of each of its numbered spans.
struct FileSpans {
    source: Source,
    /// The span of each node of the syntax tree in pre-order, raw, with its
    /// range at the same index; empty when the numbers are not increasing,
    /// and spans are then found by walking the tree.
    spans: Vec<u64>,
    ranges: Vec<Range<usize>>,
}

impl FileSpans {
    fn new(source: Source) -> Self {
        let mut spans = Vec::new();
        let mut ranges = Vec::new();
        visit(&LinkedNode::new(source.root()), &mut spans, &mut ranges);
        if !spans.is_sorted_by(|a, b| a < b) {
            spans = Vec::new();
            ranges = Vec::new();
        }
        Self { source, spans, ranges }
    }

    /// The range of `span`, a numbered span of this file: the range of the
    /// node `Source::find` finds.
    fn range(&self, span: Span) -> Option<Range<usize>> {
        if self.spans.is_empty() {
            return self.source.find(span).map(|node| node.range());
        }
        let index = self.spans.binary_search(&span.into_raw().get()).ok()?;
        Some(self.ranges[index].clone())
    }
}

fn visit(node: &LinkedNode, spans: &mut Vec<u64>, ranges: &mut Vec<Range<usize>>) {
    spans.push(node.span().into_raw().get());
    ranges.push(node.range());
    for child in node.children() {
        visit(&child, spans, ranges);
    }
}

thread_local! {
    static INDEX: RefCell<Option<SpanIndex>> = const { RefCell::new(None) };
}

/// Make a fresh index the one span lookups read, until the guard is dropped.
/// It holds the sources of the files it indexed: install it for one
/// conversion, over which the files do not change.
pub fn install() -> Installed {
    Installed(INDEX.with(|slot| slot.borrow_mut().replace(SpanIndex::default())))
}

/// Keeps a [`SpanIndex`] installed; restores the previous one on drop.
#[must_use]
pub struct Installed(Option<SpanIndex>);

impl Drop for Installed {
    fn drop(&mut self) {
        let previous = self.0.take();
        INDEX.with(|slot| *slot.borrow_mut() = previous);
    }
}

/// The byte range of `span` in its file, as `WorldExt::range` gives it.
pub fn range(world: Tracked<dyn World + '_>, span: Span) -> Option<Range<usize>> {
    match span.get() {
        SpanKind::Detached => None,
        SpanKind::Range { range, .. } => Some(range),
        SpanKind::Number { id, .. } => numbered(world, id, span, |file| file.range(span))
            .unwrap_or_else(|| {
                world.source(id).ok()?.find(span).map(|node| node.range())
            }),
    }
}

/// The source of `span`'s file and the range of the node `Source::find`
/// finds for it.
pub fn find(
    world: Tracked<dyn World + '_>,
    span: Span,
) -> Option<(Source, Range<usize>)> {
    let id = span.id()?;
    let walk = || {
        let source = world.source(id).ok()?;
        let range = source.find(span)?.range();
        Some((source, range))
    };
    match span.get() {
        SpanKind::Number { .. } => numbered(world, id, span, |file| {
            file.range(span).map(|range| (file.source.clone(), range))
        })
        .unwrap_or_else(walk),
        _ => walk(),
    }
}

/// Ask the index about the numbered `span` of file `id`: `None` when no
/// index is installed, else what `ask` reads of the file (`None` inside when
/// the file cannot be read).
fn numbered<T>(
    world: Tracked<dyn World + '_>,
    id: FileId,
    span: Span,
    ask: impl FnOnce(&FileSpans) -> Option<T>,
) -> Option<Option<T>> {
    debug_assert_eq!(span.id(), Some(id));
    INDEX.with(|slot| {
        let mut slot = slot.borrow_mut();
        let index = slot.as_mut()?;
        let file = index
            .files
            .entry(id)
            .or_insert_with(|| world.source(id).ok().map(FileSpans::new));
        Some(file.as_ref().and_then(ask))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every node of every example is found where `Source::find` finds it.
    #[test]
    fn the_index_finds_every_span_where_the_tree_walk_does() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let mut files = vec![examples.join("newsletter/main.typ")];
        for entry in std::fs::read_dir(&examples).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "typ") {
                files.push(path);
            }
        }
        assert!(files.len() > 50);
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap();
            let source = Source::new(FileId::new_for_test("example.typ"), text);
            let file = FileSpans::new(source.clone());
            assert!(!file.spans.is_empty(), "{} is not indexed", path.display());
            let mut nodes = Vec::new();
            collect(&LinkedNode::new(source.root()), &mut nodes);
            for span in nodes {
                let walked = source.find(span).map(|node| node.range());
                assert!(walked.is_some());
                assert_eq!(file.range(span), walked, "{}", path.display());
            }
            // A number no node has is found nowhere.
            let past = Span::from_raw(
                std::num::NonZeroU64::new(file.spans.last().unwrap() + 1).unwrap(),
            );
            assert_eq!(file.range(past), source.find(past).map(|node| node.range()));
        }
    }

    /// `range` and `find` answer as `WorldExt::range` and `Source::find`
    /// do, for numbered, range and detached spans and a file that cannot be
    /// read, with and without an index installed; a guard dropped puts the
    /// previous index back.
    #[test]
    fn lookups_answer_as_the_world_does_with_or_without_an_index() {
        use comemo::Track;
        use typst_library::WorldExt;

        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/minimal.typ");
        let world = crate::world::CndWorld::new_with_options(
            &path,
            typst_library::foundations::Dict::default(),
            false,
        )
        .unwrap();
        let world: &dyn World = &world;
        let id = world.main();
        let source = world.source(id).unwrap();
        let missing = FileId::new_for_test("missing.typ");
        let mut spans = Vec::new();
        collect(&LinkedNode::new(source.root()), &mut spans);
        let len = source.text().len();
        spans.extend([
            Span::detached(),
            range_span(id, 0..len),
            range_span(id, 1..2),
            range_span(missing, 0..4),
        ]);

        let check = || {
            for &span in &spans {
                assert_eq!(range(world.track(), span), world.range(span), "{span:?}");
                let walked = span.id().and_then(|file| {
                    let source = world.source(file).ok()?;
                    let range = source.find(span)?.range();
                    Some((source.id(), range))
                });
                let found =
                    find(world.track(), span).map(|(source, range)| (source.id(), range));
                assert_eq!(found, walked, "{span:?}");
            }
        };
        check();
        let _outer = install();
        check();
        let indexed = || {
            INDEX.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .is_some_and(|index| index.files.contains_key(&id))
            })
        };
        assert!(indexed());
        {
            let _inner = install();
            assert!(!indexed());
            check();
        }
        assert!(indexed());
    }

    /// A span of the raw byte `range` in file `id`. `Span`'s constructor is
    /// private: this packs one as `typst-syntax` lays it out (the file id
    /// above 48 bits, the range's two 23-bit ends above `2^47 + 2^46`).
    fn range_span(id: FileId, range: Range<usize>) -> Span {
        let ends = ((range.start as u64) << 23) | range.end as u64;
        let raw = (u64::from(id.into_raw().get()) << 48) | ((1 << 47) + (1 << 46) + ends);
        let span = Span::from_raw(std::num::NonZeroU64::new(raw).unwrap());
        assert!(matches!(span.get(), SpanKind::Range { range: r, .. } if r == range));
        span
    }

    fn collect(node: &LinkedNode, out: &mut Vec<Span>) {
        out.push(node.span());
        for child in node.children() {
            collect(&child, out);
        }
    }
}
