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

/// A document with sections: the body is cut at paragraphs 45 and 95, the first break starting a
/// new page with other margins, the second continuing on the same page.
fn sectioned() -> Document {
    let mut doc = document();
    for (block, start, left) in [(45, SectionStart::NextPage, 72.0), (95, SectionStart::Continuous, 108.0)] {
        if let Some(Block::Para(p)) = doc.body.get_mut(block).map(Arc::make_mut) {
            let mut sect = SectionProps { start, margin_left: left, ..Default::default() };
            sect.start = start;
            p.section = Some(Box::new(sect));
            p.touch();
        }
    }
    doc.last_section.start = SectionStart::NextPage;
    doc.last_section.margin_left = 90.0;
    doc
}

/// A document where paragraphs after the edits below have a hidden paragraph mark (the next one goes
/// on from their last line) or float beside the text they are anchored to in a frame the next one
/// has too, tall enough to run over a page: the state in front of a page then holds both.
fn decorated() -> Document {
    use wordcraft_doc::props::TextFrame;
    let mut doc = document();
    for (block, slot) in doc.body.iter_mut().enumerate().take(140).skip(60) {
        let mut para = Paragraph::with_text(
            &format!("Paragraph {block}, {}", "more text that goes on and on ".repeat(if block % 4 == 0 { 40 } else { 10 })),
            Default::default(),
        );
        let p = &mut para;
        if block % 4 == 0 {
            p.mark.hidden = Some(true);
        } else if block % 4 == 2 {
            p.props.frame = Some(TextFrame {
                w: Some(40.0),
                x_align: Some("right".into()),
                y: 0.05,
                h_anchor: "margin".into(),
                v_anchor: "text".into(),
                wrap: "around".into(),
                ..Default::default()
            });
        }
        *slot = para_block(para);
    }
    doc
}

/// A document in two columns, and one whose sections have two and three columns (the middle one
/// continues on the same page, so the columns before it are balanced).
fn columned() -> Document {
    use wordcraft_doc::section::Columns;
    let mut doc = document();
    doc.last_section.columns = Columns { count: 2, space: 24.0, separator: true, widths: Vec::new() };
    doc
}

fn columned_sections() -> Document {
    use wordcraft_doc::section::Columns;
    let mut doc = sectioned();
    for block in [45, 95] {
        if let Some(Block::Para(p)) = doc.body.get_mut(block).map(Arc::make_mut)
            && let Some(sect) = p.section.as_mut()
        {
            sect.columns = Columns { count: if block == 45 { 3 } else { 2 }, space: 18.0, ..Default::default() };
            p.touch();
        }
    }
    doc.last_section.columns = Columns { count: 2, space: 24.0, ..Default::default() };
    doc
}

/// A document with a footnote in every fifth paragraph.
fn footnoted() -> Document {
    let mut doc = document();
    for block in (2..doc.body.len()).step_by(5).rev() {
        let note = Paragraph::with_text(&format!("Note for paragraph {block}, with a few words."), Default::default());
        let id = doc.add_part(wordcraft_doc::PartKind::Footnote, vec![para_block(note)]);
        let at = wordcraft_doc::Pos::body(block, 9);
        let object = wordcraft_doc::para::InlineObject::NoteRef { kind: wordcraft_doc::para::NoteKind::Footnote, id, custom: String::new() };
        doc.insert_object(&at, object, &Default::default()).unwrap();
    }
    doc
}

/// Edits in each section of a document, and in a document with footnotes, lay out as a fresh
/// layout does, and are taken up from a checkpoint (and caught up) where the document allows.
#[test]
fn sections_and_footnotes_resume_too() {
    for (what, mut doc) in [("sections", sectioned()), ("footnotes", footnoted()), ("columns", columned()), ("column sections", columned_sections())]
    {
        let mut warm = LayoutCache::new();
        check(&doc, &mut warm, what);
        if what == "sections" {
            let l = layout(&doc, &mut warm, &LayoutOptions::default());
            assert!(l.pages.iter().any(|p| p.section == 2), "the fixture has three sections");
        }
        let (resumes, splices) = (warm.resumes, warm.splices);
        for (i, block) in [60, 61, 110, 111, 30, 120, 121, 75, 76].into_iter().enumerate() {
            edit_text(&mut doc, block, &format!("typed {i} in block {block}"));
            check(&doc, &mut warm, &format!("{what}: an edit in block {block}"));
        }
        assert!(warm.resumes - resumes >= 5, "{what}: most edits resume ({} of 9)", warm.resumes - resumes);
        assert!(warm.splices > splices, "{what}: some catch up with the last pass");
    }
}

/// A table of contents and cross references after the edit: their page numbers come from where the
/// bookmarks fall, so an edit that moves the bookmark to another page has to change them although
/// the blocks that show them did not change. A footer's reference counts too.
#[test]
fn page_references_in_the_unchanged_tail_follow_a_shift_of_pages() {
    let field =
        |instr: &str| InlineObject::Field { instr: instr.into(), result: "9".into(), locked: false, dirty: false, code: false, form: String::new() };
    for (what, base) in [("plain", document()), ("sections", sectioned()), ("footnotes", footnoted()), ("columns", columned())] {
        page_references_follow(what, base, &field);
    }
}

fn page_references_follow(what: &str, mut doc: Document, field: &dyn Fn(&str) -> InlineObject) {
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
        assert!(kept(&doc, &mut warm) == fresh(&doc), "{what} {name}: the start");
        let mut seen = std::collections::HashSet::new();
        // Many lines more before the bookmark push it to a later page; then fewer; a few
        // characters typed in the paragraph between the references and the end.
        for (block, text) in
            [(30, "much longer text ".repeat(120)), (30, "short".into()), (30, "much longer text ".repeat(300)), (100, "typed".into())]
        {
            edit_text(&mut doc, block, &text);
            let last = fresh(&doc);
            assert!(kept(&doc, &mut warm) == last, "{what} {name}: block {block} set to {} characters", text.len());
            seen.insert(last.clone());
        }
        assert!(seen.len() >= 3, "{what} {name}: the edits change what is shown");
        // Output fills in the references after the body is placed, so it lays out in full.
        assert_eq!(warm.resumes > 0, !opts.output_page_refs, "{what} {name}: resumes {}", warm.resumes);
    }
}

/// Enter, Backspace and a paste in the middle of a document add and remove blocks: the pages after
/// them come from the last pass, moved to their new blocks, and are what a fresh layout gives.
#[test]
fn blocks_added_and_removed_in_the_middle_splice_too() {
    use wordcraft_doc::Pos;
    for (what, base) in
        [("plain", document()), ("sections", sectioned()), ("footnotes", footnoted()), ("decorated", decorated()), ("columns", columned())]
    {
        let mut doc = base;
        let mut warm = LayoutCache::new();
        check(&doc, &mut warm, what);
        let mut caught_up = 0;
        // The decorated document is slow to lay out.
        let rounds = if what == "decorated" { 2 } else { 4 };
        for round in 0..rounds {
            // Enter in the middle of a paragraph, then typing on in the new one.
            let at = 20 + round * 12;
            let splices = warm.splices;
            doc.split_paragraph(&Pos::body(at, 30)).unwrap();
            check(&doc, &mut warm, &format!("{what}: Enter in block {at}"));
            caught_up += usize::from(warm.splices > splices);
            let splices = warm.splices;
            edit_text(&mut doc, at + 1, &format!("typed in the new paragraph {round}"));
            check(&doc, &mut warm, &format!("{what}: typing in block {}", at + 1));
            caught_up += usize::from(warm.splices > splices);
            // Typing further down, where the pass resumes from a checkpoint the splice moved.
            edit_text(&mut doc, 105 + round, &format!("typed further down {round}"));
            check(&doc, &mut warm, &format!("{what}: typing in block {} after an Enter", 105 + round));
            // Backspace at its start: the two are one again.
            let end = doc.body[at].as_para().map_or(0, |p| p.len());
            doc.delete_range(&Pos::body(at, end), &Pos::body(at + 1, 0)).unwrap();
            check(&doc, &mut warm, &format!("{what}: Backspace in block {}", at + 1));
            // Three paragraphs pasted, and one removed.
            for i in 0..3 {
                let para = Paragraph::with_text(&format!("pasted {i} ").repeat(30), Default::default());
                doc.insert_block(StoryRef::Body, &Path::top(at + 2 + i), Block::Para(Arc::new(para).as_ref().clone())).unwrap();
            }
            check(&doc, &mut warm, &format!("{what}: paste at block {}", at + 2));
            doc.remove_block(StoryRef::Body, &Path::top(at + 3)).unwrap();
            check(&doc, &mut warm, &format!("{what}: a block removed at {}", at + 3));
        }
        // The pages after an Enter, and after the typing that follows it, are the last pass's moved by
        // a block. (A paste or Backspace changes the pages after it, so they are laid out as they come
        // until the two passes meet again, if they do.)
        assert!(caught_up >= rounds * 3 / 2, "{what}: Enter and typing after it catch up with the last pass ({caught_up} of {})", rounds * 2);
    }
}

/// Every field of the page builder and of the layout context (the ones that name a body block are
/// `column_lines.first_block`, `frame_above` and `joint.next`, moved by `PbState::shift_blocks`). Resuming a pass in the middle has to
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
