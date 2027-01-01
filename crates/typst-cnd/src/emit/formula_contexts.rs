//! What the `context` blocks written in formulas return.
//!
//! A formula is read from its body as written ([`linear`]): realization
//! keeps no realized form of it. A `context` block in it holds a function
//! that has not run, so a package that builds a derivative or a quantity
//! with one would leave nothing to read (`dv(f, x)`, `qty("3", "m")`). This
//! module runs each block again, where its formula stands.
//!
//! The one thing lost is the style around the formula, which realization
//! does not keep either: a block that asks for the text's size or language
//! gets the document's defaults.
//!
//! The results are handed to the reading through a thread-local
//! ([`install`]), as [`shown_quotes`] does and for the same reason.
//!
//! [`linear`]: super::linear
//! [`shown_quotes`]: super::shown_quotes

use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;

use rustc_hash::FxHashMap;
use typst_library::engine::Engine;
use typst_library::foundations::{
    CONTEXT_RULE, Content, ContextElem, NativeElement, StyleChain,
};
use typst_library::introspection::{Introspector, Location};
use typst_library::math::EquationElem;

use crate::emit::children;

/// How many blocks may be returned one by another.
const MAX_DEPTH: usize = 64;

/// The content each block returned, by the formula it stands in and the
/// block's own hash: equal blocks of one formula return the same.
type Returned = FxHashMap<(Location, u128), Content>;

thread_local! {
    static RETURNED: RefCell<Returned> = RefCell::new(Returned::default());
    static FORMULA: Cell<Option<Location>> = const { Cell::new(None) };
}

/// Run the blocks of every formula of the document, and keep what they
/// return until the guard is dropped.
pub fn install(
    engine: &mut Engine,
    introspector: &dyn Introspector,
    styles: StyleChain,
) -> Installed {
    let mut returned = Returned::default();
    for formula in introspector.query(&EquationElem::ELEM.select()) {
        if let (Some(location), Some(equation)) =
            (formula.location(), formula.to_packed::<EquationElem>())
        {
            run(engine, &equation.body, location, styles, &mut returned, 0);
        }
    }
    Installed(RETURNED.with(|slot| slot.replace(returned)))
}

/// Run the blocks in `content`, and those they return.
fn run(
    engine: &mut Engine,
    content: &Content,
    location: Location,
    styles: StyleChain,
    returned: &mut Returned,
    depth: usize,
) {
    let mut blocks = Vec::new();
    let _ = children::traverse(content, &mut |element| {
        if element.is::<ContextElem>() {
            blocks.push(element.clone());
        }
        ControlFlow::<()>::Continue(())
    });
    for block in blocks {
        let key = (location, typst_utils::hash128(&block));
        if depth == MAX_DEPTH || returned.contains_key(&key) {
            continue;
        }
        let Some(mut element) = block.to_packed::<ContextElem>().cloned() else {
            continue;
        };
        element.set_location(location);
        // A block that fails here has failed the layout before.
        let Ok(content) = CONTEXT_RULE(&element, engine, styles) else { continue };
        returned.insert(key, content.clone());
        run(engine, &content, location, styles, returned, depth + 1);
    }
}

/// Keeps the results; restores the previous ones on drop.
#[must_use]
pub struct Installed(Returned);

impl Drop for Installed {
    fn drop(&mut self) {
        let previous = std::mem::take(&mut self.0);
        RETURNED.with(|slot| *slot.borrow_mut() = previous);
    }
}

/// Name the formula whose blocks are asked for, until the guard is dropped.
/// A formula with no location, met inside another, keeps the outer one.
pub fn within(formula: Option<Location>) -> Scoped {
    let previous = FORMULA.get();
    FORMULA.set(formula.or(previous));
    Scoped(previous)
}

/// Keeps a formula named; restores the previous one on drop.
#[must_use]
pub struct Scoped(Option<Location>);

impl Drop for Scoped {
    fn drop(&mut self) {
        FORMULA.set(self.0);
    }
}

/// What `block`, a `context` expression, returned in the formula being read.
pub fn returned_by(block: &Content) -> Option<Content> {
    if !block.is::<ContextElem>() {
        return None;
    }
    let key = (FORMULA.get()?, typst_utils::hash128(block));
    RETURNED.with(|returned| returned.borrow().get(&key).cloned())
}
