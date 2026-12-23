//! The keyboard's Languages page, as Gboard's: the keyboards added, each
//! with its layout, in the order the keyboard's language key steps through
//! them. Edit ticks them for removal and drags them into another order;
//! Add keyboard lists the languages on the phone and those the project
//! offers for download. Each language opens its own page: its layout, and
//! the other languages its word suggestions also come from (multilingual
//! typing).
//!
//! What is added lives in Larks's settings document: `osk.languages` (in
//! order), `osk.layout` (the one typed now, which the keyboard's language
//! key changes) and `osk.multilingual` (per language, the others it
//! suggests from; a language it does not name suggests from all of them).
//! Before the user picks any, `osk.languages` is missing and English with
//! every installed language is added.

use std::rc::Rc;

use larks_look::mobile::TOUCH;
use larks_look_gpui::{
    Icon, color, control_fill, control_radius, dp, icon, island, say, solid, sp, weight,
};
use gpui::{Context, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*, px};
use serde_json::{Map, Value, json};

use super::dragging::{DragList, Dragged};
use super::parts::{Fill, ROW_GAP, ROW_PAD};
use super::{Dialog, Layer, Screen, Settings};
use crate::catalog;
use crate::larks;
use crate::keyboard::{self, Installed, Offered, layout_name};

/// A row while the list is edited, in dp: rows of one height let a drag
/// say which place it is over.
const EDIT_ROW: f32 = 72.0;
/// The layout preview's width, in dp.
const PREVIEW: f32 = 250.0;

#[derive(Default)]
pub(super) struct Languages {
    installed: Vec<Installed>,
    /// What the project offers, once asked; why not, when that failed.
    offered: Option<Result<Vec<Offered>, String>>,
    asking: bool,
    /// The language being downloaded.
    busy: Option<String>,
    /// Edit is on: rows tick for removal and drag into another order.
    editing: bool,
    marked: Vec<String>,
}

/// A language Settings knows of, on the phone or offered.
struct Known {
    name: String,
    rows: Vec<String>,
    /// On the phone; else `offered` says where it is.
    installed: Option<Installed>,
    offered: Option<Offered>,
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_000_000.0)
}

/// The languages page, where Add keyboard and a language page go back to.
pub(super) fn languages_screen() -> Screen {
    catalog::sub_page("keyboard.languages").map_or(Screen::Home, Screen::Page)
}

impl Settings {
    /// Reads the installed languages when a languages screen opens; Add
    /// keyboard also asks for the list of downloads, once.
    pub(super) fn read_languages(&mut self, cx: &mut Context<Self>) {
        self.languages.installed = keyboard::installed();
        if !self.screen.is_page("keyboard.languages") {
            self.languages.editing = false;
            self.languages.marked.clear();
            self.drop_dragged();
        }
        if self.screen == Screen::AddKeyboard {
            if !self.arrival.back {
                self.language_search
                    .update(cx, |search, cx| search.clear(cx));
            }
            if self.languages.offered.is_none() && !self.languages.asking {
                self.ask_offered(cx);
            }
        }
    }

    /// The language typed now, and those added in order (it among them).
    fn languages_on(&self) -> (String, Vec<String>) {
        let layout = self
            .kept("osk.layout")
            .and_then(Value::as_str)
            .unwrap_or("en")
            .to_owned();
        let mut on: Vec<String> = match self.kept("osk.languages").and_then(Value::as_array) {
            Some(list) => list
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            None => self
                .languages
                .installed
                .iter()
                .map(|language| language.id.clone())
                .collect(),
        };
        if !on.contains(&layout) {
            on.insert(0, layout.clone());
        }
        (layout, on)
    }

    fn keep_languages(&mut self, layout: String, on: Vec<String>, cx: &mut Context<Self>) {
        self.change(
            "Keyboard languages",
            move |document| {
                larks::put(document, "osk.languages", json!(on));
                larks::put(document, "osk.layout", json!(layout));
            },
            cx,
        );
    }

    /// The other added languages `id` suggests words from.
    fn suggesting(&self, id: &str, on: &[String]) -> Vec<String> {
        let picked = self
            .kept("osk.multilingual")
            .and_then(|all| all.get(id))
            .and_then(Value::as_array);
        on.iter()
            .filter(|other| *other != id)
            .filter(|other| {
                picked.is_none_or(|picked| {
                    picked
                        .iter()
                        .any(|known| known.as_str() == Some(other.as_str()))
                })
            })
            .cloned()
            .collect()
    }

    fn keep_suggesting(&mut self, id: String, others: Vec<String>, cx: &mut Context<Self>) {
        let mut all: Map<String, Value> = self
            .kept("osk.multilingual")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        all.insert(id, json!(others));
        self.change(
            "Multilingual typing",
            move |document| larks::put(document, "osk.multilingual", Value::Object(all.clone())),
            cx,
        );
    }

    fn known(&self, id: &str) -> Option<Known> {
        let installed = self
            .languages
            .installed
            .iter()
            .find(|language| language.id == id)
            .cloned();
        let offered = match &self.languages.offered {
            Some(Ok(list)) => list.iter().find(|language| language.id == id).cloned(),
            _ => None,
        };
        let (name, rows) = match (&installed, &offered) {
            (Some(language), _) => (language.name.clone(), language.rows.clone()),
            (None, Some(language)) => (language.name.clone(), language.rows.clone()),
            (None, None) => return None,
        };
        Some(Known {
            name,
            rows,
            installed,
            offered,
        })
    }

    pub(super) fn language_name(&self, id: &str) -> String {
        self.known(id)
            .map_or_else(|| id.to_uppercase(), |known| known.name)
    }

    /// What the top group shows at its end on the Languages page: Edit,
    /// and while editing, Remove for the ticked ones.
    pub(super) fn languages_top_action(
        &self,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let editing = self.languages.editing;
        let (_, on) = self.languages_on();
        let marked = self.languages.marked.len();
        let ready = !editing || (marked > 0 && marked < on.len());
        let button = div()
            .id("language.edit")
            .flex_none()
            .h(dp(TOUCH))
            .px(dp(14.))
            .flex()
            .items_center()
            .rounded(control_radius(&self.look))
            .font_weight(weight(FontWeight::SEMIBOLD))
            .child(say(if editing { "REMOVE" } else { "EDIT" }));
        if !ready {
            return button.opacity(0.4);
        }
        self.live(button, layer.live(), cx, |this, _, cx| {
            if this.languages.editing {
                this.remove_marked(cx);
            } else {
                this.languages.editing = true;
                this.languages.marked.clear();
                cx.notify();
            }
        })
    }

    /// Ends Edit, as Back does while it is on; true when it was.
    pub(super) fn stop_editing_languages(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.languages.editing || !self.screen.is_page("keyboard.languages") {
            return false;
        }
        self.languages.editing = false;
        self.languages.marked.clear();
        self.drop_dragged();
        cx.notify();
        true
    }

    fn remove_marked(&mut self, cx: &mut Context<Self>) {
        let marked = std::mem::take(&mut self.languages.marked);
        let (mut layout, mut on) = self.languages_on();
        on.retain(|id| !marked.contains(id));
        if on.is_empty() {
            return;
        }
        if !on.contains(&layout) {
            layout = on[0].clone();
        }
        self.languages.editing = false;
        self.keep_languages(layout, on, cx);
        // A downloaded language leaves the phone too; one that came with
        // it waits under Add keyboard.
        let downloaded: Vec<String> = marked
            .into_iter()
            .filter(|id| {
                self.languages
                    .installed
                    .iter()
                    .any(|language| language.id == *id && language.downloaded)
            })
            .collect();
        if downloaded.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let gone = cx
                .background_spawn(async move {
                    downloaded
                        .iter()
                        .map(|id| keyboard::remove(id))
                        .find_map(Result::err)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                if let Some(why) = gone {
                    view.note(format!("Could not remove it: {why}"), cx);
                }
                view.languages.installed = keyboard::installed();
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn languages_page(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let live = layer.live();
        let editing = self.languages.editing;
        let (_, on) = self.languages_on();
        let mut rows: Vec<(usize, String, bool)> = on
            .iter()
            .enumerate()
            .map(|(ix, id)| (ix, id.clone(), false))
            .collect();
        if let Some(busy) = self.languages.busy.as_ref().filter(|id| !on.contains(id)) {
            rows.push((rows.len(), busy.clone(), true));
        }
        let count = on.len();
        let step = f32::from(dp(EDIT_ROW)) + 1.;
        let target = self.dragged(DragList::Languages, count, step);
        let mut parts = vec![self.first_title("Keyboard languages & layouts")];
        parts.push(
            self.rows_island(rows.into_iter(), |(ix, id, pending), ends| {
                let name = self.language_name(&id);
                let layout = self
                    .known(&id)
                    .map(|known| layout_name(&known.rows))
                    .unwrap_or_default();
                if pending {
                    return self.row(
                        SharedString::from(format!("language.pending.{id}")),
                        None,
                        name,
                        Some("Downloading…".into()),
                        ends,
                    );
                }
                if !editing {
                    let row = self.row(
                        SharedString::from(format!("language.on.{id}")),
                        None,
                        name,
                        Some(layout.into()),
                        ends,
                    );
                    return self.live(row, live, cx, move |this, window, cx| {
                        let screen = Screen::KeyboardLanguage {
                            id: SharedString::from(id.clone()),
                        };
                        this.open(screen, window, cx);
                    });
                }
                let marked = self.languages.marked.contains(&id);
                let shift = Dragged::shift(target, ix, step);
                let lifted = target.is_some_and(|dragged| dragged.from == ix);
                let radius = px(self.look.group_radius());
                let row = div()
                    .id(SharedString::from(format!("language.edit.{id}")))
                    .relative()
                    .top(px(shift))
                    .h(dp(EDIT_ROW))
                    .flex()
                    .items_center()
                    .gap(dp(ROW_GAP))
                    .pl(dp(ROW_PAD))
                    .pr(dp(4.))
                    .when(ends.0 || lifted, |row| row.rounded_t(radius))
                    .when(ends.1 || lifted, |row| row.rounded_b(radius))
                    .when(lifted, |row| row.bg(control_fill(&self.look)))
                    .child(self.check(marked))
                    .child(self.text_column(name, Some(layout.into())))
                    .child(self.drag_handle(
                        DragList::Languages,
                        (ix, count),
                        step,
                        live && count > 1,
                        cx,
                    ));
                self.live(row, live, cx, move |this, _, cx| {
                    let marked = &mut this.languages.marked;
                    if let Some(at) = marked.iter().position(|known| *known == id) {
                        marked.remove(at);
                    } else {
                        marked.push(id.clone());
                    }
                    cx.notify();
                })
            }),
        );
        if !editing {
            let add = div()
                .id("language.add")
                .flex()
                .items_center()
                .gap(dp(ROW_GAP))
                .px(dp(ROW_PAD))
                .py(dp(14.))
                .rounded(px(self.look.group_radius()))
                .text_color(solid(self.look.accent_text))
                .font_weight(weight(FontWeight::SEMIBOLD))
                .child(
                    div()
                        .flex_none()
                        .w(dp(22.))
                        .flex()
                        .justify_center()
                        .text_size(sp(26.))
                        .font_weight(weight(FontWeight::NORMAL))
                        .child("+"),
                )
                .child(say("Add keyboard"));
            parts.push(
                island(&self.look).child(self.live(add, live, cx, |this, window, cx| {
                    this.open(Screen::AddKeyboard, window, cx)
                })),
            );
        }
        parts
    }

    /// Puts the language at `from` at `to`, as its row was dragged there.
    pub(super) fn move_language(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let (layout, mut on) = self.languages_on();
        if from < on.len() && to < on.len() {
            let id = on.remove(from);
            on.insert(to, id);
            self.keep_languages(layout, on, cx);
        }
    }

    /// A small picture of a layout, as Gboard draws one over its name.
    fn keyboard_preview(&self, rows: &[String], space: &str) -> Div {
        let ink = self.look.palette.foreground;
        let widest = rows
            .iter()
            .map(|row| row.chars().count())
            .max()
            .unwrap_or(10)
            .max(10);
        let gap = 3.;
        let inner = PREVIEW - 12.;
        let key_w = (inner - gap * (widest as f32 - 1.)) / widest as f32;
        let key = |label: SharedString, width: f32, faint: bool| {
            div()
                .flex_none()
                .w(dp(width))
                .h(dp(25.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(dp(4.))
                .bg(color(ink, if faint { 0.16 } else { 0.09 }))
                .text_size(sp(11.))
                .truncate()
                .child(label)
        };
        let mut board = div()
            .w(dp(PREVIEW))
            .p(dp(6.))
            .flex()
            .flex_col()
            .gap(dp(4.))
            .rounded(dp(10.))
            .bg(color(0x000000, 0.35));
        let last = rows.len().saturating_sub(1);
        for (ix, row) in rows.iter().enumerate() {
            let mut line = div().flex().justify_center().gap(dp(gap));
            let letters = row.chars().count() as f32;
            let side = ((inner - letters * key_w - (letters + 1.) * gap) / 2.).max(key_w);
            if ix == last {
                line = line.child(key("⇧".into(), side, true));
            }
            for letter in row.chars() {
                line = line.child(key(letter.to_string().into(), key_w, false));
            }
            if ix == last {
                line = line.child(key("⌫".into(), side, true));
            }
            board = board.child(line);
        }
        let narrow = key_w * 1.5;
        let space_w = inner - narrow * 2. - key_w * 2. - gap * 4.;
        board.child(
            div()
                .flex()
                .justify_center()
                .gap(dp(gap))
                .child(key("?123".into(), narrow, true))
                .child(key(",".into(), key_w, true))
                .child(key(space.to_owned().into(), space_w, false))
                .child(key(".".into(), key_w, true))
                .child(key("↵".into(), narrow, true)),
        )
    }

    /// The layout's name under its picture, picked.
    fn layout_pill(&self, name: String) -> Div {
        let ink = self.look.on_accent;
        div()
            .w(dp(PREVIEW))
            .h(dp(42.))
            .px(dp(16.))
            .flex()
            .items_center()
            .gap(dp(12.))
            .rounded_full()
            .bg(solid(self.look.accent))
            .text_color(solid(ink))
            .font_weight(weight(FontWeight::SEMIBOLD))
            .child(icon(Icon::Check, dp(20.), solid(ink)))
            .child(div().flex_1().min_w_0().truncate().child(say(name)))
    }

    /// The island with the language's layout: its picture and its name.
    fn layout_island(&self, known: &Known) -> Div {
        let mut island = island(&self.look)
            .p(dp(18.))
            .flex()
            .flex_col()
            .items_center()
            .gap(dp(14.));
        let name = if known.rows.is_empty() {
            known.name.clone()
        } else {
            island = island.child(self.keyboard_preview(&known.rows, &known.name));
            layout_name(&known.rows)
        };
        island.child(self.layout_pill(name))
    }

    /// One added language: its layout, and the other languages its word
    /// suggestions come from too.
    pub(super) fn keyboard_language_screen(
        &self,
        id: &str,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let Some(known) = self.known(id) else {
            return Vec::new();
        };
        let live = layer.live();
        let (_, on) = self.languages_on();
        let others: Vec<String> = on.iter().filter(|other| *other != id).cloned().collect();
        let picked = self.suggesting(id, &on);
        let multilingual = !picked.is_empty();
        let mut parts = vec![
            self.layout_island(&known),
            self.chip_row("Language settings"),
        ];

        let mut rows: Vec<Option<String>> = vec![None];
        if multilingual {
            rows.extend(others.iter().cloned().map(Some));
        }
        let this_id = id.to_owned();
        parts.push(
            self.rows_island(rows.into_iter(), |other, ends| match other {
                None => {
                    let detail = if others.is_empty() {
                        "Add another keyboard to get its word suggestions here too"
                    } else {
                        "Automatically display word suggestions while you type with:"
                    };
                    let row = self
                        .row(
                            "language.multilingual",
                            None,
                            "Multilingual typing",
                            Some(detail.into()),
                            ends,
                        )
                        .child(self.toggle(multilingual));
                    let (id, others) = (this_id.clone(), others.clone());
                    self.live(row, live && !others.is_empty(), cx, move |this, _, cx| {
                        let next = if multilingual {
                            Vec::new()
                        } else {
                            others.clone()
                        };
                        this.keep_suggesting(id.clone(), next, cx);
                    })
                }
                Some(other) => {
                    let on = picked.contains(&other);
                    let row = self
                        .row(
                            SharedString::from(format!("language.with.{other}")),
                            None,
                            self.language_name(&other),
                            None,
                            ends,
                        )
                        .child(self.check(on));
                    let (id, picked) = (this_id.clone(), picked.clone());
                    self.live(row, live, cx, move |this, _, cx| {
                        let mut next = picked.clone();
                        if on {
                            next.retain(|known| *known != other);
                        } else {
                            next.push(other.clone());
                        }
                        this.keep_suggesting(id.clone(), next, cx);
                    })
                }
            }),
        );

        if let Some(installed) = known.installed.as_ref().filter(|language| language.pack) {
            let license = (!installed.license.is_empty())
                .then(|| SharedString::from(installed.license.clone()));
            let row = self.row("language.credits", None, "Credits", license, (true, true));
            let id = id.to_owned();
            parts.push(
                island(&self.look).child(self.live(row, live, cx, move |this, _, cx| {
                    this.show_credits(id.clone(), cx)
                })),
            );
        }
        parts
    }

    /// Gboard's Add keyboard: a search field, the languages on the phone
    /// that are not added, then every language there is.
    pub(super) fn add_keyboard_screen(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let live = layer.live();
        let (_, on) = self.languages_on();
        let wanted = self.language_search.read(cx).text().trim().to_lowercase();
        let matches = |name: &str, english: &str| {
            wanted.is_empty()
                || name.to_lowercase().contains(&wanted)
                || english.to_lowercase().contains(&wanted)
        };
        let mut parts = vec![
            island(&self.look)
                .p(dp(6.))
                .child(div().flex().child(self.field(
                    icon(Icon::Search, dp(22.), solid(self.look.palette.secondary)),
                    &self.language_search,
                ))),
        ];

        // Each as (id, name, English name, the line under it).
        type Row = (String, String, String, Option<String>);
        let mut suggested: Vec<Row> = Vec::new();
        for language in &self.languages.installed {
            if on.contains(&language.id) || !matches(&language.name, &language.english) {
                continue;
            }
            let detail = (language.english != language.name).then(|| language.english.clone());
            suggested.push((
                language.id.clone(),
                language.name.clone(),
                language.english.clone(),
                detail,
            ));
        }
        let mut all = suggested.clone();
        if let Some(Ok(offered)) = &self.languages.offered {
            for language in offered {
                if on.contains(&language.id)
                    || all.iter().any(|(id, ..)| *id == language.id)
                    || !matches(&language.name, &language.english)
                {
                    continue;
                }
                let mut detail = format!("{} download", megabytes(language.size));
                if language.english != language.name {
                    detail = format!("{} · {detail}", language.english);
                }
                all.push((
                    language.id.clone(),
                    language.name.clone(),
                    language.english.clone(),
                    Some(detail),
                ));
            }
        }
        all.sort_by(|a, b| a.2.cmp(&b.2));

        let list = |rows: Vec<Row>, cx: &mut Context<Self>| {
            self.rows_island(rows.into_iter(), |(id, name, _, detail), ends| {
                let row = self.row(
                    SharedString::from(format!("language.add.{id}")),
                    None,
                    name,
                    detail.map(SharedString::from),
                    ends,
                );
                self.live(row, live, cx, move |this, window, cx| {
                    let screen = Screen::AddLanguage {
                        id: SharedString::from(id.clone()),
                    };
                    this.open(screen, window, cx);
                })
            })
        };
        if !suggested.is_empty() {
            parts.push(self.chip_row("Suggested languages"));
            parts.push(list(suggested, cx));
        }
        if !all.is_empty() {
            parts.push(self.chip_row("All languages"));
            parts.push(list(all, cx));
        }
        let said = match (&self.languages.offered, self.languages.asking) {
            (_, true) => Some("Looking for more languages…".to_owned()),
            (Some(Err(why)), _) => Some(format!("No more languages: {why}")),
            _ if parts.len() == 1 && wanted.is_empty() => {
                Some("Every language there is is added".to_owned())
            }
            _ if parts.len() == 1 => Some("No language by that name".to_owned()),
            _ => None,
        };
        if let Some(said) = said {
            let failed = matches!(self.languages.offered, Some(Err(_))) && !self.languages.asking;
            let mut status = island(&self.look)
                .p(dp(12.))
                .flex()
                .flex_col()
                .gap(dp(10.))
                .child(div().px(dp(6.)).child(self.text_column(said, None)));
            if failed {
                status = status.child(self.buttons([self.button(
                    "language.retry",
                    "Look again",
                    Fill::Control,
                    live,
                    cx,
                    |this, _, cx| this.ask_offered(cx),
                )]));
            }
            parts.push(status);
        }
        parts
    }

    /// A language before it is added: its layout; the bar under it adds it.
    pub(super) fn add_language_screen(&self, id: &str) -> Vec<Div> {
        self.known(id)
            .map(|known| vec![self.layout_island(&known)])
            .unwrap_or_default()
    }

    /// Gboard's bar under a language being added: how many are picked,
    /// Cancel and Done.
    pub(super) fn add_language_bar(&self, id: &str, cx: &mut Context<Self>) -> Div {
        let busy = self.languages.busy.is_some();
        let id = id.to_owned();
        island(&self.look)
            .p(dp(10.))
            .flex()
            .items_center()
            .gap(dp(10.))
            .child(
                div()
                    .flex_1()
                    .pl(dp(8.))
                    .text_color(solid(self.look.palette.secondary))
                    .child(say("1 selected")),
            )
            .child(div().w(gpui::relative(0.62)).child(self.buttons([
                self.button(
                    "language.cancel",
                    "Cancel",
                    Fill::Control,
                    true,
                    cx,
                    |this, window, cx| this.open_at(Screen::AddKeyboard, true, window, cx),
                ),
                self.button(
                    "language.done",
                    if busy { "Downloading…" } else { "Done" },
                    Fill::Accent,
                    !busy,
                    cx,
                    move |this, window, cx| this.add_language(&id, window, cx),
                ),
            ])))
    }

    /// Done: a language on the phone is added at once; another downloads
    /// first, once the user agrees to its size and licence.
    fn add_language(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(known) = self.known(id) else {
            return;
        };
        if known.installed.is_some() {
            let (layout, mut on) = self.languages_on();
            if !on.iter().any(|known| known == id) {
                on.push(id.to_owned());
            }
            self.keep_languages(layout, on, cx);
            self.open_at(languages_screen(), true, window, cx);
        } else if let Some(offered) = known.offered {
            self.confirm_download(offered, cx);
        }
    }

    fn show_credits(&mut self, id: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let credits = cx
                .background_spawn(async move { keyboard::credits(&id) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.show(
                    Dialog::Confirm {
                        title: "Credits".into(),
                        consequence: credits
                            .unwrap_or_else(|| "No credits found".to_owned())
                            .into(),
                        action: "OK",
                        confirm: Rc::new(|_, _, _| {}),
                    },
                    cx,
                );
            });
        })
        .detach();
    }

    /// A download is the user's choice: it says what and how big first.
    fn confirm_download(&mut self, language: Offered, cx: &mut Context<Self>) {
        self.show(
            Dialog::Confirm {
                title: format!("Download {}?", language.name).into(),
                consequence: format!(
                    "{} from the project's language list ({}, {}). It adds the {} layout, word list and next words.",
                    megabytes(language.size),
                    language.license,
                    language.version,
                    language.english
                )
                .into(),
                action: "Download",
                confirm: Rc::new(move |this, window, cx| {
                    this.download(language.clone(), cx);
                    this.open_at(languages_screen(), true, window, cx);
                }),
            },
            cx,
        );
    }

    /// Downloads and checks `language`, then adds it last.
    fn download(&mut self, language: Offered, cx: &mut Context<Self>) {
        self.languages.busy = Some(language.id.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let id = language.id.clone();
            let done = cx
                .background_spawn(async move { keyboard::install(&language) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.languages.busy = None;
                view.languages.installed = keyboard::installed();
                match done {
                    Ok(()) => {
                        let (layout, mut on) = view.languages_on();
                        if !on.contains(&id) {
                            on.push(id);
                        }
                        view.keep_languages(layout, on, cx);
                    }
                    Err(why) => view.note(why, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ask_offered(&mut self, cx: &mut Context<Self>) {
        self.languages.asking = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let offered = cx.background_spawn(async { keyboard::offered() }).await;
            let _ = this.update(cx, |view, cx| {
                view.languages.asking = false;
                view.languages.offered = Some(offered);
                cx.notify();
            });
        })
        .detach();
    }
}
