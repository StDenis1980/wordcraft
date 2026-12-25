//! Tinta Office: Suggest my words for Tinta's dictionaries (File › Options › Proofing; the engine's
//! `review.suggestWords` and `review.suggestedWords`). Off by default, with the GDPR notice beside
//! it: turning it on is the consent, so there is no pop-up. "Send them automatically"
//! (`review.suggestWordsAuto`) is a second consent with its own notice, shown while the first is on.

use craft::behavior::keyed;
use craft::ui::buttons::Button;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Props as _, Show, ShowCollection, ShowContainer};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Row;
use craft::ui::list::{List, ListRow};
use craft::ui::style::TypeRole;
use egui::Ui;
use serde_json::{Value, json};

use crate::WordApp;

/// A small, faint line under the option (as the other Options notes). The page lays its rows out
/// twice a frame (measure, then paint), so everything here is a framework widget: plain egui
/// widgets would clash with their own ids.
fn note(ui: &mut Ui, text: &'static str) {
    Text::new(tl!(text)).role(TypeRole::Caption).shade(Shade::Faint).show(ui);
}

/// What the person asked for this pass; run after the widgets, which borrow nothing of the app.
enum Action {
    Run(&'static str, Value),
    Mail,
    Copy,
}

/// The option, its notice, and while it is on the listed words with Send by email, Copy and Clear.
pub(super) fn pane(app: &mut WordApp, ui: &mut Ui) {
    let mut actions = Vec::new();
    let on = app.session.prefs.tinta_suggest.enabled;
    let out = Checkbox::new(Bind::given(on)).label(tl!("Suggest my words for Tinta's dictionaries")).show(ui);
    if let Some(v) = out.value().copied() {
        actions.push(Action::Run("review.suggestWords", json!({"value": v})));
    }
    note(ui, NOTICE_WHAT);
    note(ui, NOTICE_RIGHTS);
    if app.session.prefs.tinta_suggest.forget_pending.is_some() {
        note(ui, PENDING);
    }
    if on {
        listed(app, ui, &mut actions);
    }
    for action in actions {
        match action {
            Action::Run(id, params) => drop(run(app, id, params)),
            Action::Mail => {
                if let Some(link) = run(app, "review.suggestedWords", json!({})).and_then(|s| s["mailto"].as_str().map(str::to_string)) {
                    app.canvas.open_url = Some(link);
                }
            }
            Action::Copy => {
                if let Some(text) = run(app, "review.suggestedWords", json!({})).and_then(|s| s["text"].as_str().map(str::to_string)) {
                    ui.ctx().copy_text(text);
                }
            }
        }
    }
}

/// Automatic sending, the listed words and the list's buttons (while the option is on).
fn listed(app: &mut WordApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let auto = app.session.prefs.tinta_suggest.auto;
    let out = Checkbox::new(Bind::given(auto)).label(tl!(AUTO)).show(ui);
    if let Some(v) = out.value().copied() {
        actions.push(Action::Run("review.suggestWordsAuto", json!({"value": v})));
    }
    note(ui, NOTICE_AUTO);
    let words = app.session.prefs.tinta_suggest.words.clone();
    if words.is_empty() {
        note(ui, "No words listed yet.");
        return;
    }
    let removed = std::cell::Cell::new(None::<String>);
    let removed_ref = &removed;
    let names: Vec<String> = words.iter().map(|w| w.word.clone()).collect();
    let line_of = |name: &str| {
        words.iter().find(|w| w.word == name).map_or_else(String::new, |w| {
            if w.sent { format!("{}  ·  {}  ·  {}", w.word, w.lang, tl!(SENT)) } else { format!("{}  ·  {}", w.word, w.lang) }
        })
    };
    let source = keyed(&names, |w: &String| w.clone());
    List::new(tl!("Suggest my words")).max_rows(6).show_items(ui, &source, &mut |word, _| {
        let word = word.clone();
        ListRow::new(line_of(&word)).trailing_field(Button::new(tl!("Remove")), move |out| {
            if out.clicked() {
                removed_ref.set(Some(word));
            }
        })
    });
    if let Some(w) = removed.take() {
        actions.push(Action::Run("review.suggestedWords", json!({"remove": [w]})));
    }
    let in_mail = run(app, "review.suggestedWords", json!({})).and_then(|s| s["inMail"].as_u64()).unwrap_or(0);
    Row::new().id_salt("tinta_suggest_buttons").show(ui, |ui, _| {
        if Button::new(tl!("Send by email")).show(ui).clicked() {
            actions.push(Action::Mail);
        }
        if Button::new(tl!("Copy the list")).show(ui).clicked() {
            actions.push(Action::Copy);
        }
        if Button::new(tl!("Clear the list")).show(ui).clicked() {
            actions.push(Action::Run("review.suggestedWords", json!({"clear": true})));
        }
    });
    if (in_mail as usize) < words.len() {
        let line = crate::i18n::fmt(
            tl!("The email holds {n} of {total} words; send the rest next time, or copy the list."),
            &[("n", &in_mail.to_string()), ("total", &words.len().to_string())],
        );
        Text::new(line).role(TypeRole::Caption).shade(Shade::Faint).show(ui);
    }
}

/// What is listed and sent, and that nothing goes by itself without the second consent.
const NOTICE_WHAT: &str = "Off by default. While it is on, the words you add to the dictionary are listed here with their language, on this computer only. Unless you also turn on sending them automatically, nothing is sent by itself: you review the list and email it to hola@tintaoffice.com.";

/// The second consent and its notice (tintaoffice.com's privacy policy repeats it).
const AUTO: &str = "Send them automatically";
const NOTICE_AUTO: &str = "Off by default too. While it is on, the listed words in Spanish, Catalan, Galician, Basque and Ukrainian go once a day to report.tintaoffice.com (EU) with a random installation number; the server keeps only a fingerprint of it, never your IP address. A word joins Tinta's dictionaries once 5 installations (10 for Spanish) added it and Wiktionary lists it. Turning this off removes your words from the server's counts.";
/// Beside a word automatic sending sent.
const SENT: &str = "sent";
/// While the server hasn't confirmed a withdrawal yet.
const PENDING: &str = "Removing your words from the server's counts…";

/// Why, how long and how to withdraw (the GDPR notice; tintaoffice.com's privacy policy repeats it).
const NOTICE_RIGHTS: &str = "Only these words and their language are sent, never your documents; words with digits, @ or a capital inside are left out. Tinta Office uses them only to improve its dictionaries and deletes them within 12 months; your email address is used only to reply. To withdraw, turn this off (the list is deleted) and ask hola@tintaoffice.com to delete what you sent.";

fn run(app: &mut WordApp, id: &str, params: Value) -> Option<Value> {
    match app.run(id, params) {
        Ok(v) => Some(v),
        Err(e) => {
            app.status(e);
            None
        }
    }
}

#[cfg(test)]
pub(super) const STRINGS: [&str; 13] = [
    "Suggest my words",
    "Suggest my words for Tinta's dictionaries",
    NOTICE_WHAT,
    NOTICE_RIGHTS,
    AUTO,
    NOTICE_AUTO,
    SENT,
    PENDING,
    "No words listed yet.",
    "Send by email",
    "Copy the list",
    "Clear the list",
    "The email holds {n} of {total} words; send the rest next time, or copy the list.",
];

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable;
    use serde_json::json;

    use super::STRINGS;
    use crate::prefs::Prefs;
    use crate::{Services, WordApp};

    fn harness() -> egui_kittest::Harness<'static, WordApp> {
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Services::default());
        std::sync::Arc::make_mut(&mut a.session.doc.styles).default_chr.lang = Some("es-ES".into());
        a.run("file.options", json!({"pane": "proofing"})).unwrap();
        let mut h = crate::test_harness::builder().with_size(egui::vec2(1440.0, 2400.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        h.run_steps(4);
        h
    }

    /// Clicks the control named `label` until `done` holds (at most 20 times). A click reaches a
    /// frame only if nothing changes under the pointer meanwhile, and tests of this crate run side
    /// by side in one process: another test adding a word to the shared dictionary, say, changes
    /// every window's layout between the press and the release, and the click is lost. A test
    /// about what a click does must not depend on that.
    fn click_until(
        h: &mut egui_kittest::Harness<'static, WordApp>,
        label: &str,
        done: impl Fn(&mut egui_kittest::Harness<'static, WordApp>) -> bool,
    ) {
        for _ in 0..20 {
            h.get_by_label(label).click();
            h.run_steps(2);
            if done(h) {
                return;
            }
        }
        panic!("clicking \"{label}\" never had its effect");
    }

    /// Off by default with the notice beside it; ticking it lists added words, and Send by email
    /// opens a mailto link to Tinta Office with them.
    #[test]
    fn the_option_lists_words_and_sends_them_by_email() {
        let mut h = harness();
        assert!(!h.state().session.prefs.tinta_suggest.enabled);
        let _ = h.get_by_label_contains("Off by default.");
        assert!(h.query_by_label("Send by email").is_none(), "no list while off");
        click_until(&mut h, "Suggest my words for Tinta's dictionaries", |h| h.state().session.prefs.tinta_suggest.enabled);
        let _ = h.get_by_label("No words listed yet.");
        h.state_mut().run("file.options", json!({"addWords": ["tintaventana"]})).unwrap();
        h.run_steps(2);
        let _ = h.get_by_label("tintaventana  ·  es");
        h.get_by_label("Send by email").click();
        h.run_steps(1);
        // The app hands the link to the system (the default mail client) the same frame.
        let link = h
            .output()
            .platform_output
            .commands
            .iter()
            .find_map(|c| if let egui::OutputCommand::OpenUrl(u) = c { Some(u.url.clone()) } else { None })
            .unwrap_or_default();
        assert!(link.starts_with("mailto:hola@tintaoffice.com?") && link.contains("es%09tintaventana"), "{link}");
        click_until(&mut h, "Clear the list", |h| h.state().session.prefs.tinta_suggest.words.is_empty());
        click_until(&mut h, "Suggest my words for Tinta's dictionaries", |h| !h.state().session.prefs.tinta_suggest.enabled);
    }

    /// "Send them automatically" shows only while the option is on, with its own notice; a sent
    /// word is marked, and turning it off waits for the server to forget the installation's words.
    #[test]
    fn automatic_sending_is_a_second_checkbox() {
        let mut h = harness();
        assert!(h.query_by_label("Send them automatically").is_none(), "hidden while the option is off");
        click_until(&mut h, "Suggest my words for Tinta's dictionaries", |h| h.state().session.prefs.tinta_suggest.enabled);
        let _ = h.get_by_label_contains("Off by default too.");
        assert!(!h.state().session.prefs.tinta_suggest.auto);
        click_until(&mut h, "Send them automatically", |h| h.state().session.prefs.tinta_suggest.auto);
        h.state_mut().run("file.options", json!({"addWords": ["tintaenviada"]})).unwrap();
        let p = &mut h.state_mut().session.prefs.tinta_suggest;
        let sent = wordcraft_engine::tinta_suggest::unsent(p);
        wordcraft_engine::tinta_suggest::mark_sent(p, &sent);
        p.install_id = "0f8fad5b-d9cb-469f-a165-70867728950e".into();
        h.run_steps(2);
        let _ = h.get_by_label("tintaenviada  ·  es  ·  sent");
        click_until(&mut h, "Send them automatically", |h| !h.state().session.prefs.tinta_suggest.auto);
        let _ = h.get_by_label("Removing your words from the server's counts…");
    }

    /// The option and its list come back after a restart (ui.json).
    #[test]
    fn the_option_and_its_words_survive_a_restart() {
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Services::default());
        a.run("review.suggestWords", json!({"value": true})).unwrap();
        a.run("file.options", json!({"addWords": ["tintareinicio"]})).unwrap();
        let saved = serde_json::to_vec(&a.prefs()).unwrap();
        let mut b = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Services::default());
        b.apply_prefs(serde_json::from_slice::<Prefs>(&saved).unwrap());
        assert!(b.session.prefs.tinta_suggest.enabled);
        assert_eq!(b.session.prefs.tinta_suggest.words.iter().map(|w| w.word.as_str()).collect::<Vec<_>>(), ["tintareinicio"]);
    }

    /// Every string of the option, its notice and its buttons is translated in all 34 languages (upstream added Arabic and Bosnian; Tinta added Valencian and European Portuguese).
    #[test]
    fn every_string_is_translated() {
        let rows = include_str!("../i18n/tinta.tsv");
        // Every language the file has rows for.
        let every = rows.lines().filter_map(|l| l.split('\t').next()).collect::<std::collections::BTreeSet<_>>().len();
        for s in STRINGS {
            let langs =
                rows.lines().filter(|l| l.split('\t').nth(1) == Some(s) && l.split('\t').nth(2).is_some_and(|t| !t.trim().is_empty())).count();
            assert_eq!(langs, every, "{s:?}");
        }
    }
}
