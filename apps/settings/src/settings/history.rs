//! The notification history: what arrived in the last 24 hours, which Larks
//! keeps in a file only its owner can read while the history is on.

use std::path::PathBuf;

use gpui::{Context, Div, ObjectFit, StyledImage, div, img, prelude::*};
use larks_look::words::tr;
use larks_look_gpui::{Icon, dp, solid, sp};
use serde_json::Value;

use super::parts::{ROW_GAP, ROW_PAD};
use super::{Layer, Settings};
use crate::catalog::Section;
use crate::{apps, clock};

/// The page is read, not searched: the newest are enough.
const SHOWN: usize = 150;
const ICON: f32 = 32.;

/// One notification that arrived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Arrived {
    /// Milliseconds since the epoch.
    time: i64,
    app: String,
    desktop_entry: String,
    package: String,
    title: String,
    text: String,
}

impl Settings {
    /// Reads the history Larks keeps.
    pub(super) fn read_history(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let arrived = cx.background_spawn(async { read() }).await;
            let _ = this.update(cx, |view, cx| {
                view.arrived = arrived;
                cx.notify();
            });
        })
        .detach();
    }

    /// The Notification history page: its switch, then what arrived, newest
    /// first.
    pub(super) fn history_page(
        &self,
        sections: &'static [Section],
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let mut parts = self.page(sections, layer, cx);
        // Turned off, Larks forgets it all.
        if self.kept("notifications.history") != Some(&Value::Bool(true)) {
            return parts;
        }
        parts.push(self.chip_row(tr("Last 24 hours")));
        if self.arrived.is_empty() {
            parts.push(self.rows_island(std::iter::once(()), |(), ends| {
                self.row(
                    "history-none",
                    None,
                    tr("No recent notifications"),
                    None,
                    ends,
                )
            }));
            return parts;
        }
        let whole_day = self.kept("localization.twentyFourHourClock") != Some(&Value::Bool(false));
        let today = clock::now().tm_yday;
        parts.push(self.rows_island(
            self.arrived.iter().take(SHOWN).enumerate(),
            |(ix, arrived), ends| {
                let app = self.installed.apps.iter().find(|app| arrived.from(app));
                let name = app.map_or(&arrived.app, |app| &app.name);
                let at = clock::local((arrived.time / 1000) as _);
                let mut when = hour(at.tm_hour, at.tm_min, whole_day);
                if at.tm_yday != today {
                    when = format!("{}, {when}", tr("Yesterday"));
                }
                let picture = match app.and_then(|app| app.icon.as_ref()) {
                    Some(path) => img(path.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain)
                        .into_any_element(),
                    None => self.tile(Icon::Bell, ICON).into_any_element(),
                };
                let secondary = solid(self.look.palette.secondary);
                let line = |text: &str| div().text_size(sp(14.)).child(text.to_owned());
                // Its own words, never translated.
                let row =
                    div()
                        .id(("history", ix))
                        .flex()
                        .items_start()
                        .gap(dp(ROW_GAP))
                        .px(dp(ROW_PAD))
                        .py(dp(12.))
                        .child(div().flex_none().size(dp(ICON)).child(picture))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(dp(2.))
                                .child(
                                    line(&format!("{name} • {when}"))
                                        .text_color(secondary)
                                        .truncate(),
                                )
                                .children(
                                    (!arrived.title.is_empty())
                                        .then(|| div().truncate().child(arrived.title.clone())),
                                )
                                .children((!arrived.text.is_empty()).then(|| {
                                    line(&arrived.text).text_color(secondary).line_clamp(3)
                                })),
                        );
                self.card(row, ends)
            },
        ));
        parts
    }
}

impl Arrived {
    /// Whether `app` posted it.
    fn from(&self, app: &apps::App) -> bool {
        match &app.android {
            Some(android) => android.package == self.package,
            None => {
                !self.desktop_entry.is_empty()
                    && app.id.trim_end_matches(".desktop")
                        == self.desktop_entry.trim_end_matches(".desktop")
            }
        }
    }
}

fn hour(hour: i32, minute: i32, whole_day: bool) -> String {
    if whole_day {
        return format!("{hour:02}:{minute:02}");
    }
    let half = if hour < 12 { "AM" } else { "PM" };
    format!("{}:{minute:02} {half}", (hour + 11) % 12 + 1)
}

/// The history, newest first.
fn read() -> Vec<Arrived> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")));
    state
        .and_then(|state| std::fs::read(state.join("larks/notification-history.json")).ok())
        .map(|kept| parse(&kept, clock::seconds_now()))
        .unwrap_or_default()
}

fn parse(kept: &[u8], now: i64) -> Vec<Arrived> {
    let Ok(Value::Array(kept)) = serde_json::from_slice(kept) else {
        return Vec::new();
    };
    let mut arrived: Vec<Arrived> = kept
        .iter()
        .filter_map(|entry| {
            let word = |key: &str| {
                entry
                    .get(key)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            Some(Arrived {
                time: entry.get("time")?.as_i64()?,
                app: word("app"),
                desktop_entry: word("desktopEntry"),
                package: word("package"),
                title: word("title"),
                text: word("text"),
            })
        })
        // Larks drops the old ones only as new ones come.
        .filter(|arrived| arrived.time > (now - 24 * 60 * 60) * 1000)
        .collect();
    arrived.sort_by_key(|arrived| std::cmp::Reverse(arrived.time));
    arrived
}

#[cfg(test)]
mod tests {
    use super::{hour, parse};

    #[test]
    fn reads_the_last_day_newest_first() {
        let kept = br#"[
            {"time": 1000, "app": "Old"},
            {"time": 90000000, "app": "First", "title": "a"},
            {"app": "No time"},
            {"time": 95000000, "app": "Second", "text": "b"},
            {"time": 95000400, "app": "Same second"}
        ]"#;
        let arrived = parse(kept, 100_000);
        let apps: Vec<&str> = arrived.iter().map(|each| each.app.as_str()).collect();
        assert_eq!(apps, ["Same second", "Second", "First"]);
        assert!(parse(b"nonsense", 0).is_empty());
    }

    #[test]
    fn the_hour_follows_the_clock() {
        assert_eq!(hour(17, 5, true), "17:05");
        assert_eq!(hour(17, 5, false), "5:05 PM");
        assert_eq!(hour(0, 30, false), "12:30 AM");
        assert_eq!(hour(12, 0, false), "12:00 PM");
    }
}
