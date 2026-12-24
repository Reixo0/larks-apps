//! How the Gallery window looks.

use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, FontWeight, Hsla, ObjectFit, Render, SharedString, Stateful, Window, canvas, div, img,
    list, prelude::*, px, uniform_list,
};
use larks_look::mobile;
use larks_look::words::tr;
use larks_look_gpui::{Icon, dp, icon, on_long_press, say, solid, sp, weight};
use larks_viewer::entries::{Entry, Kind};
use larks_viewer::{button, count};

use super::{Back, Dialog, Gallery, Tab, shareable};
use crate::library::{self, Row};

/// The bar at the top, the tabs or the tools at the bottom, and a day's
/// heading, dp.
const TOP: f32 = 64.0;
const BOTTOM: f32 = 64.0;
const HEADING: f32 = 48.0;
/// Between two pictures, and about how wide one is.
const GAP: f32 = 2.0;
const CELL: f32 = 84.0;
/// Around the albums, and about how wide one is.
const SPACE: f32 = 16.0;
const ALBUM: f32 = 200.0;
/// How far the page under an album is pushed aside, in widths.
const PARALLAX: f32 = 0.3;

impl Gallery {
    fn ink(&self) -> Hsla {
        solid(self.look.palette.foreground)
    }

    fn faint(&self) -> Hsla {
        solid(self.look.palette.secondary)
    }

    fn button(
        &self,
        id: &'static str,
        glyph: Icon,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        button(id, glyph, self.ink(), &self.pulse).on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.pulse.go(id, &this.look);
            action(this, window, cx)
        }))
    }

    /// The thumbnail of `entry` over what it is given, or a plain square
    /// until it is there.
    fn face(&mut self, entry: &Entry, place: bool, now: Instant) -> Div {
        let thumb = self.thumbs.get(entry, now);
        let faces = self.faces.clone();
        let path = entry.path.clone();
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(solid(self.look.palette.control))
            .children(thumb.map(|(image, there)| img(image).size_full().opacity(there).object_fit(ObjectFit::Cover)))
            // Where it is, for the picture to grow out of.
            .when(place, |face| {
                face.child(
                    canvas(move |bounds, _, _| faces.borrow_mut().insert(path, bounds), |_, _, _, _| ())
                        .absolute()
                        .inset_0()
                        .size_full(),
                )
            })
    }

    fn cell(&mut self, index: usize, entry: &Entry, side: f32, now: Instant, cx: &mut Context<Self>) -> Stateful<Div> {
        let marked = self.marks.get(&entry.path).map_or(0.0, |mark| mark.value(now));
        let selecting = self.selecting.get(now).map_or(0.0, |(_, there)| there);
        let inset = side * 0.1 * marked;
        let round = mobile::dp(12.) * marked;
        let accent = solid(self.look.accent);
        let face = self.face(entry, true, now).rounded(px(round));
        let ring = mobile::dp(22.);
        let held = entry.path.clone();
        let this = cx.entity().downgrade();
        let cell = div()
            .id(("shot", index))
            .flex_none()
            .size(px(side))
            .relative()
            .cursor_pointer()
            .active(|style| style.opacity(0.8))
            .bg(accent.opacity(0.25 * marked))
            .child(div().absolute().top(px(inset)).left(px(inset)).size(px(side - 2. * inset)).child(face))
            .when(entry.kind == Kind::Video, |cell| {
                cell.child(
                    div()
                        .absolute()
                        .top(dp(6.))
                        .right(dp(6.))
                        .size(dp(20.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(gpui::black().opacity(0.5))
                        .child(icon(Icon::Play, dp(14.), gpui::white())),
                )
            })
            .when(selecting > 0.0, |cell| {
                cell.child(
                    div()
                        .absolute()
                        .top(dp(5.))
                        .left(dp(5.))
                        .size(px(ring))
                        .opacity(selecting)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border(dp(2.))
                        .border_color(if marked > 0.5 { accent } else { gpui::white() })
                        .bg(if marked > 0.5 { accent } else { gpui::black().opacity(0.25) })
                        .when(marked > 0.0, |ring| {
                            ring.child(icon(Icon::Check, dp(14. * marked), solid(self.look.on_accent)))
                        }),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.tap(index, cx)
            }));
        on_long_press(cell, move |_, cx| {
            let _ = this.update(cx, |this, cx| this.toggle(&held, cx));
        })
    }

    /// The row at `index` of the photos, or of the album over them.
    fn row(&mut self, index: usize, album: bool, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let now = Instant::now();
        let page = match &self.album {
            Some(opened) if album => &opened.page,
            None if album => match &self.gone_album {
                Some(gone) => &gone.page,
                None => return div().into_any_element(),
            },
            _ => &self.photos,
        };
        let gap = mobile::dp(GAP);
        let side = (width - gap * (page.columns - 1) as f32) / page.columns as f32;
        match page.rows.get(index).cloned() {
            None => div().h(px(mobile::GESTURE_INSET + mobile::dp(BOTTOM))).into_any_element(),
            Some(Row::Day(day)) => {
                let range = page.day(index);
                let all = page.shots[range.clone()].iter().all(|shot| self.selected.contains(&shot.entry.path));
                let selecting = self.selecting.get(now).map_or(0.0, |(_, there)| there);
                let ink = if all { solid(self.look.accent) } else { self.faint() };
                div()
                    .id(("day", index))
                    .w_full()
                    .h(dp(HEADING))
                    .px(dp(16.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(sp(14.))
                    .font_weight(weight(FontWeight::MEDIUM))
                    .child(library::day(day, library::today()))
                    .when(selecting > 0.0, |heading| {
                        heading
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_all(range.clone(), cx)
                            }))
                            .child(
                                div()
                                    .size(dp(22.))
                                    .opacity(selecting)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .border(dp(2.))
                                    .border_color(ink)
                                    .when(all, |ring| {
                                        ring.bg(ink).child(icon(Icon::Check, dp(14.), solid(self.look.on_accent)))
                                    }),
                            )
                    })
                    .into_any_element()
            }
            Some(Row::Shots(range)) => {
                let shots = page.shots.clone();
                div()
                    .flex()
                    .gap(px(gap))
                    .pb(px(gap))
                    .children(range.map(|index| self.cell(index, &shots[index].entry, side, now, cx)))
                    .into_any_element()
            }
        }
    }

    fn shots(&mut self, album: bool, width: f32, cx: &mut Context<Self>) -> Div {
        let page = if album { self.album.as_ref().or(self.gone_album.as_ref()).map(|album| &album.page) } else { None };
        let page = page.unwrap_or(&self.photos);
        if page.shots.is_empty() {
            let words = if self.read { tr("Photos and videos will show here") } else { "" };
            return self.empty(words);
        }
        div().size_full().child(
            list(page.list.clone(), cx.processor(move |this, index, _, cx| this.row(index, album, width, cx))).size_full(),
        )
    }

    fn empty(&self, words: &'static str) -> Div {
        div()
            .size_full()
            .p(dp(32.))
            .flex()
            .items_center()
            .justify_center()
            .text_center()
            .text_size(sp(16.))
            .text_color(self.faint())
            .child(words)
    }

    fn albums(&mut self, width: f32, cx: &mut Context<Self>) -> Div {
        if self.albums.is_empty() {
            return self.shots(false, width, cx);
        }
        let columns = ((width / mobile::dp(ALBUM)).round() as usize).max(2);
        let space = mobile::dp(SPACE);
        let side = (width - space * (columns + 1) as f32) / columns as f32;
        let rows = self.albums.len().div_ceil(columns);
        let grid = uniform_list(
            "albums",
            rows,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let now = Instant::now();
                range
                    .map(|row| {
                        let albums = this.albums.clone();
                        let some = albums.iter().enumerate().skip(row * columns).take(columns);
                        div().flex().gap(px(space)).px(px(space)).pb(px(space)).children(
                            some.map(|(index, album)| {
                                let face = this.face(&album.cover, false, now).rounded(dp(20.));
                                let opened = album.clone();
                                div()
                                    .id(("album", index))
                                    .w(px(side))
                                    .cursor_pointer()
                                    .active(|style| style.opacity(0.7))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.open_album(&opened, cx)
                                    }))
                                    .child(div().size(px(side)).child(face))
                                    .child(
                                        div()
                                            .mt(dp(8.))
                                            .h(sp(20.))
                                            .truncate()
                                            .text_size(sp(14.))
                                            .font_weight(weight(FontWeight::MEDIUM))
                                            .child(SharedString::from(album.name.clone())),
                                    )
                                    .child(
                                        div()
                                            .h(sp(18.))
                                            .text_size(sp(12.))
                                            .text_color(this.faint())
                                            .child(count(album.count, "1 item", "{count} items")),
                                    )
                            }),
                        )
                    })
                    .collect::<Vec<_>>()
            }),
        );
        div().size_full().child(grid.size_full().track_scroll(&self.albums_scroll))
    }

    /// The bar at the top: the page's name, or how many are selected.
    fn top(&self, album: Option<&str>, live: bool, now: Instant, cx: &mut Context<Self>) -> Div {
        let bar = div().flex_none().h(dp(TOP)).px(dp(4.)).flex().items_center().relative();
        let selecting = if live { self.selecting.get(now).map_or(0.0, |(_, there)| there) } else { 0.0 };
        let title = |words: SharedString| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(sp(22.))
                .font_weight(weight(FontWeight::MEDIUM))
                .child(words)
        };
        if selecting > 0.0 {
            let all = 0..self.page().shots.len();
            let words = count(self.selected.len(), "1 selected", "{count} selected");
            return bar
                .opacity(selecting)
                .child(self.button("unselect", Icon::Close, cx, |this, _, cx| {
                    this.selected.clear();
                    cx.notify();
                }))
                .child(title(words.into()).pl(dp(8.)))
                .child(self.button("select-all", Icon::Checklist, cx, move |this, _, cx| this.toggle_all(all.clone(), cx)));
        }
        match album {
            Some(name) => bar
                .child(self.button("album-back", Icon::Back, cx, |this, window, cx| this.back(&Back, window, cx)))
                .child(title(name.to_owned().into()).pl(dp(4.))),
            None => bar.child(title(say("Gallery")).pl(dp(16.))),
        }
    }

    /// The tabs, which give way to what can be done with the selection.
    fn bottom(&self, now: Instant, cx: &mut Context<Self>) -> Div {
        let selecting = self.selecting.get(now).map_or(0.0, |(_, there)| there);
        let row = div().h(dp(BOTTOM)).flex();
        let row = if selecting > 0.0 {
            let single = self.single().filter(|entry| shareable(&self.places, entry)).cloned();
            row.opacity(selecting)
                .when_some(single, |row, entry| {
                    row.child(self.tool("share", Icon::Share, "Share", cx, move |this, cx| {
                        this.selected.clear();
                        this.share(entry.clone(), cx);
                    }))
                })
                .when_some(self.single().cloned(), |row, entry| {
                    row.child(self.tool("details", Icon::Info, "Details", cx, move |this, cx| {
                        this.details(entry.clone(), cx)
                    }))
                })
                .child(self.tool("delete", Icon::Delete, "Delete", cx, |this, cx| {
                    let paths = this.selected.iter().cloned().collect();
                    this.delete(paths, cx);
                }))
        } else {
            row.child(self.tab(Tab::Photos, Icon::Photos, "Photos", now, cx))
                .child(self.tab(Tab::Albums, Icon::Folder, "Albums", now, cx))
        };
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .occlude()
            .pb(px(mobile::GESTURE_INSET))
            .bg(solid(self.look.palette.control))
            .child(row)
    }

    fn tool(
        &self,
        id: &'static str,
        glyph: Icon,
        label: &'static str,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let ink = self.ink();
        div()
            .id(id)
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(dp(4.))
            .cursor_pointer()
            .active(|style| style.opacity(0.7))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.pulse.go(id, &this.look);
                action(this, cx)
            }))
            .child(div().relative().size(dp(24.)).children(self.pulse.ring(id, 24., ink)).child(icon(glyph, dp(24.), ink)))
            .child(div().text_size(sp(12.)).child(say(label)))
    }

    /// One of the tabs, as Android has them: a pill behind the icon of the
    /// one that shows.
    fn tab(&self, tab: Tab, glyph: Icon, label: &'static str, now: Instant, cx: &mut Context<Self>) -> Stateful<Div> {
        let on = self.tab == tab;
        let there = if on { self.tabs.value(now) } else { 0.0 };
        let ink = if on { self.ink() } else { self.faint() };
        div()
            .id(label)
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(dp(4.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.go(tab, cx)
            }))
            .child(
                div()
                    .relative()
                    .w(dp(56.))
                    .h(dp(30.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(there > 0.0, |pill| {
                        let wide = 56. * (0.5 + 0.5 * there);
                        pill.child(
                            div()
                                .absolute()
                                .left(dp((56. - wide) / 2.))
                                .top_0()
                                .w(dp(wide))
                                .h_full()
                                .rounded_full()
                                .bg(solid(self.look.accent).opacity(0.28 * there)),
                        )
                    })
                    .child(icon(glyph, dp(22.), ink)),
            )
            .child(div().text_size(sp(12.)).text_color(ink).child(say(label)))
    }

    /// That something went to the bin, and the way back.
    fn notice_layer(&mut self, over: bool, now: Instant, cx: &mut Context<Self>) -> Option<Div> {
        let ((), there) = self.notice.get(now)?;
        if let Some((binned, _)) = &self.undo {
            self.said = count(binned.len(), "1 item moved to the bin", "{count} items moved to the bin");
        }
        let floor = if over || self.album.is_none() || !self.selected.is_empty() { BOTTOM } else { 0. };
        Some(
            div()
                .absolute()
                .left(dp(12.))
                .right(dp(12.))
                .bottom(px(mobile::GESTURE_INSET + mobile::dp(floor + 8. - 24. * (1. - there))))
                .h(dp(56.))
                .pl(dp(20.))
                .pr(dp(6.))
                .flex()
                .items_center()
                .occlude()
                .opacity(there)
                .rounded(dp(28.))
                .bg(solid(self.look.palette.control))
                .shadow(larks_look_gpui::shadow(&self.look))
                .child(div().flex_1().min_w_0().truncate().text_size(sp(15.)).child(self.said.clone()))
                .child(
                    div()
                        .id("undo")
                        .flex_none()
                        .h(dp(44.))
                        .px(dp(20.))
                        .flex()
                        .items_center()
                        .rounded_full()
                        .bg(solid(self.look.accent))
                        .text_color(solid(self.look.on_accent))
                        .text_size(sp(14.))
                        .font_weight(weight(FontWeight::MEDIUM))
                        .cursor_pointer()
                        .active(|style| style.opacity(0.8))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.take_back(cx)
                        }))
                        .child(say("Undo")),
                ),
        )
    }

    fn dialog_layer(&self, now: Instant, cx: &mut Context<Self>) -> Option<Div> {
        let live = self.dialog.is_some();
        let dialog = self.dialog.as_ref().or(self.closing.as_ref())?;
        let ((), there) = self.dialogs.get(now)?;
        let (title, body, close) = match dialog {
            Dialog::OpenWith(entry, apps) => {
                let pressed = self.ink().opacity(0.1);
                let lines = apps.iter().enumerate().map(|(index, app)| {
                    let (opens, path) = (app.clone(), entry.path.clone());
                    div()
                        .id(("app", index))
                        .h(dp(48.))
                        .mx(dp(-24.))
                        .px(dp(24.))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .active(move |style| style.bg(pressed))
                        .text_size(sp(16.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.close_dialog(cx);
                            this.launch(opens.clone(), path.clone(), cx);
                        }))
                        .child(div().truncate().child(SharedString::from(app.name.clone())))
                });
                (tr("Open with").to_owned(), div().children(lines), "Cancel")
            }
            Dialog::Details(entry, facts) => {
                let facts = facts.iter().map(|(label, value)| {
                    div()
                        .child(div().text_size(sp(12.)).text_color(self.faint()).child(say(*label)))
                        .child(div().text_size(sp(15.)).child(SharedString::from(value.clone())))
                });
                (entry.name.clone(), div().flex().flex_col().gap(dp(12.)).children(facts), "Close")
            }
        };
        let close = div()
            .id("close")
            .h(dp(40.))
            .px(dp(16.))
            .flex()
            .items_center()
            .rounded_full()
            .text_size(sp(14.))
            .font_weight(weight(FontWeight::MEDIUM))
            .text_color(solid(self.look.accent))
            .cursor_pointer()
            .active(|style| style.opacity(0.7))
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_dialog(cx)
            }))
            .child(say(close));
        let card = div()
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
            .child(div().flex_none().pb(dp(16.)).text_size(sp(22.)).line_height(sp(28.)).line_clamp(3).child(title))
            .child(
                div().id("dialog-body").flex_shrink(1.).min_h_0().overflow_y_scroll().overflow_x_hidden().child(body),
            )
            .child(div().flex_none().flex().justify_end().pt(dp(24.)).child(close));
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .child(
                    div()
                        .id("dialog-shade")
                        .absolute()
                        .inset_0()
                        .bg(gpui::black().opacity(0.5 * there))
                        .on_click(cx.listener(|this, _, _, cx| this.close_dialog(cx))),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .p(dp(26.))
                        // Comes up into its place, and goes back down.
                        .mt(dp(28. * (1. - there)))
                        .opacity(there)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(card),
                )
                .when(!live, |layer| layer.child(div().absolute().inset_0().occlude())),
        )
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let width = f32::from(window.viewport_size().width);
        let columns = ((width / mobile::dp(CELL)) as usize).clamp(3, 12);
        self.photos.fit(columns);
        for album in self.album.iter_mut().chain(&mut self.gone_album) {
            album.page.fit(columns);
        }
        self.follow(now, cx);
        if self.animating(now) {
            window.request_animation_frame();
        }
        self.faces.borrow_mut().turn();
        let over = self.show.read(cx).is_open();
        let canvas = solid(self.look.palette.canvas);
        let window = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .font(self.font.clone())
            .text_color(self.ink())
            .bg(canvas)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back));
        // There for one picture, nothing of the pages is seen around it.
        if self.alone {
            return window.bg(gpui::black()).child(self.show.clone()).children(self.dialog_layer(now, cx)).children(
                self.toast.as_ref().and_then(|(toast, _)| toast.over(&self.look, now, 0.0)),
            );
        }
        let slide = self.slide.value(now);
        let page = |left: f32| div().absolute().top_0().bottom_0().left(px(left)).w(px(width)).flex().flex_col().bg(canvas);
        let root = (slide < 1.0).then(|| {
            let body = match self.tab {
                Tab::Photos => self.shots(false, width, cx),
                Tab::Albums => self.albums(width, cx),
            };
            let foot = if self.tab == Tab::Albums { mobile::GESTURE_INSET + mobile::dp(BOTTOM) } else { 0. };
            page(-PARALLAX * slide * width)
                .child(self.top(None, self.album.is_none(), now, cx))
                .child(div().flex_1().min_h_0().pb(px(foot)).opacity(self.tabs.value(now)).child(body))
                .children(self.album.is_none().then(|| self.bottom(now, cx)))
                .when(self.album.is_some(), |page| page.child(div().absolute().inset_0().occlude()))
        });
        let name = self.album.as_ref().or(self.gone_album.as_ref()).map(|album| album.name.clone());
        let album = name.map(|name| {
            let live = self.album.is_some();
            let body = self.shots(true, width, cx);
            let tools = live && self.selecting.get(now).is_some();
            page((1.0 - slide) * width)
                .occlude()
                .child(self.top(Some(&name), live, now, cx))
                .child(div().flex_1().min_h_0().child(body))
                .children(tools.then(|| self.bottom(now, cx)))
                .when(!live, |page| page.child(div().absolute().inset_0().occlude()))
        });
        window
            .children(root)
            .children(album)
            .child(self.show.clone())
            .children(self.notice_layer(over, now, cx))
            .children(self.dialog_layer(now, cx))
            .children(self.toast.as_ref().and_then(|(toast, _)| {
                let floor = if over { 0. } else { mobile::dp(BOTTOM) };
                toast.over(&self.look, now, floor)
            }))
    }
}
