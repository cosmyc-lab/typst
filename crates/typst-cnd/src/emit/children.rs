//! What an element holds, visited without building its fields.
//!
//! [`Content::fields`] makes a dictionary of every field an element has set,
//! each turned into a value. The conversion goes through all the content of
//! a document several times over, and most of it is sequences, styles, texts
//! and paragraphs: for these it is read where it is.

use std::ops::ControlFlow;

use typst_library::foundations::{Content, SequenceElem, StyledElem, Value};
use typst_library::introspection::TagElem;
use typst_library::model::ParElem;
use typst_library::text::{SpaceElem, TextElem};

/// Visit each content that the fields of `content` hold, in order, until `f`
/// breaks.
pub fn each<B>(
    content: &Content,
    f: &mut dyn FnMut(&Content) -> ControlFlow<B>,
) -> ControlFlow<B> {
    if let Some(sequence) = content.to_packed::<SequenceElem>() {
        return sequence.children.iter().try_for_each(f);
    }
    if let Some(styled) = content.to_packed::<StyledElem>() {
        return f(&styled.child);
    }
    if let Some(par) = content.to_packed::<ParElem>() {
        return f(&par.body);
    }
    // None of their fields is content.
    if content.is::<TextElem>() || content.is::<SpaceElem>() || content.is::<TagElem>() {
        return ControlFlow::Continue(());
    }
    content.fields().iter().try_for_each(|(_, value)| each_in(value, f))
}

fn each_in<B>(
    value: &Value,
    f: &mut dyn FnMut(&Content) -> ControlFlow<B>,
) -> ControlFlow<B> {
    match value {
        Value::Content(content) => f(content),
        Value::Array(array) => array.iter().try_for_each(|value| each_in(value, f)),
        _ => ControlFlow::Continue(()),
    }
}

/// Visit `content` and all it holds, depth first, until `f` breaks: what
/// [`Content::traverse`] does.
pub fn traverse<F, B>(content: &Content, f: &mut F) -> ControlFlow<B>
where
    F: FnMut(&Content) -> ControlFlow<B>,
{
    f(content)?;
    each(content, &mut |child| traverse(child, f))
}

#[cfg(test)]
mod tests {
    use typst_library::World;
    use typst_library::foundations::{Dict, NativeElement};

    use super::*;

    /// The content of every example is visited as `Content::traverse` visits
    /// it.
    #[test]
    fn visits_what_content_traverse_does() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let mut visited = 0;
        for entry in std::fs::read_dir(examples).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "typ") {
                continue;
            }
            let world =
                crate::world::CndWorld::new_with_options(&path, Dict::default(), false)
                    .unwrap();
            let Ok(document) = crate::compile(&world as &dyn World).output else {
                continue;
            };
            let introspector = document.introspector().clone();
            let selector = ParElem::ELEM.select();
            let pars = typst_library::introspection::Introspector::query(
                introspector.as_ref(),
                &selector,
            );
            for par in pars {
                let mut ours = Vec::new();
                let _ = traverse(&par, &mut |element| {
                    ours.push((element.elem(), element.span()));
                    ControlFlow::<()>::Continue(())
                });
                let mut theirs = Vec::new();
                let _ = par.traverse(&mut |element| {
                    theirs.push((element.elem(), element.span()));
                    ControlFlow::<()>::Continue(())
                });
                assert_eq!(ours, theirs, "{}", path.display());
                visited += ours.len();
            }
        }
        assert!(visited > 1000);
    }
}
