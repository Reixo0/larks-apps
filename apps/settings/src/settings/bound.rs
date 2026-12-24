//! The settings on the made-up and Larks-backed pages, where their values
//! live (`catalog::Source`): reading each for its row and changing it, and
//! the settings Settings works out itself: the screen lock, the lock's delay
//! and the accent.

use larks_look::words::fill;
use larks_look_gpui::say;
use std::rc::Rc;

use gpui::{AppContext, Context, Focusable, SharedString, Window};
use serde_json::{Value, json};

use super::launcher::HomeShot;
use super::pin_page::{PinGoal, PinSaid, PinStep};
use super::{Dialog, Screen, Settings};
use crate::catalog::{self, Item, Kind, LOCK_DELAYS, Source};
use crate::fingerprint::{self, Opened};
use crate::larks::{self, Refusal};
use crate::lock::{self, Outcome};
use crate::wallpaper;

/// Whether a row that depends on another is on its page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Standing {
    Shown,
    /// There, but faint and still until a switch is on.
    Faint,
    Hidden,
}

/// How a row stands when the one it depends on stands as `other`: one that
/// waits for a `switch` to be on shows faint meanwhile, as Android's
/// dependencies do, and one that goes with another option is gone.
fn depends(other: Standing, switch: bool, met: bool) -> Standing {
    match (other, met) {
        (Standing::Hidden, _) => Standing::Hidden,
        (other, true) => other,
        (_, false) if switch => Standing::Faint,
        (_, false) => Standing::Hidden,
    }
}

#[cfg(test)]
mod tests {
    use super::{Standing::*, depends};

    #[test]
    fn rows_wait_for_a_switch_faint_and_for_an_option_hidden() {
        assert_eq!(depends(Shown, true, true), Shown);
        assert_eq!(depends(Shown, true, false), Faint);
        assert_eq!(depends(Shown, false, false), Hidden);
        // What goes with a faint row is faint, and with a hidden one hidden.
        assert_eq!(depends(Faint, true, true), Faint);
        assert_eq!(depends(Faint, true, false), Faint);
        assert_eq!(depends(Faint, false, false), Hidden);
        assert_eq!(depends(Hidden, true, true), Hidden);
    }
}

/// Where a wallpaper effect's strength is kept, and what it starts at.
fn wallpaper_effect(key: &str) -> (&'static str, f64) {
    if key == "themes.wallpaper.blureffect" {
        ("lockScreen.blurRadius", 16.0)
    } else {
        ("lockScreen.dimAmount", 0.4)
    }
}

impl Settings {
    /// The value at `path` in Larks's document, when it is there.
    pub(super) fn kept(&self, path: &str) -> Option<&Value> {
        let document = self.larks.document.as_ref()?;
        Some(larks::at(document, path)).filter(|value| !value.is_null())
    }

    /// Whether a toggle is on.
    pub(super) fn on(&self, item: &Item) -> bool {
        let Kind::Toggle(start) = item.kind else {
            return false;
        };
        match item.source {
            Source::Larks(path) => self.kept(path).and_then(Value::as_bool).unwrap_or(start),
            Source::Own => self.own_on(item),
            Source::Made => self.values.on(item),
            _ => start,
        }
    }

    /// A slider's level, 0 to 1.
    pub(super) fn level(&self, item: &Item) -> f32 {
        let Kind::Slider(start) = item.kind else {
            return 0.0;
        };
        match item.source {
            Source::Range(path, low, high) => self
                .kept(path)
                .and_then(Value::as_f64)
                .map_or(start, |value| {
                    ((value as f32 - low) / (high - low)).clamp(0.0, 1.0)
                }),
            Source::Volume(role) => self.role_level(role),
            Source::Made => self.values.level(item),
            _ => start,
        }
    }

    /// The option a choice or segmented setting is on; None when its value
    /// is none of them.
    pub(super) fn picked(&self, item: &Item) -> Option<usize> {
        let (Kind::Segmented(_, start) | Kind::Choice(_, start)) = item.kind else {
            return None;
        };
        match item.source {
            Source::Words(path, words) => match self.kept(path).and_then(Value::as_str) {
                Some(word) => words.iter().position(|&each| each == word),
                None => Some(start),
            },
            Source::Numbers(path, numbers) => match self.kept(path).and_then(Value::as_f64) {
                Some(number) => numbers
                    .iter()
                    .position(|&each| each as f64 == number.round()),
                None => Some(start),
            },
            Source::Own => self.own_picked(item),
            Source::Made => Some(self.values.picked(item)),
            _ => Some(start),
        }
    }

    /// How a row stands now: some only go with one option of another, or
    /// with a toggle off (0) or on (1), and only while that one shows
    /// (Android's preference dependencies chain).
    pub(super) fn row_standing(&self, item: &Item) -> Standing {
        let Some((key, options)) = item.only else {
            return Standing::Shown;
        };
        let Some(other) = catalog::find(key) else {
            return Standing::Hidden;
        };
        let toggle = matches!(other.kind, Kind::Toggle(_));
        let picked = if toggle {
            Some(usize::from(self.on(other)))
        } else {
            self.picked(other)
        };
        let met = picked.is_some_and(|picked| options.contains(&picked));
        // AODSchedule keeps both times, faint while the sun decides.
        let toggle = toggle || key == "lockdisplay.schedule.mode";
        // Lawnchair folds the background's rows away with it.
        let faint = toggle
            && (options == [1] || key == "lockdisplay.schedule.mode")
            && key != "dock.plate";
        depends(self.row_standing(other), faint, met)
    }

    /// Whether a row is on its page, faint or not.
    pub(super) fn shows(&self, item: &Item) -> bool {
        self.row_standing(item) != Standing::Hidden
    }

    fn own_picked(&self, item: &Item) -> Option<usize> {
        match item.key {
            "themes.wallpaper.blureffect" | "themes.wallpaper.dimeffect" => {
                let (path, _) = wallpaper_effect(item.key);
                let level = self.kept(path).and_then(Value::as_f64).unwrap_or(0.0);
                Some(usize::from(level > 0.0))
            }
            "display.contrast.level" => {
                let level = self
                    .kept("appearance.paletteContrast")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                catalog::CONTRAST_LEVELS
                    .iter()
                    .position(|&each| each == level)
            }
            "security.lock" => self
                .lock
                .pin_length
                .map(|length| if length > 0 { 0 } else { 1 }),
            // Locking on, by default, then the delay; off is Never.
            "security.after" => {
                if self.kept("power.idleLockEnabled") == Some(&json!(false)) {
                    return Some(LOCK_DELAYS.len());
                }
                let seconds = self
                    .kept("power.screenOffLockDelaySeconds")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                LOCK_DELAYS
                    .iter()
                    .position(|&(_, delay)| u64::from(delay) == seconds)
            }
            "display.size.scale" => self.display_size(),
            "display.size.android" => self.android_size(),
            "language.system" => Some(self.language_picked()),
            _ => None,
        }
    }

    /// What a choice, or a row that opens a screen, shows under its title.
    pub(super) fn shown(&self, item: &Item) -> SharedString {
        if item.key == "security.fingerprint" {
            return match self.fingers.enrolled.as_ref().map(Vec::len) {
                _ if self.lock.pin_length == Some(0) => "Needs a PIN".into(),
                _ if !self.on(&catalog::FINGERPRINT_UNLOCK) => "Off".into(),
                None => "No reader".into(),
                Some(0) => "No fingers".into(),
                Some(1) => "1 finger".into(),
                Some(fingers) => fill("{count} fingers", &[("count", &fingers.to_string())]).into(),
            };
        }
        if let Source::Sound(kind) = item.source {
            return self.sound_shown(kind);
        }
        if item.key == "sound.output" {
            return self.speaker_shown();
        }
        if item.key == "tethering.wifi" {
            return self.hotspot_sharing();
        }
        if item.key == "hotspot.security" {
            return self.hotspot_security_shown();
        }
        if item.key == "style.contrast"
            && let Some(level) = catalog::find("display.contrast.level")
        {
            return self.shown(level);
        }
        if item.key == "accessibility.motion.dark"
            && let Some(dark) = catalog::find("display.dark")
        {
            return self.shown(dark);
        }
        if matches!(item.source, Source::Page(_) | Source::Fixed)
            || item.key == "themes.monet"
            || item.key == "themes.monet.pick"
        {
            return item.detail.unwrap_or_default().into();
        }
        if item.key == "style.accent" {
            return self.colors_summary();
        }
        if item.key == "style.wallpaper" {
            let home = wallpaper::name(
                self.wallpapers
                    .current
                    .as_deref()
                    .unwrap_or(wallpaper::LARKS),
            );
            return match &self.wallpapers.lock {
                Some(lock) => format!("{home} · {}", wallpaper::name(lock)).into(),
                None => home.into(),
            };
        }
        if item.key == "monitor.wallpaper" {
            return wallpaper::name(
                self.wallpapers
                    .monitor
                    .as_deref()
                    .unwrap_or(wallpaper::LARKS),
            )
            .into();
        }
        if item.key == "statusbar.customcarrier" {
            return self.carrier_shown();
        }
        if item.key == "statusbar.clock.dateformat" {
            return self.date_shown();
        }
        if item.key == "statusbar.logo.image" {
            // Settings shows the picture's path, else what to do.
            return match self
                .kept("statusBar.logoImage")
                .and_then(|path| path.as_str())
            {
                Some(path) if !path.is_empty() => path.to_owned().into(),
                _ => "Choose an image from gallery".into(),
            };
        }
        if let Some(shown) = self.own_shown(item) {
            return shown;
        }
        let (Kind::Choice(options, _) | Kind::Segmented(options, _)) = item.kind else {
            return item.detail.unwrap_or_default().into();
        };
        match (self.picked(item), item.key) {
            (Some(ix), _) => options[ix].into(),
            (None, "security.lock") => "Reading…".into(),
            (None, "style.accent") => "Custom".into(),
            (None, _) => "Not set".into(),
        }
    }

    /// The line under a row's title.
    pub(super) fn detail(&self, item: &Item) -> Option<SharedString> {
        item.detail.map(SharedString::from)
    }

    pub(super) fn flip(&mut self, item: &'static Item, cx: &mut Context<Self>) {
        let on = !self.on(item);
        match item.source {
            Source::Larks(path) => self.change(
                item.title,
                move |document| larks::put(document, path, json!(on)),
                cx,
            ),
            Source::Own => self.own_flip(item, cx),
            Source::Made => {
                self.values.set(item, on);
                cx.notify();
            }
            _ => {}
        }
    }

    /// The count a slider shows: the home grid's waits for Apply.
    pub(super) fn count_picked(&self, item: &Item) -> Option<usize> {
        self.grid
            .iter()
            .find(|(key, _)| *key == item.key)
            .map(|&(_, option)| option)
            .or_else(|| self.picked(item))
    }

    /// Moves a slider of counts to `option`; `done` when the finger lets go.
    pub(super) fn slide_count(
        &mut self,
        item: &'static Item,
        option: usize,
        done: bool,
        cx: &mut Context<Self>,
    ) {
        // A smaller home grid moves icons, so it changes on Apply only.
        if item.key.starts_with("homescreen.grid.") {
            self.grid.retain(|(key, _)| *key != item.key);
            if self.picked(item) != Some(option) {
                self.grid.push((item.key, option));
            }
            self.ask_home(HomeShot::Grid, cx);
            return cx.notify();
        }
        // The whole screen changes, so only once the finger lets go.
        if item.key == "display.size.scale" {
            self.grid.retain(|(key, _)| *key != item.key);
            self.grid.push((item.key, option));
            if done {
                self.set_display_scale(catalog::DISPLAY_SCALES[option], cx);
            }
            return cx.notify();
        }
        // Android's apps may start again, so it waits for the finger too.
        if item.key == "display.size.android" {
            self.grid.retain(|(key, _)| *key != item.key);
            self.grid.push((item.key, option));
            if done {
                self.pick_android_size(option, cx);
            }
            return cx.notify();
        }
        let Source::Numbers(path, numbers) = item.source else {
            return;
        };
        let number = numbers[option];
        let edit = move |document: &mut Value| larks::put(document, path, json!(number));
        if done {
            self.change(item.title, edit, cx);
        } else if let Some(document) = self.larks.document.as_mut() {
            edit(document);
            cx.notify();
        }
    }

    /// Gives the home screen the grid its sliders show.
    pub(super) fn apply_grid(&mut self, cx: &mut Context<Self>) {
        let picked = std::mem::take(&mut self.grid);
        let numbers: Vec<_> = picked
            .into_iter()
            .filter_map(|(key, option)| match catalog::find(key)?.source {
                Source::Numbers(path, numbers) => Some((path, numbers[option])),
                _ => None,
            })
            .collect();
        self.change(
            "Home screen grid",
            move |document| {
                for &(path, number) in &numbers {
                    larks::put(document, path, json!(number));
                }
            },
            cx,
        );
    }

    /// Moves a slider to `level` while it is held; `done` keeps it. Larks's
    /// settings change when the finger lets go; the volume follows it.
    pub(super) fn slide(
        &mut self,
        item: &'static Item,
        level: f32,
        done: bool,
        cx: &mut Context<Self>,
    ) {
        let level = level.clamp(0.0, 1.0);
        // A level kept in steps of its own is rounded to those.
        let level = match catalog::whole_steps(item.key) {
            Some(_) => level,
            None => (level * 100.0).round() / 100.0,
        };
        match item.source {
            Source::Range(path, low, high) => {
                let value = if let Some((_, _, step, _)) = catalog::whole_steps(item.key) {
                    json!((((low + level * (high - low)) / step).round() * step) as i64)
                } else {
                    json!(((low + level * (high - low)) * 1000.0).round() / 1000.0)
                };
                let edit = move |document: &mut Value| larks::put(document, path, value.clone());
                if done {
                    self.change(item.title, edit, cx);
                } else if let Some(document) = self.larks.document.as_mut() {
                    edit(document);
                    cx.notify();
                }
            }
            Source::Volume(role) => self.set_role_level(role, level, done, cx),
            Source::Made => {
                self.values.set_unsaved(item, level);
                if done {
                    self.values.save();
                }
                cx.notify();
            }
            _ => {}
        }
    }

    pub(super) fn pick_option(
        &mut self,
        item: &'static Item,
        option: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match item.source {
            Source::Words(path, words) => {
                let word = words[option];
                self.change(
                    item.title,
                    move |document| larks::put(document, path, json!(word)),
                    cx,
                );
                if path == "sound.alarmOutput" {
                    let _ = std::process::Command::new("pw-metadata")
                        .args(["-n", "nx809j-audio", "0", "alarm.output", word])
                        .spawn();
                }
            }
            Source::Numbers(path, numbers) => {
                let number = numbers[option];
                self.change(
                    item.title,
                    move |document| larks::put(document, path, json!(number)),
                    cx,
                );
            }
            Source::Made => {
                self.values.set(item, option);
                cx.notify();
            }
            Source::Own => match item.key {
                "security.lock" if option == 0 && self.lock.pin_length.unwrap_or(0) > 0 => {
                    self.ask_pin_page(PinGoal::Change, window, cx)
                }
                "security.lock" if option == 0 => {
                    self.ask_pin_page(PinGoal::Set { fingers: false }, window, cx)
                }
                "security.lock" if self.lock.pin_length.unwrap_or(0) > 0 => {
                    self.ask_clear_pin(None, window, cx)
                }
                "security.after" => {
                    let seconds = LOCK_DELAYS.get(option).map(|&(_, seconds)| seconds);
                    self.change(
                        item.title,
                        move |document| {
                            larks::put(document, "power.idleLockEnabled", json!(seconds.is_some()));
                            if let Some(seconds) = seconds {
                                larks::put(
                                    document,
                                    "power.screenOffLockDelaySeconds",
                                    json!(seconds),
                                );
                            }
                        },
                        cx,
                    );
                }
                "language.system" => self.set_language(option, cx),
                "themes.wallpaper.blureffect" | "themes.wallpaper.dimeffect" => {
                    if self.picked(item) == Some(option) {
                        return;
                    }
                    let (path, start) = wallpaper_effect(item.key);
                    let level = if option == 0 { 0.0 } else { start };
                    self.change(
                        item.title,
                        move |document| larks::put(document, path, json!(level)),
                        cx,
                    )
                }
                "display.contrast.level" => {
                    let level = catalog::CONTRAST_LEVELS[option];
                    self.change(
                        item.title,
                        move |document| {
                            larks::put(document, "appearance.paletteContrast", json!(level))
                        },
                        cx,
                    )
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Shows the options of a choice in a dialog.
    pub(super) fn choose(&mut self, item: &'static Item, cx: &mut Context<Self>) {
        let (Kind::Choice(options, _) | Kind::Segmented(options, _)) = item.kind else {
            return;
        };
        if item.key == "statusbar.clock.dateformat" {
            return self.choose_date_format(item, cx);
        }
        if item.key == "statusbar.clockchip" || item.key == "statusbar.logo.style" {
            return self.choose_chip(item, cx);
        }
        self.show(
            Dialog::Pick {
                title: item.title.into(),
                options: options.iter().map(|&option| option.into()).collect(),
                picked: self.picked(item).unwrap_or(options.len()),
                pick: Rc::new(move |this, option, window, cx| {
                    this.pick_option(item, option, window, cx)
                }),
            },
            cx,
        );
    }

    pub(super) fn act(&mut self, item: &'static Item, window: &mut Window, cx: &mut Context<Self>) {
        match item.kind {
            Kind::Opens if item.key == "style.wallpaper" => {
                self.open(Screen::Wallpapers, window, cx)
            }
            Kind::Opens if item.key == "themes.monet.pick" => {
                self.open_aside(Screen::Colors, window, cx)
            }
            Kind::Opens if let Source::Sound(kind) = item.source => {
                self.open(Screen::Sounds(kind), window, cx)
            }
            Kind::Opens if item.key == "sound.output" => self.choose_speaker(cx),
            Kind::Opens if let Source::Page(id) = item.source => {
                if let Some(page) = catalog::page(id) {
                    self.open_aside(Screen::Page(page), window, cx)
                }
            }
            Kind::Opens if item.key == "style.accent" => self.open(Screen::Colors, window, cx),
            Kind::Opens if item.key == "display.livedisplay.calibration" => {
                self.ask_calibration(cx)
            }
            Kind::Opens if item.key == "monitor.wallpaper" => {
                self.open(Screen::MonitorWallpapers, window, cx)
            }
            Kind::Opens if item.key == "security.fingerprint" => self.open_fingers(window, cx),
            Kind::Opens if item.key == "security.pin" => {
                self.ask_pin_page(PinGoal::Change, window, cx)
            }
            Kind::Opens if ["statusbar.customcarrier", "lockdisplay.text"].contains(&item.key) => {
                self.ask_text(item, window, cx)
            }
            Kind::Opens if item.key == "homescreen.clear" => self.ask_clear_home(cx),
            Kind::Opens if item.key == "display.width" => self.ask_width(window, cx),
            Kind::Opens if item.key == "statusbar.logo.image" => {
                self.open(Screen::LogoFiles, window, cx)
            }
            Kind::Opens if item.key == "quicksettings.header.image" => {
                self.open(Screen::QsHeaderFiles, window, cx)
            }
            Kind::Opens => match catalog::sub_page(item.key) {
                Some(page) => {
                    self.grid.clear();
                    self.open(Screen::Page(page), window, cx)
                }
                None => self.own_open(item, window, cx),
            },
            _ => {}
        }
    }

    /// Changes Larks's settings document with `edit`: here at once, then in
    /// Larks, which streams the document back.
    pub(super) fn change(
        &mut self,
        what: &'static str,
        edit: impl Fn(&mut Value) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(document) = self.larks.document.as_mut() else {
            return self.note("Larks does not answer", cx);
        };
        edit(document);
        cx.notify();
        let link = self.larks.link.clone();
        cx.spawn(async move |this, cx| {
            if let Err(Refusal(said)) = link.edit(&edit).await {
                let _ = this.update(cx, |view, cx| {
                    view.note(
                        fill(
                            "Could not change {what}: {why}",
                            &[
                                ("what", &say(what).to_lowercase()),
                                ("why", &say(said.as_str())),
                            ],
                        ),
                        cx,
                    )
                });
            }
        })
        .detach();
    }

    /// Reads the lock PIN's length and the enrolled fingers.
    pub(super) fn read_lock(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let length = cx.background_spawn(async { lock::pin_length() }).await;
            let _ = this.update(cx, |view, cx| {
                view.lock.pin_length = length;
                cx.notify();
            });
        })
        .detach();
        self.read_fingers(cx);
    }

    /// The fingerprints, behind the PIN: asked for, or set first when there
    /// is none, since fingerprints never unlock without one. The PIN opens
    /// Larks's fingerprint session; the password only sets a first PIN.
    pub(super) fn open_fingers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.lock.pin_length {
            Some(0) => self.ask_pin_page(PinGoal::Set { fingers: true }, window, cx),
            Some(_) => self.ask_pin_page(PinGoal::Fingers, window, cx),
            None => self.note("The screen lock does not answer", cx),
        }
    }

    fn ask_clear_pin(
        &mut self,
        error: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_secrets(cx);
        self.show(Dialog::ClearPin { error }, cx);
        window.focus(&self.password.focus_handle(cx), cx);
    }

    /// Hands `request` to Larks's PIN helper, then does what follows it, or
    /// asks again after a wrong password or PIN.
    pub(super) fn send_pin(
        &mut self,
        request: PinRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.lock.busy {
            return;
        }
        self.lock.busy = true;
        cx.notify();
        let after = request.after();
        cx.spawn_in(window, async move |this, cx| {
            let (outcome, opened) = cx.background_spawn(async move { request.send() }).await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.lock.busy = false;
                view.pin_sent(after, outcome, window, cx);
                if let Some(opened) = opened {
                    view.session_opened(opened, window, cx);
                }
            });
        })
        .detach();
    }

    /// Goes on to the fingerprints with the session the PIN opened, or says
    /// why there is none.
    pub(super) fn session_opened(
        &mut self,
        opened: Opened,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match opened {
            Opened::Open(session, enrolled) => {
                self.dismiss(window, cx);
                self.follow_session(session, enrolled, cx);
                if self.screen != Screen::Fingers {
                    self.open(Screen::Fingers, window, cx);
                }
            }
            Opened::WrongPin => self.pin_refused(None, window, cx),
            Opened::Wait(seconds) => self.pin_refused(Some(seconds), window, cx),
            Opened::NoPin => {
                self.lock.pin_length = Some(0);
                self.dismiss(window, cx);
                self.ask_pin_page(PinGoal::Set { fingers: true }, window, cx);
            }
            Opened::Failed => {
                self.dismiss(window, cx);
                self.note("Fingerprints cannot change now", cx);
            }
        }
    }

    fn pin_sent(
        &mut self,
        after: After,
        outcome: Outcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let wrong = match outcome {
            Outcome::WrongPassword => "Wrong password",
            Outcome::WrongPin => "Wrong PIN",
            Outcome::InvalidPin => "Use 4 to 16 digits",
            Outcome::Failed => {
                self.dismiss(window, cx);
                self.note("Could not change the screen lock", cx);
                return;
            }
            Outcome::Saved | Outcome::Cleared => {
                self.dismiss(window, cx);
                match after {
                    After::Set { length, fingers } => {
                        self.lock.pin_length = Some(length);
                        // With `fingers` the session opens next, with this PIN.
                        if !fingers {
                            self.note("The lock screen asks for the PIN", cx);
                        }
                    }
                    After::Change { length } => {
                        self.lock.pin_length = Some(length);
                        self.note("The PIN is changed", cx);
                    }
                    After::Clear => {
                        self.lock.pin_length = Some(0);
                        self.note(
                            if self
                                .fingers
                                .enrolled
                                .as_ref()
                                .is_some_and(|fingers| !fingers.is_empty())
                            {
                                "Fingerprints stop unlocking until a PIN is set"
                            } else {
                                "The lock screen asks for the password"
                            },
                            cx,
                        );
                    }
                }
                return;
            }
        };
        match after {
            After::Set { .. } | After::Change { .. } => {
                let step = match outcome {
                    Outcome::WrongPassword => PinStep::Password,
                    Outcome::WrongPin => PinStep::Current,
                    _ => PinStep::New,
                };
                self.ask_step_again(step, PinSaid::Wrong(wrong), window, cx)
            }
            After::Clear => self.ask_clear_pin(Some(wrong), window, cx),
        }
    }
}

/// What goes to Larks's PIN helper.
pub(super) enum PinRequest {
    /// A first PIN, or one forgotten, behind the account password.
    Set {
        password: String,
        pin: String,
        fingers: bool,
    },
    Change {
        current: String,
        pin: String,
    },
    Clear {
        password: String,
    },
}

/// What follows a request once the helper says yes; no secrets.
#[derive(Clone, Copy)]
enum After {
    Set { length: u32, fingers: bool },
    Change { length: u32 },
    Clear,
}

impl PinRequest {
    fn after(&self) -> After {
        match self {
            PinRequest::Set { pin, fingers, .. } => After::Set {
                length: pin.len() as u32,
                fingers: *fingers,
            },
            PinRequest::Change { pin, .. } => After::Change {
                length: pin.len() as u32,
            },
            PinRequest::Clear { .. } => After::Clear,
        }
    }

    /// The helper's answer and, for a first PIN the fingerprints asked
    /// for, their session, opened with it.
    fn send(self) -> (Outcome, Option<Opened>) {
        match self {
            PinRequest::Set {
                password,
                pin,
                fingers,
            } => {
                let outcome = lock::set_pin(&password, &pin);
                let opened = (fingers && outcome == Outcome::Saved)
                    .then(|| fingerprint::Session::open(&pin));
                (outcome, opened)
            }
            PinRequest::Change { current, pin } => (lock::change_pin(&current, &pin), None),
            PinRequest::Clear { password } => (lock::clear_pin(&password), None),
        }
    }
}
