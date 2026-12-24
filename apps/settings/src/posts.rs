//! Which apps posted notifications in the last week, as larksd notes them.

use std::collections::HashMap;

use serde_json::Value;

use crate::apps::App;

/// NotificationUsageStats looks this far back.
const DAYS: u64 = 7;

/// What one app posted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Posted {
    /// What it calls itself.
    pub name: String,
    /// Its last one, in milliseconds since the epoch.
    pub last: u64,
    /// How many in the week.
    pub week: u64,
}

/// By Android package, desktop entry without its suffix, or name.
pub type Posts = HashMap<String, Posted>;

pub fn read() -> Posts {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".local/state"))
        });
    state
        .and_then(|state| {
            std::fs::read_to_string(state.join("larks/notification-apps.json")).ok()
        })
        .map(|text| parse(&text))
        .unwrap_or_default()
}

fn parse(text: &str) -> Posts {
    let Ok(kept) = serde_json::from_str::<Value>(text) else {
        return Posts::new();
    };
    kept["apps"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(key, posted)| {
            Some((
                key.clone(),
                Posted {
                    name: posted["name"].as_str()?.to_owned(),
                    last: posted["last"].as_u64()?,
                    week: posted["days"]
                        .as_object()?
                        .values()
                        .filter_map(Value::as_u64)
                        .sum(),
                },
            ))
        })
        .collect()
}

/// Android's four lists (AppFilterRegistry's for notifications).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Recent,
    Frequent,
    All,
    Off,
}

impl Filter {
    pub const EACH: [Filter; 4] = [Filter::Recent, Filter::Frequent, Filter::All, Filter::Off];

    pub fn title(self) -> &'static str {
        match self {
            Filter::Recent => "Most recent",
            Filter::Frequent => "Most frequent",
            Filter::All => "All apps",
            Filter::Off => "Turned off",
        }
    }
}

/// One row of the list.
#[derive(Clone, Debug)]
pub struct Row<'a> {
    /// What `notifications.blocked` calls it.
    pub key: String,
    pub name: String,
    /// None for one that posts but is not in the drawer.
    pub app: Option<&'a App>,
    pub posted: Option<Posted>,
}

/// What `app`'s notifications are known by.
pub fn key(app: &App, posts: &Posts) -> String {
    if let Some(android) = &app.android {
        return android.package.clone();
    }
    let entry = app.id.trim_end_matches(".desktop");
    // Some name no desktop entry with what they post.
    if !posts.contains_key(entry) && posts.contains_key(&app.name) {
        return app.name.clone();
    }
    entry.to_owned()
}

/// The apps `filter` shows, in its order.
pub fn rows<'a>(
    apps: &'a [App],
    posts: &Posts,
    blocked: &[String],
    filter: Filter,
    wanted: &str,
) -> Vec<Row<'a>> {
    let wanted = wanted.trim().to_lowercase();
    let mut seen = std::collections::HashSet::new();
    let mut rows: Vec<Row> = Vec::new();
    for app in apps {
        let key = key(app, posts);
        // One row for a package, whose activities may each have an icon.
        if seen.insert(key.clone()) {
            rows.push(Row {
                name: app.name.clone(),
                app: Some(app),
                posted: posts.get(&key).cloned(),
                key,
            });
        }
    }
    for (key, posted) in posts {
        if seen.insert(key.clone()) {
            let name = if posted.name.is_empty() { key } else { &posted.name };
            rows.push(Row {
                key: key.clone(),
                name: name.clone(),
                app: None,
                posted: Some(posted.clone()),
            });
        }
    }
    rows.retain(|row| {
        row.name.to_lowercase().contains(&wanted)
            && match filter {
                Filter::Recent | Filter::Frequent => row.posted.is_some(),
                Filter::All => true,
                Filter::Off => blocked.contains(&row.key),
            }
    });
    rows.sort_by(|a, b| {
        let by = |row: &Row| match (&row.posted, filter) {
            (Some(posted), Filter::Recent) => posted.last,
            (Some(posted), Filter::Frequent) => posted.week,
            _ => 0,
        };
        by(b)
            .cmp(&by(a))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.key.cmp(&b.key))
    });
    rows
}

/// How often an app posts, as Android says it: a count and its words.
pub fn often(week: u64) -> (u64, &'static str) {
    match ((week + DAYS / 2) / DAYS, week) {
        (1, _) => (1, "About 1 notification per day"),
        (0, 1) => (1, "About 1 notification per week"),
        (0, week) => (week, "About {count} notifications per week"),
        (daily, _) => (daily, "About {count} notifications per day"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::Android;

    fn app(id: &str, name: &str, package: Option<&str>) -> App {
        App {
            id: id.into(),
            name: name.into(),
            android: package.map(|package| Android {
                package: package.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn names(rows: &[Row]) -> Vec<String> {
        rows.iter().map(|row| row.name.clone()).collect()
    }

    #[test]
    fn each_filter_has_its_apps_and_order() {
        let apps = [
            app("org.x.Mail.desktop", "mail", None),
            app("chat1.desktop", "Chat", Some("com.chat")),
            app("chat2.desktop", "Chat too", Some("com.chat")),
            app("old.desktop", "Old", None),
            app("quiet.desktop", "Quiet", None),
        ];
        let posts = parse(
            r#"{"version":1,"apps":{
            "org.x.Mail":{"name":"Mail","last":5,"days":{"1":9,"2":1}},
            "com.chat":{"name":"Chat","last":9,"days":{"2":3}},
            "Old":{"name":"Old","last":1,"days":{"2":1}},
            "com.services":{"name":"Services","last":7,"days":{"2":2}}}}"#,
        );
        let blocked = ["Old".to_owned(), "quiet".to_owned()];
        let of = |filter| names(&rows(&apps, &posts, &blocked, filter, ""));
        assert_eq!(of(Filter::Recent), ["Chat", "Services", "mail", "Old"]);
        assert_eq!(of(Filter::Frequent), ["mail", "Chat", "Services", "Old"]);
        assert_eq!(of(Filter::All), ["Chat", "mail", "Old", "Quiet", "Services"]);
        assert_eq!(of(Filter::Off), ["Old", "Quiet"]);
        assert_eq!(names(&rows(&apps, &posts, &blocked, Filter::All, " MA")), ["mail"]);
        assert!(parse("[").is_empty());
    }

    #[test]
    fn how_often_reads_as_androids() {
        assert_eq!(often(1), (1, "About 1 notification per week"));
        assert_eq!(often(3), (3, "About {count} notifications per week"));
        assert_eq!(often(7), (1, "About 1 notification per day"));
        assert_eq!(often(70), (10, "About {count} notifications per day"));
    }
}
