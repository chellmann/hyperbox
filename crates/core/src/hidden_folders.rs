//! The Folders of an IMAP Account that the person does not want in Hyperbox (Settings › the
//! account › "Folders"): the sidebar leaves them out and sync does not read them. The choice
//! stays on this computer: the server's own subscriptions do not change.

use serde_json::{Value, json};

use crate::archive;

/// The Account setting (`Account::settings`): a list of remote ids. The hidden ones are kept,
/// not the shown ones, so a Folder that is new on the server shows.
const KEY: &str = "hidden_folders";

/// The remote ids of the hidden Folders. The chosen archive Folder is never one of them:
/// Archive moves mail there.
pub fn ids(settings: &Value) -> Vec<String> {
    let archive = archive::choice(settings).map(|c| c.id);
    settings
        .get(KEY)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|id| Some(*id) != archive.as_deref())
        .map(str::to_owned)
        .collect()
}

/// `settings` with these hidden Folders; the other settings stay.
pub fn with_ids(settings: &Value, ids: &[String]) -> Value {
    let mut settings = match settings {
        Value::Object(_) => settings.clone(),
        _ => json!({}),
    };
    let map = settings.as_object_mut().expect("an object");
    if ids.is_empty() {
        map.remove(KEY);
    } else {
        map.insert(KEY.into(), json!(ids));
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_other_settings_and_never_hides_the_chosen_archive() {
        let hidden = ["Work".to_owned(), "Done".to_owned()];
        let settings = with_ids(&json!({ "sync_days": 30 }), &hidden);
        assert_eq!(ids(&settings), hidden);
        assert_eq!(settings["sync_days"], 30);
        let choice = archive::Choice {
            id: "Done".into(),
            name: "Done".into(),
        };
        assert_eq!(
            ids(&archive::with_choice(&settings, Some(&choice))),
            ["Work"]
        );
        assert_eq!(with_ids(&settings, &[]), json!({ "sync_days": 30 }));
        for bad in [json!(null), json!({ KEY: "x" }), json!({ KEY: [1, null] })] {
            assert!(ids(&bad).is_empty(), "{bad}");
        }
    }
}
