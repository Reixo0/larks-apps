//! What the window looks like: the bars, the home page, lists and grids.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Instant, SystemTime};

use gpui::{
    AnyElement, Context, Div, FontWeight, ObjectFit, Render, SharedString, Stateful, Transformation, Window,
    canvas, div, img, prelude::*, px, radians, relative, uniform_list,
};
use jiff::{Timestamp, Zoned, tz::TimeZone};
use larks_look::words::{fill, tr};
use larks_look::{Appearance, mobile};
use larks_look_gpui::{Icon, color, dp, icon, on_long_press, say, solid, sp, weight};

use super::{At, Dock, Files, Menu, Snack, dialogs::Dialog};
use crate::entries::{self, Entry, Kind, Sort};
use crate::jobs::{Work, count};
use crate::moves;
use crate::places;
use crate::prefs::Prefs;

pub const COLUMNS: usize = 3;
const BAR: f32 = 64.0;
const ROW: f32 = 68.0;
const TILE: f32 = 44.0;
/// How far a page's cards are from its edge.
const EDGE: f32 = 16.0;
/// The row at the bottom, over the gesture strip, and what floats above it.
pub const DOCK: f32 = 56.0;
const SNACK: f32 = 64.0;
/// A tile's corners, in tiles.
pub const ROUND: f32 = 0.27;
/// A line of a menu, and the space over and under them all.
const ITEM: f32 = 48.0;
const MENU_PAD: f32 = 8.0;

/// A line of a menu: its name, whether it can be used, whether it is the
/// choice made, and what it does.
pub(super) type Item = (SharedString, bool, bool, Rc<dyn Fn(&mut Files, &mut Window, &mut Context<Files>)>);

/// The icon and colours of a kind: the tile in the dark and in the light
/// appearance, and what is on it (Android's homepage colours).
pub fn looks(kind: Kind) -> (Icon, u32, u32, u32) {
    match kind {
        Kind::Folder => (Icon::Folder, 0xA1C9FF, 0xD0E4FF, 0x04409F),
        Kind::Image => (Icon::Photos, 0x60D5F3, 0xACEDFF, 0x004E5D),
        Kind::Video => (Icon::Play, 0xFFB3AE, 0xFFDADC, 0x8A1A16),
        Kind::Audio => (Icon::Music, 0xFFB683, 0xFFDCC3, 0x753403),
        Kind::Document => (Icon::FileText, 0xFCBD00, 0xFFE07C, 0x6D3A01),
        Kind::Text => (Icon::FileText, 0xC7C7C7, 0xE3E3E3, 0x474747),
        Kind::Archive => (Icon::Zip, 0xD9BAFD, 0xEEDCFE, 0x5629A4),
        Kind::App => (Icon::Android, 0x80DA88, 0xBEEFBB, 0x00522C),
        Kind::Other => (Icon::FileText, 0xC7C7C7, 0xE3E3E3, 0x474747),
    }
}

/// `at` as a short date: the time today, the day this year.
pub fn date(at: SystemTime, long: bool) -> String {
    let Ok(at) = Timestamp::try_from(at) else {
        return String::new();
    };
    let at = at.to_zoned(TimeZone::system());
    let now = Zoned::now();
    let format = if long {
        "%-d %B %Y, %H:%M"
    } else if at.date() == now.date() {
        "%H:%M"
    } else if at.year() == now.year() {
        "%-d %b"
    } else {
        "%-d %b %Y"
    };
    at.strftime(format).to_string()
}

/// The folders from `path` up to the home folder, or to the system's root
/// outside of it.
pub fn steps(path: &Path, home: &Path) -> Vec<PathBuf> {
    let all = path.ancestors().map(Path::to_owned);
    if path.starts_with(home) {
        all.take_while(|step| step.starts_with(home)).collect()
    } else {
        all.collect()
    }
}

fn about(entry: &Entry) -> String {
    let size = if entry.is_folder() {
        count(entry.size as usize, "1 item", "{count} items")
    } else {
        entries::size(entry.size)
    };
    format!("{} · {size}", date(entry.modified, false))
}

impl Files {
    pub(super) fn ink(&self) -> gpui::Hsla {
        solid(self.look.palette.foreground)
    }

    pub(super) fn faint(&self) -> gpui::Hsla {
        solid(self.look.palette.secondary)
    }

    pub(super) fn tile(&self, glyph: Icon, dark: u32, light: u32, ink: u32, size: f32) -> Div {
        let fill = if self.look.appearance == Appearance::Dark { dark } else { light };
        div()
            .flex_none()
            .size(dp(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded(dp(size * ROUND))
            .bg(solid(fill))
            .child(icon(glyph, dp(size * 0.58), solid(ink)))
    }

    /// The picture of `entry`, or its kind's tile, `size` dp square.
    fn face(&mut self, entry: &Entry, size: f32, now: Instant) -> Div {
        let (glyph, dark, light, ink) = looks(entry.kind);
        let Some((image, there)) = self.thumbnail(entry, now) else {
            return self.tile(glyph, dark, light, ink, size);
        };
        // Where it is, for the picture to grow out of.
        let faces = self.moves.faces.clone();
        let path = entry.path.clone();
        let place = canvas(
            move |bounds, _, _| {
                faces.borrow_mut().insert(path, bounds);
            },
            |_, _, _, _| (),
        );
        div()
            .relative()
            .flex_none()
            .size(dp(size))
            .rounded(dp(size * ROUND))
            .overflow_hidden()
            .when(there < 1.0, |face| {
                face.child(self.tile(glyph, dark, light, ink, size).absolute().top_0().left_0())
            })
            .child(
                img(image)
                    .size_full()
                    .opacity(there)
                    .rounded(dp(size * ROUND))
                    .object_fit(ObjectFit::Cover),
            )
            .when(entry.kind == Kind::Image, |face| face.child(place.absolute().inset_0().size_full()))
            .when(entry.kind == Kind::Video, |face| {
                face.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .size(dp(size * 0.45))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(gpui::black().opacity(0.5))
                                .child(icon(Icon::Play, dp(size * 0.32), gpui::white())),
                        ),
                )
            })
    }

    /// A tap opens or, once something is selected, selects; so does a hold.
    fn touchable(&self, element: Stateful<Div>, entry: &Entry, cx: &mut Context<Self>) -> Stateful<Div> {
        let pressed = self.ink().opacity(0.08);
        let (tapped, held) = (entry.clone(), entry.clone());
        let this = cx.entity().downgrade();
        on_long_press(
            element
                .cursor_pointer()
                .active(move |style| style.bg(pressed))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.tap(tapped.clone(), window, cx)
                })),
            move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    if !this.selectable(&held) {
                        return;
                    }
                    // Selecting is not typing: the keyboard goes.
                    window.focus(&this.focus_handle, cx);
                    this.toggle(&held.path, cx)
                });
            },
        )
    }

    /// The tick on a selected entry, `there` of the way in.
    fn mark(&self, there: f32) -> Div {
        let size = 20. * there;
        div()
            .absolute()
            .right(dp(7. - size / 2.))
            .bottom(dp(7. - size / 2.))
            .size(dp(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(solid(self.look.accent))
            .child(icon(Icon::Check, dp(14. * there), solid(self.look.on_accent)))
    }

    /// How selected an entry looks.
    fn marked(&self, entry: &Entry, now: Instant) -> f32 {
        self.moves.marks.get(&entry.path).map_or(0.0, |mark| mark.value(now))
    }

    fn row(&mut self, id: impl Into<gpui::ElementId>, entry: &Entry, folder: bool, now: Instant, cx: &mut Context<Self>) -> Stateful<Div> {
        let mark = self.marked(entry, now);
        let cut = self.clip.as_ref().is_some_and(|clip| clip.cut && clip.paths.contains(&entry.path));
        let mut about = about(entry);
        if folder && let Some(folder) = entry.path.parent() {
            about = format!("{} · {about}", self.name_of(folder));
        }
        let face = self.face(entry, TILE, now);
        let row = div()
            .id(id)
            .w_full()
            .h(dp(ROW))
            .px(dp(EDGE))
            .flex()
            .items_center()
            .gap(dp(16.))
            .when(mark > 0., |row| row.bg(color(self.look.accent, 0.18 * mark)))
            .when(entry.hidden || cut, |row| row.opacity(0.6))
            .child(div().relative().flex_none().child(face).when(mark > 0., |face| face.child(self.mark(mark))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(sp(16.))
                            .line_height(relative(1.3))
                            .child(SharedString::from(entry.name.clone())),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(sp(13.))
                            .line_height(relative(1.3))
                            .text_color(self.faint())
                            .child(about),
                    ),
            );
        self.touchable(row, entry, cx)
    }

    fn cell(&mut self, index: usize, entry: &Entry, width: f32, now: Instant, cx: &mut Context<Self>) -> Stateful<Div> {
        let mark = self.marked(entry, now);
        let face = self.face(entry, width - 16., now);
        let cell = div()
            .id(("cell", index))
            .flex_none()
            .w(dp(width))
            .h(dp(width + 28.))
            .p(dp(8.))
            .rounded(dp(16.))
            .flex()
            .flex_col()
            .gap(dp(6.))
            .when(mark > 0., |cell| cell.bg(color(self.look.accent, 0.18 * mark)))
            .when(entry.hidden, |cell| cell.opacity(0.6))
            .child(div().relative().flex_none().child(face).when(mark > 0., |face| face.child(self.mark(mark))))
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_center()
                    .text_size(sp(13.))
                    .child(SharedString::from(entry.name.clone())),
            );
        self.touchable(cell, entry, cx)
    }

    /// Room under the last entry for what lies at the bottom.
    fn foot(&self) -> f32 {
        let snack = if self.snack(Instant::now()).is_some() { SNACK + 8. } else { 0. };
        self.floor() + mobile::dp(16. + snack)
    }

    fn list(&mut self, width: f32, now: Instant, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.shown();
        let searching = self.search.is_some();
        let screen = self.screen();
        if shown.is_empty() {
            let text = match (&self.search, &screen.failed) {
                (Some(search), _) if search.looking.is_some() => "",
                (Some(search), _) if search.input.read(cx).text().trim().is_empty() => "",
                (Some(_), _) => "Nothing found",
                (None, Some(failed)) => return self.empty(failed.clone()).into_any_element(),
                (None, None) if screen.loading => "",
                (None, None) if screen.at == At::Bin => "The bin is empty",
                (None, None) => "Nothing here",
            };
            return self.empty(tr(text).to_owned()).into_any_element();
        }
        let scroll = match &self.search {
            Some(search) => search.scroll.clone(),
            None => screen.scroll.clone(),
        };
        let grid = self.prefs.grid && !searching;
        // Where each comes from says more than the date where they are mixed.
        let from = searching || matches!(screen.at, At::Kind(_) | At::Recent);
        let rows = if grid { shown.len().div_ceil(COLUMNS) } else { shown.len() };
        let across = (width / mobile::dp(1.) - 2. * 8.) / COLUMNS as f32;
        // Only the page that shows has entries on the move.
        let page = (!searching).then_some(screen.id);
        let render = cx.processor(move |this: &mut Self, range: Range<usize>, _, cx| {
            let columns = if grid { COLUMNS } else { 1 };
            let pose = |this: &Self, index: usize| {
                let shuffle = this.moves.shuffle.as_ref().filter(|shuffle| Some(shuffle.screen) == page);
                shuffle.map(|shuffle| shuffle.pose(&shown[index].path, index, columns, now))
            };
            range
                .map(|row| {
                    if grid {
                        let from = row * COLUMNS;
                        let cells: Vec<_> = (from..(from + COLUMNS).min(shown.len()))
                            .map(|index| {
                                let pose = pose(this, index);
                                let cell = this.cell(index, &shown[index], across, now, cx);
                                posed(cell, pose, (across, across + 28.))
                            })
                            .collect();
                        div().px(dp(8.)).flex().children(cells).into_any_element()
                    } else {
                        let pose = pose(this, row);
                        let line = this.row(("row", row), &shown[row], from, now, cx);
                        posed(line, pose, (0., ROW)).into_any_element()
                    }
                })
                .collect::<Vec<_>>()
        });
        uniform_list("entries", rows, render)
            .track_scroll(&scroll)
            .size_full()
            .pb(px(self.foot()))
            .into_any_element()
    }

    fn empty(&self, text: String) -> Div {
        div()
            .size_full()
            .pb(dp(160.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(sp(16.))
            .text_color(self.faint())
            .child(say(text))
    }

    fn heading(&self, text: &'static str) -> Div {
        div()
            .px(dp(EDGE))
            .pt(dp(24.))
            .pb(dp(8.))
            .text_size(sp(14.))
            .font_weight(weight(FontWeight::MEDIUM))
            .text_color(solid(self.look.accent_text))
            .child(say(text))
    }

    /// A card of the home page.
    fn card(&self, id: impl Into<gpui::ElementId>, cx: &mut Context<Self>, at: At) -> Stateful<Div> {
        let pressed = self.ink().opacity(0.08);
        div()
            .id(id)
            .bg(solid(self.look.palette.raised))
            .rounded(dp(20.))
            .cursor_pointer()
            .active(move |style| style.bg(pressed))
            .on_click(cx.listener(move |this, _, _, cx| this.go(at.clone(), cx)))
    }

    fn home(&mut self, now: Instant, cx: &mut Context<Self>) -> AnyElement {
        let faint = self.faint();
        let (used, total) = self.space.unwrap_or((0, 0));
        let part = if total > 0 { used as f32 / total as f32 } else { 0.0 };
        let storage = self
            .card("storage", cx, At::Folder(places::home()))
            .mx(dp(EDGE))
            .p(dp(16.))
            .flex()
            .items_center()
            .gap(dp(16.))
            .child(self.tile(Icon::Smartphone, 0x67D4FF, 0xBDE9FF, 0x004D68, TILE))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(sp(17.)).child(say("Internal storage")))
                    .child(div().text_size(sp(13.)).text_color(faint).child(fill(
                        "{free} free of {total}",
                        &[
                            ("free", &entries::size(total.saturating_sub(used))),
                            ("total", &entries::size(total)),
                        ],
                    )))
                    .child(
                        div()
                            .mt(dp(10.))
                            .h(dp(6.))
                            .rounded_full()
                            .bg(solid(self.look.palette.track))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(part.clamp(0.02, 1.0)))
                                    .rounded_full()
                                    .bg(solid(self.look.accent)),
                            ),
                    ),
            );
        let kinds = [Kind::Image, Kind::Video, Kind::Audio, Kind::Document, Kind::Archive, Kind::App];
        let kinds = kinds.map(|kind| {
            let (glyph, dark, light, ink) = looks(kind);
            self.card(super::kind_name(kind), cx, At::Kind(kind))
                .flex_1()
                .min_w_0()
                .py(dp(14.))
                .flex()
                .flex_col()
                .items_center()
                .gap(dp(8.))
                .child(self.tile(glyph, dark, light, ink, TILE))
                .child(div().text_size(sp(13.)).child(say(super::kind_name(kind))))
        });
        let mut kinds = kinds.into_iter();
        let grid = div().px(dp(EDGE)).flex().flex_col().gap(dp(8.)).children((0..2).map(|_| {
            div().flex().gap(dp(8.)).children(kinds.by_ref().take(3).collect::<Vec<_>>())
        }));
        let places = self.places.clone();
        let mut lines: Vec<AnyElement> = Vec::new();
        for (index, place) in places.iter().enumerate() {
            let (_, dark, light, ink) = looks(Kind::Folder);
            let last = self.picker.is_some() && index + 1 == places.len();
            let line = self.line_card(("place", index), index == 0, last, cx, At::Folder(place.path.clone()));
            lines.push(
                line.child(self.tile(Icon::Folder, dark, light, ink, 36.))
                    .child(div().flex_1().min_w_0().text_size(sp(16.)).child(say(place.name)))
                    .when(place.shared, |line| {
                        line.child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(dp(4.))
                                .text_size(sp(12.))
                                .text_color(faint)
                                .child(icon(Icon::Android, dp(16.), faint))
                                .child(say("Shared")),
                        )
                    })
                    .into_any_element(),
            );
        }
        // What is in the bin is put back before it is used.
        if self.picker.is_none() {
            lines.push(
            self.line_card(("place", places.len()), places.is_empty(), true, cx, At::Bin)
                .child(self.tile(Icon::Delete, 0xC7C7C7, 0xE3E3E3, 0x474747, 36.))
                .child(div().flex_1().text_size(sp(16.)).child(say("Bin")))
                .into_any_element(),
            );
        }
        // Only a folder is wanted, or a place to save.
        let folders = self.picking(|ask| ask.folders() || ask.saves());
        let recent = self.screen().shown.clone();
        let rows: Vec<_> = recent
            .iter()
            .enumerate()
            .map(|(index, entry)| self.row(("recent", index), entry, true, now, cx))
            .collect();
        div()
            .id("home")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.home_scroll)
            .pt(dp(8.))
            .pb(px(self.foot()))
            .child(storage)
            .when(!folders, |home| home.child(self.heading("Categories")).child(grid))
            .child(self.heading("Folders"))
            .child(div().px(dp(EDGE)).flex().flex_col().gap(dp(2.)).children(lines))
            .when(!rows.is_empty() && !folders, |home| {
                home.child(
                    div()
                        .flex()
                        .items_end()
                        .justify_between()
                        .child(self.heading("Recent"))
                        .child(
                            div()
                                .id("all-recent")
                                .px(dp(EDGE))
                                .py(dp(8.))
                                .text_size(sp(14.))
                                .text_color(solid(self.look.accent_text))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| this.go(At::Recent, cx)))
                                .child(say("See all")),
                        ),
                )
                .children(rows)
            })
            .into_any_element()
    }

    /// A line of a run of cards.
    fn line_card(&self, id: impl Into<gpui::ElementId>, first: bool, last: bool, cx: &mut Context<Self>, at: At) -> Stateful<Div> {
        let (outer, inner) = (dp(20.), dp(4.));
        self.card(id, cx, at)
            .h(dp(60.))
            .px(dp(16.))
            .flex()
            .items_center()
            .gap(dp(16.))
            .rounded_t(if first { outer } else { inner })
            .rounded_b(if last { outer } else { inner })
    }

    fn top(&mut self, cx: &mut Context<Self>) -> Div {
        let ink = self.ink();
        let bar = div().flex_none().h(dp(BAR)).px(dp(4.)).flex().items_center();
        if !self.selected.is_empty() {
            let bytes: u64 = self.chosen().iter().filter(|e| !e.is_folder()).map(|e| e.size).sum();
            return bar
                .bg(solid(self.look.palette.control))
                .child(self.button("unselect", Icon::Close, ink, cx, |this, _, cx| {
                    this.selected.clear();
                    this.menu = None;
                    cx.notify();
                }))
                .child(self.titles(
                    fill("{count} selected", &[("count", &self.selected.len().to_string())]),
                    if bytes > 0 { entries::size(bytes) } else { String::new() },
                ))
                .child(self.button("select-all", Icon::Checklist, ink, cx, |this, _, cx| this.select_all(cx)));
        }
        if let Some(search) = &self.search {
            let input = search.input.clone();
            return bar
                .child(self.button("search-back", Icon::Back, ink, cx, |this, window, cx| {
                    this.back(&super::Back, window, cx)
                }))
                .child(div().flex_1().min_w_0().child(input.clone()))
                .child(self.button("search-clear", Icon::Close, ink, cx, move |_, window, cx| {
                    input.update(cx, |input, cx| input.clear(cx));
                    window.focus(&gpui::Focusable::focus_handle(&input, cx), cx);
                }));
        }
        let subtitle = if self.screen().at == At::Home { String::new() } else { self.subtitle() };
        bar.child(self.button("drawer", Icon::Menu, ink, cx, |this, _, cx| {
            this.menu = None;
            this.drawer = true;
            cx.notify();
        }))
        .child(self.titles(if self.picker.is_some() { self.picker_title() } else { self.title() }, subtitle))
        .child(self.button("more", Icon::More, ink, cx, |this, _, cx| this.open_menu(Menu::More, cx)))
        .when(self.picker.is_some(), |bar| {
            bar.child(self.button("leave", Icon::Close, ink, cx, |this, window, cx| this.leave(window, cx)))
        })
    }

    pub(super) fn open_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.menu = (self.menu != Some(menu)).then_some(menu);
        cx.notify();
    }

    fn titles(&self, title: String, subtitle: String) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .px(dp(4.))
            .child(div().truncate().text_size(sp(20.)).line_height(relative(1.25)).child(title))
            .when(!subtitle.is_empty(), |titles| {
                titles.child(
                    div()
                        .truncate()
                        .text_size(sp(12.))
                        .line_height(relative(1.25))
                        .text_color(self.faint())
                        .child(subtitle),
                )
            })
    }

    /// The folders over this one, to go up in one tap.
    fn trail(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let path = self.folder().filter(|_| self.search.is_none())?;
        let steps = steps(path, &places::home());
        let last = steps.len() - 1;
        let pressed = self.ink().opacity(0.1);
        Some(
            div()
                .id("trail")
                .flex_none()
                .h(dp(40.))
                .w_full()
                .overflow_x_scroll()
                .track_scroll(&self.screen().crumbs)
                .flex()
                .items_center()
                .px(dp(12.))
                .children(steps.into_iter().rev().enumerate().map(|(index, step)| {
                    let here = index == last;
                    let name = self.name_of(&step);
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .when(index > 0, |crumb| crumb.child(icon(Icon::Chevron, dp(18.), self.faint())))
                        .child(
                            div()
                                .id(("crumb", index))
                                .px(dp(6.))
                                .h(dp(36.))
                                .flex()
                                .items_center()
                                .rounded(dp(10.))
                                .whitespace_nowrap()
                                .text_size(sp(14.))
                                .text_color(if here { solid(self.look.accent_text) } else { self.faint() })
                                .child(name)
                                .when(!here, |crumb| {
                                    crumb.cursor_pointer().active(move |style| style.bg(pressed)).on_click(
                                        cx.listener(move |this, _, _, cx| this.up_to(&step, cx)),
                                    )
                                }),
                        )
                })),
        )
    }

    /// Goes to a folder over this one: back to its screen if there is one.
    fn up_to(&mut self, path: &Path, cx: &mut Context<Self>) {
        let at = At::Folder(path.to_owned());
        self.settle();
        match self.screens.iter().rposition(|screen| screen.at == at) {
            Some(index) if index + 1 < self.screens.len() => {
                let left = self.screens.pop();
                self.screens.truncate(index + 1);
                self.slide(true, left, None);
                self.load(cx);
                cx.notify();
            }
            Some(_) => {}
            None => self.jump(at, cx),
        }
    }

    /// An action with its name under it.
    fn action(
        &self,
        id: &'static str,
        glyph: Icon,
        label: &'static str,
        ready: bool,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let pressed = self.ink().opacity(0.12);
        let action = div()
            .id(id)
            .flex_1()
            .min_w_0()
            .h(dp(60.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(dp(3.))
            .rounded(dp(16.))
            .child(icon(glyph, dp(22.), self.ink()))
            .child(div().text_size(sp(11.)).child(say(label)));
        if !ready {
            return action.opacity(0.38);
        }
        action.cursor_pointer().active(move |style| style.bg(pressed)).on_click(cx.listener(
            move |this, _, window, cx| {
                cx.stop_propagation();
                act(this, window, cx)
            },
        ))
    }

    /// The row at the bottom: what can be done here, or with the selection.
    fn dock(&self, now: Instant, cx: &mut Context<Self>) -> Option<Div> {
        let (dock, there) = self.moves.docked.get(now)?;
        let height = mobile::GESTURE_INSET + mobile::dp(DOCK);
        let row = div().h(dp(DOCK)).px(dp(8.)).flex().items_center().opacity(self.moves.dock.value(now));
        let row = match dock {
            Dock::Tools => self.tools(row, now, cx),
            Dock::Binned => row
                .child(self.action("restore", Icon::Restore, "Restore", true, cx, |this, _, cx| {
                    let binned = this.chosen_binned();
                    this.work(Work::Restore(binned), cx);
                }))
                .child(self.action("erase", Icon::Delete, "Delete", true, cx, |this, window, cx| {
                    let chosen = this.chosen();
                    this.ask_delete(chosen, window, cx)
                })),
            Dock::Selection => {
                let one = self.selected.len() == 1;
                row.child(self.action("copy", Icon::Copy, "Copy", true, cx, |this, _, cx| this.hold(false, cx)))
                    .child(self.action("cut", Icon::Cut, "Move", true, cx, |this, _, cx| this.hold(true, cx)))
                    .child(self.action("delete", Icon::Delete, "Delete", true, cx, |this, window, cx| {
                        let chosen = this.chosen();
                        this.ask_delete(chosen, window, cx)
                    }))
                    .child(self.action("rename", Icon::Edit, "Rename", one, cx, |this, window, cx| {
                        let Some(entry) = this.chosen().into_iter().next() else {
                            return;
                        };
                        if this.may_go(std::slice::from_ref(&entry.path), cx) {
                            let name = entry.name.clone();
                            this.ask(Dialog::Rename(entry, None), &name, window, cx);
                        }
                    }))
                    .child(self.action("others", Icon::More, "More", true, cx, |this, _, cx| {
                        this.open_menu(Menu::Selection, cx)
                    }))
            }
        };
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(height * (there - 1.)))
                .h(px(height))
                .occlude()
                .bg(solid(self.look.palette.control))
                .child(row),
        )
    }

    /// MiXplorer's row: search, view, new, refresh, sort and select all.
    fn tools(&self, row: Div, now: Instant, cx: &mut Context<Self>) -> Div {
        type Act = fn(&mut Files, &mut Window, &mut Context<Files>);
        let screen = self.screen();
        let folder = self.folder().is_some() && screen.failed.is_none();
        let (home, bin) = (screen.at == At::Home, screen.at == At::Bin);
        let some = !home && !screen.shown.is_empty() && self.picking_several();
        let view = if self.prefs.grid { Icon::ViewList } else { Icon::ViewGrid };
        let tools: [(&'static str, Icon, bool, Act); 6] = [
            ("search", Icon::Search, !bin, |this, window, cx| this.start_search(window, cx)),
            ("view", view, !home, |this, _, cx| {
                this.set_prefs(Prefs { grid: !this.prefs.grid, ..this.prefs }, cx)
            }),
            ("new", Icon::Add, folder, |this, window, cx| {
                if this.picker.is_some() {
                    this.ask(Dialog::New { folder: true, fault: None }, "", window, cx)
                } else {
                    this.open_menu(Menu::New, cx)
                }
            }),
            ("refresh", Icon::Refresh, true, |this, _, cx| {
                this.moves.spin = Some(this.look.tween(2 * moves::SLIDE));
                this.refresh(cx);
                cx.notify();
            }),
            ("sort", Icon::Sort, folder, |this, _, cx| this.open_menu(Menu::Sort, cx)),
            ("select-all", Icon::SelectAll, some, |this, _, cx| this.select_all(cx)),
        ];
        let pressed = self.ink().opacity(0.12);
        row.children(tools.into_iter().map(|(id, glyph, ready, act)| {
            let turn = self.moves.spin.filter(|_| id == "refresh").map_or(0., |spin| {
                larks_look::decelerate(spin.progress(now)) * std::f32::consts::TAU
            });
            let glyph = icon(glyph, dp(24.), self.ink());
            let glyph = if turn > 0. { glyph.with_transformation(Transformation::rotate(radians(turn))) } else { glyph };
            let button = div()
                .id(id)
                .size(dp(mobile::TOUCH))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .child(glyph);
            let button = if ready {
                button.cursor_pointer().active(move |style| style.bg(pressed)).on_click(cx.listener(
                    move |this, _, window, cx| {
                        cx.stop_propagation();
                        act(this, window, cx)
                    },
                ))
            } else {
                button.opacity(0.38)
            };
            div().flex_1().flex().justify_center().child(button)
        }))
    }

    /// What floats over the row: the running job, what went to the bin, or
    /// what is to be put somewhere.
    fn snack_layer(&mut self, now: Instant, cx: &mut Context<Self>) -> Option<Div> {
        let (snack, there) = self.moves.snack.get(now)?;
        let live = self.snack(now) == Some(snack);
        let bar = div()
            .mx(dp(12.))
            .px(dp(8.))
            .h(dp(SNACK))
            .flex()
            .items_center()
            .rounded(dp(20.))
            .bg(solid(self.look.key))
            .shadow_md();
        let text = |text: String| div().flex_1().min_w_0().pl(dp(12.)).truncate().text_size(sp(15.)).child(text);
        let bar = if !live {
            // What it was about is gone already.
            bar.child(text(self.moves.said.clone()))
        } else if let (Snack::Job, Some(job)) = (snack, &self.job) {
            let part = job.progress.part();
            let words = if job.counted {
                format!("{} {:.0}%", tr(job.label), part * 100.)
            } else {
                format!("{}…", tr(job.label))
            };
            let stop = self.button("stop", Icon::Close, self.ink(), cx, |this, _, cx| this.stop_job(cx));
            let line = div()
                .flex_1()
                .min_w_0()
                .pl(dp(12.))
                .child(div().text_size(sp(15.)).child(words.clone()))
                .when(job.counted, |line| {
                    line.child(
                        div()
                            .mt(dp(8.))
                            .h(dp(4.))
                            .rounded_full()
                            .bg(solid(self.look.palette.track))
                            .child(div().h_full().w(relative(part)).rounded_full().bg(solid(self.look.accent))),
                    )
                });
            self.moves.said = words;
            bar.child(line).child(stop)
        } else if let (Snack::Undo, Some((binned, _))) = (snack, &self.undo) {
            let words = count(binned.len(), "1 item moved to the bin", "{count} items moved to the bin");
            self.moves.said = words.clone();
            bar.child(text(words)).child(self.pill("undo", "Undo", true, cx, |this, _, cx| this.take_back(cx)))
        } else if let (Snack::Clip, Some(clip)) = (snack, &self.clip) {
            let words = if clip.cut {
                count(clip.paths.len(), "1 item to move", "{count} items to move")
            } else {
                count(clip.paths.len(), "1 item to copy", "{count} items to copy")
            };
            self.moves.said = words.clone();
            let ready = self.folder().is_some() && self.search.is_none();
            let label = if ready { "Paste here" } else { "Open a folder" };
            bar.child(text(words))
                .child(self.button("drop-clip", Icon::Close, self.ink(), cx, |this, _, cx| {
                    this.clip = None;
                    cx.notify();
                }))
                .child(self.pill("paste", label, ready, cx, |this, _, cx| this.paste(cx)))
        } else {
            return None;
        };
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(self.floor() + mobile::dp(8. - 24. * (1. - there))))
                .opacity(there)
                .child(bar),
        )
    }

    pub(super) fn pill(
        &self,
        id: &'static str,
        label: impl Into<SharedString>,
        ready: bool,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let pill = div()
            .id(id)
            .flex_none()
            .h(dp(44.))
            .px(dp(20.))
            .mr(dp(4.))
            .flex()
            .items_center()
            .rounded_full()
            .bg(solid(self.look.accent))
            .text_color(solid(self.look.on_accent))
            .text_size(sp(14.))
            .font_weight(weight(FontWeight::MEDIUM))
            .child(say(label));
        if !ready {
            return pill.opacity(0.5);
        }
        pill.cursor_pointer().active(|style| style.opacity(0.8)).on_click(cx.listener(
            move |this, _, window, cx| {
                cx.stop_propagation();
                act(this, window, cx)
            },
        ))
    }

    fn items(&self, menu: Menu) -> Vec<Item> {
        fn act(act: fn(&mut Files, &mut Window, &mut Context<Files>)) -> Item {
            (SharedString::default(), true, false, Rc::new(act))
        }
        let item = |name: &'static str, ready: bool, does: Item| (name.into(), ready, false, does.3);
        let chosen = self.chosen();
        match menu {
            Menu::Selection => {
                let Some(first) = chosen.first() else {
                    return Vec::new();
                };
                let one = chosen.len() == 1;
                let folder = first.path.parent();
                let together = chosen.iter().all(|entry| entry.path.parent() == folder);
                vec![
                    item("Share", one && self.shareable(first), act(|this, _, cx| this.share(cx))),
                    item("Open with", one && !first.is_folder(), act(|this, _, cx| {
                        if let Some(entry) = this.chosen().into_iter().next() {
                            this.settle();
                            this.open_with(entry, cx);
                        }
                    })),
                    item("Compress", together, act(|this, window, cx| {
                        let chosen = this.chosen();
                        let Some(first) = chosen.first() else {
                            return;
                        };
                        let name = if chosen.len() == 1 {
                            let stem = first.path.file_stem().filter(|_| !first.is_folder());
                            stem.map_or(first.name.clone(), |stem| stem.to_string_lossy().into_owned())
                        } else {
                            tr("Archive").to_owned()
                        };
                        this.ask(Dialog::Compress(chosen, None), &name, window, cx);
                    })),
                    item("Details", one, act(|this, window, cx| {
                        if let Some(entry) = this.chosen().into_iter().next() {
                            this.ask_details(entry, window, cx);
                        }
                    })),
                ]
            }
            Menu::New => vec![
                item("Folder", true, act(|this, window, cx| {
                    this.ask(Dialog::New { folder: true, fault: None }, "", window, cx)
                })),
                item("File", true, act(|this, window, cx| {
                    this.ask(Dialog::New { folder: false, fault: None }, "", window, cx)
                })),
            ],
            Menu::Sort => {
                // As people expect each: names from A, the rest from the most.
                let ways = [
                    ("Name, A to Z", Sort::Name, false),
                    ("Name, Z to A", Sort::Name, true),
                    ("Newest first", Sort::Date, true),
                    ("Oldest first", Sort::Date, false),
                    ("Largest first", Sort::Size, true),
                    ("Smallest first", Sort::Size, false),
                    ("Type", Sort::Type, false),
                ];
                ways.into_iter()
                    .map(|(name, sort, reversed)| -> Item {
                        let on = self.prefs.sort == sort && self.prefs.reversed == reversed;
                        let act = move |this: &mut Files, _: &mut Window, cx: &mut Context<Files>| {
                            this.menu = None;
                            this.set_prefs(Prefs { sort, reversed, ..this.prefs }, cx);
                        };
                        (name.into(), true, on, Rc::new(act))
                    })
                    .collect()
            }
            Menu::Filter => self.filters(),
            Menu::More => {
                let mut items = Vec::new();
                if self.screen().at == At::Bin {
                    let some = !self.screen().shown.is_empty();
                    items.push(item("Empty the bin", some, act(|this, window, cx| {
                        let all = this.screen().shown.to_vec();
                        this.ask_delete(all, window, cx);
                    })));
                    return items;
                }
                let label = if self.prefs.hidden { "Hide hidden files" } else { "Show hidden files" };
                items.push(item(label, true, act(|this, _, cx| {
                    this.menu = None;
                    this.set_prefs(Prefs { hidden: !this.prefs.hidden, ..this.prefs }, cx);
                })));
                if self.folder().is_some() {
                    items.push(item("Details", true, act(|this, window, cx| {
                        this.menu = None;
                        if let Some(Ok(entry)) = this.folder().map(|path| Entry::read(path.to_owned())) {
                            this.ask_details(entry, window, cx);
                        }
                        cx.notify();
                    })));
                }
                items
            }
        }
    }

    fn menu_layer(&self, (width, height): (f32, f32), now: Instant, cx: &mut Context<Self>) -> Option<Div> {
        let (menu, there) = self.moves.menu.get(now)?;
        let live = self.menu.is_some();
        let items = self.items(menu);
        if items.is_empty() {
            return None;
        }
        let pressed = self.ink().opacity(0.1);
        // It unrolls from the button that opened it.
        let all = mobile::dp(items.len() as f32 * ITEM + 2. * MENU_PAD);
        // An app may have more kinds of file than fit.
        let whole = all.min(height * 0.6);
        let unrolled = if live { 0.5 + 0.5 * there } else { 1.0 };
        let accent = solid(self.look.accent_text);
        let up = menu != Menu::More;
        let lines = div().id("menu-lines").absolute().left_0().right_0().h(px(whole)).py(dp(MENU_PAD)).children(
            items.into_iter().enumerate().map(|(index, (label, ready, on, act))| {
                let item = div()
                    .id(("menu-line", index))
                    .flex_none()
                    .h(dp(ITEM))
                    .px(dp(20.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(sp(16.))
                    .when(on, |item| item.text_color(accent))
                    .child(div().min_w_0().truncate().child(say(label)))
                    .when(on, |item| item.child(icon(Icon::Check, dp(20.), accent)));
                if !ready {
                    return item.opacity(0.38);
                }
                item.cursor_pointer().active(move |style| style.bg(pressed)).on_click(cx.listener(
                    move |this, _, window, cx| {
                        cx.stop_propagation();
                        act(this, window, cx)
                    },
                ))
            }),
        );
        let lines = lines.when(all > whole, |lines| lines.overflow_y_scroll());
        let card = div()
            .absolute()
            .w(dp(if menu == Menu::Filter { 280. } else { 216. }))
            .h(px(whole * unrolled))
            .rounded(dp(16.))
            .bg(solid(self.look.key))
            .shadow_lg()
            .occlude()
            .overflow_hidden()
            .opacity(there)
            .child(if up { lines.bottom_0() } else { lines.top_0() });
        let above = px(self.floor() + mobile::dp(8.));
        let card = match menu {
            Menu::More => card.right(dp(8.)).top(dp(8.)),
            Menu::Selection | Menu::Sort | Menu::Filter => card.right(dp(8.)).bottom(above),
            Menu::New => card.left(px(width * 0.3)).bottom(above),
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .child(div().id("menu-away").absolute().inset_0().occlude().on_click(cx.listener(
                    |this, _, _, cx| {
                        this.menu = None;
                        cx.notify();
                    },
                )))
                .child(card)
                .when(!live, |layer| layer.child(div().absolute().inset_0().occlude())),
        )
    }

    /// The page on top of the stack, moved right by so many widths and faded.
    fn page(&mut self, (shift, solidity): (f32, f32), live: bool, width: f32, now: Instant, cx: &mut Context<Self>) -> Stateful<Div> {
        let top = self.top(cx);
        let top = if live { top.opacity(self.moves.top.value(now)) } else { top };
        let trail = self.trail(cx);
        let home = self.screen().at == At::Home && self.search.is_none();
        let body = if home { self.home(now, cx) } else { self.list(width, now, cx) };
        let fade = if live { self.moves.grid.value(now) } else { 1.0 };
        div()
            .id(("page", self.screen().id as usize))
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(shift * width))
            .w(px(width))
            .opacity(solidity)
            .bg(solid(self.look.palette.canvas))
            .flex()
            .flex_col()
            .child(top)
            .children(trail)
            .child(div().flex_1().min_h_0().w_full().overflow_hidden().opacity(fade).child(body))
            .when(!live, |page| page.child(div().absolute().inset_0().occlude()))
    }

    /// The page on its way out, drawn as if it were still the one on top.
    fn leaving_page(&mut self, pose: (f32, f32), width: f32, now: Instant, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let mut page = self.moves.page.take()?;
        let shown = match page.left.take() {
            Some(left) => {
                self.screens.push(left);
                None
            }
            None if self.screens.len() > 1 => self.screens.pop(),
            None => {
                self.moves.page = Some(page);
                return None;
            }
        };
        let selected = std::mem::take(&mut self.selected);
        std::mem::swap(&mut self.search, &mut page.search);
        let drawn = self.page(pose, false, width, now, cx);
        std::mem::swap(&mut self.search, &mut page.search);
        self.selected = selected;
        match shown {
            Some(shown) => self.screens.push(shown),
            None => page.left = self.screens.pop(),
        }
        self.moves.page = Some(page);
        Some(drawn)
    }
}

/// `element` on its way to its place in a list, in steps of `size` dp.
fn posed(element: Stateful<Div>, pose: Option<(f32, f32, f32)>, size: (f32, f32)) -> Stateful<Div> {
    match pose {
        None => element,
        // One that is new fades in; the rest keep how solid they are.
        Some((_, _, there)) if there < 1.0 => element.opacity(there),
        Some((across, down, _)) => element.left(dp(across * size.0)).top(dp(down * size.1)),
    }
}

impl Render for Files {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let size = window.viewport_size();
        let (width, height) = (f32::from(size.width), f32::from(size.height));
        self.extent = ((width, height), window.scale_factor());
        self.measure(window.is_fullscreen());
        self.follow(now, cx);
        self.watch_window(window, cx);
        if self.animating(now) {
            window.request_animation_frame();
        }
        // It reads where the pictures were last; the pages say so anew.
        let viewer = self.viewer_layer((width, height), now, cx);
        self.moves.faces.borrow_mut().clear();
        let back = self.moves.page.as_ref().is_some_and(|page| page.back);
        let push = self.moves.page.as_ref().map_or(1.0, |page| larks_look::decelerate(page.clock.progress(now)));
        let (shown, leaving) = moves::pages(push, back);
        let leaving = self.leaving_page(leaving, width, now, cx);
        let shown = self.page(shown, true, width, now, cx);
        // Whatever goes or comes on the right is the one on top.
        let (under, over) = if back { (Some(shown), leaving) } else { (leaving, Some(shown)) };
        let snack = self.snack_layer(now, cx);
        let snack_height = if self.snack(now).is_some() { mobile::dp(SNACK + 8.) } else { 0. };
        // An app's file window rises over the app, which dims meanwhile.
        let risen = self.picker.as_ref().map_or(1.0, |picker| picker.risen.value(now));
        let files = div()
            .absolute()
            .left_0()
            .top(px((1. - risen) * height))
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .font(self.font.clone())
            .text_color(self.ink())
            .bg(solid(self.look.palette.canvas))
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .children(under)
            .children(over)
            .children(snack)
            .children(self.pick_bar(cx))
            .children(self.player_bar(now, cx))
            .children(self.dock(now, cx))
            .children(viewer)
            .children(self.drawer_layer(now, cx))
            .children(self.menu_layer((width, height), now, cx))
            .children(self.dialog_layer(now, cx))
            .children(self.toast.as_ref().and_then(|(toast, _)| {
                // Clear of the row and of what floats over it.
                let floor = if self.viewer.is_some() { self.keyboard } else { self.floor() + snack_height };
                toast.over(&self.look, now, floor)
            }));
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .when(risen < 1.0, |window| window.bg(gpui::black().opacity(0.32 * risen)))
            .child(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trail_starts_at_home_or_the_root() {
        let home = Path::new("/home/a");
        let trail = |path: &str| {
            steps(Path::new(path), home)
                .iter()
                .map(|step| step.display().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(trail("/home/a/b/c"), ["/home/a/b/c", "/home/a/b", "/home/a"]);
        assert_eq!(trail("/home/a"), ["/home/a"]);
        assert_eq!(trail("/home"), ["/home", "/"]);
        assert_eq!(trail("/"), ["/"]);
    }
}
