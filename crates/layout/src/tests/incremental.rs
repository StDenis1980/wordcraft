//! The groundwork for laying out only what an edit changes: an edit followed by a layout that keeps
//! the cache must give exactly the pages a fresh layout gives, edit after edit, and the state a
//! pass carries from one block to the next is listed, so a field added to it is noticed.
//! The roadmap ("Typing in very long documents") says why.
use crate::*;
use wordcraft_doc::{PartKind, Path, StoryRef, para_block};

fn document() -> Document {
    let text = (1..=140)
        .map(|i| format!("Paragraph {i} of text that is long enough to need a line or two when laid out on the page, and a few words more."))
        .collect::<Vec<_>>()
        .join("\n");
    let mut doc = Document::from_text(&text);
    super::in_wrap_test_font(&mut doc);
    doc
}

/// The pages as text: what tells two layouts apart.
fn shown(l: &DocLayout) -> String {
    format!("{:#?}", l.pages)
}

fn fresh(doc: &Document) -> String {
    shown(&layout(doc, &mut LayoutCache::new(), &LayoutOptions::default()))
}

fn edit_text(doc: &mut Document, block: usize, text: &str) {
    doc.body[block] = para_block(Paragraph::with_text(text, Default::default()));
}

/// One edit, then both layouts: the one that kept the cache from the layout before and a fresh one.
fn check(doc: &Document, warm: &mut LayoutCache, what: &str) {
    let kept = shown(&layout(doc, warm, &LayoutOptions::default()));
    assert!(kept == fresh(doc), "{what}: the layout that kept the cache differs from a fresh one");
}

#[test]
fn edits_one_after_another_lay_out_as_a_fresh_layout_does() {
    let mut doc = document();
    let mut warm = LayoutCache::new();
    check(&doc, &mut warm, "the start");
    let pages = layout(&doc, &mut warm, &LayoutOptions::default()).pages.len();
    assert!(pages >= 3, "the fixture needs several pages: {pages}");

    // A longer paragraph in the middle, one line shorter again, an empty one.
    let resumes = warm.resumes;
    edit_text(&mut doc, 70, &"much longer text ".repeat(60));
    check(&doc, &mut warm, "a paragraph that grows by many lines");
    assert!(warm.resumes > resumes, "an edit in the middle of a plain document takes the pass up from a checkpoint");
    edit_text(&mut doc, 70, "short");
    check(&doc, &mut warm, "the same paragraph shortened");
    edit_text(&mut doc, 3, "");
    check(&doc, &mut warm, "an emptied paragraph near the start");
    // Paragraphs added and removed move everything after them.
    doc.insert_block(StoryRef::Body, &Path::top(40), Block::Para(Paragraph::with_text("inserted", Default::default()))).unwrap();
    check(&doc, &mut warm, "a paragraph inserted");
    doc.body.remove(100);
    check(&doc, &mut warm, "a paragraph removed");
    // A page break before a paragraph, a heading that keeps with the next one, a table.
    if let Some(Block::Para(p)) = doc.body.get_mut(20).map(Arc::make_mut) {
        p.props.page_break_before = Some(true);
        // As every edit through the engine does: the cache keys paragraphs by revision.
        p.touch();
    }
    check(&doc, &mut warm, "a page break before a paragraph");
    if let Some(Block::Para(p)) = doc.body.get_mut(55).map(Arc::make_mut) {
        p.props.keep_next = Some(true);
        p.touch();
    }
    edit_text(&mut doc, 54, &"fills the page ".repeat(120));
    check(&doc, &mut warm, "keep with next at a page's end");
    doc.insert_block(StoryRef::Body, &Path::top(90), Block::Table(wordcraft_doc::Table::new(3, 2, 300.0))).unwrap();
    check(&doc, &mut warm, "a table inserted");
    // Undone the way the editor does: the earlier blocks come back.
    let before = doc.body.to_vec();
    edit_text(&mut doc, 10, "typed");
    check(&doc, &mut warm, "a word typed");
    doc.body = before;
    check(&doc, &mut warm, "the edit undone");
}

/// Typing in the middle of a document, a character at a time, across the line that wraps and the
/// page that fills: each layout takes the pass up from a checkpoint and gives the pages a fresh
/// layout gives.
#[test]
fn typing_in_the_middle_resumes_every_time() {
    let mut doc = document();
    let mut warm = LayoutCache::new();
    check(&doc, &mut warm, "the start");
    let mut text = String::from("Typed paragraph");
    let resumes = warm.resumes;
    for i in 0..40 {
        text.push_str(if i % 7 == 6 { " word" } else { "x" });
        edit_text(&mut doc, 100, &text);
        check(&doc, &mut warm, "a character typed");
    }
    assert_eq!(warm.resumes - resumes, 40, "every layout after the first edit resumes");
    assert!(warm.splices >= 20, "most of them catch up with the last pass at the next page and stop: {}", warm.splices);
    // The way the editor lays out while typing: the word being typed has no spelling squiggle, and
    // the one typed in before is drawn with it again.
    let resumes = warm.resumes;
    for (block, text) in [(100, "typed on"), (30, "and in another paragraph"), (30, "and in another paragraph, more")] {
        edit_text(&mut doc, block, text);
        let Some(Block::Para(p)) = doc.body.get(block).map(|b| &**b) else { panic!("a paragraph") };
        let opts = LayoutOptions { typing_word: Some(TypingWord { rev: p.rev, start: 0, end: 3 }), proofing: true, ..Default::default() };
        let kept = shown(&layout(&doc, &mut warm, &opts));
        assert!(kept == shown(&layout(&doc, &mut LayoutCache::new(), &opts)), "typing word in block {block}");
    }
    assert!(warm.resumes > resumes, "typing with a word being typed resumes too");
    // Near the start of the document the pass starts again from the first block: no checkpoint
    // is behind it.
    let resumes = warm.resumes;
    edit_text(&mut doc, 1, "typed near the start");
    check(&doc, &mut warm, "an edit near the start");
    assert_eq!(warm.resumes, resumes, "no checkpoint to take up from");
    // The end of the document.
    let last = doc.body.len() - 1;
    for i in 0..5 {
        edit_text(&mut doc, last, &format!("the last paragraph, edit {i}"));
        check(&doc, &mut warm, "an edit at the end");
    }
}

/// A table of contents and cross references after the edit: their page numbers come from where the
/// bookmarks fall, so an edit that moves the bookmark to another page has to change them although
/// the blocks that show them did not change. A footer's reference counts too.
#[test]
fn page_references_in_the_unchanged_tail_follow_a_shift_of_pages() {
    let field =
        |instr: &str| InlineObject::Field { instr: instr.into(), result: "9".into(), locked: false, dirty: false, code: false, form: String::new() };
    let mut doc = document();
    // Bookmarked heading in the middle; references before it, right after it and at the very end.
    doc.para_mut(StoryRef::Body, &Path::top(60))
        .unwrap()
        .insert_object(0, InlineObject::BookmarkStart { name: "_Toc1".into() }, &Default::default())
        .unwrap();
    for i in [5, 61, 139] {
        let p = doc.para_mut(StoryRef::Body, &Path::top(i)).unwrap();
        let n = p.len();
        p.insert_object(n, field("PAGEREF _Toc1 \\h"), &Default::default()).unwrap();
    }
    let mut fp = Paragraph::new();
    fp.insert_object(0, field("PAGEREF _Toc1"), &Default::default()).unwrap();
    doc.last_section.footers.default = Some(doc.add_part(PartKind::Footer, vec![para_block(fp)]));
    for (name, opts) in [("on screen", LayoutOptions::default()), ("in output", LayoutOptions { output_page_refs: true, ..Default::default() })] {
        let mut doc = doc.clone();
        let mut warm = LayoutCache::new();
        let kept = |doc: &Document, warm: &mut LayoutCache| shown(&layout(doc, warm, &opts));
        let fresh = |doc: &Document| shown(&layout(doc, &mut LayoutCache::new(), &opts));
        assert!(kept(&doc, &mut warm) == fresh(&doc), "{name}: the start");
        let mut seen = std::collections::HashSet::new();
        // Many lines more before the bookmark push it to a later page; then fewer; a few
        // characters typed in the paragraph between the references and the end.
        for (block, text) in
            [(30, "much longer text ".repeat(120)), (30, "short".into()), (30, "much longer text ".repeat(300)), (100, "typed".into())]
        {
            edit_text(&mut doc, block, &text);
            let last = fresh(&doc);
            assert!(kept(&doc, &mut warm) == last, "{name}: block {block} set to {} characters", text.len());
            seen.insert(last.clone());
        }
        assert!(seen.len() >= 3, "{name}: the edits change what is shown");
        // Output fills in the references after the body is placed, so it lays out in full.
        assert_eq!(warm.resumes > 0, !opts.output_page_refs, "{name}: resumes {}", warm.resumes);
    }
}

/// Every field of the page builder and of the layout context. Resuming a pass in the middle has to
/// restore each one that changes from block to block, or know that it doesn't. Adding a field
/// breaks this build: decide there, and in the checkpoint, which kind it is.
#[test]
fn the_state_a_pass_carries_is_listed() {
    let _listed = |c: &crate::ctx::Ctx, b: &crate::page::PageBuilder| {
        let crate::ctx::Ctx {
            doc: _,
            numbering: _,
            cache: _,
            opts: _,
            counters: _,
            para_memo: _,
            chain_start: _,
            chain_table: _,
            num_log: _,
            fields: _,
            notes_hash: _,
            numbers: _,
            eq_count: _,
            boxes: _,
            chains: _,
            cell_pages: _,
            grid: _,
            hide_deleted: _,
            uses_totals: _,
            track_totals: _,
            pct_base: _,
            quiet_marks: _,
            joined: _,
            stacked_marks: _,
            mirror: _,
            table_keys: _,
            pin: _,
            footer_wraps: _,
            header_tables: _,
            fitted: _,
            floats_above: _,
            hf: _,
            alphas: _,
            header_repeats: _,
        } = c;
        let crate::page::PageBuilder { sect: _, early: _, st } = b;
        let crate::page::PbState {
            pages: _,
            page_format: _,
            sect_idx: _,
            col: _,
            cols: _,
            y: _,
            top: _,
            page_top: _,
            bottom: _,
            number: _,
            web: _,
            notes: _,
            carry: _,
            mark_floor: _,
            orig_bottom: _,
            prev: _,
            after_break_mark: _,
            prev_at_top: _,
            joint: _,
            next_starts_page: _,
            restart_at: _,
            excl: _,
            float_tables: _,
            line_no: _,
            page_items_start: _,
            block_marks: _,
            page_valign: _,
            seps: _,
            para_end: _,
            behind: _,
            front: _,
            max_y: _,
            content_bottom: _,
            balance: _,
            relaxed: _,
            col_break_page: _,
            sect_beneath: _,
            beneath: _,
            foot_top: _,
            leading_floor: _,
            seeded: _,
            framed: _,
            settle: _,
            column_lines: _,
            frame_column: _,
            frame_above: _,
        } = st;
    };
}
