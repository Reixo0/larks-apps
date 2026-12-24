//! The drawer of places on the left, as MiXplorer's bookmarks: a tap on one
//! goes there, a tap beside it or a swipe to the left closes it.

use std::time::Instant;

use gpui::{Context, DispatchPhase, Div, FontWeight, Stateful, TouchEvent, TouchPhase, canvas, div, prelude::*, px, relative};
use larks_look::mobile;
use larks_look::words::fill;
use larks_viewer::looks;
use larks_look_gpui::{Icon, color, dp, icon, say, solid, sp, weight};

use super::{At, Files, kind_name};
use crate::entries::{self, Kind};
use crate::places;

/// Android's drawer: how wide it is, and its corners.
const WIDTH: f32 = 312.0;
const ROUND: f32 = 28.0;
/// How far a finger goes before it drags, and before it closes, dp.
const SLOP: f32 = 10.0;
const CLOSE: f32 = 72.0;

impl Files {
    fn place(
        &self,
        id: impl Into<gpui::ElementId>,
        tile: (Icon, u32, u32, u32),
        name: &'static str,
        at: At,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let pressed = self.ink().opacity(0.1);
        let here = self.screen().at == at;
        let (glyph, dark, light, ink) = tile;
        div()
            .id(id)
            .flex_none()
            .mx(dp(12.))
            .px(dp(12.))
            .min_h(dp(52.))
            .flex()
            .items_center()
            .gap(dp(16.))
            .rounded(dp(26.))
            .when(here, |line| line.bg(color(self.look.accent, 0.2)))
            .cursor_pointer()
            .active(move |style| style.bg(pressed))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                // The end of a swipe that closed it is no tap.
                if this.drawer {
                    this.jump(at.clone(), cx);
                }
            }))
            .child(self.tile(glyph, dark, light, ink, 34.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(sp(15.))
                    .font_weight(weight(if here { FontWeight::MEDIUM } else { FontWeight::NORMAL }))
                    .child(say(name)),
            )
    }

    pub(super) fn drawer_layer(&self, now: Instant, cx: &mut Context<Self>) -> Option<Div> {
        let ((), there) = self.moves.drawer.get(now)?;
        let width = mobile::dp(WIDTH);
        let dragged = self.moves.drag.and_then(|(.., dragged)| dragged).unwrap_or(0.0);
        let there = (there - dragged / width).clamp(0.0, 1.0);
        let faint = self.faint();
        let heading = |text: &'static str| {
            div()
                .flex_none()
                .px(dp(24.))
                .pt(dp(16.))
                .pb(dp(6.))
                .text_size(sp(13.))
                .text_color(faint)
                .child(say(text))
        };
        let rule = || div().flex_none().mx(dp(24.)).mt(dp(10.)).h(px(1.)).bg(solid(self.look.palette.separator));
        let (used, total) = self.space.unwrap_or((0, 0));
        let part = if total > 0 { used as f32 / total as f32 } else { 0.0 };
        let storage = self
            .place(
                "drawer-storage",
                (Icon::Smartphone, 0x67D4FF, 0xBDE9FF, 0x004D68),
                "Internal storage",
                At::Folder(places::home()),
                cx,
            )
            .child(
                div()
                    .flex_none()
                    .w(dp(76.))
                    .child(
                        div()
                            .h(dp(4.))
                            .rounded_full()
                            .bg(solid(self.look.palette.track))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(part.clamp(0.02, 1.0)))
                                    .rounded_full()
                                    .bg(solid(self.look.accent)),
                            ),
                    )
                    .child(div().pt(dp(3.)).truncate().text_size(sp(11.)).text_color(faint).child(fill(
                        "{free} free",
                        &[("free", &entries::size(total.saturating_sub(used)))],
                    ))),
            );
        let grey = (0xC7C7C7, 0xE3E3E3, 0x474747);
        let list = div()
            .id("drawer-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pb(px(mobile::GESTURE_INSET))
            .flex()
            .flex_col()
            .child(self.place("drawer-home", (Icon::Home, 0xFFB683, 0xFFDCC3, 0x753403), "Home", At::Home, cx))
            .child(storage)
            .children(self.places.iter().enumerate().map(|(index, place)| {
                self.place(("drawer-place", index), looks(Kind::Folder), place.name, At::Folder(place.path.clone()), cx)
                    .when(place.shared, |line| line.child(icon(Icon::Android, dp(16.), faint)))
            }))
            .child(rule())
            .child(heading("Categories"))
            .children(
                [Kind::Image, Kind::Video, Kind::Audio, Kind::Document, Kind::Archive, Kind::App].map(|kind| {
                    self.place(kind_name(kind), looks(kind), kind_name(kind), At::Kind(kind), cx)
                }),
            )
            .child(self.place("drawer-recent", (Icon::Recent, 0x80DA88, 0xBEEFBB, 0x00522C), "Recent", At::Recent, cx))
            .child(rule())
            .child(div().h(dp(10.)).flex_none())
            .when(self.picker.is_none(), |list| {
                list.child(self.place("drawer-bin", (Icon::Delete, grey.0, grey.1, grey.2), "Bin", At::Bin, cx))
            })
            .child(self.place(
                "drawer-system",
                (Icon::Storage, grey.0, grey.1, grey.2),
                "System files",
                At::Folder("/".into()),
                cx,
            ));
        let panel = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(width * (there - 1.0)))
            .w(px(width))
            .occlude()
            .flex()
            .flex_col()
            .bg(solid(self.look.palette.control))
            .rounded_r(dp(ROUND))
            .overflow_hidden()
            .child(
                div()
                    .flex_none()
                    .h(dp(64.))
                    .px(dp(24.))
                    .flex()
                    .items_center()
                    .text_size(sp(20.))
                    .child(say("Files")),
            )
            .child(list);
        Some(
            div()
                .absolute()
                .inset_0()
                .child(
                    div()
                        .id("drawer-away")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(gpui::black().opacity(0.5 * there))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.drawer = false;
                            cx.notify();
                        })),
                )
                .child(panel)
                .when(self.drawer, |layer| layer.child(self.drawer_finger(cx))),
        )
    }

    /// Lets a finger push the drawer away.
    fn drawer_finger(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                window.on_mouse_event(move |event: &TouchEvent, phase, _, cx| {
                    let Some(files) = this.upgrade().filter(|_| phase == DispatchPhase::Bubble) else {
                        return;
                    };
                    files.update(cx, |files, cx| files.push_drawer(event, cx));
                });
            },
        )
        .absolute()
        .size_0()
    }

    fn push_drawer(&mut self, event: &TouchEvent, cx: &mut Context<Self>) {
        let drag = &mut self.moves.drag;
        if event.phase == TouchPhase::Started {
            if drag.is_none() {
                *drag = Some((event.id, event.position, None));
            }
            return;
        }
        let Some((_, from, dragged)) = drag.as_mut().filter(|(id, ..)| *id == event.id) else {
            return;
        };
        let left = f32::from(from.x - event.position.x);
        let down = f32::from(event.position.y - from.y).abs();
        match event.phase {
            TouchPhase::Started => {}
            TouchPhase::Moved => {
                if dragged.is_none() && down > mobile::dp(SLOP) && down >= left.abs() {
                    // It scrolls the list.
                    *drag = None;
                } else if dragged.is_some() || left > mobile::dp(SLOP) {
                    *dragged = Some(left.max(0.0));
                    cx.notify();
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let ended = event.phase == TouchPhase::Ended;
                if let Some((.., Some(dragged))) = drag.take() {
                    self.moves.drawer.place((1.0 - dragged / mobile::dp(WIDTH)).clamp(0.0, 1.0));
                    self.drawer = !(ended && dragged > mobile::dp(CLOSE));
                    cx.notify();
                }
            }
        }
    }
}
