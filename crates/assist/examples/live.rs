//! Runs one request against a real (or local) model on a sample document and prints what the
//! assistant proposed. Not part of the tests: it needs a server.
//!
//! ```text
//! WORDCRAFT_ASSIST_ENDPOINT=http://127.0.0.1:8089/v1 WORDCRAFT_ASSIST_MODEL=model \
//!   cargo run -p wordcraft-assist --example live -- "Make the first paragraph formal"
//! ```
//!
//! Only loopback endpoints are accepted here, so no text leaves the machine by accident.

use std::sync::Arc;

use craft_assist::{Ask, AssistSettings, Assistant, MemoryKeys, Session, Update};
use wordcraft_assist::{WordWorkspace, app_info, policy, selection_chip};
use wordcraft_doc::Document;
use wordcraft_engine::Session as Editor;

fn main() {
    let prompt = std::env::args().nth(1).unwrap_or_else(|| "Make the first paragraph more formal.".into());
    let endpoint = std::env::var("WORDCRAFT_ASSIST_ENDPOINT").unwrap_or_else(|_| "http://127.0.0.1:11434/v1".into());
    let model = std::env::var("WORDCRAFT_ASSIST_MODEL").unwrap_or_else(|_| "model".into());
    let settings = AssistSettings::from_json(
        &serde_json::json!({"version": 1, "enabled": true, "active": "live", "connections": [{
            "id": "live", "label": "Local model", "kind": "open_ai_compatible", "endpoint": endpoint, "model": model, "needs_key": false}]})
        .to_string(),
    );
    let Ok(mut settings) = settings else { return eprintln!("bad settings") };
    let Some(conn) = settings.active_connection().cloned() else { return eprintln!("no connection") };
    if !conn.is_local() {
        return eprintln!("this example only talks to a loopback address");
    }
    settings.grant_consent(&conn);
    let assistant = Assistant::with_https(settings, Arc::new(MemoryKeys::default()));

    let mut editor =
        Editor::new(Document::from_text("hey guys, just wanna say the report is kinda late.\nThe second paragraph stays as it is.\nThanks a lot!"));
    let tr = |s: &str| s.to_string();
    let _ = editor.run("select.paragraph", &serde_json::json!({}));
    println!("selected: {:?} sel: {:?}", editor.selected_text(), editor.sel);
    let chip = selection_chip(&editor, &tr);
    println!("chip: {:?}", chip.as_ref().map(|c| &c.label));
    let ask = Ask { prompt, chips: chip.into_iter().collect(), whole_document: false };
    let mut ws = WordWorkspace::new(&mut editor, &tr);
    let started = Session::start(&assistant, &mut ws, app_info("English"), policy(), &ask, "Assistant");
    let mut session = match started {
        Ok(s) => s,
        Err(e) => return eprintln!("start failed: {e:?}"),
    };
    loop {
        match session.poll(&mut ws, &|_| false) {
            Update::Working => std::thread::sleep(std::time::Duration::from_millis(50)),
            Update::Approval => session.answer(false),
            Update::Proposal => {
                if let craft_assist::Status::Done(o) = session.status() {
                    for t in &o.tools {
                        println!("tool: {} -> {:?}", t.title, t.outcome);
                    }
                }
                if let Some(p) = session.proposal() {
                    println!("reply: {}", p.reply);
                    for c in &p.changes {
                        println!("change: {}", c.summary);
                    }
                }
                match session.accept(&mut ws) {
                    Ok(()) => println!("accepted"),
                    Err(e) => println!("accept failed: {e:?}"),
                }
                break;
            }
            other => {
                println!("ended: {other:?}");
                break;
            }
        }
    }
    println!("--- document ---\n{}", ws.session.doc.plain_text(wordcraft_doc::StoryRef::Body));
    println!("undo steps: {}", ws.session.undo_depth());
}
