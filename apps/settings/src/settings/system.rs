//! The system's pages: Date and time with its time zones, Storage, the apps
//! installed and whether Android apps run, and the language. Each reads
//! what it shows when it opens; the clock again every second while it
//! shows.

use std::collections::HashSet;
use std::time::Duration;

use gpui::{
    Context, Div, Focusable, FontWeight, ObjectFit, SharedString, Stateful, StyledImage, Window, div, img,
    prelude::*,
};
use larks_look::words::{self, fill, tr};
use larks_look_gpui::{Icon, dp, icon, say, solid, sp, weight};
use serde_json::{Value, json};

use super::page::FAINT;
use super::parts::{ROW_FOOT, ROW_GAP, ROW_HEIGHT, ROW_PAD};
use super::{Dialog, Layer, Screen, Settings};
use crate::catalog::{self, Item, Section};
use crate::{about, apps, clock, firefox, language, larks, larksdroid, recents, sizes};

/// An app's icon in the installed apps, in dp.
pub(super) const APP_ICON: f32 = 36.0;

/// Android's own times for its schedules, in minutes from midnight: 22:00
/// and 6:00.
const EVENING: i64 = 22 * 60;
const MORNING: i64 = 6 * 60;

/// Where the time of day a row asks for is kept, and what it starts as.
fn daily(key: &str) -> Option<(&'static str, i64)> {
    Some(match key {
        "lockdisplay.schedule.start" => ("lockScreen.alwaysOnStart", EVENING),
        "lockdisplay.schedule.end" => ("lockScreen.alwaysOnEnd", MORNING),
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
            let (home, apps) = cx.background_spawn(async { sizes::read() }).await;
            let _ = this.update(cx, |view, cx| {
                view.storage.home = Some(home);
                view.storage.apps = Some(apps);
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
            "apps.firefox" => !firefox::plain(),
            "display.rotation.use" => {
                self.kept("rotationLock.enabled") != Some(&serde_json::Value::Bool(true))
            }
            "notifications.silent" => {
                self.kept("statusBar.iconLowPriority") != Some(&serde_json::Value::Bool(true))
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
            "navigation.gesture"
            | "display.dark.standard"
            | "gestures.doublepower.camera"
            | "gestures.holdpower.menu" => true,
            "themes.monet.wallpaper" => {
                self.kept("appearance.accentSource") != Some(&serde_json::json!("custom"))
            }
            _ => false,
        }
    }

    pub(super) fn own_flip(&mut self, item: &'static Item, cx: &mut Context<Self>) {
        match item.key {
            "apps.firefox" => {
                if let Err(error) = firefox::set_plain(!firefox::plain()) {
                    log::warn!("Firefox's layout: {error}");
                    self.note(tr("Could not save the setting"), cx);
                }
                cx.notify();
            }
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
            "notifications.silent" => {
                let shown = self.own_on(item);
                self.change(
                    item.title,
                    move |document| {
                        larks::put(
                            document,
                            "statusBar.iconLowPriority",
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
            "display.width" => self.smallest_width().map(|width| format!("{width} dp").into()),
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
            "gestures.doublepower" => {
                if self.on(catalog::find("gestures.doublepower.use")?) {
                    Some(format!("{} / {}", tr("On"), tr("Open Camera")).into())
                } else {
                    self.on_shown("gestures.doublepower.use")
                }
            }
            "display.saver" => Some(self.saver_summary()),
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
            "appdrawer.hidden" => Some(match app_list(self.kept(HIDDEN)).len() {
                0 => tr("No hidden apps").into(),
                1 => tr("1 app hidden").into(),
                count => fill("{count} apps hidden", &[("count", &count.to_string())]).into(),
            }),
            "notifications.cooldown" => self.on_shown("notifications.cooldown.use"),
            "notifications.flash" | "accessibility.flash" => {
                let on = ["notifications.cameraFlash", "notifications.screenFlash"]
                    .iter()
                    .any(|path| self.kept(path) == Some(&Value::Bool(true)));
                Some(if on { "On" } else { "Off" }.into())
            }
            "notifications.flash.screen" => Some(self.flash_color().1.into()),
            "lockdisplay.text" => Some(
                match self.kept("lockScreen.text").and_then(Value::as_str) {
                    Some(text) if !text.is_empty() => text.to_owned().into(),
                    _ => "None".into(),
                },
            ),
            "lockdisplay.schedule" => {
                Some(self.shown(catalog::find("lockdisplay.schedule.mode")?))
            }
            "lockdisplay.schedule.start" | "lockdisplay.schedule.end" => {
                let start = item.key.ends_with("start");
                let mode = self.picked(catalog::find("lockdisplay.schedule.mode")?);
                Some(match (mode, start) {
                    (Some(1 | 2), true) => "Sunset".into(),
                    (Some(1 | 3), false) => "Sunrise".into(),
                    (Some(2..=4), _) => {
                        let (path, start) = daily(item.key)?;
                        self.minutes_shown(path, start).into()
                    }
                    _ => "-".into(),
                })
            }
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
            "notifications.flash.screen" => self.ask_flash_color(cx),
            "display.rate.minimum" => self.choose_minimum_rate(cx),
            "display.rate.peak" => self.choose_rate(cx),
            "general.accent" => self.open_aside(Screen::Colors, window, cx),
            "time.zone" if self.clock.is_some() => {
                // Read again each time: summer time may have come meanwhile.
                self.zones = clock::zones();
                self.zone_search.update(cx, |search, cx| search.clear(cx));
                self.open(Screen::Zones, window, cx)
            }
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

    /// Every time zone by city, with a search field; the phone's comes
    /// first, marked, while nothing is searched.
    pub(super) fn zones_screen(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(state) = &self.clock else {
            return Vec::new();
        };
        let current = &state.zone;
        let wanted = self.zone_search.read(cx).text().to_owned();
        let zones = clock::found(&self.zones, &wanted);
        let mut parts = vec![div().w_full().flex().pb(dp(8.)).child(self.field(
            icon(Icon::Search, dp(22.), solid(self.look.palette.secondary)),
            &self.zone_search,
        ))];
        let mut row = |zone: &clock::Zone, ends| {
            let picked = zone.id == *current;
            let id = zone.id.clone();
            let detail = match zone.country.is_empty() {
                true => zone.offset_text(),
                false => format!("{} · {}", zone.country, zone.offset_text()),
            };
            let row = self
                .row(
                    SharedString::from(id.clone()),
                    None,
                    tr_city(&zone.id),
                    Some(larks_look_gpui::say(detail)),
                    ends,
                )
                .child(self.radio(picked));
            self.live(row, layer.live() && !picked, cx, move |this, window, cx| {
                this.pick_zone(id.clone(), window, cx)
            })
        };
        if wanted.trim().is_empty() {
            let mine = self.zones.iter().find(|zone| zone.id == *current).cloned();
            // One the table leaves out, such as a fixed offset.
            let mine = mine.unwrap_or_else(|| clock::Zone::named(current));
            parts.push(self.rows_island([mine].iter(), &mut row));
        }
        match zones.is_empty() {
            true => parts.push(self.note_line(tr("No time zones"))),
            false => parts.push(self.rows_island(zones.into_iter(), &mut row)),
        }
        parts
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
    pub(super) fn storage_page(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let Some((used, all)) = self.storage.used else {
            return Vec::new();
        };
        let home = self.storage.home.as_ref();
        let apps = self.storage.apps.as_deref();
        let sum = |games: bool| {
            apps.map(|apps| {
                let of = apps.iter().filter(|size| size.game() == games);
                of.map(sizes::AppSize::all).sum::<u64>()
            })
        };
        let outside: u64 = apps.into_iter().flatten().map(|size| size.outside).sum();
        let size = |bytes: Option<u64>| {
            SharedString::from(bytes.map_or_else(|| tr("Counting…").to_owned(), about::bytes))
        };
        let kinds = [
            (Icon::Apps, "Apps", sum(false)),
            (Icon::StorageOther, "Other", home.map(|home| home.other)),
            (Icon::StorageGames, "Games", sum(true)),
            (Icon::StorageVideos, "Videos", home.map(|home| home.videos)),
            (Icon::StorageImages, "Images", home.map(|home| home.images)),
            (Icon::StorageDocuments, "Documents", home.map(|home| home.documents)),
            (Icon::StorageAudio, "Audio", home.map(|home| home.audio)),
            (Icon::StorageBin, "Bin", home.map(|home| home.bin)),
            (
                Icon::StorageSystem,
                "System",
                home.map(|home| used.saturating_sub(home.all() + outside)),
            ),
        ];
        let count = kinds.len();
        let rows = kinds.into_iter().enumerate().map(|(ix, (glyph, title, bytes))| {
            let ends = (ix == 0, ix + 1 == count);
            let share = bytes.map_or(0.0, |bytes| bytes as f32 / all as f32);
            let row = self.kind_row(title, glyph, size(bytes), share, ends);
            let page = match title {
                "Apps" => "storage.apps",
                "Games" => "storage.games",
                _ => return row,
            };
            self.live(row, layer.live(), cx, move |this, window, cx| {
                if let Some(page) = catalog::page(page) {
                    this.open(Screen::Page(page), window, cx)
                }
            })
        });
        let kinds = self.cards().children(rows);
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
            kinds,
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
                            .child(
                                div()
                                    .font_weight(weight(FontWeight::MEDIUM))
                                    .child(say(title)),
                            )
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

    /// The apps, or the games, by what they take, the largest first.
    pub(super) fn app_sizes_page(
        &self,
        games: bool,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let Some(sizes) = &self.storage.apps else {
            return vec![self.chip_row("Counting…")];
        };
        let sizes: Vec<_> = sizes.iter().filter(|size| size.game() == games).collect();
        if sizes.is_empty() {
            return vec![self.chip_row(if games { "No games" } else { "No apps" })];
        }
        // Android's list has no cards.
        vec![div().flex().flex_col().children(sizes.into_iter().map(|size| {
            let row = div()
                .id(SharedString::from(size.app.id.clone()))
                .flex()
                .items_center()
                .gap(dp(18.))
                .px(dp(2.))
                .min_h(dp(ROW_HEIGHT))
                .child(self.app_picture(&size.app, 32.))
                .child(self.text_column(
                    size.app.name.clone(),
                    Some(about::bytes(size.all()).into()),
                ));
            let app = size.app.clone();
            self.live(row, layer.live(), cx, move |this, window, cx| {
                this.open_app_storage(&app, window, cx)
            })
        }))]
    }

    /// An Android app's page has its storage and what clears it; a Linux
    /// app's says what it takes.
    fn open_app_storage(&mut self, app: &apps::App, window: &mut Window, cx: &mut Context<Self>) {
        let screen = match &app.android {
            Some(android) => Screen::AndroidApp {
                package: android.package.clone().into(),
            },
            None => Screen::AppStorage {
                id: app.id.clone().into(),
            },
        };
        self.open_aside(screen, window, cx);
    }

    /// What one Linux app takes.
    pub(super) fn app_storage_screen(&self, id: &str) -> Vec<Div> {
        let Some(sizes) = &self.storage.apps else {
            return vec![self.chip_row("Counting…")];
        };
        let Some(size) = sizes.iter().find(|size| size.app.id == id) else {
            return vec![self.chip_row("The size of this app is not known")];
        };
        let hero = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(dp(10.))
            .pt(dp(8.))
            .pb(dp(16.))
            .child(self.app_picture(&size.app, 56.))
            .child(
                div()
                    .text_size(sp(20.))
                    .font_weight(weight(FontWeight::SEMIBOLD))
                    .child(size.app.name.clone()),
            );
        let rows = [
            ("App size", size.code),
            ("User data", size.data),
            ("Total", size.all()),
        ];
        vec![
            hero,
            self.rows_island(rows.into_iter(), |(title, bytes), ends| {
                self.row(title, None, title, None, ends)
                    .child(self.value(about::bytes(bytes)))
            }),
        ]
    }

    /// Puts the apps opened last over the Apps page's settings, in place of
    /// its first section, whose link ends them.
    pub(super) fn recent_apps(&self, parts: &mut Vec<Div>, layer: Layer, cx: &mut Context<Self>) {
        let installed = &self.installed.apps;
        let recent: Vec<_> = self
            .installed
            .recent
            .iter()
            .filter(|recent| recent.id != OWN)
            .filter_map(|recent| {
                let app = installed.iter().find(|app| app.id == recent.id)?;
                Some((app, recent.at))
            })
            .take(RECENT_APPS)
            .collect();
        if recent.is_empty() || parts.is_empty() {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        let rows = recent.into_iter().enumerate().map(|(ix, (app, at))| {
            let said = at.map(|at| {
                let (count, said) = recents::ago(at, now);
                SharedString::from(fill(said, &[("count", &count.to_string())]))
            });
            let row = self
                .card(div().id(SharedString::from(app.id.clone())), (ix == 0, false))
                .flex()
                .items_center()
                .gap(dp(ROW_GAP))
                .px(dp(ROW_PAD))
                .py(dp(ROW_FOOT))
                .min_h(dp(ROW_HEIGHT))
                .child(self.app_picture(app, APP_ICON))
                .child(self.text_column(app.name.clone(), said));
            let app = app.clone();
            self.live(row, layer.live(), cx, move |this, window, cx| {
                this.open_app_storage(&app, window, cx)
            })
        });
        let rows: Vec<_> = rows.collect();
        let all = self
            .card(div().id("apps.all"), (false, true))
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .px(dp(ROW_PAD))
            .min_h(dp(ROW_HEIGHT))
            .child(
                div()
                    .flex_none()
                    .w(dp(APP_ICON))
                    .flex()
                    .justify_center()
                    .child(self.chevron()),
            )
            .child(self.text_column(
                fill("See all {count} apps", &[("count", &installed.len().to_string())]),
                None,
            ));
        let all = self.live(all, layer.live(), cx, |this, window, cx| {
            if let Some(page) = catalog::page("apps.all") {
                this.open(Screen::Page(page), window, cx)
            }
        });
        parts[0] = self.cards().children(rows).child(all);
        parts.insert(0, self.first_title("Recently opened apps"));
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
        let hidden = app_list(self.kept(HIDDEN));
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
                        move |document| set_listed(document, HIDDEN, &id, shown),
                        cx,
                    )
                })
            },
        ));
        parts
    }

    /// EvolutionX's Full screen apps: what it does, a search field, then
    /// every Android app with a switch.
    pub(super) fn full_screen_page(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let wanted = self.app_search.read(cx).text().trim().to_lowercase();
        let on = app_list(self.kept(FULL_SCREEN));
        let mut packages = HashSet::new();
        // One row for a package, whose activities may each have an icon.
        let apps = self
            .installed
            .apps
            .iter()
            .filter_map(|app| Some((app, app.android.as_ref()?.package.clone())))
            .filter(|(_, package)| packages.insert(package.clone()))
            .filter(|(app, _)| app.name.to_lowercase().contains(&wanted))
            .collect::<Vec<_>>();
        let mut parts = vec![
            div()
                .w_full()
                .px(dp(4.))
                .text_color(solid(self.look.palette.secondary))
                .child(say(tr("When turned on, the app will display at the maximum scale and fill the entire screen. If there is an abnormal display, you can turn off the switch of the app and switch to the original scale display."))),
            div().w_full().flex().child(self.field(
                icon(Icon::Search, dp(22.), solid(self.look.palette.secondary)),
                &self.app_search,
            )),
        ];
        if apps.is_empty() {
            if wanted.is_empty() {
                parts.push(self.note_line(tr("No Android apps")));
            }
            return parts;
        }
        parts.push(self.rows_island(apps.into_iter(), |(app, package), ends| {
            let fills = on.contains(&package);
            let row = self.app_row(app, ends).child(self.toggle(fills));
            self.live(row, layer.live(), cx, move |this, _, cx| {
                let package = package.clone();
                this.change(
                    "Full screen apps",
                    move |document| set_listed(document, FULL_SCREEN, &package, !fills),
                    cx,
                )
            })
        }));
        parts
    }

    /// An app's icon, `size` dp across.
    pub(super) fn app_picture(&self, app: &apps::App, size: f32) -> Div {
        let picture = match &app.icon {
            Some(path) => img(path.clone())
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => self.tile(Icon::Apps, size).into_any_element(),
        };
        div().flex_none().size(dp(size)).child(picture)
    }

    pub(super) fn app_row(&self, app: &apps::App, ends: (bool, bool)) -> Stateful<Div> {
        self.card(div().id(SharedString::from(app.id.clone())), ends)
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .px(dp(ROW_PAD))
            .py(dp(ROW_FOOT))
            .min_h(dp(ROW_HEIGHT))
            .child(self.app_picture(app, APP_ICON))
            .child(div().flex_1().min_w_0().truncate().child(app.name.clone()))
    }
}

/// How many of the apps opened last the Apps page has.
const RECENT_APPS: usize = 4;
/// Settings itself, which Android leaves out of them too.
const OWN: &str = "org.larks.Settings.desktop";

/// The ids of the apps the drawer leaves out.
const HIDDEN: &str = "home.drawer.hiddenApps";

/// The Android apps that fill the screen, by package; LarksDroid reads them.
const FULL_SCREEN: &str = "display.fullScreenApps";

pub(super) fn app_list(kept: Option<&Value>) -> Vec<String> {
    kept.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Puts the app `id` on the list kept at `key`, or takes it off.
pub(super) fn set_listed(document: &mut Value, key: &str, id: &str, on: bool) {
    let mut list = app_list(Some(larks::at(document, key)));
    list.retain(|each| each != id);
    if on {
        list.push(id.to_owned());
    }
    larks::put(document, key, json!(list));
}

/// A zone's city in the app's language.
fn tr_city(zone: &str) -> String {
    let city = clock::city(zone);
    words::translate(&city).map_or(city, str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::{HIDDEN, app_list, set_listed};
    use crate::larks;
    use serde_json::json;

    #[test]
    fn an_app_is_hidden_once_and_comes_back() {
        let mut document = json!({"home": {"columns": 5}});
        set_listed(&mut document, HIDDEN, "a.desktop", true);
        set_listed(&mut document, HIDDEN, "a.desktop", true);
        set_listed(&mut document, HIDDEN, "b.desktop", true);
        assert_eq!(
            app_list(Some(larks::at(&document, HIDDEN))),
            ["a.desktop", "b.desktop"]
        );
        set_listed(&mut document, HIDDEN, "a.desktop", false);
        assert_eq!(
            app_list(Some(larks::at(&document, HIDDEN))),
            ["b.desktop"]
        );
        assert_eq!(document["home"]["columns"], json!(5));
    }
}
