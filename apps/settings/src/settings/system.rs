//! The system's pages: Date and time with its time zones, Storage, the apps
//! installed and whether Android apps run, and the language. Each reads
//! what it shows when it opens; the clock again every second while it
//! shows.

use std::time::Duration;

use gpui::{
    Context, Div, Focusable, FontWeight, ObjectFit, SharedString, Stateful, StyledImage, Window, div, img,
    prelude::*,
};
use larks_look::words::{self, fill, tr};
use larks_look_gpui::{Icon, dp, say, solid};
use serde_json::{Value, json};

use super::page::FAINT;
use super::parts::{ROW_FOOT, ROW_GAP, ROW_HEIGHT, ROW_PAD};
use super::{Dialog, Layer, Screen, Settings};
use crate::catalog::{self, Item, Section};
use crate::{about, apps, clock, language, larks, larksdroid};

/// An app's icon in the installed apps, in dp.
pub(super) const APP_ICON: f32 = 36.0;

/// Android's own times for its schedules, in minutes from midnight: 22:00
/// and 6:00.
const EVENING: i64 = 22 * 60;
const MORNING: i64 = 6 * 60;

/// Where the time of day a row asks for is kept, and what it starts as.
fn daily(key: &str) -> Option<(&'static str, i64)> {
    Some(match key {
        "display.dark.start" => ("display.darkStart", EVENING),
        "display.dark.end" => ("display.darkEnd", MORNING),
        "display.nightlight.start" => ("display.nightLightStart", EVENING),
        "display.nightlight.end" => ("display.nightLightEnd", MORNING),
        _ => return None,
    })
}

impl Settings {
    /// Reads the clock every second while Date and time or the time zones
    /// show: the rows say the time, and the network may change it.
    pub(super) fn follow_clock(&mut self, cx: &mut Context<Self>) {
        if !["time", "glance"].iter().any(|page| self.screen.is_page(page))
            && self.screen != Screen::Zones
        {
            self.reading_clock = None;
            return;
        }
        if self.reading_clock.is_some() {
            return;
        }
        self.reading_clock = Some(cx.spawn(async move |this, cx| {
            loop {
                let state = clock::read().await;
                let taken = this.update(cx, |view, cx| {
                    view.clock = state;
                    cx.notify();
                });
                if taken.is_err() {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        }));
    }

    /// Reads how full the storage is at once, and counts the home folder
    /// meanwhile.
    pub(super) fn read_storage(&mut self, cx: &mut Context<Self>) {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_owned());
        self.storage.used = about::storage(&home);
        if self.storage.counting.is_some() {
            return;
        }
        self.storage.counting = Some(cx.spawn(async move |this, cx| {
            let home = cx.background_spawn(async { about::home_used() }).await;
            let _ = this.update(cx, |view, cx| {
                view.storage.home = Some(home);
                view.storage.counting = None;
                cx.notify();
            });
        }));
    }

    /// Reads the apps.
    pub(super) fn read_apps(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let apps = cx.background_spawn(async { apps::read() }).await;
            let _ = this.update(cx, |view, cx| {
                view.installed.apps = apps;
                cx.notify();
            });
        })
        .detach();
    }

    /// Whether a toggle Settings works out itself is on.
    pub(super) fn own_on(&self, item: &Item) -> bool {
        match item.key {
            "time.auto" => self.clock.as_ref().is_some_and(|clock| clock.network),
            "android.run" => self.installed.larksdroid,
            "display.rotation.use" => {
                self.kept("rotationLock.enabled") != Some(&serde_json::Value::Bool(true))
            }
            "display.dark.use" => self.larks.prefs().is_none_or(|prefs| prefs.dark),
            "accessibility.system.rotate" => {
                self.kept("rotationLock.enabled") != Some(&serde_json::Value::Bool(true))
            }
            "accessibility.motion.blur" => {
                self.kept("home.windowBlurs") == Some(&serde_json::Value::Bool(false))
            }
            "notifications.lockscreen.use" => {
                self.kept("notifications.lockPreview") != Some(&serde_json::json!("hidden"))
            }
            "navigation.gesture" | "display.dark.standard" => true,
            "themes.monet.wallpaper" => {
                self.kept("appearance.accentSource") != Some(&serde_json::json!("custom"))
            }
            _ => false,
        }
    }

    pub(super) fn own_flip(&mut self, item: &'static Item, cx: &mut Context<Self>) {
        match item.key {
            "themes.monet.wallpaper" => {
                let source = if self.own_on(item) {
                    "custom"
                } else {
                    "wallpaper"
                };
                self.change(
                    item.title,
                    move |document| {
                        crate::larks::put(
                            document,
                            "appearance.accentSource",
                            serde_json::json!(source),
                        )
                    },
                    cx,
                );
            }
            // Off holds the screen as it is now: the way it is turned is
            // Larks's to find, so none is given.
            "accessibility.motion.blur" => {
                let blurs = self.own_on(item);
                self.change(
                    item.title,
                    move |document| {
                        larks::put(document, "home.windowBlurs", serde_json::json!(blurs))
                    },
                    cx,
                );
            }
            "notifications.lockscreen.use" => {
                let shown = if self.own_on(item) { "hidden" } else { "full" };
                self.change(
                    item.title,
                    move |document| {
                        larks::put(
                            document,
                            "notifications.lockPreview",
                            serde_json::json!(shown),
                        )
                    },
                    cx,
                );
            }
            "display.rotation.use" | "accessibility.system.rotate" => {
                let on = !self.own_on(item);
                self.change(
                    item.title,
                    move |document| document["rotationLock"] = serde_json::json!({"enabled": !on}),
                    cx,
                );
            }
            // Every app follows, this one too.
            "display.dark.use" => {
                let dark = !self.own_on(item);
                self.change(
                    item.title,
                    move |document| larks::set_dark(document, dark),
                    cx,
                );
            }
            "time.auto" => {
                let Some(state) = self.clock.as_mut() else {
                    return self.note(tr("The clock does not answer"), cx);
                };
                if !state.network && !state.can_network {
                    return self.note(tr("The phone has no service to set the time"), cx);
                }
                state.network = !state.network;
                let on = state.network;
                cx.notify();
                cx.spawn(async move |this, cx| {
                    if let Err(said) = clock::set_network(on).await {
                        let _ = this.update(cx, |view, cx| {
                            view.note(
                                tr("Could not change the clock: {why}").replace("{why}", &said),
                                cx,
                            )
                        });
                    }
                })
                .detach();
            }
            "android.run" => {
                if !larksdroid::installed() {
                    return self.note(tr("LarksDroid is not installed"), cx);
                }
                let on = !self.installed.larksdroid;
                self.installed.larksdroid = on;
                cx.notify();
                cx.spawn(async move |this, cx| {
                    let set = cx.background_spawn(larksdroid::set(on)).await;
                    let _ = this.update(cx, |view, cx| {
                        view.installed.larksdroid = larksdroid::starts();
                        if let Err(said) = set {
                            view.note(
                                tr("Could not change Android apps: {why}").replace("{why}", &said),
                                cx,
                            );
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            _ => {}
        }
    }

    /// The language picked: Larks's, else the one the app shows.
    pub(super) fn language_picked(&self) -> usize {
        let kept = self.kept("localization.locale").and_then(Value::as_str);
        match kept.and_then(|word| {
            language::LANGUAGES
                .iter()
                .position(|language| language.larks == word)
        }) {
            Some(ix) => ix,
            None => usize::from(words::language() == words::Language::Chinese),
        }
    }

    /// Changes the language of Larks, of the apps it starts and of the
    /// system. Settings changes with Larks's settings document.
    pub(super) fn set_language(&mut self, option: usize, cx: &mut Context<Self>) {
        let Some(language) = language::LANGUAGES.get(option) else {
            return;
        };
        let (word, locale) = (language.larks, language.locale);
        self.change(
            "Language",
            move |document| {
                larks::put(document, "localization.locale", json!(word));
                larks::put(
                    document,
                    "applicationEnvironment.default.LANG",
                    json!(locale),
                );
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            if let Err(said) = language::set_system(locale).await {
                let _ = this.update(cx, |view, cx| {
                    view.note(
                        tr("Could not change the system's language: {why}").replace("{why}", &said),
                        cx,
                    )
                });
            }
        })
        .detach();
    }

    /// What a row Settings works out itself shows under its title.
    pub(super) fn own_shown(&self, item: &Item) -> Option<SharedString> {
        let now = clock::now();
        let twenty_four = self.on(catalog::find("time.24")?);
        match item.key {
            "time.zone" => Some(match &self.clock {
                Some(state) => tr_city(&state.zone).into(),
                None => tr("Reading…").into(),
            }),
            "time.date" => Some(clock::date_text(&now).into()),
            "time.time" => Some(clock::time_text(&now, twenty_four).into()),
            // Its switch is on the row.
            "display.adaptive" => Some("".into()),
            "display.timeout" => Some(self.timeout_shown()),
            "display.rate" | "display.rate.peak" => Some(self.rate_shown()),
            "display.rate.minimum" => Some(self.minimum_rate_shown()),
            "display.contrast" => Some(self.shown(catalog::find("display.contrast.level")?)),
            "lockdisplay.shortcuts" => Some(
                format!(
                    "{}, {}",
                    larks_look_gpui::say(self.shown(catalog::find("lockdisplay.shortcuts.left")?)),
                    larks_look_gpui::say(self.shown(catalog::find("lockdisplay.shortcuts.right")?)),
                )
                .into(),
            ),
            "display.rotation" => self.on_shown("display.rotation.use"),
            "display.blurs" => self.on_shown("display.blurs.allow"),
            "general.accent" => Some(self.colors_summary()),
            "notifications.lockscreen" => {
                let shown = self.on(catalog::find("notifications.lockscreen.use")?);
                Some(if shown { "Show all" } else { "Show none" }.into())
            }
            "homescreen.grid" => Some(
                format!(
                    "{} × {}",
                    self.shown(catalog::find("homescreen.grid.columns")?),
                    self.shown(catalog::find("homescreen.grid.rows")?),
                )
                .into(),
            ),
            "appdrawer.hidden" => Some(match hidden_apps(self.kept(HIDDEN)).len() {
                0 => tr("No hidden apps").into(),
                1 => tr("1 app hidden").into(),
                count => fill("{count} apps hidden", &[("count", &count.to_string())]).into(),
            }),
            "display.dark" => self.schedule_shown("display.dark.use", "display.dark"),
            "display.nightlight" => {
                self.schedule_shown("display.nightlight.use", "display.nightLight")
            }
            key => {
                let (path, start) = daily(key)?;
                Some(self.minutes_shown(path, start).into())
            }
        }
    }

    /// Opens the time zones, or asks for the date or the time.
    pub(super) fn own_open(&mut self, item: &Item, window: &mut Window, cx: &mut Context<Self>) {
        match item.key {
            "display.rate.minimum" => self.choose_minimum_rate(cx),
            "display.rate.peak" => self.choose_rate(cx),
            "general.accent" => self.open_aside(Screen::Colors, window, cx),
            "time.zone" if self.clock.is_some() => self.open(Screen::Zones, window, cx),
            "time.zone" => self.note(tr("The clock does not answer"), cx),
            "time.date" => self.ask_clock(true, None, window, cx),
            "time.time" => self.ask_clock(false, None, window, cx),
            key if daily(key).is_some() => self.ask_daily(item, None, window, cx),
            _ => {}
        }
    }

    fn on_shown(&self, key: &str) -> Option<SharedString> {
        Some(tr(if self.on(catalog::find(key)?) { "On" } else { "Off" }).into())
    }

    /// The time of day kept at `path`, in minutes from midnight.
    fn minutes(&self, path: &str, start: i64) -> i64 {
        self.kept(path).and_then(Value::as_i64).unwrap_or(start)
    }

    fn minutes_shown(&self, path: &str, start: i64) -> String {
        let twenty_four = catalog::find("time.24").is_some_and(|item| self.on(item));
        clock::minutes_text(self.minutes(path, start), twenty_four)
    }

    /// Whether the toggle `key` is on, and when the schedule under `path`
    /// switches it next, as Android puts it.
    fn schedule_shown(&self, key: &str, path: &str) -> Option<SharedString> {
        let on = self.on(catalog::find(key)?);
        let schedule = self.kept(&format!("{path}Schedule"));
        let next = match (schedule.and_then(Value::as_str), on) {
            (Some("sun"), true) => tr("Will turn off automatically at sunrise").to_owned(),
            (Some("sun"), false) => tr("Will turn on automatically at sunset").to_owned(),
            (Some("custom"), true) => fill(
                "Will turn off automatically at {time}",
                &[("time", &self.minutes_shown(&format!("{path}End"), MORNING))],
            ),
            (Some("custom"), false) => fill(
                "Will turn on automatically at {time}",
                &[(
                    "time",
                    &self.minutes_shown(&format!("{path}Start"), EVENING),
                )],
            ),
            _ => return Some(if on { "On" } else { "Off" }.into()),
        };
        Some(format!("{} / {next}", tr(if on { "On" } else { "Off" })).into())
    }

    /// Asks for the time of day a schedule turns something on or off,
    /// saying `error` when asked again.
    fn ask_daily(
        &mut self,
        item: &Item,
        error: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(item), Some((path, start))) = (catalog::find(item.key), daily(item.key)) else {
            return;
        };
        if error.is_none() {
            let typed = clock::minutes_text(self.minutes(path, start), true);
            self.clock_field
                .update(cx, |input, cx| input.set_text(typed, cx));
        }
        self.show(Dialog::Daily { item, error }, cx);
        window.focus(&self.clock_field.focus_handle(cx), cx);
    }

    /// Keeps the time of day the dialog's field says.
    pub(super) fn set_daily(
        &mut self,
        item: &'static Item,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(minutes) = clock::minutes(self.clock_field.read(cx).text()) else {
            return self.ask_daily(item, Some("Not a time"), window, cx);
        };
        self.dismiss(window, cx);
        if let Some((path, _)) = daily(item.key) {
            self.change(
                item.title,
                move |document| larks::put(document, path, json!(minutes)),
                cx,
            );
        }
    }

    /// Asks for the date, or the time, saying `error` when asked again.
    pub(super) fn ask_clock(
        &mut self,
        date: bool,
        error: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if error.is_none() {
            let now = clock::now();
            let typed = if date {
                clock::date_text(&now)
            } else {
                clock::time_text(&now, true)
            };
            self.clock_field
                .update(cx, |input, cx| input.set_text(typed, cx));
        }
        self.show(Dialog::Clock { date, error }, cx);
        window.focus(&self.clock_field.focus_handle(cx), cx);
    }

    /// Sets the clock to what the dialog's field says.
    pub(super) fn set_clock(&mut self, date: bool, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.clock_field.read(cx).text().to_owned();
        let seconds = if date {
            clock::with_date(&typed)
        } else {
            clock::with_time(&typed)
        };
        let Some(seconds) = seconds else {
            let error = if date { "Not a date" } else { "Not a time" };
            return self.ask_clock(date, Some(error), window, cx);
        };
        self.dismiss(window, cx);
        cx.spawn(async move |this, cx| {
            let set = clock::set_time(seconds).await;
            let _ = this.update(cx, |view, cx| {
                if let Err(said) = set {
                    view.note(
                        tr("Could not change the clock: {why}").replace("{why}", &said),
                        cx,
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The time zones to pick from, the phone's marked; one not among them
    /// comes first.
    pub(super) fn zones_screen(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(state) = &self.clock else {
            return Vec::new();
        };
        let current = state.zone.clone();
        let mut zones: Vec<&str> = Vec::new();
        if !clock::ZONES.iter().any(|(_, zone)| *zone == current) {
            zones.push(&current);
        }
        zones.extend(clock::ZONES.iter().map(|(_, zone)| *zone));
        let rows = zones.into_iter().map(|zone| zone.to_owned());
        vec![
            self.rows_island(rows.collect::<Vec<_>>().into_iter(), |zone, ends| {
                let picked = zone == current;
                let row = self
                    .row(
                        SharedString::from(zone.clone()),
                        None,
                        tr_city(&zone),
                        Some(zone.clone().into()),
                        ends,
                    )
                    .child(self.radio(picked));
                self.live(row, layer.live() && !picked, cx, move |this, window, cx| {
                    this.pick_zone(zone.clone(), window, cx)
                })
            }),
        ]
    }

    fn pick_zone(&mut self, zone: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.clock.as_mut() {
            state.zone = zone.clone();
        }
        let back = Self::parent(&self.screen);
        self.open_at(back, true, window, cx);
        cx.spawn(async move |this, cx| {
            let set = clock::set_zone(&zone).await;
            let _ = this.update(cx, |view, cx| {
                if let Err(said) = set {
                    view.note(
                        tr("Could not change the time zone: {why}").replace("{why}", &said),
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    /// How full the storage is, then what fills it, as Android sorts it.
    pub(super) fn storage_page(&self) -> Vec<Div> {
        let Some((used, all)) = self.storage.used else {
            return Vec::new();
        };
        let home = self.storage.home;
        let size = |bytes: Option<u64>| {
            SharedString::from(bytes.map_or_else(|| tr("Counting…").to_owned(), about::bytes))
        };
        let kinds = [
            (Icon::StorageOther, "Other", home.map(|home| home.other)),
            (Icon::StorageVideos, "Videos", home.map(|home| home.videos)),
            (Icon::StorageImages, "Images", home.map(|home| home.images)),
            (Icon::StorageDocuments, "Documents", home.map(|home| home.documents)),
            (Icon::StorageAudio, "Audio", home.map(|home| home.audio)),
            (Icon::StorageBin, "Bin", home.map(|home| home.bin)),
            (
                Icon::StorageSystem,
                "System",
                home.map(|home| used.saturating_sub(home.all())),
            ),
        ];
        let count = kinds.len();
        let rows = kinds.into_iter().enumerate().map(|(ix, (glyph, title, bytes))| {
            let ends = (false, ix + 1 == count);
            let share = bytes.map_or(0.0, |bytes| bytes as f32 / all as f32);
            self.kind_row(title, glyph, size(bytes), share, ends)
        });
        // Android's pill to its Files app; ours cannot free space yet.
        let free = self
            .row(
                "storage.free",
                Some(Icon::StorageBin),
                "Free up space",
                Some("Go to the Files app to manage and free up space".into()),
                (true, true),
            )
            .rounded_full()
            .bg(solid(self.look.container));
        vec![
            self.storage_island(used, all),
            div().opacity(FAINT).child(free),
            self.cards()
                .child(self.faint(
                    "storage.apps",
                    self.kind_row("Apps", Icon::Apps, "".into(), 0.0, (true, false)),
                    (true, false),
                ))
                .children(rows),
        ]
    }

    /// A kind of file: its size across from its name, and its share of the
    /// storage under both.
    fn kind_row(
        &self,
        title: &'static str,
        glyph: Icon,
        size: SharedString,
        share: f32,
        ends: (bool, bool),
    ) -> Stateful<Div> {
        let row = div()
            .id(title)
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .px(dp(ROW_PAD))
            .min_h(dp(ROW_HEIGHT))
            .child(self.plain_icon(glyph))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(dp(8.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(div().font_weight(FontWeight::MEDIUM).child(say(title)))
                            .child(self.value(size)),
                    )
                    .child(self.bar(share, 4., 2., 4.)),
            );
        self.card(row, ends)
    }

    /// Storage's line on the home screen.
    pub(super) fn storage_summary(&self) -> Option<SharedString> {
        let (used, all) = self.storage.used.or(self.about.facts.as_ref()?.storage)?;
        Some(
            tr("{used} used of {all}")
                .replace("{used}", &about::bytes(used))
                .replace("{all}", &about::bytes(all))
                .into(),
        )
    }

    /// The Apps page: its settings, then the apps installed.
    pub(super) fn apps_page(
        &self,
        sections: &'static [Section],
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let mut parts = self.page(sections, layer, cx);
        let installed = &self.installed.apps;
        if !installed.is_empty() {
            parts.push(self.rows_island(
                installed.iter(),
                |app, ends| self.app_row(app, ends),
            ));
        }
        parts
    }

    /// The Hidden apps page: each app with whether the drawer leaves it out.
    pub(super) fn drawer_page(
        &self,
        sections: &'static [Section],
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let mut parts = self.page(sections, layer, cx);
        let installed = &self.installed.apps;
        if installed.is_empty() {
            return parts;
        }
        let hidden = hidden_apps(self.kept(HIDDEN));
        parts.push(self.note_line(tr("Apps switched on are hidden from the drawer and its search")));
        parts.push(self.rows_island(
            installed.iter(),
            |app, ends| {
                let shown = !hidden.contains(&app.id);
                let row = self.app_row(app, ends).child(self.toggle(!shown));
                let id = app.id.clone();
                self.live(row, layer.live(), cx, move |this, _, cx| {
                    let id = id.clone();
                    this.change(
                        "Hidden apps",
                        move |document| set_hidden(document, &id, shown),
                        cx,
                    )
                })
            },
        ));
        parts
    }

    pub(super) fn app_row(&self, app: &apps::App, ends: (bool, bool)) -> Stateful<Div> {
        let picture = match &app.icon {
            Some(path) => img(path.clone())
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => self.tile(Icon::Apps, APP_ICON).into_any_element(),
        };
        self.card(div().id(SharedString::from(app.id.clone())), ends)
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .px(dp(ROW_PAD))
            .py(dp(ROW_FOOT))
            .min_h(dp(ROW_HEIGHT))
            .child(div().flex_none().size(dp(APP_ICON)).child(picture))
            .child(div().flex_1().min_w_0().truncate().child(app.name.clone()))
    }
}

/// The ids of the apps the drawer leaves out.
const HIDDEN: &str = "home.drawer.hiddenApps";

fn hidden_apps(kept: Option<&Value>) -> Vec<String> {
    kept.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Hides the app `id` from the drawer, or shows it again.
fn set_hidden(document: &mut Value, id: &str, hide: bool) {
    let mut hidden = hidden_apps(Some(larks::at(document, HIDDEN)));
    hidden.retain(|each| each != id);
    if hide {
        hidden.push(id.to_owned());
    }
    larks::put(document, HIDDEN, json!(hidden));
}

/// A zone's city in the app's language.
fn tr_city(zone: &str) -> String {
    match clock::ZONES.iter().find(|(_, each)| *each == zone) {
        Some((city, _)) => tr(city).to_owned(),
        None => clock::city(zone),
    }
}

#[cfg(test)]
mod tests {
    use super::{HIDDEN, hidden_apps, set_hidden};
    use crate::larks;
    use serde_json::json;

    #[test]
    fn an_app_is_hidden_once_and_comes_back() {
        let mut document = json!({"home": {"columns": 5}});
        set_hidden(&mut document, "a.desktop", true);
        set_hidden(&mut document, "a.desktop", true);
        set_hidden(&mut document, "b.desktop", true);
        assert_eq!(
            hidden_apps(Some(larks::at(&document, HIDDEN))),
            ["a.desktop", "b.desktop"]
        );
        set_hidden(&mut document, "a.desktop", false);
        assert_eq!(
            hidden_apps(Some(larks::at(&document, HIDDEN))),
            ["b.desktop"]
        );
        assert_eq!(document["home"]["columns"], json!(5));
    }
}
