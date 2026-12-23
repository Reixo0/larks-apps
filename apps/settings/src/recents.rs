//! The apps opened last, as Larks's launcher keeps them.

use std::path::PathBuf;

use serde_json::Value;

/// An app's desktop entry id, and when it was last opened, in milliseconds
/// since the epoch, where Larks wrote that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    pub id: String,
    pub at: Option<u64>,
}

pub fn read() -> Vec<Recent> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state"))
        });
    state
        .and_then(|state| {
            std::fs::read_to_string(state.join("larks/application-recents.json")).ok()
        })
        .map(|text| parse(&text))
        .unwrap_or_default()
}

fn parse(text: &str) -> Vec<Recent> {
    let Ok(kept) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    kept["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|entry| {
            Some(Recent {
                id: entry.strip_prefix("desktop:")?.to_owned(),
                at: kept["times"][entry].as_u64(),
            })
        })
        .collect()
}

/// How long ago `at` was, as Android says it: a count and its unit.
pub fn ago(at: u64, now: u64) -> (u64, &'static str) {
    let minutes = now.saturating_sub(at) / 60_000;
    match minutes {
        1 => (1, "1 minute ago"),
        0..60 => (minutes, "{count} minutes ago"),
        60..120 => (1, "1 hour ago"),
        120..1440 => (minutes / 60, "{count} hours ago"),
        1440..2880 => (1, "1 day ago"),
        _ => (minutes / 1440, "{count} days ago"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_have_their_times() {
        let text = r#"{"version":1,"entries":["desktop:a.desktop","local:x","desktop:b.desktop"],
            "times":{"desktop:a.desktop":5}}"#;
        assert_eq!(
            parse(text),
            [
                Recent { id: "a.desktop".into(), at: Some(5) },
                Recent { id: "b.desktop".into(), at: None },
            ]
        );
        assert!(parse("{").is_empty());
    }

    #[test]
    fn times_read_as_androids() {
        let minute = 60_000;
        assert_eq!(ago(0, 30_000), (0, "{count} minutes ago"));
        assert_eq!(ago(0, minute), (1, "1 minute ago"));
        assert_eq!(ago(0, 59 * minute), (59, "{count} minutes ago"));
        assert_eq!(ago(0, 90 * minute), (1, "1 hour ago"));
        assert_eq!(ago(0, 3 * 60 * minute), (3, "{count} hours ago"));
        assert_eq!(ago(0, 50 * 60 * minute), (2, "{count} days ago"));
        assert_eq!(ago(9, 5), (0, "{count} minutes ago"));
    }
}
