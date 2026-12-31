//! WordCraft's side of the built-in assistant (`craft-assist`): the adapter that lets the
//! assistant work on a copy of the open document, shows the result as a proposal and applies it
//! as one undo step.
//!
//! - [`WordWorkspace`] is the app's [`Workspace`]: it copies the open document and its selection
//!   into a [`WordDraft`], describes what changed, and accepts the draft into the open document.
//! - [`WordDraft`] is the tool table the model drives: the document tools of WordCraft's MCP
//!   server, held to the editing commands in [`ALLOWED_COMMANDS`], so the assistant cannot open,
//!   save, export or print files, change settings or run macros.
//! - [`policy`] says which tools are offered, which see only the selection, and which never run.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod diff;
mod draft;

pub use diff::describe_changes;
pub use draft::{ALLOWED_COMMANDS, WordDraft, app_info, policy, selection_chip};

use craft_assist::{Change, Workspace};
use wordcraft_engine::Session;

/// Turns an English template into the interface language. `{n}` and the like are filled after.
pub type Translate<'a> = &'a dyn Fn(&str) -> String;

/// The open document of a [`Session`], as the assistant works on it.
pub struct WordWorkspace<'a> {
    /// The session whose active document the assistant edits.
    pub session: &'a mut Session,
    tr: Translate<'a>,
}

impl<'a> WordWorkspace<'a> {
    /// A workspace over `session`; `tr` translates the proposal's wording (English is the key).
    pub fn new(session: &'a mut Session, tr: Translate<'a>) -> Self {
        Self { session, tr }
    }
}

impl Workspace for WordWorkspace<'_> {
    type Draft = WordDraft;

    fn draft(&mut self) -> Result<WordDraft, String> {
        Ok(WordDraft::new(self.session).translated(self.tr))
    }

    fn changes(&mut self, draft: &mut WordDraft) -> Vec<Change> {
        describe_changes(&draft.base_document(), &draft.session().doc, self.tr)
    }

    fn accept(&mut self, draft: WordDraft, label: &str) -> Result<(), String> {
        if draft.base_id() != self.session.document_id() {
            return Err((self.tr)("Another document is open now; ask again in the document the assistant worked on."));
        }
        if draft.base_rev() != self.session.rev() {
            return Err((self.tr)("The document changed while the assistant worked; ask again so it starts from the new text."));
        }
        let (doc, sel) = draft.into_result();
        self.session.replace_as_one_step(label, doc, sel);
        Ok(())
    }
}
