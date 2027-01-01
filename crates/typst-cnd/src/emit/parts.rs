//! The cells of a row that breaks across pages.
//!
//! Such a cell is drawn a part at a time, each in a frame whose logical parent
//! is the cell, after the cell's own tags, which hold nothing. The parts of its
//! row stand between its own: what is open at the end of one is open again in
//! the next, and not in its neighbours. A walk over the frames that keeps what
//! is open therefore keeps it for each cell.

use rustc_hash::FxHashMap;
use typst_library::foundations::Content;
use typst_library::introspection::{Location, Tag};
use typst_library::layout::{GridCell, GroupItem};
use typst_library::model::TableCell;

/// What is open in each cell met so far, in the terms of one walk.
#[derive(Debug)]
pub struct Parts<S>(FxHashMap<Location, S>);

impl<S> Default for Parts<S> {
    fn default() -> Self {
        Self(FxHashMap::default())
    }
}

impl<S: Clone> Parts<S> {
    /// Note what is `open` in the cell that `tag` starts, if it starts one.
    pub fn follow(&mut self, tag: &Tag, open: &S) {
        if let Tag::Start(inner, _) = tag
            && is_cell(inner)
            && let Some(location) = inner.location()
        {
            self.0.insert(location, open.clone());
        }
    }

    /// Go into `group`: when it is a part of a cell, `open` becomes what is
    /// open there. Returns what was, for [`Parts::leave`].
    pub fn enter(&mut self, group: &GroupItem, open: &mut S) -> Option<S> {
        let own = self.0.remove(&group.parent?.location)?;
        Some(std::mem::replace(open, own))
    }

    /// Come out of `group`, with what [`Parts::enter`] returned.
    pub fn leave(&mut self, group: &GroupItem, open: &mut S, around: Option<S>) {
        if let Some(around) = around
            && let Some(parent) = group.parent
        {
            self.0.insert(parent.location, std::mem::replace(open, around));
        }
    }
}

fn is_cell(inner: &Content) -> bool {
    inner.is::<GridCell>() || inner.is::<TableCell>()
}
