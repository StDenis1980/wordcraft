//! The assistant's adapter on a real document: edits happen on a copy, the proposal says what
//! changed, accepting is one undo step, and the tools stay inside the document.

use craft_assist::provider::scripted::{ScriptedProvider, Turn};
use craft_assist::tools::tool_info;
use craft_assist::{Ask, Limits, Run, RunConfig, Workspace, run_blocking};
use craft_mcp_server::Tools;
use std::sync::Arc;
use wordcraft_assist::{WordDraft, WordWorkspace, app_info, policy};
use wordcraft_doc::Document;
use wordcraft_engine::Session;

fn tr(s: &str) -> String {
    s.to_string()
}

fn session(text: &str) -> Session {
    Session::new(Document::from_text(text))
}

fn text(s: &Session) -> String {
    s.doc.plain_text(wordcraft_doc::StoryRef::Body)
}

fn run_script(draft: &mut WordDraft, turns: Vec<Turn>, whole: bool) {
    let config = RunConfig {
        provider: Arc::new(ScriptedProvider::new(turns)),
        app: app_info("English"),
        policy: policy(),
        limits: Limits::default(),
        text_only: false,
    };
    let ask = Ask { prompt: "go".into(), chips: Vec::new(), whole_document: whole };
    let mut run = Run::new(config, &ask, draft);
    let outcome = run_blocking(&mut run, draft, &mut |_| false, &mut |_| {});
    assert!(outcome.is_ok(), "{outcome:?}");
}

#[test]
fn edits_a_copy_and_accepting_is_one_undo_step() {
    let mut live = session("Hello world.\nSecond paragraph.");
    let before = text(&live);
    let depth = live.undo_depth();
    let mut ws = WordWorkspace::new(&mut live, &tr);
    let mut draft = ws.draft().unwrap();
    run_script(
        &mut draft,
        vec![Turn::calls(&[("select_text", r#"{"text":"world"}"#), ("type_text", r#"{"text":"there"}"#)]), Turn::text("done")],
        true,
    );
    let changes = ws.changes(&mut draft);
    assert!(!changes.is_empty());
    assert_eq!(text(ws.session), before, "the open document is untouched until accept");
    ws.accept(draft, "Assistant: go").unwrap();
    assert_ne!(text(&live), before);
    assert!(text(&live).contains("Hello there."));
    assert_eq!(live.undo_depth(), depth + 1, "one undo step");
    live.run("edit.undo", &serde_json::json!({})).unwrap();
    assert_eq!(text(&live), before);
}

#[test]
fn a_document_that_changed_meanwhile_is_not_overwritten() {
    let mut live = session("One.\nTwo.");
    let mut ws = WordWorkspace::new(&mut live, &tr);
    let draft = ws.draft().unwrap();
    ws.session.run("text.insert", &serde_json::json!({"text": "typed by the person"})).unwrap();
    let typed = text(ws.session);
    assert!(ws.accept(draft, "Assistant").is_err());
    assert_eq!(text(&live), typed);
}

#[test]
fn files_and_windows_are_out_of_reach() {
    let mut live = session("Keep me.");
    let mut draft = WordWorkspace::new(&mut live, &tr).draft().unwrap();
    let names: Vec<String> = draft.list().iter().filter_map(|d| d["name"].as_str().map(str::to_string)).collect();
    for hidden in ["open_document", "save_document", "new_document", "render_page", "click"] {
        assert!(!names.iter().any(|n| n == hidden), "{hidden} is offered");
    }
    assert!(names.iter().any(|n| n == "get_selection"));
    for call in [
        ("execute", serde_json::json!({"command": "file.open", "params": {"path": "/etc/hostname"}})),
        ("execute", serde_json::json!({"command": "file.saveAs", "params": {"path": "/tmp/x.docx"}})),
        ("save_document", serde_json::json!({"path": "/tmp/x.docx"})),
    ] {
        let reply = draft.call(call.0, &call.1);
        assert_eq!(reply["isError"], true, "{call:?}: {reply}");
    }
    assert_eq!(text(draft.session()), "Keep me.");
}

#[test]
fn without_whole_document_only_the_selection_is_readable() {
    let mut live = session("Private text.");
    let mut draft = WordWorkspace::new(&mut live, &tr).draft().unwrap();
    let policy = policy();
    let mut offered =
        |whole: bool| -> Vec<String> { draft.list().iter().filter_map(tool_info).filter(|t| policy.offers(t, whole)).map(|t| t.spec.name).collect() };
    let narrow = offered(false);
    assert!(narrow.iter().any(|n| n == "get_selection"));
    assert!(!narrow.iter().any(|n| n == "get_text" || n == "inspect_document"));
    let wide = offered(true);
    assert!(wide.iter().any(|n| n == "get_text"));
}

#[test]
fn the_proposal_names_the_paragraphs_that_changed() {
    let mut live = session("Alpha.\nBeta.\nGamma.");
    let mut ws = WordWorkspace::new(&mut live, &tr);
    let mut draft = ws.draft().unwrap();
    run_script(&mut draft, vec![Turn::calls(&[("select_text", r#"{"text":"Beta"}"#), ("type_text", r#"{"text":"Bravo"}"#)]), Turn::text("ok")], true);
    let changes = ws.changes(&mut draft);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert!(changes[0].summary.contains('2'), "{changes:?}");
}

#[test]
fn replacing_a_selected_paragraph_keeps_the_break_before_the_next_one() {
    let mut live = session("First line.\nSecond line.");
    live.run("select.paragraph", &serde_json::json!({})).unwrap();
    let mut draft = WordWorkspace::new(&mut live, &tr).draft().unwrap();
    let reply = draft.call("replace_selection", &serde_json::json!({"text": "A new first line."}));
    assert_ne!(reply["isError"], true, "{reply}");
    let after = text(draft.session());
    assert!(after.starts_with("A new first line."), "{after:?}");
    assert!(after.contains("\nSecond line."), "the next paragraph was joined: {after:?}");
}

#[test]
fn a_command_outside_the_list_is_refused() {
    let mut live = session("Keep me.");
    let mut draft = WordWorkspace::new(&mut live, &tr).draft().unwrap();
    // Reading a file by a path from the model, the person's dictionary, document restrictions,
    // and the style organizer: refused because they are off the list, not because the call was malformed.
    for command in ["styles.copyFrom", "review.addToDictionary", "review.restrict", "review.readAloud", "styles.organizer", "file.open"] {
        let reply = draft.call("execute", &serde_json::json!({"command": command, "params": {"path": "/etc/hostname", "word": "x"}}));
        assert_eq!(reply["isError"], true, "{command}: {reply}");
        let text = reply["content"][0]["text"].as_str().unwrap_or_default();
        assert!(text.contains("is not allowed"), "{command} was refused for another reason: {text}");
    }
    let batch = draft.call("batch", &serde_json::json!({"commands": [{"command": "styles.copyFrom", "params": {"path": "/etc/hostname"}}]}));
    assert_eq!(batch["isError"], true, "{batch}");
    assert_eq!(text(draft.session()), "Keep me.");
}

#[test]
fn nothing_is_written_after_the_text_to_change_was_not_found() {
    // The caret is in the empty third paragraph, as after typing two lines and Enter.
    let mut live = session("First\nSecond\n");
    let mut draft = WordWorkspace::new(&mut live, &tr).draft().unwrap();
    let lost = draft.call("select_text", &serde_json::json!({"text": "Missing"}));
    assert_eq!(lost["isError"], true, "{lost}");
    for (tool, args) in [
        ("type_text", serde_json::json!({"text": "Last"})),
        ("replace_selection", serde_json::json!({"text": "Last"})),
        ("execute", serde_json::json!({"command": "text.insert", "params": {"text": "Last"}})),
        ("batch", serde_json::json!({"commands": [{"command": "text.insert", "params": {"text": "Last"}}]})),
    ] {
        let reply = draft.call(tool, &args);
        assert_eq!(reply["isError"], true, "{tool}: {reply}");
    }
    assert_eq!(text(draft.session()), "First\nSecond\n", "nothing was written");
    // A search that succeeds makes writing possible again.
    let found = draft.call("select_text", &serde_json::json!({"text": "Second"}));
    assert_eq!(found["isError"], false, "{found}");
    let wrote = draft.call("replace_selection", &serde_json::json!({"text": "Last"}));
    assert_eq!(wrote["isError"], false, "{wrote}");
    assert_eq!(text(draft.session()), "First\nLast\n");
}

#[test]
fn a_word_the_model_put_in_quotes_is_still_found() {
    let mut live = session("First\nSecond\n");
    let mut draft = WordWorkspace::new(&mut live, &tr).draft().unwrap();
    for quoted in ["'Second'", "\"Second\"", "\u{2018}Second\u{2019}"] {
        let reply = draft.call("select_text", &serde_json::json!({"text": quoted}));
        assert_eq!(reply["isError"], false, "{quoted}: {reply}");
    }
}

#[test]
fn a_line_break_written_as_backslash_n_becomes_a_break() {
    let mut live = session("First\n");
    let mut draft = WordWorkspace::new(&mut live, &tr).draft().unwrap();
    draft.call("select_text", &serde_json::json!({"text": "First"}));
    // The two characters `\n`, twice, as a small model writes them.
    let reply = draft.call("replace_selection", &serde_json::json!({"text": "Dear Maria,\\n\\nthank you"}));
    assert_eq!(reply["isError"], false, "{reply}");
    let after = text(draft.session());
    assert!(!after.contains('\\'), "no literal backslash reaches the document: {after:?}");
    assert!(after.starts_with("Dear Maria,\n"), "{after:?}");
    assert!(after.contains("thank you"), "{after:?}");
}

#[test]
fn a_proposal_that_adds_paragraphs_says_which_ones_without_plural_slips() {
    use wordcraft_assist::describe_changes;
    let before = session("One\nTwo\nThree").doc.clone();
    let say = |text: &str| describe_changes(&before, &session(text).doc, &tr).into_iter().map(|c| c.summary).collect::<Vec<_>>().join(" | ");
    // One paragraph (block 3) became three.
    let grown = say("One\nTwo\nA\nB\nC");
    assert!(!grown.contains("1 "), "no `1 blocks` or `1 paragraphs`: {grown}");
    assert!(grown.contains('3'), "names the paragraph: {grown}");
    let one_more = say("One\nTwo\nThree\nFour");
    assert!(!one_more.contains("1 paragraphs"), "{one_more}");
}

#[test]
fn the_tools_are_listed_with_titles_in_the_persons_language() {
    let mut live = session("Hi");
    let es = |s: &str| if s == "Select text" { "Seleccionar texto".to_string() } else { s.to_string() };
    let mut draft = WordWorkspace::new(&mut live, &es).draft().unwrap();
    let titles: Vec<String> = draft.list().iter().filter_map(|d| d["title"].as_str().map(str::to_string)).collect();
    assert!(titles.iter().any(|t| t == "Seleccionar texto"), "{titles:?}");
    assert!(titles.iter().any(|t| t == "Type text" || t == "Replace selected text"), "untranslated titles stay English: {titles:?}");
}

#[test]
fn backslashes_in_paths_and_code_are_left_as_typed() {
    for typed in [r"C:\new\test", r"see C:\new\table.txt, then", r#"printf("hi\n");"#, r"a\\n b", r"tab\tstop"] {
        let mut live = session("First\n");
        let mut draft = WordWorkspace::new(&mut live, &tr).draft().unwrap();
        draft.call("select_text", &serde_json::json!({"text": "First"}));
        let reply = draft.call("replace_selection", &serde_json::json!({"text": typed}));
        assert_eq!(reply["isError"], false, "{typed}: {reply}");
        assert!(text(draft.session()).starts_with(typed), "{typed} changed to {:?}", text(draft.session()));
    }
    // Prose with the break written as `\n` after a sentence still gets its break.
    let mut live = session("First\n");
    let mut draft = WordWorkspace::new(&mut live, &tr).draft().unwrap();
    draft.call("select_text", &serde_json::json!({"text": "First"}));
    draft.call("replace_selection", &serde_json::json!({"text": r"Thanks.\nBye"}));
    assert!(text(draft.session()).starts_with("Thanks.\nBye"), "{:?}", text(draft.session()));
}
