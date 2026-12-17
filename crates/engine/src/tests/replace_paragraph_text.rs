//! tintaoffice-web#67: `edit.replaceParagraphText` replaces one paragraph's text anywhere
//! (body, table cell, header) without touching its paragraph mark, so paragraphs never merge.

use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::{Block, Paragraph, PartKind, Path, Pos, StoryRef};

use crate::{Selection, Session};

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// A heading, a paragraph with a bold word in the middle, a 2 x 2 table, and a header; the
/// returned id is the header part.
fn doc() -> (Session, u32) {
    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "text.insert", json!({"text": "Title"}));
    run(&mut s, "para.style", json!({"style": "Heading1"}));
    run(&mut s, "text.insert", json!({"text": "\nalpha beta gamma\n", "paragraphs": true}));
    run(&mut s, "insert.table", json!({"rows": 2, "cols": 2}));
    s.sel = Selection { anchor: Pos::body(1, 6), focus: Pos::body(1, 10) };
    run(&mut s, "format.bold", json!({}));
    let header = s.doc.add_part(PartKind::Header, vec![Arc::new(Block::Para(Paragraph::with_text("head", Default::default())))]);
    (s, header)
}

fn body_paragraphs(s: &Session) -> usize {
    s.doc.body.iter().filter(|b| b.as_para().is_some()).count()
}

fn style_of(s: &Session, story: StoryRef, path: &[u32]) -> Option<String> {
    s.doc.para(story, &Path(path.to_vec())).and_then(|p| p.props.style.clone())
}

#[test]
fn replaces_body_cell_and_header_paragraphs_without_merging() {
    let (mut s, header) = doc();
    let blocks = s.doc.body.len();
    let heading_style = style_of(&s, StoryRef::Body, &[0]);

    let r = run(&mut s, "edit.replaceParagraphText", json!({"path": [1], "text": "new middle"}));
    assert_eq!(r["replaced"], true);
    assert_eq!(r["old"], "alpha beta gamma");
    run(&mut s, "edit.replaceParagraphText", json!({"path": [0], "text": "New title"}));
    let cell = [2, 1, 0, 0];
    run(&mut s, "edit.replaceParagraphText", json!({"path": cell, "text": "in a cell"}));
    let r = run(&mut s, "edit.replaceParagraphText", json!({"path": [0], "story": {"part": header}, "text": "new head"}));
    assert_eq!(r["old"], "head");

    assert_eq!(s.doc.body.len(), blocks, "no paragraph merged or split");
    assert_eq!(s.doc.para(StoryRef::Body, &Path(vec![0])).unwrap().plain_text(), "New title");
    assert_eq!(s.doc.para(StoryRef::Body, &Path(vec![1])).unwrap().plain_text(), "new middle");
    assert_eq!(s.doc.para(StoryRef::Body, &Path(cell.to_vec())).unwrap().plain_text(), "in a cell");
    assert_eq!(s.doc.para(StoryRef::Part(header), &Path(vec![0])).unwrap().plain_text(), "new head");
    assert_eq!(style_of(&s, StoryRef::Body, &[0]), heading_style, "paragraph style stays");
}

#[test]
fn mixed_formatting_takes_the_first_letters_and_one_undo_restores() {
    let (mut s, _) = doc();
    let before = s.doc.para(StoryRef::Body, &Path(vec![1])).unwrap().clone();
    run(&mut s, "edit.replaceParagraphText", json!({"path": [1], "text": "replaced"}));
    let p = s.doc.para(StoryRef::Body, &Path(vec![1])).unwrap();
    assert!((0..p.text.len()).all(|i| p.props_of_char(i).bold != Some(true)), "first letter wasn't bold, so none is");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.doc.para(StoryRef::Body, &Path(vec![1])).unwrap(), &before, "one undo step");
}

#[test]
fn empty_text_empties_the_paragraph_and_empty_paragraphs_fill() {
    let (mut s, _) = doc();
    let n = body_paragraphs(&s);
    run(&mut s, "edit.replaceParagraphText", json!({"path": [1], "text": ""}));
    assert_eq!(s.doc.para(StoryRef::Body, &Path(vec![1])).unwrap().plain_text(), "");
    run(&mut s, "edit.replaceParagraphText", json!({"path": [1], "text": "again"}));
    assert_eq!(s.doc.para(StoryRef::Body, &Path(vec![1])).unwrap().plain_text(), "again");
    assert_eq!(body_paragraphs(&s), n);
}

#[test]
fn bad_input_is_an_error_and_changes_nothing() {
    let (mut s, _) = doc();
    let before = s.doc.body.clone();
    for v in [
        json!({"text": "x"}),
        json!({"path": [99], "text": "x"}),
        json!({"path": [2], "text": "x"}),
        json!({"path": [1, 1], "text": "x"}),
        json!({"path": [1], "text": "two\nlines"}),
        json!({"path": [1]}),
        json!({"path": [1], "story": {"part": 4242}, "text": "x"}),
        json!({"path": "1", "text": "x"}),
    ] {
        assert!(s.run("edit.replaceParagraphText", &v).is_err(), "{v}");
    }
    assert_eq!(s.doc.body, before);
}

#[test]
fn inspect_lists_the_paths_the_command_takes() {
    let (mut s, header) = doc();
    let r = run(&mut s, "document.inspect", json!({}));
    let table = r["blocks"].as_array().unwrap().iter().find(|b| b["type"] == "table").unwrap();
    let paths: Vec<&Value> = table["cellParagraphs"].as_array().unwrap().iter().map(|p| &p["path"]).collect();
    assert!(paths.contains(&&json!([2, 1, 1, 0])));
    let part = r["parts"].as_array().unwrap().iter().find(|p| p["id"] == header).unwrap();
    assert_eq!(part["paragraphs"][0]["path"], json!([0]));
}
