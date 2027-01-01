//! What a document says in its pages' margins, once.
//!
//! Typst marks a page's header, footer, background and foreground as
//! artifacts: they repeat, and are not the document's content. Templates also
//! print there what is said nowhere else: the recipient and the date of a
//! letter, the lines of a title page, the title of a slide. This module
//! tells the two apart by what the pages show:
//!
//! - a text printed on several pages is furniture. A slide's title may stay
//!   over the few pages its content appears on, one after the other;
//! - so is a text the body says too (a running header repeats the chapter's
//!   title), and a page number. Texts are compared without their numbers.
//!
//! The rest is content, read as a paragraph where the page prints it.

use std::collections::BTreeMap;

use typst_layout::PagedDocument;
use typst_library::engine::Engine;
use typst_library::foundations::{Content, NativeElement};
use typst_library::introspection::{Introspector, Location};
use typst_library::model::{Document, HeadingElem, ParElem};

use crate::emit::ancestry::Ancestry;
use crate::emit::extract;

/// What is printed with a page number: "Page 3 of 12".
const PAGE_WORDS: [&str; 12] = [
    "page", "of", "pages", "sur", "seite", "von", "side", "av", "página", "de", "pagina",
    "di",
];

/// Have what the margins of `paged` say once read as the document's text.
pub fn admit(engine: &Engine, ancestry: &mut Ancestry, paged: &PagedDocument) {
    if ancestry.margin_pars().is_empty() {
        return;
    }
    let introspector = paged.introspector();
    // Each margin's paragraph, the page it is on, and what it says.
    let mut texts: Vec<(Location, usize, String)> = Vec::new();
    let mut body = String::new();
    let mut headings = Vec::new();
    for elem in introspector.query(&ParElem::ELEM.select()) {
        let (Some(location), Some(par)) = (elem.location(), elem.to_packed::<ParElem>())
        else {
            continue;
        };
        let margin = ancestry.margin_pars().get(&location);
        // What a box holds is said by the paragraph around it, unless that one
        // lays out boxes alone.
        if margin.is_some()
            && (ancestry.is_shell(location) || ancestry.covering_par(location).is_some())
        {
            continue;
        }
        if let Some((margin, said)) =
            margin.and_then(|margin| Some((margin, margin.body(&par.body)?)))
        {
            // As the paragraph would be read: spaces stand between its parts.
            let source = |span| extract::source_text(engine, span);
            let (read, _) = extract::extract_paragraph(&said, &source);
            if !holds_page_number(&read.value, margin.page + 1, paged.pages().len()) {
                texts.push((location, margin.page, fold(&read.value)));
            }
        } else if !ancestry.is_artifact(location) {
            body.push_str(&folded(&par.body));
            body.push('\n');
        }
    }
    for elem in introspector.query(&HeadingElem::ELEM.select()) {
        if let Some(heading) = elem.to_packed::<HeadingElem>() {
            headings.push(folded(&heading.body));
        }
    }
    let info = paged.info();
    let known = info.title.iter().chain(&info.author).map(|text| fold(text));
    headings.extend(known);
    headings.retain(|text| !text.is_empty());

    let mut pages: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (_, page, text) in &texts {
        pages.entry(text).or_default().push(*page);
    }
    for on in pages.values_mut() {
        on.sort_unstable();
        on.dedup();
    }
    let count = paged.pages().len();
    let is_slides = paged.pages().iter().all(|page| {
        let size = page.frame.size();
        size.x > size.y
    });
    // The pages a slide's title may stay on.
    let longest = if is_slides { (count / 3).clamp(1, 12) } else { 1 };

    let mut admitted = Vec::new();
    for (location, page, text) in &texts {
        let on = &pages[text.as_str()];
        let is_furniture = *page != on[0]
            || on.len() > longest
            || on[on.len() - 1] - on[0] >= on.len()
            || text.chars().count() < 2
            || body.contains(text.as_str())
            || headings.iter().any(|heading| text.contains(heading.as_str()));
        let is_page_number = text.split(' ').all(|word| PAGE_WORDS.contains(&word));
        if !is_furniture && !is_page_number {
            admitted.push(*location);
        }
    }
    ancestry.admit(&admitted);
}

/// Whether `text` begins or ends with the number of its `page`, or ends with
/// the `count` of pages: a running line, even in a document of one page.
fn holds_page_number(text: &str, page: usize, count: usize) -> bool {
    let (page, count) = (page.to_string(), count.to_string());
    let mut words = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let first = words.next();
    let last = words.next_back().or(first);
    first == Some(&page) || last == Some(&page) || last == Some(&count)
}

/// The words of `content`, to be compared.
fn folded(content: &Content) -> String {
    fold(&content.plain_text())
}

/// The words of `text` in lowercase, without its numbers: "Page 3 of 12" and
/// "Page iv of 12" are one text.
fn fold(text: &str) -> String {
    let is_number = |word: &str| {
        word.chars().all(char::is_numeric)
            || word.chars().all(|c| "ivxlc".contains(c))
            || word.chars().all(|c| "IVXLC".contains(c))
    };
    let mut out = String::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty() || is_number(word) {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(word.chars().flat_map(char::to_lowercase));
    }
    out
}
