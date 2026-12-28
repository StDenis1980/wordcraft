//! Where a layout pass can be taken up again: the state it carried into a body block, kept in the
//! layout cache for the next pass (the first step of laying out only what an edit changes; nothing
//! reads these yet). One is taken in front of the first block placed on each new page.
use super::ctx::Ctx;
use super::page::{PageBuilder, PbState};
use wordcraft_doc::numbering::Counters;

/// The page builder without its pages, and the walk state `Snap` keeps, in front of body block
/// `block` of section `section`.
pub(crate) struct Checkpoint {
    pub(crate) block: usize,
    pub(crate) section: usize,
    pub(crate) st: PbState,
    pub(crate) pages: usize,
    pub(crate) items: usize,
    pub(crate) behind: usize,
    pub(crate) counters: Counters,
    pub(crate) eq_count: u32,
    pub(crate) page_field: u32,
    pub(crate) boxes: usize,
    pub(crate) header_repeats: usize,
}

impl Checkpoint {
    pub(crate) fn take(pb: &mut PageBuilder, ctx: &Ctx, block: usize, section: usize) -> Self {
        // The pages stay out of the copy, as in `Snap`: it would cost the whole document.
        let (pages, behind, front) = (std::mem::take(&mut pb.st.pages), std::mem::take(&mut pb.st.behind), std::mem::take(&mut pb.st.front));
        let st = pb.st.clone();
        (pb.st.pages, pb.st.behind, pb.st.front) = (pages, behind, front);
        Checkpoint {
            block,
            section,
            st,
            pages: pb.st.pages.len(),
            items: pb.st.pages.last().map_or(0, |p| p.items.len()),
            behind: pb.st.behind.last().copied().unwrap_or(0),
            counters: ctx.counters.clone(),
            eq_count: ctx.eq_count,
            page_field: ctx.fields.page,
            boxes: ctx.boxes.total(),
            header_repeats: ctx.header_repeats,
        }
    }
}
