//! The built-in assistant's pane and settings section (experimental, off until the person turns
//! it on in File › Options › Agents). The logic is `craft-assist`, WordCraft's adapter is
//! `wordcraft-assist`; this file draws them and runs what the person did through the app's
//! commands.

use craft_assist::{Ask, AssistSettings, Assistant, ErrorKind, Session, Status, Update};
use craft_assist_ui::{
    AssistPanel, ConsentAction, Destination, Look, Palette, PanelAction, PanelView, ProposalAction, SettingsSection, consent_card,
};
use serde_json::json;
use wordcraft_assist::{WordDraft, WordWorkspace, app_info, policy, selection_chip};

use crate::WordApp;

/// What the assistant keeps between frames.
#[derive(Default)]
pub struct AssistState {
    assistant: Option<Assistant>,
    panel: AssistPanel,
    section: SettingsSection,
    session: Option<Session<WordDraft>>,
    /// A request waiting for the person's consent to send text to the provider.
    consent: Option<Ask>,
    /// The pass the pane was last drawn in, to focus the request line when it opens.
    last_pass: u64,
    /// The egui pass in which the pane opened: the request line asks for focus in every call of it.
    focus_pass: u64,
    /// The egui pass the pane body last ran in, and how many times in it.
    body_pass: u64,
    body_calls: u8,
    settings_pass: u64,
    settings_calls: u8,
    /// The selection the chips were made for.
    chips_for: Option<String>,
}

impl AssistState {
    #[cfg(test)]
    pub(crate) fn request_text(&self) -> &str {
        &self.panel.prompt.text
    }

    /// Uses `assistant` instead of the person's saved one (tests).
    #[cfg(test)]
    pub(crate) fn set_assistant(&mut self, assistant: Assistant) {
        self.assistant = Some(assistant);
    }

    fn assistant(&mut self) -> Option<&mut Assistant> {
        if self.assistant.is_none() {
            self.assistant = load();
        }
        self.assistant.as_mut()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn load() -> Option<Assistant> {
    // Tests never read or write the person's own settings file.
    let settings =
        if cfg!(test) { AssistSettings::default() } else { AssistSettings::load(&craft_assist::settings::default_path()?).unwrap_or_default() };
    Some(Assistant::with_https(settings, std::sync::Arc::new(craft_assist::settings::OsKeyring::new())))
}

#[cfg(target_arch = "wasm32")]
fn load() -> Option<Assistant> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn save(assistant: &Assistant) {
    if cfg!(test) {
        return;
    }
    if let Some(path) = craft_assist::settings::default_path() {
        // A failed save leaves the old file; the next change tries again.
        let _ = assistant.settings.save(&path);
    }
}

#[cfg(target_arch = "wasm32")]
fn save(_: &Assistant) {}

fn tr(s: &str) -> String {
    crate::i18n::t(s).to_string()
}

/// A line of explanation, drawn by the framework so the pane's two passes keep their ids apart.
fn note(ui: &mut egui::Ui, text: &str) {
    use craft::ui::contract::Show;
    craft::ui::display::Text::new(tr(text)).show(ui);
}

/// The theme tokens as the assistant's palette.
fn palette(ui: &egui::Ui) -> Palette {
    use craft::ui::style::rgba_color;
    let c = &craft::ui::runtime::env::Env::of(ui).tokens.color;
    Palette {
        surface: rgba_color(c.surface.panel),
        border: rgba_color(c.line.border),
        text: rgba_color(c.text.normal),
        weak_text: rgba_color(c.text.muted),
        accent: rgba_color(c.accent.strong),
        warning: rgba_color(c.status.warn.fg),
        error: rgba_color(c.status.bad.fg),
    }
}

/// egui's own widgets (the request field, checkbox, buttons) take their colours from the visuals,
/// which the craft theme does not drive: set the ones the assistant's widgets use from the tokens.
fn themed(ui: &mut egui::Ui) {
    use craft::ui::style::rgba_color;
    let c = craft::ui::runtime::env::Env::of(ui).tokens.color;
    let v = ui.visuals_mut();
    v.override_text_color = Some(rgba_color(c.text.normal));
    v.extreme_bg_color = rgba_color(c.surface.control);
    v.hyperlink_color = rgba_color(c.accent.text);
    v.selection.bg_fill = rgba_color(c.accent.soft);
    v.selection.stroke = egui::Stroke::new(1.0, rgba_color(c.accent.on_soft));
    v.widgets.noninteractive.fg_stroke.color = rgba_color(c.text.normal);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.fg_stroke.color = rgba_color(c.text.normal);
        w.bg_stroke.color = rgba_color(c.line.control_edge);
    }
    v.widgets.inactive.weak_bg_fill = rgba_color(c.surface.control);
    v.widgets.inactive.bg_fill = rgba_color(c.surface.control);
}

fn language_name(code: &str) -> String {
    match code {
        "en" => "English",
        "uk" => "Ukrainian",
        "es" => "Spanish",
        "ca" => "Catalan",
        "gl" => "Galician",
        "eu" => "Basque",
        "it" => "Italian",
        "fr" => "French",
        "de" => "German",
        "pl" => "Polish",
        "ro" => "Romanian",
        "cs" => "Czech",
        "lt" => "Lithuanian",
        "pt" => "Portuguese",
        other => other,
    }
    .to_string()
}

/// The "Built-in assistant" section of File › Options › Agents.
pub(crate) fn settings_section(app: &mut WordApp, ui: &mut egui::Ui) {
    let look = Look { tr: &tr, palette: palette(ui) };
    ui.add_space(8.0);
    if app.assist.assistant().is_none() {
        ui.heading(tr("Built-in assistant"));
        note(ui, "The built-in assistant is not available in the web version.");
        return;
    }
    // The section draws its own heading, "Built-in assistant": only the mark goes above it.
    note(ui, "Experimental");
    // The page may be measured and drawn in one egui pass; the section's plain egui widgets would
    // claim the same ids twice, so each measuring call gets its own scope (as in `pane`).
    let call = scope_call(ui, &mut app.assist.settings_pass, &mut app.assist.settings_calls);
    let AssistState { section, assistant: Some(assistant), .. } = &mut app.assist else { return };
    let changed = ui.push_id(("assistant-settings", call), |ui| section.show(ui, &look, assistant)).inner;
    if changed {
        save(assistant);
    }
}

/// The id scope of this call. The host measures a body (sizing passes, possibly several, and only
/// in the first passes after it opens) before it draws it; the measuring calls take numbers from
/// 1 up in the egui pass, and the drawing call is always 0. The drawn widgets keep their ids from
/// one pass to the next, so a focused field stays focused (the first letter typed is not lost).
fn scope_call(ui: &egui::Ui, pass_seen: &mut u64, calls: &mut u8) -> u8 {
    if !ui.is_sizing_pass() {
        return 0;
    }
    let pass = ui.ctx().cumulative_pass_nr();
    let call = if *pass_seen == pass { calls.saturating_add(1) } else { 1 };
    *pass_seen = pass;
    *calls = call;
    call
}

/// The assistant's pane: the conversation, the proposal and the request line.
pub(crate) fn pane(app: &mut WordApp, ui: &mut egui::Ui) {
    use craft::ui::contract::ShowContainer;
    // The pane host measures the body before drawing it, in the same `Ui`: the framework's stack
    // keeps the two passes' widget ids apart.
    craft::ui::layout_components::Stack::new().fill_width().show(ui, |ui, _| {
        // The assistant's parts are plain egui widgets, which take their ids from their place:
        // the calls that measure and the one that draws would claim the same ones.
        let call = scope_call(ui, &mut app.assist.body_pass, &mut app.assist.body_calls);
        ui.push_id(("assistant-pane", call), |ui| {
            themed(ui);
            pane_body(app, ui);
        });
    });
}

fn pane_body(app: &mut WordApp, ui: &mut egui::Ui) {
    let look = Look { tr: &tr, palette: palette(ui) };
    let pass = ui.ctx().cumulative_pass_nr();
    if app.assist.last_pass + 1 < pass {
        app.assist.focus_pass = pass;
        app.assist.chips_for = None;
    }
    // The pane host measures the body and then draws it in the same pass, and a focus request is
    // used up by the first call: ask again in the second, or the drawn field never gets it.
    if app.assist.focus_pass == pass {
        app.assist.panel.prompt.focus();
    }
    app.assist.last_pass = pass;
    if app.assist.assistant().is_none() {
        note(ui, "The built-in assistant is not available in the web version.");
        return;
    }
    let enabled = app.assist.assistant.as_ref().is_some_and(|a| a.settings.enabled);
    if !enabled {
        note(ui, "The built-in assistant is off. Turn it on, choose a connection and a model in File › Options › Agents.");
        return;
    }
    poll(app, &look);
    refresh_chips(app);
    let mut action = None;
    let mut consent_action = None;
    if app.assist.consent.is_some()
        && let Some(assistant) = app.assist.assistant.as_ref()
        && let Some(conn) = assistant.settings.active_connection()
    {
        consent_action = consent_card(ui, &look, &conn.label, &conn.endpoint, None, false);
    }
    let destination = match app.assist.assistant.as_ref().and_then(|a| a.settings.active_connection()) {
        Some(c) => Destination { label: c.label.clone(), local: c.is_local() },
        None => Destination::default(),
    };
    {
        let session = app.assist.session.as_ref();
        let view = PanelView {
            destination: &destination,
            status: session.map(|s| s.status()),
            proposal: session.and_then(|s| s.proposal()).map(|p| (p.reply.as_str(), p.changes.as_slice())),
        };
        action = action.or(app.assist.panel.show(ui, &look, &view));
    }
    if let Some(a) = consent_action {
        consent(app, a);
    }
    if let Some(action) = action {
        act(app, &look, action);
    }
}

fn poll(app: &mut WordApp, look: &Look<'_>) {
    let ctx_busy = app.assist.session.as_ref().is_some_and(|s| s.is_busy());
    if !ctx_busy {
        return;
    }
    let AssistState { session, panel, assistant, .. } = &mut app.assist;
    let Some(session) = session.as_mut() else { return };
    let mut ws = WordWorkspace::new(&mut app.session, &tr);
    let update = session.poll(&mut ws, &|_| false);
    match update {
        Update::Working | Update::Approval => {}
        Update::Proposal => panel.record(look, session.status(), true),
        Update::Answered | Update::Cancelled | Update::Failed(_) => panel.record(look, session.status(), false),
        Update::Applied => {
            panel.record(look, session.status(), false);
            panel.note(tr("Changes applied as one undo step."));
        }
    }
    if let Status::Done(outcome) = session.status()
        && !matches!(update, Update::Working | Update::Approval)
        && let Some(a) = assistant.as_mut()
    {
        a.record_usage(outcome.usage);
        save(a);
    }
}

fn refresh_chips(app: &mut WordApp) {
    if app.assist.session.as_ref().is_some_and(|s| s.is_busy()) {
        return;
    }
    let key = app.session.selected_text();
    if app.assist.chips_for.as_deref() == Some(key.as_str()) {
        return;
    }
    app.assist.chips_for = Some(key);
    app.assist.panel.prompt.chips = selection_chip(&app.session, &tr).into_iter().collect();
}

fn start(app: &mut WordApp, ask: Ask) {
    let AssistState { assistant, session, panel, consent, .. } = &mut app.assist;
    let Some(assistant) = assistant.as_ref() else { return };
    let mut ws = WordWorkspace::new(&mut app.session, &tr);
    let lang = language_name(crate::i18n::current().code());
    match Session::start(assistant, &mut ws, app_info(&lang), policy(), &ask, &tr("Assistant")) {
        Ok(s) => *session = Some(s),
        Err(e) if e.kind == ErrorKind::ConsentNeeded => *consent = Some(ask),
        Err(e) => {
            let text = if e.message.is_empty() { tr(e.summary()) } else { format!("{} {}", tr(e.summary()), e.message) };
            panel.note(text);
        }
    }
}

fn consent(app: &mut WordApp, action: ConsentAction) {
    let ask = app.assist.consent.take();
    if action != ConsentAction::Allow {
        return;
    }
    if let Some(assistant) = app.assist.assistant.as_mut()
        && let Some(conn) = assistant.settings.active_connection().cloned()
    {
        assistant.settings.grant_consent(&conn);
        save(assistant);
    }
    if let Some(ask) = ask {
        start(app, ask);
    }
}

fn act(app: &mut WordApp, look: &Look<'_>, action: PanelAction) {
    match action {
        PanelAction::Submit(ask) => start(app, ask),
        PanelAction::Refine(prompt) => {
            if let Some(s) = app.assist.session.as_mut() {
                s.refine(&prompt);
            }
        }
        PanelAction::Stop => {
            if let Some(s) = app.assist.session.as_mut() {
                s.stop();
            }
        }
        PanelAction::Answer(allow) => {
            if let Some(s) = app.assist.session.as_mut() {
                s.answer(allow);
            }
        }
        PanelAction::Proposal(ProposalAction::AcceptAll) => {
            let AssistState { session, panel, .. } = &mut app.assist;
            if let Some(s) = session.as_mut() {
                let mut ws = WordWorkspace::new(&mut app.session, &tr);
                match s.accept(&mut ws) {
                    Ok(()) => panel.note(look.t("Changes applied as one undo step.")),
                    Err(e) => panel.note(e.message),
                }
            }
            app.assist.chips_for = None;
        }
        PanelAction::Proposal(ProposalAction::Reject) => {
            if let Some(s) = app.assist.session.as_mut() {
                s.reject();
            }
            app.assist.panel.note(look.t("Changes rejected."));
        }
        PanelAction::Proposal(_) => {}
        PanelAction::Close => {
            // Closing is a command, so an automation client can do the same.
            let _ = app.run("view.assistantPane", json!({"value": false}));
        }
    }
}
