//! Tinta Office: export and import of all settings (File › Options › General), to restore them
//! after a reinstall. The file is the suite's `craft-settings` bundle:
//! `{"format","version","app","settings"}` with the interface preferences ([`crate::prefs::Prefs`],
//! which hold the custom keyboard shortcuts, ribbon and Quick Access Toolbar) as `settings`.
//! Texto keeps no passwords or tokens. What stays on the machine is listed in [`EXCLUDED`]: file
//! paths, the person's name and initials, the error-report and suggested-words ids and the agent
//! link's folders and port.

use craft::host::{PickId, PickRequest, Picked};
use serde_json::{Map, Value, json};

use crate::WordApp;
use crate::prefs::Prefs;

const FORMAT: &str = "craft-settings";
const VERSION: u64 = 1;
const APP: &str = "wordcraft";
const MAX_BYTES: usize = 4 * 1024 * 1024;

/// Keys (`a.b` is key `b` inside group `a`) that stay on this machine.
pub const EXCLUDED: &[&str] = &[
    "recent",
    "author",
    "initials",
    "integrations",
    "navCollapsed",
    "stylesPaneFloat",
    "displayServer",
    "editing.dictionariesFolder",
    "editing.customDictionary",
    "editing.userTemplatesFolder",
    "editing.defaultFileLocation",
    "editing.tintaReports",
    "editing.tintaSuggest",
];

fn strip(value: &mut Value, excluded: &[&str]) {
    for path in excluded {
        match path.split_once('.') {
            Some((group, key)) => {
                if let Some(map) = value.get_mut(group).and_then(Value::as_object_mut) {
                    map.remove(key);
                }
            }
            None => {
                if let Some(map) = value.as_object_mut() {
                    map.remove(*path);
                }
            }
        }
    }
}

/// The settings as a bundle file's text.
pub fn export(prefs: &Prefs) -> Result<String, serde_json::Error> {
    let mut settings = serde_json::to_value(prefs)?;
    strip(&mut settings, EXCLUDED);
    serde_json::to_string_pretty(&json!({"format": FORMAT, "version": VERSION, "app": APP, "settings": settings}))
}

/// Sets `value` at `path` (one or two keys deep) in `target`; `false` when the place is not there.
fn put(target: &mut Map<String, Value>, group: Option<&str>, key: &str, value: Value) -> Option<Value> {
    match group {
        Some(g) => target.get_mut(g)?.as_object_mut()?.insert(key.to_string(), value),
        None => target.insert(key.to_string(), value),
    }
}

/// Lays the imported keys over `current`, one key at a time (and one key inside a group at a time): a
/// key the file lacks keeps its value, and a value that does not fit keeps the current one, so one
/// bad value never costs the rest. Returns the settings and how many values did not fit.
fn overlay(current: &Prefs, incoming: &Value) -> (Prefs, usize) {
    let mut merged = serde_json::to_value(current).unwrap_or(Value::Null);
    let Some(source) = incoming.as_object() else { return (current.clone(), 0) };
    let mut skipped = 0;
    let mut places: Vec<(Option<&str>, &str, &Value)> = Vec::new();
    for (key, value) in source {
        let group = merged.get(key).filter(|v| v.is_object()).and(value.as_object());
        match group {
            Some(inner) => places.extend(inner.iter().map(|(k, v)| (Some(key.as_str()), k.as_str(), v))),
            None => places.push((None, key.as_str(), value)),
        }
    }
    for (group, key, value) in places {
        let path = group.map_or_else(|| key.to_string(), |g| format!("{g}.{key}"));
        if EXCLUDED.contains(&path.as_str()) || EXCLUDED.contains(&group.unwrap_or(key)) {
            continue;
        }
        let Some(target) = merged.as_object_mut() else { break };
        let Some(before) = put(target, group, key, value.clone()) else { continue };
        if serde_json::from_value::<Prefs>(Value::Object(target.clone())).is_err() {
            skipped += 1;
            put(target, group, key, before);
        }
    }
    (serde_json::from_value(merged).unwrap_or_else(|_| current.clone()), skipped)
}

/// Reads a bundle and returns the preferences with its values laid over the current ones, and how
/// many values did not fit.
pub fn import(current: &Prefs, text: &str) -> Result<(Prefs, usize), String> {
    if text.len() > MAX_BYTES {
        return Err(tl!("This file is too large to be a settings file.").to_string());
    }
    let not_settings = || tl!("This is not a settings file.").to_string();
    let bundle: Value = serde_json::from_str(text).map_err(|_| not_settings())?;
    if bundle.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(not_settings());
    }
    if bundle.get("app").and_then(Value::as_str) != Some(APP) {
        return Err(tl!("This settings file is from another app.").to_string());
    }
    if bundle.get("version").and_then(Value::as_u64).unwrap_or(0) > VERSION {
        return Err(tl!("This settings file is from a newer version of the app.").to_string());
    }
    Ok(overlay(current, bundle.get("settings").unwrap_or(&Value::Null)))
}

#[derive(Clone, Copy)]
enum Transfer {
    Export,
    Import,
}

/// Settings files waiting for their picker.
#[derive(Default)]
pub struct State {
    waiting: Vec<(PickId, Transfer)>,
}

fn request(request: PickRequest) -> PickRequest {
    request.filter("Settings (.json)", &["json"])
}

/// Asks for the file to save the settings to.
pub(crate) fn start_export(app: &mut WordApp) {
    match export(&app.prefs()) {
        Ok(text) => {
            let ticket = app.host.files().save(request(PickRequest::save("settings").file_name("wordcraft-settings.json")), text.into_bytes());
            app.tinta_settings.waiting.push((ticket, Transfer::Export));
        }
        Err(e) => app.status(e.to_string()),
    }
}

/// Asks for the settings file to load.
pub(crate) fn start_import(app: &mut WordApp) {
    let ticket = app.host.files().pick(request(PickRequest::open("settings")));
    app.tinta_settings.waiting.push((ticket, Transfer::Import));
}

/// Takes the pickers' answers; called every frame.
pub(crate) fn poll(app: &mut WordApp) {
    if app.tinta_settings.waiting.is_empty() {
        return;
    }
    let waiting = std::mem::take(&mut app.tinta_settings.waiting);
    for (ticket, transfer) in waiting {
        let Some(answer) = app.host.files().take_answer(ticket) else {
            app.tinta_settings.waiting.push((ticket, transfer));
            continue;
        };
        match (transfer, answer) {
            (Transfer::Export, Picked::Saved { path, .. }) => {
                app.status(tl!("Settings saved to {file}.").replace("{file}", &path.display().to_string()))
            }
            (Transfer::Export, Picked::Downloaded(name)) => app.status(tl!("Settings saved to {file}.").replace("{file}", &name)),
            (Transfer::Import, Picked::Paths(paths)) => {
                let read = paths.first().ok_or_else(String::new).and_then(|p| match std::fs::metadata(p) {
                    Ok(m) if m.len() > MAX_BYTES as u64 => Err(tl!("This file is too large to be a settings file.").to_string()),
                    Ok(_) => std::fs::read_to_string(p).map_err(|e| e.to_string()),
                    Err(e) => Err(e.to_string()),
                });
                apply(app, read);
            }
            (Transfer::Import, Picked::Contents(files)) => {
                apply(app, files.into_iter().next().map(|(_, b)| String::from_utf8_lossy(&b).into_owned()).ok_or_else(String::new));
            }
            (_, Picked::Failed(e) | Picked::Unavailable(e)) => app.status(e),
            _ => {}
        }
    }
}

/// Applies a settings file's text and says how it went.
pub(crate) fn apply(app: &mut WordApp, read: Result<String, String>) {
    match read.and_then(|text| import(&app.prefs(), &text)) {
        Ok((prefs, skipped)) => {
            // What stays on the machine stays: the settings the file cannot carry are taken from the running app.
            let mut next = prefs;
            let mine = app.prefs();
            next.recent = mine.recent;
            next.author = mine.author;
            next.initials = mine.initials;
            next.integrations = mine.integrations;
            app.apply_prefs(next);
            let said = if skipped == 0 {
                tl!("Settings loaded.").to_string()
            } else {
                tl!("Settings loaded; {n} values did not fit and were left as they were.").replace("{n}", &skipped.to_string())
            };
            app.status(said);
        }
        Err(e) if e.is_empty() => {}
        Err(e) => app.status(tl!("The settings were not loaded: {error}").replace("{error}", &e)),
    }
}

/// The Options row: a note and two buttons. The page lays its rows out twice a frame, so these are
/// framework widgets.
pub(crate) fn pane(app: &mut WordApp, ui: &mut egui::Ui) {
    use craft::ui::buttons::Button;
    use craft::ui::contract::{Props as _, Show as _, ShowContainer as _};
    use craft::ui::display::{Shade, Text};
    use craft::ui::layout_components::Row;
    use craft::ui::style::TypeRole;
    Text::new(tl!("Save your settings, including keyboard shortcuts, to a file and load them after reinstalling. Passwords and sign-in data are never saved.").to_string())
        .role(TypeRole::Caption)
        .shade(Shade::Faint)
        .show(ui);
    let (mut export_now, mut import_now) = (false, false);
    Row::new().id_salt("tinta_settings_buttons").show(ui, |ui, _| {
        export_now = Button::new(tl!("Export Settings…")).show(ui).clicked();
        import_now = Button::new(tl!("Import Settings…")).show(ui).clicked();
    });
    if export_now {
        start_export(app);
    }
    if import_now {
        start_import(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_set(settings: &Value, group: Option<&str>) -> Vec<String> {
        let at = group.map_or(Some(settings), |g| settings.get(g));
        let mut keys: Vec<String> = at.and_then(Value::as_object).map(|m| m.keys().cloned().collect()).unwrap_or_default();
        keys.sort();
        keys
    }

    fn exported(prefs: &Prefs) -> Value {
        serde_json::from_str::<Value>(&export(prefs).unwrap()).unwrap()
    }

    /// The file holds exactly these settings. A new `Prefs` field fails this test until somebody
    /// decides whether it may travel; nothing secret (a password, a sign-in token, a path, a name)
    /// may be added to the lists.
    #[test]
    fn the_file_holds_the_reviewed_settings_and_nothing_personal() {
        let mut prefs = Prefs {
            recent: vec!["/home/ana/payroll-secret.docx".into()],
            author: Some("Ana Pérez".into()),
            initials: "AP".into(),
            ..Default::default()
        };
        prefs.integrations.connect_agents = true;
        prefs.integrations.agents.read_root = "/home/ana/agent-secret".into();
        prefs.editing.default_file_location = Some("/home/ana/docs-secret".into());
        prefs.editing.tinta_reports.install_id = "0f0f0f0f-0f0f-0f0f-0f0f-0f0f0f0f0f0f".into();
        let text = export(&prefs).unwrap();
        for private in ["payroll-secret", "Ana", "agent-secret", "docs-secret", "0f0f0f0f"] {
            assert!(!text.contains(private), "{private} must not be exported");
        }
        let bundle = exported(&prefs);
        assert_eq!((bundle["format"].as_str(), bundle["app"].as_str()), (Some(FORMAT), Some(APP)));
        let settings = &bundle["settings"];
        assert_eq!(key_set(settings, None), REVIEWED_TOP);
        assert_eq!(key_set(settings, Some("editing")), REVIEWED_EDITING);
    }

    const REVIEWED_TOP: [&str; 47] = [
        "alignmentGuides",
        "animations",
        "backstage",
        "backstagePage",
        "captionLabels",
        "caretAnimation",
        "checkSpelling",
        "darkPage",
        "dateTimeFormat",
        "dateTimeLanguage",
        "dateTimeUpdate",
        "dictionary",
        "editing",
        "fontDownloadNotice",
        "fontPicker",
        "inkPens",
        "keyboard",
        "keytipsEnabled",
        "language",
        "lastCaptionLabel",
        "miniToolbar",
        "navPane",
        "navTab",
        "numerals",
        "optionsPane",
        "panePlaces",
        "printBackgrounds",
        "quickAccessToolbar",
        "readAloudRate",
        "readAloudSkipCitations",
        "recentColors",
        "recentCount",
        "recentSymbols",
        "ribbon",
        "ribbonCollapsed",
        "scrollSpeed",
        "showDiscord",
        "startScreen",
        "statusCount",
        "stylesPaneDock",
        "tab",
        "tableGridlines",
        "theme",
        "tintaLook",
        "touchpadScrollSpeed",
        "uiScale",
        "updateFieldsBeforePrint",
    ];
    const REVIEWED_EDITING: [&str; 25] = [
        "autocorrect",
        "checkSpelling",
        "countNotes",
        "defaultLanguage",
        "defaultZoom",
        "detectLanguage",
        "ignoreInternet",
        "ignoreNumbers",
        "ignoreUppercase",
        "insertKeyOvertype",
        "markGrammar",
        "marks",
        "markup",
        "measurementUnits",
        "overrideDocumentZoom",
        "overtype",
        "paperColor",
        "pasteAdjustsSpacing",
        "printMarkup",
        "readPageColor",
        "region",
        "skipBlankListParagraphs",
        "textSmoothing",
        "tintaUpdates",
        "typingReplacesSelection",
    ];

    #[test]
    fn a_roundtrip_restores_the_choices_and_keeps_the_rest() {
        let mut keys = craft::keymap::Overrides::default();
        keys.insert("format.bold", vec!["Mod+Shift+B".into()]);
        let saved = Prefs { keyboard: crate::prefs::Shortcuts(keys), tinta_look: !Prefs::default().tinta_look, ..Default::default() };
        let text = export(&saved).unwrap();
        let here = Prefs { recent: vec!["/kept.docx".into()], ..Default::default() };
        let (got, skipped) = import(&here, &text).unwrap();
        assert_eq!(got.keyboard.0.get("format.bold"), Some(&["Mod+Shift+B".to_string()][..]));
        assert_ne!(got.tinta_look, here.tinta_look);
        assert_eq!(got.recent, here.recent);
        assert_eq!(skipped, 0);
    }

    #[test]
    fn a_value_that_does_not_fit_costs_only_itself_and_foreign_files_are_refused() {
        let text = r#"{"format":"craft-settings","version":1,"app":"wordcraft","settings":{"tintaLook":"banana","ribbonCollapsed":true,"editing":{"overtype":"banana","countNotes":true}}}"#;
        let here = Prefs::default();
        let (got, skipped) = import(&here, text).unwrap();
        assert_eq!(got.tinta_look, here.tinta_look, "the bad value keeps the current one");
        assert!(got.ribbon_collapsed, "its neighbour is applied");
        assert_eq!(got.editing.overtype, here.editing.overtype);
        assert!(got.editing.count_notes, "and a neighbour inside the group too");
        assert_eq!(skipped, 2);
        assert!(import(&here, "not json").is_err());
        assert!(import(&here, r#"{"format":"craft-settings","version":1,"app":"gridcraft","settings":{}}"#).is_err());
        assert!(import(&here, r#"{"format":"craft-settings","version":99,"app":"wordcraft","settings":{}}"#).is_err());
    }

    /// A file written by version 1 of the format keeps loading: this text is frozen. If a change makes it fail, keep reading
    /// the old shape (or raise the version) instead of editing the text.
    #[test]
    fn a_file_written_by_version_one_still_loads() {
        let frozen = r#"{"format":"craft-settings","version":1,"app":"wordcraft","settings":{"keyboard":{"format.bold":["Mod+Shift+B"]}}}"#;
        let (got, skipped) = import(&Prefs::default(), frozen).unwrap();
        assert_eq!(got.keyboard.0.get("format.bold"), Some(&["Mod+Shift+B".to_string()][..]));
        assert_eq!(skipped, 0);
    }
}
