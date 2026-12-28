//! The title a table of contents gets is not numbered as the headings are.

use serde_json::json;

use crate::Session;

#[test]
fn the_title_of_a_table_of_contents_takes_no_number_from_the_headings_list() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Chapter one\nChapter two"));
    for h in ["Chapter one", "Chapter two"] {
        s.run("select.text", &json!({"text": h})).unwrap();
        s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    }
    s.run("list.multilevelPreset", &json!({"preset": "headings"})).unwrap();
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("references.toc", &json!({})).unwrap();
    let styles = &s.doc.styles;
    let heading = styles.resolve_para(&wordcraft_doc::props::ParaProps { style: Some("Heading1".into()), ..Default::default() });
    assert!(heading.numbering.is_some_and(|n| n.num != 0), "the headings are numbered");
    let title = styles.resolve_para(&wordcraft_doc::props::ParaProps { style: Some("TOCHeading".into()), ..Default::default() });
    assert!(title.numbering.is_none_or(|n| n.num == 0), "the title of the table of contents is not");
}
