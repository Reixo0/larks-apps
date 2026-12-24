//! A PDF or a text over the whole window. What `larks_viewer` shows, photos,
//! videos and songs, lies over the window too.

use std::io::Read;
use std::time::Instant;

use gpui::{App, Context, Div, ScrollHandle, SharedString, div, prelude::*, px};
use larks_look::mobile;
use larks_look_gpui::{Icon, dp, solid, sp};

use super::Files;
use crate::entries::Entry;
use crate::moves::{self, Way};

/// The most of a text that is shown.
const TEXT: u64 = 96 << 10;
pub enum Viewer {
    Pages(super::pages::Pages),
    Text {
        entry: Entry,
        lines: Option<Result<Vec<SharedString>, String>>,
        cut: bool,
        scroll: ScrollHandle,
    },
}

/// Lets go of the pictures of a viewer that is gone.
pub(super) fn drop_pictures(viewer: Option<Viewer>, cx: &mut App) {
    if let Some(Viewer::Pages(pages)) = viewer {
        for image in pages.images() {
            cx.drop_image(image, None);
        }
    }
}

impl Files {
    pub(super) fn view_text(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let path = entry.path.clone();
        drop_pictures(self.viewer.take(), cx);
        self.viewer = Some(Viewer::Text { entry, lines: None, cut: false, scroll: ScrollHandle::new() });
        self.moves.viewer = Way::at(0.0);
        self.moves.viewer.go(1.0, self.look.tween(moves::SLIDE), Instant::now());
        cx.spawn(async move |this, cx| {
            let read = path.clone();
            let text = cx
                .background_spawn(async move {
                    let mut bytes = Vec::new();
                    std::fs::File::open(&read)?.take(TEXT + 1).read_to_end(&mut bytes)?;
                    std::io::Result::Ok(bytes)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Viewer::Text { entry, lines, cut, .. }) = &mut this.viewer
                    && entry.path == path
                {
                    *cut = text.as_ref().is_ok_and(|bytes| bytes.len() as u64 > TEXT);
                    *lines = Some(text.map_err(|error| super::reason(&error)).map(|bytes| {
                        String::from_utf8_lossy(&bytes)
                            .lines()
                            .map(|line| SharedString::from(line.replace('\t', "    ")))
                            .collect()
                    }));
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn close_viewer(&mut self) {
        if let Some(viewer) = self.viewer.take() {
            self.moves.viewer.go(0.0, self.look.tween(moves::COME), Instant::now());
            // One still leaving gives way; `follow` lets go of this one.
            self.moves.gone_viewer = Some(viewer);
        }
    }

    pub(super) fn viewer_layer(&self, window: (f32, f32), now: Instant, cx: &mut Context<Self>) -> Option<Div> {
        let layer = div().absolute().inset_0().occlude();
        let live = self.viewer.is_some();
        let viewer = self.viewer.as_ref().or(self.moves.gone_viewer.as_ref())?;
        let there = self.moves.viewer.value(now);
        let layer = match viewer {
            Viewer::Pages(pages) => self.pages_layer(layer, pages, there, window, cx),
            Viewer::Text { entry, lines, cut, scroll } => {
                let ink = solid(self.look.palette.foreground);
                let faint = solid(self.look.palette.secondary);
                let app = entry.clone();
                let body = div()
                    .id("text")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(scroll)
                    .px(dp(16.))
                    .pb(px(mobile::GESTURE_INSET))
                    .text_size(sp(14.))
                    .line_height(sp(20.));
                let body = match lines {
                    None => body,
                    Some(Err(error)) => body.text_color(faint).child(error.clone()),
                    Some(Ok(lines)) => body
                        .children(lines.iter().map(|line| div().min_h(sp(20.)).child(line.clone())))
                        .when(*cut, |body| {
                            body.child(div().pt(dp(16.)).text_color(faint).child(larks_look::words::tr(
                                "Only the beginning of this file is shown",
                            )))
                        }),
                };
                // Slides in from the right, as a page does.
                layer
                    .left(px(window.0 * (1. - there)))
                    .right(px(-window.0 * (1. - there)))
                    .bg(solid(self.look.palette.canvas))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_none()
                            .h(dp(64.))
                            .px(dp(4.))
                            .flex()
                            .items_center()
                            .child(self.button("viewer-back", Icon::Back, ink, cx, |this, window, cx| {
                                this.back(&super::Back, window, cx)
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(sp(18.))
                                    .child(SharedString::from(entry.name.clone())),
                            )
                            .child(self.button("viewer-open", Icon::Edit, ink, cx, move |this, _, cx| {
                                this.open_with(app.clone(), cx)
                            })),
                    )
                    .child(body)
            }
        };
        // What leaves is not touched anymore.
        Some(layer.when(!live, |layer| layer.child(div().absolute().inset_0().occlude())))
    }

    /// A round button with nothing under its icon.
    pub(super) fn button(
        &self,
        id: &'static str,
        glyph: Icon,
        ink: gpui::Hsla,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut gpui::Window, &mut Context<Self>) + 'static,
    ) -> gpui::Stateful<Div> {
        larks_viewer::button(id, glyph, ink, &self.moves.pulse).on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.moves.pulse.go(id, &this.look);
            action(this, window, cx)
        }))
    }
}
