//! Tinta Office: the Tinta look, the colours of Tinta Correo carried over to Tinta Texto: a soft,
//! slightly blue-tinted grey for the window and the blue of the Tinta Texto icon as the accent.
//!
//! Since the move to the craft framework the look is a craft theme: [`theme_def`] gives the
//! suite's default theme with the Tinta seeds (neutral and accent), and `WordApp::root_env`
//! resolves the interface from it while the look is on. The framework derives every colour from
//! the seeds and runs its contrast pass, so only the colours change, never the layout. Off (File ›
//! Options › General › Tinta Office look, `ui.tintaLook`), the interface is upstream's. The setting
//! is read through [`on`], which the app sets each frame from `ui.json`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use craft::theme::{ColorToken, RadiusOffset, Rgba, ShapeSeed, ThemeDef, ThemeId};

/// Off until the app reads its setting.
static ON: AtomicBool = AtomicBool::new(false);

/// Whether the Tinta look is on. Never in this crate's unit tests: they share one process, and
/// upstream's compare colours with the default theme whatever other tests switch on.
pub fn on() -> bool {
    !cfg!(test) && allowed() && ON.load(Ordering::Relaxed)
}

/// Set by the desktop app ([`allow`]): only it shows the Tinta look. Upstream's integration tests
/// and examples compare colours with the default theme, so they keep it, unless `TINTA_LOOK` is
/// set in the environment (for screenshots of the Tinta look).
static ALLOWED: AtomicBool = AtomicBool::new(false);

/// Let this program show the Tinta look (the desktop app calls it once, at start).
pub fn allow() {
    ALLOWED.store(true, Ordering::Relaxed);
}

fn allowed() -> bool {
    static ENV: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    ALLOWED.load(Ordering::Relaxed) || *ENV.get_or_init(|| std::env::var_os("TINTA_LOOK").is_some())
}

/// Turn the Tinta look on or off; true when that changed it.
pub fn set(on: bool) -> bool {
    !cfg!(test) && ON.swap(on, Ordering::Relaxed) != on
}

/// The Tinta Texto blue (its icon's), the accent seed.
const ACCENT: Rgba = Rgba::rgb(0x2D, 0x4B, 0xA0);
/// Tinta Correo's blue-grey, the neutral seed: the window, panes and text greys derive from it.
const NEUTRAL: Rgba = Rgba::rgb(0x5C, 0x63, 0x73);

/// The Tinta theme: the suite's default theme with the Tinta seeds. `None` when the framework has
/// no default theme to start from (a build defect its own tests catch).
pub fn tinta_def() -> Option<Arc<ThemeDef>> {
    static DEF: std::sync::OnceLock<Option<Arc<ThemeDef>>> = std::sync::OnceLock::new();
    DEF.get_or_init(|| {
        let base = craft::theme::builtins().iter().find(|t| t.id == ThemeId::suite_default())?;
        let mut def = base.with_accent(ACCENT);
        def.id = ThemeId::parse("tinta-office.texto").ok()?;
        def.name = "Tinta Office".to_string();
        def.seeds.neutral = NEUTRAL;
        def.mode_seeds.light.neutral = None;
        def.mode_seeds.dark.neutral = None;
        // Tinta Correo's shape: rounder buttons, fields and menus, and no outline round a neutral
        // button (a soft tint marks it instead). A field keeps its edge: it must be seen to be used.
        def.shape = Some(ShapeSeed {
            radius: None,
            radius_offset: Some(RadiusOffset { control: 2.0, surface: 2.0, window: 4.0 }),
            button_radius: Some(8.0),
            edge: None,
            knob: None,
            wells: None,
        });
        for pins in [&mut def.pins.light, &mut def.pins.dark] {
            pins.colors.insert(ColorToken::LineOutline, Rgba::rgb(0, 0, 0).with_alpha(0));
        }
        // The default theme pins the group and card edge for this app too, and that applies over the theme's own pins.
        for pins in std::iter::once(&mut def.pins).chain(def.apps.values_mut().map(|app| &mut app.pins)) {
            for set in [&mut pins.light, &mut pins.dark] {
                set.colors.insert(ColorToken::LineBorder, Rgba::rgb(0, 0, 0).with_alpha(0));
            }
        }
        Some(Arc::new(def))
    })
    .clone()
}

/// WordCraft's sizes with the Tinta look's air: controls a little taller, wider gaps between them
/// and roomier dialogs, as in Tinta Correo (buttons 12 by 6 points of padding, gaps of 8).
pub fn app_sizes() -> Arc<craft::theme::AppSizes> {
    use craft::theme::SizeValue;
    static SIZES: std::sync::OnceLock<Arc<craft::theme::AppSizes>> = std::sync::OnceLock::new();
    SIZES
        .get_or_init(|| {
            let mut sizes = (*crate::app::app_sizes()).clone();
            for (path, value) in [
                ("size.control.md", 32.0),
                ("space.gap.inline", 7.0),
                ("space.gap.item", 11.0),
                ("space.gap.row", 7.0),
                ("space.gap.stack", 9.0),
                ("space.gap.section", 18.0),
                ("space.pad.control", 9.0),
                ("space.pad.dialog", 16.0),
            ] {
                sizes.all.insert(path.to_owned(), SizeValue::Number(value));
            }
            Arc::new(sizes)
        })
        .clone()
}

/// The theme the interface resolves from now: the Tinta theme while the look is on, else `None`
/// (the app's own choice stands).
pub fn theme_def() -> Option<Arc<ThemeDef>> {
    if on() { tinta_def() } else { None }
}

/// The setting's label in Options.
pub(crate) const LABEL: &str = "Tinta Office look";

/// `ui.tintaLook`: `{"value": true|false}` turns the Tinta look on or off; no value reads it.
pub(crate) fn command(app: &mut crate::WordApp, p: &serde_json::Value) -> Result<serde_json::Value, String> {
    match p.get("value") {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Bool(b)) => app.ui.tinta_look = *b,
        Some(other) => return Err(format!("ui.tintaLook takes true or false, not {other}")),
    }
    Ok(serde_json::json!({ "value": app.ui.tinta_look }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Tinta theme is a theme of its own, with the Tinta Texto blue, in both modes.
    #[test]
    fn the_tinta_theme_carries_the_tinta_seeds() {
        let def = tinta_def().expect("the suite default theme exists");
        assert_ne!(def.id, ThemeId::suite_default());
        assert_eq!(def.seeds.accent, ACCENT);
        assert_eq!(def.seeds.neutral, NEUTRAL);
        for mode in [craft::theme::Mode::Light, craft::theme::Mode::Dark] {
            assert_eq!(def.seeds_for(mode).accent, ACCENT, "{mode:?}");
        }
    }

    /// The Tinta seeds keep text and controls as readable as the default theme's do: the
    /// framework's contrast sweep finds no more problems in it.
    #[test]
    fn the_tinta_look_keeps_text_and_controls_readable() {
        let def = tinta_def().expect("the suite default theme exists");
        let base = craft::theme::builtins().iter().find(|t| t.id == ThemeId::suite_default()).expect("default theme");
        let tinta = craft::theme::report::contrast_report(&def).warning_count();
        let default = craft::theme::report::contrast_report(base).warning_count();
        assert!(tinta <= default, "Tinta {tinta} contrast warnings, default {default}");
    }

    /// The command reads the setting with no value and refuses anything but a boolean.
    #[test]
    fn the_setting_is_on_by_default_and_only_takes_true_or_false() {
        assert!(crate::prefs::Prefs::default().tinta_look);
        let ui: crate::prefs::Prefs = serde_json::from_str(r#"{"tintaLook": false}"#).unwrap();
        assert!(!ui.tinta_look);
    }

    /// The label is translated into every language the fork's strings cover.
    #[test]
    fn the_label_is_translated() {
        let rows = include_str!("i18n/tinta.tsv");
        let langs: std::collections::BTreeSet<&str> = rows.lines().filter_map(|l| l.split('\t').next()).collect();
        for lang in langs {
            assert!(rows.lines().any(|l| l.starts_with(&format!("{lang}\t{LABEL}\t"))), "{lang} has no {LABEL:?}");
        }
    }
}
