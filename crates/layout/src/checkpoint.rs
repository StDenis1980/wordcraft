//! Where a layout pass can be taken up again: the state it carried into a body block, kept in the
//! layout cache for the next pass, so that a pass after an edit places only the blocks from a
//! page or two before the change on (see the roadmap, "Typing in very long documents"). One is
//! taken in front of the first block placed on each new page. Only documents [`plain`] allows are
//! resumed; every other pass lays everything out.
use super::ctx::{Ctx, Joining, PageKey};
use super::page::{PageBuilder, PbState};
use super::{Block, Document, LayoutOptions, Page, ViewMode};
use std::ops::Range;
use std::sync::Arc;
use wordcraft_doc::numbering::Counters;
use wordcraft_doc::section::{PageVAlign, SectionProps};
use wordcraft_doc::{Blocks, Settings};

/// The page builder without its pages, the walk state `Snap` keeps (and what it doesn't: the
/// look-ahead of a keep-with-next chain and the paragraph joined to the line above), and the page
/// being filled, in front of body block `block`.
#[derive(Clone, Debug)]
pub(crate) struct Checkpoint {
    pub(crate) block: usize,
    st: PbState,
    /// The pages before this one are in [`LastPass::pages`] and are done.
    pages: usize,
    last_page: Option<Page>,
    behind: usize,
    front: Vec<Range<usize>>,
    counters: Counters,
    eq_count: u32,
    page_field: u32,
    header_repeats: usize,
    chain_start: Option<(usize, Counters)>,
    chain_table: Option<(usize, u32, Counters, (u32, PageKey), f32)>,
    joined: Option<Joining>,
}

impl Checkpoint {
    /// The section the block is in.
    pub(crate) fn section(&self) -> usize {
        self.st.sect_idx
    }

    /// How many pages the builder had.
    pub(crate) fn pages(&self) -> usize {
        self.pages
    }

    /// The checkpoint as it is when the body has `by` more top-level blocks (or fewer) in front of it.
    pub(crate) fn shift_blocks(&mut self, by: isize) {
        let moved = |b: usize| (b as isize + by).max(0) as usize;
        self.block = moved(self.block);
        self.st.shift_blocks(by);
        if let Some(p) = &mut self.last_page {
            p.shift_blocks(by);
        }
        if let Some((b, _)) = &mut self.chain_start {
            *b = moved(*b);
        }
        if let Some((b, ..)) = &mut self.chain_table {
            *b = moved(*b);
        }
    }

    pub(crate) fn take(pb: &mut PageBuilder, ctx: &Ctx, block: usize) -> Self {
        let st = state_without_pages(pb);
        Checkpoint {
            block,
            st,
            pages: pb.st.pages.len(),
            last_page: pb.st.pages.last().cloned(),
            behind: pb.st.behind.last().copied().unwrap_or(0),
            front: pb.st.front.last().cloned().unwrap_or_default(),
            counters: ctx.counters.clone(),
            eq_count: ctx.eq_count,
            page_field: ctx.fields.page,
            header_repeats: ctx.header_repeats,
            chain_start: ctx.chain_start.clone(),
            chain_table: ctx.chain_table.clone(),
            joined: ctx.joined,
        }
    }

    /// Put the pass back as it was in front of `block`: the pages `last` laid out before this one,
    /// then the page as it was. `later` are the checkpoints that followed this one in `last`.
    /// What `last` laid out after is kept, to take up again where the new pass catches up with it.
    pub(crate) fn restore(self, last: LastPass, later: Vec<Checkpoint>, pb: &mut PageBuilder, ctx: &mut Ctx) -> OldTail {
        let n = self.pages.saturating_sub(1);
        let (mut pages, mut behind, mut front) = (last.pages, last.behind, last.front);
        let (tail_pages, tail_behind, tail_front) =
            (pages.split_off(n.min(pages.len())), behind.split_off(n.min(behind.len())), front.split_off(n.min(front.len())));
        if let Some(p) = self.last_page {
            pages.push(p);
            behind.push(self.behind);
            front.push(self.front);
        }
        pb.st = self.st;
        (pb.st.pages, pb.st.behind, pb.st.front) = (pages, behind, front);
        ctx.counters = self.counters;
        ctx.eq_count = self.eq_count;
        ctx.fields.page = self.page_field;
        ctx.header_repeats = self.header_repeats;
        ctx.chain_start = self.chain_start;
        ctx.chain_table = self.chain_table;
        ctx.joined = self.joined;
        OldTail {
            checkpoints: later,
            from: n,
            pages: tail_pages,
            behind: tail_behind,
            front: tail_front,
            end: last.end_st,
            same_from: usize::MAX,
            delta: 0,
        }
    }
}

/// The page builder's state without its pages (they would cost the whole document to copy).
pub(crate) fn state_without_pages(pb: &mut PageBuilder) -> PbState {
    let (pages, behind, front) = (std::mem::take(&mut pb.st.pages), std::mem::take(&mut pb.st.behind), std::mem::take(&mut pb.st.front));
    let st = pb.st.clone();
    (pb.st.pages, pb.st.behind, pb.st.front) = (pages, behind, front);
    st
}

/// What the last pass laid out after the checkpoint a pass was taken up from. When the new pass
/// reaches a checkpoint in the same state as one of these, in front of the same block, with the
/// blocks from there on the same, the rest of the last pass is what it would lay out: it takes
/// that over and stops.
pub(crate) struct OldTail {
    checkpoints: Vec<Checkpoint>,
    /// The page the tail's pages start at.
    from: usize,
    pages: Vec<Page>,
    behind: Vec<usize>,
    front: Vec<Vec<Range<usize>>>,
    /// The builder's state when the last pass had placed its last block.
    end: PbState,
    /// The first block from which on the body is the same blocks as it was.
    pub(crate) same_from: usize,
    /// How many more blocks the body has than it had: a block of the tail is at its old place
    /// plus this.
    pub(crate) delta: isize,
}

impl OldTail {
    /// Which of the tail's checkpoints `at` is the same as, if it is in front of the same block
    /// in the same state.
    pub(crate) fn matching(&self, at: &Checkpoint) -> Option<usize> {
        if at.block < self.same_from {
            return None;
        }
        let old = isize::try_from(at.block).ok()?.checked_sub(self.delta)?;
        let i = self.checkpoints.iter().position(|c| c.block as isize == old)?;
        let mut was = self.checkpoints[i].clone();
        was.shift_blocks(self.delta);
        (format!("{was:?}") == format!("{at:?}")).then_some(i)
    }

    /// Take over the rest of the last pass: its pages from the one `at` (the checkpoint that
    /// matched, already in `recorded`) is on, its state at the end, and its later checkpoints.
    pub(crate) fn splice(&mut self, i: usize, at_pages: usize, pb: &mut PageBuilder, recorded: &mut Vec<Checkpoint>) -> bool {
        let Some(k) = at_pages.checked_sub(1).and_then(|n| n.checked_sub(self.from)).filter(|k| *k <= self.pages.len()) else { return false };
        let n = at_pages - 1;
        let (mut pages, mut behind, mut front) =
            (std::mem::take(&mut pb.st.pages), std::mem::take(&mut pb.st.behind), std::mem::take(&mut pb.st.front));
        pages.truncate(n);
        behind.truncate(n);
        front.truncate(n);
        let mut tail: Vec<Page> = self.pages.drain(k..).collect();
        tail.iter_mut().for_each(|p| p.shift_blocks(self.delta));
        pages.extend(tail);
        behind.extend(self.behind.drain(k..));
        front.extend(self.front.drain(k..));
        pb.st = self.end.clone();
        pb.st.shift_blocks(self.delta);
        (pb.st.pages, pb.st.behind, pb.st.front) = (pages, behind, front);
        let delta = self.delta;
        recorded.extend(self.checkpoints.drain(i + 1..).map(|mut c| {
            c.shift_blocks(delta);
            c
        }));
        true
    }
}

/// What the last pass laid out, as it stood when the last block was placed, and what it depended
/// on besides the body's blocks.
pub(crate) struct LastPass {
    pub(crate) env: u64,
    pub(crate) rewrap: bool,
    pub(crate) settings: Settings,
    pub(crate) author: (Arc<str>, Arc<str>),
    pub(crate) sections: Vec<(usize, SectionProps)>,
    /// The room each section left for the body: top, first page's top, bottom, first page's bottom.
    pub(crate) tops: Vec<[f32; 4]>,
    pub(crate) notes_hash: u64,
    /// The paragraph the word being typed was in, by revision.
    pub(crate) typing: Option<u64>,
    pub(crate) body: Blocks,
    pub(crate) checkpoints: Vec<Checkpoint>,
    pub(crate) pages: Vec<Page>,
    pub(crate) behind: Vec<usize>,
    pub(crate) front: Vec<Vec<Range<usize>>>,
    /// Cache entries the pass used: more than this once the pass is resumed means stale ones.
    pub(crate) used: usize,
    /// The builder's state without its pages when the last block had been placed.
    pub(crate) end_st: PbState,
}

/// How many checkpoints earlier than the one in front of the changed block a pass starts from.
const BACK: usize = 1;

impl LastPass {
    /// Whether what this pass depended on besides the body's blocks is as it is now.
    pub(crate) fn matches(&self, doc: &Document, (env, notes_hash): (u64, u64), rewrap: bool, sections: &[(usize, &SectionProps)]) -> bool {
        // A section ends at the same block, or where it is now when blocks came or went before it.
        let delta = doc.body.len() as isize - self.body.len() as isize;
        self.env == env
            && self.notes_hash == notes_hash
            && self.rewrap == rewrap
            && self.settings == doc.settings
            && *self.author.0 == *doc.core.title
            && *self.author.1 == *doc.core.creator
            && self.sections.len() == sections.len()
            && self.sections.iter().zip(sections).all(|(a, b)| (a.0 == b.0 || b.0 as isize - a.0 as isize == delta) && a.1 == *b.1)
    }

    /// The first block from which on the body is the same blocks as the last pass had (as the
    /// last pass had them, moved by the second number: blocks added or removed in the middle).
    pub(crate) fn tail(&self, doc: &Document) -> (usize, isize) {
        let (old, new) = (&self.body, &doc.body);
        let delta = new.len() as isize - old.len() as isize;
        let same_front = old.iter().zip(new.iter()).take_while(|(a, b)| Arc::ptr_eq(a, b)).count();
        if same_front == old.len() && same_front == new.len() {
            return (0, 0);
        }
        let room = old.len().min(new.len()) - same_front;
        let same_back = old.iter().rev().zip(new.iter().rev()).take(room).take_while(|(a, b)| Arc::ptr_eq(a, b)).count();
        (new.len() - same_back, delta)
    }

    /// The checkpoint to take up the pass from: the last one in front of the first changed block
    /// (`keeps` says whether a block is kept with the next, so the blocks before it are placed
    /// knowing it), and one more before it.
    pub(crate) fn resume_point(&self, doc: &Document, opts: &LayoutOptions, keeps: impl Fn(usize) -> bool) -> Option<usize> {
        let mut changed = self.body.iter().zip(doc.body.iter()).position(|(a, b)| !Arc::ptr_eq(a, b)).unwrap_or(self.body.len().min(doc.body.len()));
        // The paragraph the word being typed is in has its squiggles drawn (or not) by it.
        let rev_at = |rev: u64| doc.body.iter().position(|b| matches!(&**b, Block::Para(p) if p.rev == rev));
        for rev in self.typing.into_iter().chain(opts.typing_word.map(|t| t.rev)) {
            // One that is gone was edited, and is among the changed blocks.
            changed = changed.min(rev_at(rev).unwrap_or(changed));
        }
        while changed > 0 && keeps(changed - 1) {
            changed -= 1;
        }
        let at = self.checkpoints.iter().rposition(|c| c.block <= changed)?;
        at.checked_sub(BACK)
    }
}

/// Whether a pass over a document with these sections can be resumed and recorded: print view,
/// sections of one column with no line numbers, vertical alignment or turned text. What the body
/// shows besides (page totals, floats above their anchors, text boxes, endnotes) is checked once
/// the blocks are placed, and a pass that finds any is done again in full.
pub(crate) fn plain(doc: &Document, opts: &LayoutOptions, sections: &[(usize, &SectionProps)]) -> bool {
    opts.view == ViewMode::Print
        && opts.outline.is_none()
        && !opts.comment_balloons
        && !opts.output_page_refs
        && !doc.settings.mirror_margins
        && !sections.is_empty()
        && sections.iter().all(|(_, sect)| {
            sect.columns.count <= 1
                && sect.line_numbers.is_none()
                && sect.valign == PageVAlign::Top
                && !sect.text_direction.is_turned()
                && sect.balance_columns != Some(true)
        })
}
