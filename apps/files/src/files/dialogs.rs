//! The questions Files asks, on Android's card over the dimmed screen.

use std::time::Instant;

use gpui::{Context, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*, px};
use larks_look::mobile;
use larks_look::words::{fill, tr};
use larks_look_gpui::{dp, say, solid, sp, weight};

use super::{At, Files};
use crate::entries::{self, Entry, bad_name};
use crate::jobs::{Work, count};
use crate::open::App;
use crate::ops::{self, Bin};

pub enum Dialog {
    /// A folder, or an empty file.
    New { folder: bool, fault: Option<&'static str> },
    Rename(Entry, Option<&'static str>),
    Compress(Vec<Entry>, Option<&'static str>),
    /// Whether the bin takes them all, and whether they go there.
    Delete { entries: Vec<Entry>, takes: bool, bin: bool },
    EraseBinned(Vec<Entry>),
    Extract {
        entry: Entry,
        names: Option<Result<Vec<String>, String>>,
    },
    Install(Entry),
    OpenWith(Entry, Vec<App>),
    Details(Entry, Option<u64>),
    /// A file an app saves over.
    Replace(std::path::PathBuf),
}

impl Files {
    pub(super) fn ask(&mut self, dialog: Dialog, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        if matches!(dialog, Dialog::New { .. } | Dialog::Rename(..) | Dialog::Compress(..)) {
            self.field.update(cx, |field, cx| field.set_text(text.to_owned(), cx));
            window.focus(&gpui::Focusable::focus_handle(&self.field, cx), cx);
        }
        self.dialog = Some(dialog);
        self.moves.closing = None;
        cx.notify();
    }

    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog.take() {
            self.moves.closing = Some(dialog);
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    pub(super) fn ask_delete(&mut self, entries: Vec<Entry>, window: &mut Window, cx: &mut Context<Self>) {
        if entries.is_empty() {
            return;
        }
        if self.screen().at == At::Bin && self.search.is_none() {
            return self.ask(Dialog::EraseBinned(entries), "", window, cx);
        }
        let paths: Vec<_> = entries.iter().map(|entry| entry.path.clone()).collect();
        if !self.may_go(&paths, cx) {
            return;
        }
        let bin = Bin::home();
        let takes = paths.iter().all(|path| bin.takes(path));
        self.ask(Dialog::Delete { entries, takes, bin: takes }, "", window, cx);
    }

    pub(super) fn ask_details(&mut self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        let path = entry.path.clone();
        self.ask(Dialog::Details(entry, None), "", window, cx);
        cx.spawn(async move |this, cx| {
            let weighed = path.clone();
            let bytes = cx.background_spawn(async move { ops::weigh(&weighed) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Dialog::Details(entry, size)) = &mut this.dialog
                    && entry.path == path
                {
                    *size = Some(bytes);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The dialog's own button, or Enter in its field.
    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.field.read(cx).text().trim().to_owned();
        let folder = self.folder().map(std::path::Path::to_owned);
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        match dialog {
            Dialog::New { folder: is_folder, fault } => {
                *fault = bad_name(&typed);
                let Some(folder) = folder.filter(|_| fault.is_none()) else {
                    return cx.notify();
                };
                let path = folder.join(&typed);
                let made = if *is_folder {
                    std::fs::create_dir(&path)
                } else {
                    std::fs::File::create_new(&path).map(drop)
                };
                match made {
                    Ok(()) => {
                        let id = self.screen().id;
                        self.close_dialog(window, cx);
                        self.load(cx);
                        self.reveal(id, vec![path], cx);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        *fault = Some("That name is taken");
                        cx.notify();
                    }
                    Err(error) => {
                        self.close_dialog(window, cx);
                        self.say(super::reason(&error), cx);
                    }
                }
            }
            Dialog::Rename(entry, fault) => {
                *fault = bad_name(&typed);
                if fault.is_some() {
                    return cx.notify();
                }
                let from = entry.path.clone();
                let to = from.with_file_name(&typed);
                if from != to {
                    match ops::rename(&from, &to) {
                        Ok(()) => {}
                        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                            *fault = Some("That name is taken");
                            return cx.notify();
                        }
                        Err(error) => self.say(super::reason(&error), cx),
                    }
                }
                let id = self.screen().id;
                self.close_dialog(window, cx);
                self.settle();
                self.refresh(cx);
                self.reveal(id, vec![to], cx);
            }
            Dialog::Compress(entries, fault) => {
                *fault = bad_name(&typed);
                if fault.is_some() {
                    return cx.notify();
                }
                let paths = entries.iter().map(|entry| entry.path.clone()).collect();
                self.answer(Work::Compress(paths, typed), window, cx);
            }
            Dialog::Extract { entry, names: Some(Ok(_)) } => {
                let path = entry.path.clone();
                let Some(folder) = path.parent().map(std::path::Path::to_owned) else {
                    return;
                };
                self.answer(Work::Extract(path, folder), window, cx);
            }
            Dialog::Install(entry) => {
                let work = Work::Install(entry.path.clone());
                self.answer(work, window, cx);
            }
            Dialog::EraseBinned(entries) => {
                let work = Work::EraseBinned(entries.iter().map(|entry| entry.path.clone()).collect());
                self.answer(work, window, cx);
            }
            Dialog::Delete { entries, bin, .. } => {
                let paths = entries.iter().map(|entry| entry.path.clone()).collect();
                let work = if *bin { Work::Bin(paths) } else { Work::Erase(paths) };
                self.answer(work, window, cx);
            }
            Dialog::Replace(path) => {
                let path = path.clone();
                self.close_dialog(window, cx);
                self.answer_with(vec![path], window, cx);
            }
            Dialog::Extract { .. }
            | Dialog::OpenWith(..)
            | Dialog::Details(..) => {}
        }
    }

    fn answer(&mut self, work: Work, window: &mut Window, cx: &mut Context<Self>) {
        self.close_dialog(window, cx);
        self.work(work, cx);
    }

    /// One of a dialog's answers.
    fn choice(
        &self,
        id: &'static str,
        label: &'static str,
        filled: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let look = &self.look;
        let button = div()
            .id(id)
            .flex_none()
            .h(dp(40.))
            .px(dp(16.))
            .flex()
            .items_center()
            .rounded_full()
            .border(dp(1.))
            .text_size(sp(14.))
            .font_weight(weight(FontWeight::MEDIUM))
            .cursor_pointer()
            .active(|style| style.opacity(0.8))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                action(this, window, cx)
            }))
            .child(say(label));
        if filled {
            button
                .bg(solid(look.accent))
                .border_color(solid(look.accent))
                .text_color(solid(look.on_accent))
        } else {
            button
                .border_color(solid(look.palette.separator))
                .text_color(solid(look.accent_text))
        }
    }

    fn typed(&self, fault: Option<&'static str>) -> Div {
        let look = &self.look;
        let line = if fault.is_some() { look.palette.error } else { look.accent };
        div()
            .child(
                div()
                    .min_h(dp(48.))
                    .flex()
                    .items_center()
                    .border_b(dp(2.))
                    .border_color(solid(line))
                    .child(div().flex_1().min_w_0().child(self.field.clone())),
            )
            .child(
                div()
                    .h(sp(20.))
                    .pt(dp(4.))
                    .text_size(sp(12.))
                    .text_color(solid(look.palette.error))
                    .children(fault.map(say)),
            )
    }

    fn line(&self, id: impl Into<gpui::ElementId>, on: bool, label: impl Into<SharedString>) -> Stateful<Div> {
        let ink = solid(if on { self.look.accent } else { self.look.palette.secondary });
        let pressed = solid(self.look.palette.foreground).opacity(0.1);
        div()
            .id(id)
            .h(dp(48.))
            .mx(dp(-24.))
            .px(dp(24.))
            .flex()
            .items_center()
            .gap(dp(16.))
            .cursor_pointer()
            .active(move |style| style.bg(pressed))
            .child(
                div()
                    .flex_none()
                    .size(dp(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border(dp(2.))
                    .border_color(ink)
                    .when(on, |ring| ring.child(div().size(dp(10.)).rounded_full().bg(ink))),
            )
            .child(div().flex_1().min_w_0().truncate().text_size(sp(16.)).child(label.into()))
    }

    /// The dialog, or the one that just closed while it leaves.
    pub(super) fn dialog_layer(&self, now: Instant, cx: &mut Context<Self>) -> Option<Div> {
        let live = self.dialog.is_some();
        let dialog = self.dialog.as_ref().or(self.moves.closing.as_ref())?;
        let ((), there) = self.moves.dialog.get(now)?;
        let secondary = solid(self.look.palette.secondary);
        let note = |text: String| {
            div().text_size(sp(14.)).line_height(sp(20.)).text_color(secondary).child(text)
        };
        let mut answers = Vec::new();
        let cancel = |this: &Self, cx: &mut Context<Self>| {
            this.choice("cancel", "Cancel", false, cx, |this, window, cx| this.close_dialog(window, cx))
        };
        let go = |this: &Self, label: &'static str, cx: &mut Context<Self>| {
            this.choice("answer", label, true, cx, |this, window, cx| this.submit(window, cx))
        };
        let items = |entries: &[Entry]| match entries {
            [entry] => entry.name.clone(),
            _ => count(entries.len(), "1 item", "{count} items"),
        };
        let (title, body) = match dialog {
            Dialog::New { folder, fault } => {
                answers.extend([cancel(self, cx), go(self, "Create", cx)]);
                (tr(if *folder { "New folder" } else { "New file" }).to_owned(), self.typed(*fault))
            }
            Dialog::Rename(_, fault) => {
                answers.extend([cancel(self, cx), go(self, "Rename", cx)]);
                (tr("Rename").to_owned(), self.typed(*fault))
            }
            Dialog::Compress(_, fault) => {
                answers.extend([cancel(self, cx), go(self, "Compress", cx)]);
                (tr("Compress to a zip file").to_owned(), self.typed(*fault))
            }
            Dialog::Delete { entries, takes, bin } => {
                answers.extend([cancel(self, cx), go(self, "Delete", cx)]);
                let ways = [("Move to the bin", true), ("Delete forever", false)];
                let body = if *takes {
                    div().children(ways.into_iter().map(|(label, to_bin)| {
                        self.line(label, *bin == to_bin, say(label)).on_click(cx.listener(
                            move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(Dialog::Delete { bin, .. }) = &mut this.dialog {
                                    *bin = to_bin;
                                    cx.notify();
                                }
                            },
                        ))
                    }))
                } else {
                    note(tr("This can't go to the bin, so it can't be brought back.").to_owned())
                };
                (fill("Delete {items}?", &[("items", &items(entries))]), body)
            }
            Dialog::EraseBinned(entries) => {
                answers.extend([cancel(self, cx), go(self, "Delete forever", cx)]);
                (
                    fill("Delete {items} forever?", &[("items", &items(entries))]),
                    note(tr("This can't be undone.").to_owned()),
                )
            }
            Dialog::Extract { entry, names } => {
                answers.push(cancel(self, cx));
                let body = match names {
                    None => note(tr("Reading…").to_owned()),
                    Some(Err(error)) => note(say(error.clone()).to_string()),
                    Some(Ok(names)) => {
                        answers.push(go(self, "Extract", cx));
                        let files = names.iter().filter(|name| !name.ends_with('/')).count();
                        let mut text = count(files, "1 file", "{count} files");
                        for name in names.iter().filter(|name| !name.ends_with('/')).take(5) {
                            text.push_str("\n• ");
                            text.push_str(name);
                        }
                        if files > 5 {
                            text.push_str("\n…");
                        }
                        note(text)
                    }
                };
                (entry.name.clone(), body)
            }
            Dialog::Replace(path) => {
                answers.extend([cancel(self, cx), go(self, "Replace", cx)]);
                (Self::replace_title(path), note(tr("What is in it now will be gone.").to_owned()))
            }
            Dialog::Install(entry) => {
                answers.extend([cancel(self, cx), go(self, "Install", cx)]);
                (
                    tr("Install in Android?").to_owned(),
                    note(format!(
                        "{}\n\n{}",
                        entry.name,
                        tr("Only install apps from places you trust.")
                    )),
                )
            }
            Dialog::OpenWith(entry, apps) => {
                answers.push(cancel(self, cx));
                let path = &entry.path;
                (
                    tr("Open with").to_owned(),
                    div().children(apps.iter().enumerate().map(|(index, app)| {
                        let (app, path) = (app.clone(), path.clone());
                        self.line(("app", index), false, app.name.clone()).on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.close_dialog(window, cx);
                                this.launch(app.clone(), path.clone(), cx);
                            },
                        ))
                    })),
                )
            }
            Dialog::Details(entry, bytes) => {
                answers.push(self.choice("cancel", "Close", false, cx, |this, window, cx| {
                    this.close_dialog(window, cx)
                }));
                let folder = entry.path.parent().unwrap_or(&entry.path).display().to_string();
                let size = bytes.map_or_else(|| "…".to_owned(), entries::size);
                let mut rows = vec![
                    ("Location", folder),
                    ("Size", size),
                    ("Changed", super::draw::date(entry.modified, true)),
                ];
                if entry.is_folder() {
                    rows.insert(2, ("Contains", count(entry.size as usize, "1 item", "{count} items")));
                }
                if self.places.iter().any(|place| place.shared && entry.path.starts_with(&place.path)) {
                    rows.push(("Shared", tr("Android apps can see this").to_owned()));
                }
                (
                    entry.name.clone(),
                    div().flex().flex_col().gap(dp(12.)).children(rows.into_iter().map(|(label, value)| {
                        div()
                            .child(div().text_size(sp(12.)).text_color(secondary).child(say(label)))
                            .child(div().text_size(sp(15.)).child(value))
                    })),
                )
            }
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .child(
                    div()
                        .id("scrim")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(gpui::black().opacity(0.6 * there))
                        .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx))),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .bottom(px(self.keyboard.max(mobile::dp(24.))))
                        .p(dp(26.))
                        // Comes up into its place, and goes back down.
                        .mt(dp(28. * (1. - there)))
                        .opacity(there)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .id("dialog")
                                .occlude()
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .w_full()
                                .max_w(dp(400.))
                                .max_h_full()
                                .flex()
                                .flex_col()
                                .p(dp(24.))
                                .rounded(dp(28.))
                                .bg(solid(self.look.palette.control))
                                .child(
                                    div()
                                        .flex_none()
                                        .pb(dp(16.))
                                        .text_size(sp(22.))
                                        .line_height(sp(28.))
                                        .line_clamp(3)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .id("dialog-body")
                                        .flex_shrink(1.)
                                        .min_h_0()
                                        .overflow_y_scroll()
                                        .overflow_x_hidden()
                                        .child(body),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .flex()
                                        .flex_wrap()
                                        .justify_end()
                                        .gap(dp(8.))
                                        .pt(dp(24.))
                                        .children(answers),
                                ),
                        ),
                )
                .when(!live, |layer| layer.child(div().absolute().inset_0().occlude())),
        )
    }
}
