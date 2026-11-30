mod common;

use common::{all_nodes_full, cnd_for_example, paragraph_text};
use typst_cnd::RichText;

#[test]
fn lang_only_where_it_differs() {
    let cnd = cnd_for_example("marks.typ");
    assert_eq!(cnd.doc.lang.as_deref(), Some("en"));
    let french = paragraph_text(&cnd, "français");
    assert_eq!(french.lang.as_deref(), Some("fr"));
    let with_lang: Vec<_> = all_nodes_full(&cnd)
        .into_iter()
        .flat_map(|node| node.texts())
        .filter(|text| text.lang.is_some())
        .map(|text| text.value.as_str())
        .collect();
    assert_eq!(with_lang, ["Une phrase en français."]);
}

#[test]
fn default_lang_goes_on_doc_not_texts() {
    let cnd = cnd_for_example("bib_rich.typ");
    assert_eq!(cnd.doc.lang.as_deref(), Some("en"));
    let mut texts: Vec<&RichText> = all_nodes_full(&cnd)
        .into_iter()
        .flat_map(|node| node.texts())
        .collect();
    texts.extend(cnd.bibliography.iter().filter_map(|entry| entry.formatted.as_ref()));
    assert!(texts.len() > 3);
    for text in texts {
        assert_eq!(text.lang, None, "{:?}", text.value);
    }
}

#[test]
fn label_texts_take_their_own_lang() {
    let cnd = cnd_for_example("lang.typ");
    assert_eq!(cnd.doc.lang.as_deref(), Some("en"));
    let mut langs: Vec<(&str, Option<&str>)> = all_nodes_full(&cnd)
        .into_iter()
        .flat_map(|node| node.texts())
        .map(|text| (text.value.as_str(), text.lang.as_deref()))
        .collect();
    langs.sort();
    assert_eq!(
        langs,
        [
            ("Languages", None),
            ("Mostly English words with un mot inside.", None),
            ("Terme", Some("fr")),
            ("Un auteur", Some("fr")),
            ("Une citation.", Some("fr")),
            ("Une définition.", Some("fr")),
            ("Une légende", Some("fr")),
            ("abcd abcd", Some("fr")),
        ]
    );
}
