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

/// The value and `lang` of every text, in reading order.
fn text_langs(cnd: &typst_cnd::Cnd) -> Vec<(String, Option<String>)> {
    all_nodes_full(cnd)
        .into_iter()
        .flat_map(|node| node.texts())
        .map(|text| (text.value.clone(), text.lang.clone()))
        .collect()
}

#[test]
fn an_inline_foreign_phrase_does_not_make_the_document_language() {
    let cnd = cnd_for_example("lang_inline_foreign.typ");
    assert_eq!(cnd.doc.lang.as_deref(), Some("en"));
    for (value, lang) in text_langs(&cnd) {
        assert_eq!(lang, None, "{value:?} inherits the document's language");
    }
}

#[test]
fn the_document_language_is_the_majority_one_when_none_is_set() {
    let cnd = cnd_for_example("lang_majority.typ");
    assert_eq!(cnd.doc.lang.as_deref(), Some("fr"));
    assert_eq!(
        text_langs(&cnd),
        [
            ("An English opening with one Wort.".into(), Some("en".into())),
            (
                "Un long paragraphe en français, avec bien plus de mots que l\u{2019}ouverture."
                    .into(),
                None
            ),
            ("Un second paragraphe en français, lui aussi assez long.".into(), None),
        ]
    );
}

#[test]
fn a_language_set_before_any_content_is_the_document_language() {
    let cnd = cnd_for_example("lang_set_before_content.typ");
    assert_eq!(cnd.doc.lang.as_deref(), Some("fr"));
    assert_eq!(
        text_langs(&cnd),
        [
            ("Titre".into(), None),
            (
                "A long English paragraph, with many more words than the French heading."
                    .into(),
                Some("en".into())
            ),
            ("A second English paragraph, quite long as well.".into(), Some("en".into())),
        ]
    );
}

#[test]
fn a_language_a_template_sets_first_is_the_document_language() {
    let cnd = cnd_for_example("lang_template.typ");
    assert_eq!(cnd.doc.lang.as_deref(), Some("de"));
    assert_eq!(
        text_langs(&cnd),
        [
            ("Ein kurzer Satz.".into(), None),
            (
                "A long English paragraph, with many more words than the German one."
                    .into(),
                Some("en".into())
            ),
        ]
    );
}

#[test]
fn an_opening_foreign_phrase_does_not_make_the_document_language() {
    let cnd = cnd_for_example("lang_opening_phrase.typ");
    assert_eq!(cnd.doc.lang.as_deref(), Some("en"));
    for (value, lang) in text_langs(&cnd) {
        assert_eq!(lang, None, "{value:?} inherits the document's language");
    }
}
