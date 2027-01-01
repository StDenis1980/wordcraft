//! Tinta Office: whether the app looks for a new version when it starts, and when a found one was
//! last offered, so the offer comes at most once a day. The app's window makes the check; the choice
//! is in the options and in the command `tools.updateCheck`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{CmdError, CommandSpec};

/// Seconds between two offers that nobody asked for.
const PAUSE: i64 = 24 * 60 * 60;

/// The saved choice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatePrefs {
    pub at_start: bool,
    /// Unix seconds of the last offer, 0 before the first.
    pub last_offer: i64,
}

impl Default for UpdatePrefs {
    fn default() -> Self {
        Self { at_start: true, last_offer: 0 }
    }
}

impl UpdatePrefs {
    /// Whether a start at `now` (Unix seconds) looks for a new version. A last offer in the future
    /// (the clock was set back) doesn't stop it.
    pub fn due(&self, now: i64) -> bool {
        self.at_start && !(0..PAUSE).contains(&now.saturating_sub(self.last_offer))
    }
}

/// A damaged saved value reads as the default and never stops the other preferences from loading.
pub fn lenient<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<UpdatePrefs, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(d)?).unwrap_or_default())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("tools.updateCheck", "Check for New Versions at Start", "File › Options › General", |s, v| {
            match v.get("value") {
                None | Some(Value::Null) => {}
                Some(Value::Bool(on)) => s.prefs.tinta_updates.at_start = *on,
                Some(_) => return Err(CmdError::Params("`value` must be true or false".into())),
            }
            Ok(json!({"value": s.prefs.tinta_updates.at_start}))
        })
        .params("{value?: bool} → {value: bool}; File › Options: whether the app asks GitHub for a newer version when it starts"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;

    #[test]
    fn a_start_looks_once_a_day_until_it_is_turned_off() {
        let mut s = Session::new(wordcraft_doc::Document::new());
        let now = 1_800_000_000;
        assert!(s.prefs.tinta_updates.due(now), "on by default");
        s.prefs.tinta_updates.last_offer = now;
        assert!(!s.prefs.tinta_updates.due(now + 60));
        assert!(s.prefs.tinta_updates.due(now + PAUSE));
        assert!(s.prefs.tinta_updates.due(now - 60), "the clock was set back");
        s.run("tools.updateCheck", &json!({"value": false})).unwrap();
        assert!(!s.prefs.tinta_updates.due(now + PAUSE));
        assert!(s.run("tools.updateCheck", &json!({"value": "no"})).is_err());
    }

    #[test]
    fn a_damaged_choice_reads_as_the_default() {
        #[derive(Deserialize)]
        struct Saved {
            #[serde(deserialize_with = "lenient")]
            updates: UpdatePrefs,
        }
        let saved: Saved = serde_json::from_value(json!({"updates": {"at_start": "maybe"}})).unwrap();
        assert_eq!(saved.updates, UpdatePrefs::default());
    }
}
