//! The copy of the document the assistant edits, and the tools it may call on it.

use std::collections::BTreeSet;

use craft_assist::{AppInfo, Chip, Policy};
use craft_mcp_server::{Effect, Tools, tool};
use serde_json::{Value, json};
use wordcraft_doc::Document;
use wordcraft_engine::command_access::CommandAllowlist;
use wordcraft_engine::{Selection, Session};
use wordcraft_mcp::Headless;
use wordcraft_mcp::tools::{call_tool, tool_definitions};

/// The commands the assistant may run, by id or `group.*`. Editing the text, its formatting,
/// paragraphs, tables, lists and styles, selecting, replacing, and review marks; no file, view,
/// print, export, settings, macro or developer commands.
pub const ALLOWED_COMMANDS: &str = "
text.* para.* format.* table.* list.* styles.* select.* review.*
edit.undo edit.redo edit.cut edit.copy edit.paste edit.pasteText edit.find edit.findNext edit.findPrevious
edit.replace edit.replaceAll edit.replaceParagraphText
insert.link insert.removeLink insert.symbol insert.pageBreak insert.horizontalLine insert.dateTime insert.spreadsheet
document.selection document.text document.paragraph
";

/// The MCP tools offered, by name. The rest (open, save, render, windows, clicks and keys) are
/// not offered. `get_selection` is the assistant's own.
const OFFERED: &[&str] = &[
    "list_commands",
    "execute",
    "insert_table",
    "batch",
    "type_text",
    "select_text",
    "get_text",
    "inspect_document",
    "get_selection",
    "replace_selection",
];

/// Offered even without "whole document": they only see the selection.
const SELECTION_READS: &[&str] = &["get_selection", "list_commands"];

/// The assistant's rules for WordCraft's tools.
pub fn policy() -> Policy {
    let set = |names: &[&str]| names.iter().map(|n| (*n).to_string()).collect::<BTreeSet<_>>();
    Policy {
        hidden: set(&[
            "new_document",
            "open_document",
            "save_document",
            "list_documents",
            "render_page",
            "screenshot",
            "click",
            "key",
            "ui_inspect",
            "parity",
        ]),
        always_ask: BTreeSet::new(),
        selection_reads: set(SELECTION_READS),
    }
}

/// Who the assistant works for, with the interface language's English name.
pub fn app_info(language: &str) -> AppInfo {
    AppInfo { name: "Tinta Texto".into(), language: language.into() }
}

/// The context chip for the selected text, `None` when nothing is selected. `tr` translates
/// "Selection: {n} words".
pub fn selection_chip(session: &Session, tr: &dyn Fn(&str) -> String) -> Option<Chip> {
    let text = session.selected_text();
    if text.trim().is_empty() {
        return None;
    }
    let words = text.split_whitespace().count();
    Some(Chip { label: tr("Selection: {n} words").replace("{n}", &words.to_string()), text })
}

const INSTRUCTIONS: &str = "You edit a copy of the person's document in a word processor; they review your changes before \
anything is kept. Use get_selection to read the selected text and replace_selection to rewrite it, and get_text or inspect_document only when you were allowed to see the \
whole document. Change text with type_text after select_text, or with execute (list_commands finds command ids; format.*, para.*, \
table.*, text.*, edit.replace*). Keep the person's formatting unless asked to change it, and change only what was asked.";

/// A copy of the open document, edited through the assistant's tools.
pub struct WordDraft {
    head: Headless,
    base: Document,
    base_rev: u64,
    base_id: u64,
}

impl WordDraft {
    /// Copies `live`'s active document and selection.
    pub fn new(live: &Session) -> Self {
        let mut head = Headless::default();
        head.session = Session::new(live.doc.clone());
        head.session.sel = live.sel.clone();
        let allowed = CommandAllowlist::parse(ALLOWED_COMMANDS, &head.session.registry).ok().map(std::sync::Arc::new);
        head = head.with_command_allowlist(allowed);
        Self { head, base: live.doc.clone(), base_rev: live.rev(), base_id: live.document_id() }
    }

    /// The edited copy.
    pub fn session(&self) -> &Session {
        &self.head.session
    }

    /// The document as it was when the copy was made.
    pub fn base_document(&self) -> Document {
        self.base.clone()
    }

    /// The revision of the open document the copy was made from.
    pub fn base_rev(&self) -> u64 {
        self.base_rev
    }

    /// The id of the open document the copy was made from.
    pub fn base_id(&self) -> u64 {
        self.base_id
    }

    /// The edited document and its selection.
    pub fn into_result(self) -> (Document, Selection) {
        let s = self.head.session;
        (s.doc, s.sel)
    }
}

/// `schema` without the `doc` property: the assistant has one document.
fn without_doc(mut def: Value) -> Value {
    if let Some(p) = def.pointer_mut("/inputSchema/properties").and_then(Value::as_object_mut) {
        p.remove("doc");
    }
    def
}

/// `def` re-annotated as an edit that stays in the copy: undoable, no files, no network.
fn as_edit(def: Value) -> Value {
    let read_only = def.pointer("/annotations/readOnlyHint").and_then(Value::as_bool) == Some(true);
    let name = def["name"].as_str().unwrap_or("").to_string();
    let title = def["title"].as_str().unwrap_or(&name).to_string();
    let desc = def["description"].as_str().unwrap_or("").to_string();
    let schema = def["inputSchema"].clone();
    tool(&name, &title, &desc, schema, if read_only { Effect::ReadOnly } else { Effect::Edits })
}

impl Tools for WordDraft {
    fn instructions(&self) -> String {
        INSTRUCTIONS.into()
    }

    fn list(&mut self) -> Vec<Value> {
        let mut out: Vec<Value> = match tool_definitions() {
            Value::Array(all) => {
                all.into_iter().filter(|d| d["name"].as_str().is_some_and(|n| OFFERED.contains(&n))).map(without_doc).map(as_edit).collect()
            }
            _ => Vec::new(),
        };
        out.push(tool(
            "replace_selection",
            "Replace selected text",
            "Replace the selected text with `text`. Keeps a paragraph break the selection ends with, so the next paragraph is not joined to the new text. Separate paragraphs in `text` with a line break.",
            json!({"type": "object", "properties": {"text": {"type": "string", "description": "The new text"}}, "required": ["text"]}),
            Effect::Edits,
        ));
        out.push(tool(
            "get_selection",
            "Selected text",
            "The selected text, and the formatting at the selection. Empty text means nothing is selected.",
            json!({"type": "object", "properties": {}}),
            Effect::ReadOnly,
        ));
        out
    }

    fn call(&mut self, name: &str, args: &Value) -> Value {
        let refuse = |m: &str| json!({"content": [{"type": "text", "text": m}], "isError": true});
        if !OFFERED.contains(&name) {
            return refuse("this tool is not available to the assistant");
        }
        let mut args = args.clone();
        if let Some(o) = args.as_object_mut() {
            o.remove("doc");
        }
        if name == "get_selection" {
            use wordcraft_mcp::Backend;
            return match self.head.call("document.selection", json!({})) {
                Ok(v) => json!({"content": [{"type": "text", "text": v.to_string()}], "isError": false}),
                Err(e) => refuse(&e),
            };
        }
        if name == "replace_selection" {
            let Some(text) = args.get("text").and_then(Value::as_str) else { return refuse("missing `text`") };
            let had_break = self.head.session.selected_text().ends_with('\n');
            let typed = text.trim_end_matches('\n');
            let reply = call_tool(&mut self.head, "type_text", &json!({"text": typed, "paragraphs": true})).to_value();
            // The replaced selection took its closing paragraph break with it: put one back.
            if had_break && reply["isError"] != true {
                let _ = self.head.session.run("text.newParagraph", &json!({}));
            }
            return reply;
        }
        call_tool(&mut self.head, name, &args).to_value()
    }
}

// The assistant's own `Tools` shape, forwarded to the MCP table above (with the server's
// argument check), so the assistant needs no particular craft-libs revision.
craft_assist::mcp_tools!(WordDraft, craft_mcp_server);
