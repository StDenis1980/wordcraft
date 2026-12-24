//! Paragraph style chains are resolved once per layout pass ([`Ctx::resolve_para`]), and a change to
//! the style sheet shows in the next pass even when the layout cache is kept.
use crate::*;
use wordcraft_doc::resolve::ParaStyleMemo;

fn long_doc() -> Document {
    let text = (1..=80)
        .map(|i| format!("Paragraph {i} of text that is long enough to need a line or two when laid out on the page."))
        .collect::<Vec<_>>()
        .join("\n");
    let mut doc = Document::from_text(&text);
    super::in_wrap_test_font(&mut doc);
    doc
}

fn pages_of(doc: &Document, cache: &mut LayoutCache) -> usize {
    layout(doc, cache, &LayoutOptions::default()).pages.len()
}

/// A style change between two passes that share a layout cache changes the second pass as much as
/// it would a fresh layout.
#[test]
fn a_style_change_shows_in_the_next_pass_that_keeps_the_cache() {
    let mut doc = long_doc();
    let mut warm = LayoutCache::new();
    let before = pages_of(&doc, &mut warm);
    assert!(before >= 2, "the fixture needs more than one page");

    // The editor keeps the earlier sheet in its undo history, so a change makes a new one.
    let history = doc.styles.clone();
    Arc::make_mut(&mut doc.styles).default_para.space_after = Some(60.0);
    let after_warm = pages_of(&doc, &mut warm);
    let after_cold = pages_of(&doc, &mut LayoutCache::new());
    assert!(after_cold > before, "more space after each paragraph makes more pages: {before} -> {after_cold}");
    assert_eq!(after_warm, after_cold, "a kept cache lays out the changed styles the same as a fresh one");

    // Back again: the same.
    doc.styles = history;
    assert_eq!(pages_of(&doc, &mut warm), before);
}

/// The memo gives what resolving the paragraph from scratch gives, for the styles the document has,
/// one it doesn't, and direct formatting over them.
#[test]
fn memoised_resolution_matches_resolving_from_scratch() {
    let mut doc = long_doc();
    for id in ["Heading1", "Title", "ListParagraph", "NoSuchStyle"] {
        let mut p = wordcraft_doc::props::ParaProps { style: Some(id.into()), ..Default::default() };
        let memo = ParaStyleMemo::default();
        // Twice: the second answer comes from the memo.
        for _ in 0..2 {
            assert_eq!(
                serde_json::to_value(doc.styles.resolve_para_memo(&p, &memo)).unwrap(),
                serde_json::to_value(doc.styles.resolve_para(&p)).unwrap(),
                "{id}"
            );
        }
        p.space_before = Some(7.0);
        p.tabs = Some(vec![]);
        assert_eq!(
            serde_json::to_value(doc.styles.resolve_para_memo(&p, &memo)).unwrap(),
            serde_json::to_value(doc.styles.resolve_para(&p)).unwrap(),
            "{id} with direct formatting"
        );
    }
    // A memo is for one style sheet: a fresh one after a change sees it.
    let p = wordcraft_doc::props::ParaProps::default();
    let old = ParaStyleMemo::default();
    let _ = doc.styles.resolve_para_memo(&p, &old);
    Arc::make_mut(&mut doc.styles).default_para.space_after = Some(33.0);
    assert_eq!(doc.styles.resolve_para_memo(&p, &ParaStyleMemo::default()).space_after, 33.0);
}
