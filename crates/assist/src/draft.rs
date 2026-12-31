//! The copy of the document the assistant edits, and the tools it may call on it.

use std::collections::BTreeSet;

use craft_assist::{AppInfo, Chip, Policy};
use craft_mcp_server::{Effect, Tools, tool};
use serde_json::{Value, json};
use wordcraft_doc::Document;
use wordcraft_engine::command_access::CommandAllowlist;
use wordcraft_engine::file_access::AutomationRoots;
use wordcraft_engine::{Selection, Session};
use wordcraft_mcp::Headless;
use wordcraft_mcp::tools::{call_tool, tool_definitions};

/// The commands the assistant may run, by id: an explicit list, so a command added to the engine
/// later is out of reach until someone adds it here. Editing the text, its formatting, paragraphs,
/// tables, lists and styles, selecting, and review marks; no file, view, print, export, settings,
/// macro or developer commands, none that opens a dialog or pane, and none that reads or writes a
/// file or changes the person's dictionary, proofing or restrictions (`styles.copyFrom`,
/// `review.addToDictionary`, `review.restrict`, `review.readAloud`, `styles.organizer`, ...).
pub const ALLOWED_COMMANDS: &str = "
text.backTab text.backspace text.columnBreak text.copyright text.delete text.deleteSentenceBack
text.deleteWordBack text.deleteWordForward text.ellipsis text.emDash text.insert text.insertTab
text.lineBreak text.nbHyphen text.nbsp text.newParagraph text.optionalHyphen text.overtype
text.pageBreak text.registered text.tab text.toggleUnicode text.trademark text.typeCode
para.addSpaceBefore para.align para.alignCenter para.alignLeft para.alignRight
para.blankBetween para.borders para.bullets para.convertBreaks para.defineBullet
para.defineNumber para.demote para.distribute para.double para.hangingIndent para.heading1
para.heading2 para.heading3 para.indent para.indentToSpaces para.indents para.justify
para.keepLines para.keepNext para.lineSpacing para.listLevel para.ltr para.moveDown para.moveUp
para.multilevel para.normal para.numbering para.oneAndHalf para.outdent para.outlineLevel
para.pageBreakBefore para.promote para.removeBlank para.removeExtraSpaces para.removeHanging
para.removeLineBreaks para.removeSpaceAfter para.reset para.restartNumbering para.rtl
para.separateParagraphs para.set para.setNumberingValue para.shading para.single para.sort
para.spacesToIndent para.spacing para.style para.tabs para.trimLeadingSpaces para.widowControl
format.allCaps format.bold format.border format.changeCase format.charStyle format.clear
format.color format.doubleStrikethrough format.doubleUnderline format.emboss
format.emphasisMark format.enclose format.engrave format.font format.growFont format.growFont1
format.hidden format.highlight format.italic format.outline format.phonetic format.position
format.resetChar format.scale format.set format.shading format.shadow format.shrinkFont
format.shrinkFont1 format.size format.smallCaps format.spacing format.state
format.strikethrough format.subscript format.superscript format.textEffects format.underline
format.underlineColor format.wordUnderline
table.altText table.autofit table.borderPainter table.borders table.cellAlign table.cellMargins
table.columnWidth table.deleteCells table.deleteColumn table.deleteRow table.deleteStyle
table.deleteTable table.distributeColumns table.distributeRows table.draw table.eraser
table.fitColumn table.formula table.fromText table.insertAt table.insertColumnLeft
table.insertColumnRight table.insertRowAbove table.insertRowBelow table.look table.merge
table.modifyStyle table.moveDrag table.newStyle table.properties table.quick table.repeatHeader
table.resizeDrag table.rowHeight table.rtl table.selectAt table.selectCell table.selectColumn
table.selectRow table.selectTable table.shading table.sort table.split table.splitTable
table.style table.textDirection table.toText
list.define list.get list.multilevelPreset
select.addObject select.all select.collapse select.column select.extend select.line
select.member select.objects select.paragraph select.range select.sentence select.similar
select.text select.word
styles.addToGallery styles.apply styles.create styles.delete styles.inspect styles.list
styles.modify styles.rename styles.setVisibility styles.updateToMatch
review.accept review.acceptAll review.acceptAndNext review.applySuggestion review.deleteComment
review.editComment review.newComment review.nextChange review.nextComment review.previousChange
review.previousComment review.reject review.rejectAll review.rejectAndNext review.reply
review.resolveComment review.trackChanges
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
    /// No allowlist could be built: `execute` and `batch` are refused.
    closed: bool,
    /// A search for the text to change found nothing: nothing is written until a selection
    /// succeeds, so the new text does not land at the caret, somewhere else in the document.
    lost_selection: bool,
    /// The tools' titles in the person's language (the step list shows them); English where a
    /// title has no translation.
    titles: std::collections::BTreeMap<String, String>,
    /// The empty folder the copy's file access is confined to; removed with the copy.
    sandbox: Option<std::path::PathBuf>,
}

impl Drop for WordDraft {
    fn drop(&mut self) {
        if let Some(dir) = self.sandbox.take() {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

impl WordDraft {
    /// Copies `live`'s active document and selection.
    pub fn new(live: &Session) -> Self {
        // The copy gets an empty folder as both its read and its write root: a command that reads
        // or writes a file by a path from the model finds nothing and can put nothing outside.
        // Without roots a headless session does not check file paths at all.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir =
            std::env::temp_dir().join(format!("wordcraft-assist-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let roots = std::fs::create_dir_all(&dir).ok().and_then(|()| AutomationRoots::new(Some(&dir), Some(&dir)).ok().flatten());
        let sandbox = roots.as_ref().map(|_| dir);
        let mut head = Headless::default().with_automation_roots(roots);
        head.session = Session::new(live.doc.clone());
        head.session.sel = live.sel.clone();
        // A list that does not parse (a command renamed) lets nothing through, not everything.
        let allowed = CommandAllowlist::parse(ALLOWED_COMMANDS, &head.session.registry)
            .or_else(|_| CommandAllowlist::parse("document.text", &head.session.registry))
            .ok();
        let closed = allowed.is_none();
        head = head.with_command_allowlist(allowed.map(std::sync::Arc::new));
        Self {
            head,
            base: live.doc.clone(),
            base_rev: live.rev(),
            base_id: live.document_id(),
            closed,
            lost_selection: false,
            titles: Default::default(),
            sandbox,
        }
    }

    /// Shows the tools' titles through `tr`.
    #[must_use]
    pub fn translated(mut self, tr: &dyn Fn(&str) -> String) -> Self {
        if let Value::Array(all) = tool_definitions() {
            for def in all {
                if let (Some(name), Some(title)) = (def["name"].as_str(), def["title"].as_str()) {
                    self.titles.insert(name.to_string(), tr(title));
                }
            }
        }
        for title in ["Replace selected text", "Selected text"] {
            self.titles.insert(title.to_string(), tr(title));
        }
        self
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
    pub fn into_result(mut self) -> (Document, Selection) {
        let s = &mut self.head.session;
        (std::mem::replace(&mut s.doc, Document::new()), std::mem::take(&mut s.sel))
    }
}

/// Whether a call can write: typing, replacing, a table, or any command that is not a selection
/// or a read.
fn writes_text(name: &str, args: &Value) -> bool {
    let reads = |c: &str| c.starts_with("select.") || c.starts_with("document.");
    match name {
        "type_text" | "replace_selection" | "insert_table" => true,
        "execute" => args["command"].as_str().is_none_or(|c| !reads(c)),
        "batch" => args["commands"].as_array().is_none_or(|all| all.iter().any(|c| c["command"].as_str().is_none_or(|c| !reads(c)))),
        _ => false,
    }
}

/// Whether `text` is prose whose line breaks a model wrote as the two characters `\n`: no real
/// line break, and either a doubled `\n\n` or a `\n` right after sentence punctuation. A Windows
/// path (`C:\new\test`), code or text with a doubled backslash is left as typed.
fn escaped_breaks(text: &str) -> bool {
    if text.contains('\n') || text.contains("\\\\") || text.contains(":\\") {
        return false;
    }
    text.contains("\\n\\n") || [".\\n", "!\\n", "?\\n", ",\\n", ";\\n"].iter().any(|p| text.contains(p))
}

/// `text` without one pair of quotes around it (straight or curly), as a model often writes a
/// word it was asked to find.
fn unquote(text: &str) -> &str {
    let t = text.trim();
    for (open, close) in [('\'', '\''), ('"', '"'), ('\u{2018}', '\u{2019}'), ('\u{201c}', '\u{201d}'), ('`', '`')] {
        if let Some(inner) = t.strip_prefix(open).and_then(|r| r.strip_suffix(close)) {
            return inner;
        }
    }
    t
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
        for def in &mut out {
            let name = def["name"].as_str().unwrap_or("").to_string();
            let english = def["title"].as_str().unwrap_or("").to_string();
            if let Some(t) = self.titles.get(&name).or_else(|| self.titles.get(&english)).filter(|t| !t.is_empty()) {
                def["title"] = json!(t);
            }
        }
        out
    }

    fn call(&mut self, name: &str, args: &Value) -> Value {
        let writes = writes_text(name, args);
        if writes && self.lost_selection {
            return json!({"content": [{"type": "text", "text": "Nothing was changed: the text to change was not found, so there is no place to write. Select the right text first, or tell the person it is not in the document."}], "isError": true});
        }
        let selects = name == "select_text" || (matches!(name, "execute") && args["command"].as_str().is_some_and(|c| c.starts_with("select.")));
        let mut reply = self.call_tool(name, args);
        if name == "select_text" && reply["isError"] == true {
            // A model often puts the word in quotes: try it without them.
            if let Some(plain) = args["text"].as_str().map(unquote).filter(|t| !t.is_empty() && Some(*t) != args["text"].as_str()) {
                let mut again = args.clone();
                again["text"] = json!(plain);
                reply = self.call_tool(name, &again);
            }
        }
        if selects {
            self.lost_selection = reply["isError"] == true && name == "select_text";
        }
        reply
    }
}

impl WordDraft {
    fn call_tool(&mut self, name: &str, args: &Value) -> Value {
        let refuse = |m: &str| json!({"content": [{"type": "text", "text": m}], "isError": true});
        if !OFFERED.contains(&name) {
            return refuse("this tool is not available to the assistant");
        }
        if self.closed && matches!(name, "execute" | "batch") {
            return refuse("commands are not available to the assistant");
        }
        let mut args = args.clone();
        if let Some(o) = args.as_object_mut() {
            o.remove("doc");
        }
        // A small model often writes a line break as the two characters `\n`: make it the break.
        if let Some(t) =
            args.get("text").and_then(Value::as_str).filter(|t| escaped_breaks(t)).filter(|_| matches!(name, "type_text" | "replace_selection"))
        {
            let fixed = t.replace("\\r\\n", "\n").replace("\\n", "\n").replace("\\t", "\t");
            args["text"] = json!(fixed);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_works_in_an_empty_folder_of_its_own_and_every_listed_command_exists() {
        let live = Session::new(Document::new());
        let draft = WordDraft::new(&live);
        assert!(draft.head.automation_roots().is_some(), "without roots file paths are not checked");
        assert!(!draft.closed, "a listed command is not in the engine any more");
        let dir = draft.sandbox.clone().expect("sandbox folder");
        assert_eq!(std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(1), 0);
        drop(draft);
        assert!(!dir.exists(), "the folder goes with the copy");
    }
}
