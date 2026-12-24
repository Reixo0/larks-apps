//! Files as the window where an app opens or saves files: it rises over the
//! app, and the bar above the bottom row has what the app waits for.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use async_channel::Sender;
use std::rc::Rc;

use gpui::{Context, Div, Entity, FontWeight, SharedString, Window, div, prelude::*, px};
use larks_look::mobile;
use larks_look::words::{fill, tr};
use larks_look_gpui::input::{Submitted, TextInput};
use larks_look_gpui::{Icon, dp, icon, solid, sp, weight};

use super::{At, Files, Menu, dialogs::Dialog};
use crate::entries::{Entry, bad_name};
use crate::moves::{self, Way};
use crate::ops;
use crate::picker::{Answer, Ask, What};
use crate::places;

/// The bar's height, dp.
pub const BAR: f32 = 68.0;

pub struct Picker {
    pub ask: Ask,
    /// The name to save under.
    pub name: Entity<TextInput>,
    /// Dropped without an answer when the user leaves.
    answer: Sender<Answer>,
    /// What was chosen, sent once the window is down.
    chosen: Option<Vec<PathBuf>>,
    /// How far the window has risen.
    pub risen: Way,
    pub leaving: bool,
}

fn writable(folder: &Path) -> bool {
    let Ok(path) = CString::new(folder.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: the string ends in a zero and outlives the call.
    unsafe { libc::access(path.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
}

impl Files {
    /// Makes this window one that answers `ask`.
    pub fn pick(&mut self, ask: Ask, answer: Sender<Answer>, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| TextInput::new(tr("Name"), &self.look, 1, cx));
        if let What::Save { name: suggested } = &ask.what {
            let suggested = suggested.replace('/', "_");
            name.update(cx, |field, cx| field.set_text(suggested, cx));
        }
        self._subscriptions.push(cx.subscribe_in(&name, window, |this, _, _: &Submitted, window, cx| {
            this.accept(window, cx)
        }));
        let downloads = || {
            let place = self.places.iter().find(|place| place.name == "Downloads")?;
            place.path.is_dir().then(|| place.path.clone())
        };
        // Files are found from home; what is saved needs a folder.
        let start = ask.folder.clone().or_else(|| ask.saves().then(downloads).flatten());
        self.picker = Some(Picker { ask, name, answer, chosen: None, risen: Way::at(0.0), leaving: false });
        match start {
            Some(folder) if folder != places::home() || self.picking(Ask::folders) || self.picking(Ask::saves) => {
                self.go(At::Folder(folder), cx)
            }
            _ => self.load(cx),
        }
        self.moves.page = None;
        if let Some(picker) = &mut self.picker {
            picker.risen.go(1.0, self.look.tween(moves::SLIDE), Instant::now());
        }
    }

    /// Whether this window picks, and what it picks is so.
    pub(super) fn picking(&self, so: impl Fn(&Ask) -> bool) -> bool {
        self.picker.as_ref().is_some_and(|picker| so(&picker.ask))
    }

    /// Whether `entry` can be selected.
    pub(super) fn selectable(&self, entry: &Entry) -> bool {
        self.picker.as_ref().is_none_or(|picker| picker.ask.several() && picker.ask.takes(entry))
    }

    /// Goes down again, and is gone. The app is answered last: it takes its
    /// window from under this one as it goes on.
    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = &mut self.picker else {
            return window.remove_window();
        };
        if std::mem::replace(&mut picker.leaving, true) {
            return;
        }
        picker.risen.go(0.0, self.look.tween(moves::COME), Instant::now());
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let running = this.update(cx, |this, _| {
                    this.picker.as_ref().is_some_and(|picker| picker.risen.running(Instant::now()))
                });
                if !running.unwrap_or(false) {
                    break;
                }
            }
            let _ = this.update_in(cx, |this, window, _| {
                if let Some(picker) = &mut this.picker
                    && let Some(paths) = picker.chosen.take()
                {
                    let _ = picker.answer.try_send(picker.ask.answer(paths));
                }
                window.remove_window();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn answer_with(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(picker) = self.picker.as_mut().filter(|picker| !picker.leaving) {
            picker.chosen = Some(paths);
            self.leave(window, cx);
        }
    }

    /// A tap on a file, or on what a search found.
    pub(super) fn picked(&mut self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = &self.picker else {
            return;
        };
        if picker.ask.saves() {
            // The name of one that is there, to take its place or to change.
            let name = picker.name.clone();
            name.update(cx, |field, cx| field.set_text(entry.name, cx));
            cx.notify();
        } else if picker.ask.takes(&entry) {
            self.answer_with(vec![entry.path], window, cx);
        }
    }

    /// The bar's button.
    pub(super) fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = &self.picker else {
            return;
        };
        let what = picker.ask.what.clone();
        let typed = picker.name.read(cx).text().trim().to_owned();
        if !self.selected.is_empty() {
            let chosen = self.chosen().into_iter().map(|entry| entry.path).collect();
            return self.answer_with(chosen, window, cx);
        }
        let Some(folder) = self.folder().filter(|_| self.search.is_none()).map(Path::to_owned) else {
            return;
        };
        if !matches!(what, What::Open { .. }) && !writable(&folder) {
            return self.say(tr("You can't save in this folder"), cx);
        }
        match what {
            What::Open { folders: true, .. } => self.answer_with(vec![folder], window, cx),
            What::Open { .. } => {}
            What::Save { .. } => {
                if let Some(fault) = bad_name(&typed) {
                    return self.say(tr(fault), cx);
                }
                let path = folder.join(typed);
                if path.is_dir() {
                    self.go(At::Folder(path), cx);
                } else if ops::exists(&path) {
                    self.ask(Dialog::Replace(path), "", window, cx);
                } else {
                    self.answer_with(vec![path], window, cx);
                }
            }
            What::SaveAll { names } => {
                self.answer_with(ops::free_names(&folder, &names), window, cx);
            }
        }
    }

    /// Whether more than one thing can be selected.
    pub(super) fn picking_several(&self) -> bool {
        self.picker.as_ref().is_none_or(|picker| picker.ask.several())
    }

    /// The app's filters, and its own questions.
    pub(super) fn filters(&self) -> Vec<super::draw::Item> {
        let Some(picker) = &self.picker else {
            return Vec::new();
        };
        let mut items: Vec<super::draw::Item> = Vec::new();
        if !picker.ask.folders() && picker.ask.filters.len() > 1 {
            for (index, filter) in picker.ask.filters.iter().enumerate() {
                let on = picker.ask.filter == Some(index);
                let act = move |this: &mut Files, _: &mut Window, cx: &mut Context<Files>| {
                    this.filter_by(Some(index), cx)
                };
                items.push((filter.name.clone().into(), true, on, Rc::new(act)));
            }
        }
        for (index, choice) in picker.ask.choices.iter().enumerate() {
            // A box to tick turns; one of several options is taken.
            let ways = match choice.options.as_slice() {
                [] => {
                    let on = choice.chosen == "true";
                    vec![((!on).to_string(), choice.label.clone(), on)]
                }
                options => options
                    .iter()
                    .map(|(id, label)| (id.clone(), format!("{}: {label}", choice.label), *id == choice.chosen))
                    .collect(),
            };
            for (chosen, label, on) in ways {
                let act = move |this: &mut Files, _: &mut Window, cx: &mut Context<Files>| {
                    if let Some(choice) = this.picker.as_mut().and_then(|picker| picker.ask.choices.get_mut(index)) {
                        choice.chosen = chosen.clone();
                    }
                    cx.notify();
                };
                items.push((label.into(), true, on, Rc::new(act)));
            }
        }
        items
    }

    /// Lists the files of another filter.
    pub(super) fn filter_by(&mut self, filter: Option<usize>, cx: &mut Context<Self>) {
        self.menu = None;
        if let Some(picker) = &mut self.picker {
            picker.ask.filter = filter;
        }
        self.arrange_all(cx);
        self.look_again(cx);
    }

    pub(super) fn picker_title(&self) -> String {
        let Some(picker) = &self.picker else {
            return String::new();
        };
        if !picker.ask.title.is_empty() {
            return picker.ask.title.clone();
        }
        let title = match &picker.ask.what {
            What::Open { folders: true, .. } => "Choose a folder",
            What::Open { several: true, .. } => "Choose files",
            What::Open { .. } => "Choose a file",
            What::Save { .. } | What::SaveAll { .. } => "Save",
        };
        tr(title).to_owned()
    }

    /// The bar above the row, or above the keyboard.
    pub(super) fn pick_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let picker = self.picker.as_ref()?;
        let ask = &picker.ask;
        let faint = self.faint();
        let here = self.folder().is_some() && self.search.is_none();
        let words = |text: String| {
            div().flex_1().min_w_0().line_clamp(2).text_size(sp(14.)).line_height(sp(19.)).text_color(faint).child(text)
        };
        let (left, label, ready) = match &ask.what {
            _ if !self.selected.is_empty() => {
                (words(crate::jobs::count(self.selected.len(), "1 item", "{count} items")), "Choose", true)
            }
            What::Save { .. } => {
                let field = div()
                    .flex_1()
                    .min_w_0()
                    .h(dp(44.))
                    .px(dp(14.))
                    .flex()
                    .items_center()
                    .rounded(dp(14.))
                    .bg(solid(self.look.key))
                    .child(div().flex_1().min_w_0().child(picker.name.clone()));
                (field, "Save", here)
            }
            What::SaveAll { names } => {
                (words(crate::jobs::count(names.len(), "1 file to save", "{count} files to save")), "Save here", here)
            }
            What::Open { folders: true, .. } => {
                let text = if here { self.title() } else { tr("Open a folder").to_owned() };
                (words(text), "Use folder", here)
            }
            What::Open { several, .. } => {
                let text = if *several { "Tap a file, or hold to choose several" } else { "Tap a file" };
                (words(tr(text).to_owned()), "", false)
            }
        };
        let saves = matches!(ask.what, What::Save { .. });
        let kinds = ask.filters.len() > 1 && !ask.folders();
        let filter = (kinds || !ask.choices.is_empty()).then(|| {
            let name = ask.filter.filter(|_| kinds).and_then(|index| ask.filters.get(index));
            let name = name.map_or_else(|| tr("Options").to_owned(), |filter| filter.name.clone());
            let pressed = self.ink().opacity(0.12);
            div()
                .id("filter")
                .flex_none()
                .max_w(dp(150.))
                .h(dp(36.))
                // The name to save under needs the room.
                .when(saves, |button| button.px(dp(10.)))
                .when(!saves, |button| button.pl(dp(14.)).pr(dp(6.)))
                .flex()
                .items_center()
                .gap(dp(4.))
                .rounded_full()
                .bg(solid(self.look.key))
                .text_size(sp(13.))
                .font_weight(weight(FontWeight::MEDIUM))
                .cursor_pointer()
                .active(move |style| style.bg(pressed))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_menu(Menu::Filter, cx)
                }))
                .when(!saves, |button| button.child(div().min_w_0().truncate().child(name)))
                .child(icon(Icon::Sort, dp(16.), faint))
        });
        let label = ask.accept.clone().filter(|_| !label.is_empty()).unwrap_or_else(|| tr(label).to_owned());
        let button = (!label.is_empty())
            .then(|| self.pill("accept", SharedString::from(label), ready, cx, |this, window, cx| this.accept(window, cx)));
        // Over the keyboard it goes on down to it.
        let below = self.base();
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(below + mobile::dp(BAR)))
                .occlude()
                .bg(solid(self.look.palette.control))
                .child(
                    div()
                        .h(dp(BAR))
                        .pl(dp(16.))
                        .pr(dp(10.))
                        .flex()
                        .items_center()
                        .gap(dp(10.))
                        .child(left)
                        .children(filter)
                        .children(button),
                ),
        )
    }

    pub(super) fn replace_title(path: &Path) -> String {
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        fill("Replace {name}?", &[("name", &name)])
    }
}
