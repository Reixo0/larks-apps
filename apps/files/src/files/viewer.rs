//! A picture or a text over the whole window. Pictures of the same folder
//! are a swipe apart.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, Context, DispatchPhase, Div, ObjectFit, Pixels, Point, RenderImage, ScrollHandle, SharedString,
    TouchEvent, TouchId, TouchPhase, canvas, div, img, prelude::*, px,
};
use larks_look::{lerp, mobile};
use larks_look_gpui::{Icon, dp, icon, solid, sp};

use super::Files;
use crate::entries::{Entry, Kind};
use crate::moves::{self, Way};
use crate::pictures;

/// The most of a text that is shown.
const TEXT: u64 = 96 << 10;
/// How far a finger goes for the next picture, dp.
const SWIPE: f32 = 56.0;
/// Between two pictures while they pass, dp.
const GAP: f32 = 16.0;
/// How far a picture gives at either end of the folder.
const GIVE: f32 = 0.3;
/// How long the opening waits for the picture, so that it is the picture
/// itself that grows.
const WAIT: Duration = Duration::from_millis(200);

pub enum Viewer {
    Picture {
        entries: Vec<Entry>,
        at: usize,
        /// This one and its neighbours, and those asked for.
        images: HashMap<usize, Result<Arc<RenderImage>, ()>>,
        asked: HashSet<usize>,
        bars: bool,
        /// The finger on it, where it came down, and whether it drags.
        finger: Option<(TouchId, Point<Pixels>, bool)>,
        /// How far the pictures are from their places.
        offset: Way,
        /// Not to be seen until its picture is there.
        waiting: bool,
    },
    /// A video or a song, which `Playback` plays.
    Media {
        entry: Entry,
        bars: bool,
        /// When it was last touched: the bars go some time after.
        touched: Instant,
        /// The finger on the line, and the part of the way it is at.
        scrub: Option<(TouchId, f32)>,
        /// The finger on the video, where and when it came down.
        finger: Option<(TouchId, Point<Pixels>, Instant)>,
        taps: super::listen::Taps,
    },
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
    let images: Vec<Arc<RenderImage>> = match viewer {
        Some(Viewer::Picture { images, .. }) => images.into_values().flatten().collect(),
        Some(Viewer::Pages(pages)) => pages.images().collect(),
        _ => return,
    };
    for image in images {
        cx.drop_image(image, None);
    }
}

/// Where a picture of `width` by `height` goes in the middle of a window, as
/// large as fits: left, top, width and height.
pub(super) fn fit(width: f32, height: f32, window: (f32, f32)) -> [f32; 4] {
    let scale = (window.0 / width.max(1.)).min(window.1 / height.max(1.));
    let (width, height) = (width * scale, height * scale);
    [(window.0 - width) / 2., (window.1 - height) / 2., width, height]
}

impl Files {
    pub(super) fn view_picture(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let mut entries: Vec<Entry> =
            self.shown().iter().filter(|each| each.kind == Kind::Image).cloned().collect();
        let at = entries.iter().position(|each| each.path == entry.path).unwrap_or_else(|| {
            entries = vec![entry];
            0
        });
        drop_pictures(self.viewer.take(), cx);
        self.viewer = Some(Viewer::Picture {
            entries,
            at,
            images: HashMap::new(),
            asked: HashSet::new(),
            bars: true,
            finger: None,
            offset: Way::at(0.0),
            waiting: true,
        });
        self.moves.viewer = Way::at(0.0);
        self.load_pictures(cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(WAIT).await;
            let _ = this.update(cx, |this, cx| this.grow(cx));
        })
        .detach();
    }

    /// Lets the opened picture come, if it still waits.
    fn grow(&mut self, cx: &mut Context<Self>) {
        if let Some(Viewer::Picture { waiting, .. }) = &mut self.viewer
            && std::mem::take(waiting)
        {
            self.moves.viewer.go(1.0, self.look.tween(moves::SLIDE), Instant::now());
            cx.notify();
        }
    }

    /// Reads the picture that shows and those beside it, and drops the rest.
    fn load_pictures(&mut self, cx: &mut Context<Self>) {
        let Some(Viewer::Picture { entries, at, images, asked, .. }) = &mut self.viewer else {
            return;
        };
        let near = at.saturating_sub(1)..(*at + 2).min(entries.len());
        asked.retain(|index| near.contains(index));
        let far: Vec<usize> = images.keys().filter(|index| !near.contains(index)).copied().collect();
        for image in far.iter().filter_map(|index| images.remove(index)).flatten() {
            cx.drop_image(image, None);
        }
        let wanted = [Some(*at), at.checked_add(1), at.checked_sub(1)];
        for index in wanted.into_iter().flatten().filter(|index| near.contains(index)) {
            if !asked.insert(index) {
                continue;
            }
            let path = entries[index].path.clone();
            cx.spawn(async move |this, cx| {
                let read = path.clone();
                let whole = cx.background_spawn(async move { pictures::whole(&read) }).await;
                let _ = this.update(cx, |this, cx| {
                    let Some(Viewer::Picture { entries, at, images, asked, .. }) = &mut this.viewer else {
                        return;
                    };
                    // Swiped past, or another folder's by now.
                    if !asked.contains(&index) || entries.get(index).is_none_or(|entry| entry.path != path) {
                        return;
                    }
                    let shown = *at == index;
                    if let Some(Ok(old)) = images.insert(index, whole.ok_or(())) {
                        cx.drop_image(old, None);
                    }
                    if shown {
                        this.grow(cx);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    /// Lets go of the pictures at `dragged`: to the one `step` further if
    /// there is one, or back into place.
    fn turn(&mut self, step: isize, dragged: f32, width: f32, cx: &mut Context<Self>) {
        let tween = self.look.tween(moves::COME);
        let Some(Viewer::Picture { entries, at, offset, .. }) = &mut self.viewer else {
            return;
        };
        let next = at.checked_add_signed(step).filter(|next| *next < entries.len() && step != 0);
        let from = match next {
            Some(next) => {
                *at = next;
                dragged + step as f32 * (width + mobile::dp(GAP))
            }
            None => dragged,
        };
        *offset = Way::at(from);
        offset.go(0.0, tween, Instant::now());
        self.load_pictures(cx);
    }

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

    /// The pictures at `there` of the way from the thumbnail of the one that
    /// shows to the whole window.
    fn strip(&self, viewer: &Viewer, there: f32, window: (f32, f32), now: Instant) -> Div {
        let strip = div().absolute().inset_0().overflow_hidden();
        let Viewer::Picture { entries, at, images, offset, .. } = viewer else {
            return strip;
        };
        let offset = offset.value(now);
        let near = at.saturating_sub(1)..(*at + 2).min(entries.len());
        strip.children(near.filter_map(|index| {
            // Its neighbours are out of sight but for a swipe.
            if index != *at && (there < 1.0 || offset == 0.0) {
                return None;
            }
            let left = offset + (index as f32 - *at as f32) * (window.0 + mobile::dp(GAP));
            let image = match images.get(&index) {
                Some(Ok(image)) => image,
                failed => {
                    let words = failed.map(|_| larks_look::words::tr("This picture can't be shown"));
                    return Some(
                        div()
                            .absolute()
                            .left(px(left))
                            .top_0()
                            .w(px(window.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(gpui::white().opacity(there))
                            .text_size(sp(14.))
                            .children(words),
                    );
                }
            };
            let size = image.size(0);
            let whole = fit(size.width.0 as f32, size.height.0 as f32, window);
            let face = self.moves.faces.borrow().get(&entries[index].path).copied().filter(|_| there < 1.0);
            let (rect, round, solid) = match face {
                Some(face) => {
                    let face = [face.origin.x, face.origin.y, face.size.width, face.size.height].map(f32::from);
                    let rect = std::array::from_fn(|side| lerp(face[side], whole[side], there));
                    (rect, face[2] * super::draw::ROUND * (1. - there), 1.0)
                }
                None => (whole, 0.0, there),
            };
            let [x, y, width, height] = rect;
            Some(
                div()
                    .absolute()
                    .left(px(left + x))
                    .top(px(y))
                    .w(px(width))
                    .h(px(height))
                    .opacity(solid)
                    .child(img(image.clone()).size_full().rounded(px(round)).object_fit(ObjectFit::Cover)),
            )
        }))
    }

    pub(super) fn viewer_layer(&self, window: (f32, f32), now: Instant, cx: &mut Context<Self>) -> Option<Div> {
        let layer = div().absolute().inset_0().occlude();
        let live = self.viewer.is_some();
        let viewer = self.viewer.as_ref().or(self.moves.gone_viewer.as_ref())?;
        let there = self.moves.viewer.value(now);
        let layer = match viewer {
            Viewer::Picture { waiting: true, .. } => layer,
            Viewer::Media { .. } => self.media_layer(layer, viewer, there, window, now, cx),
            Viewer::Pages(pages) => self.pages_layer(layer, pages, there, window, cx),
            Viewer::Picture { entries, at, .. } => {
                let entry = &entries[*at];
                let shareable = self.shareable(entry);
                let path = entry.path.clone();
                let white = gpui::white();
                let bars = self.moves.bars.get(now).map_or(0.0, |(_, bars)| bars) * there;
                layer
                    .bg(gpui::black().opacity(there))
                    .child(self.fingers(cx))
                    .child(self.strip(viewer, there, window, now))
                    .when(bars > 0.0, |layer| {
                        layer.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(dp(64.))
                                .px(dp(4.))
                                .flex()
                                .items_center()
                                .opacity(bars)
                                .bg(gpui::black().opacity(0.5))
                                .child(self.button("viewer-back", Icon::Back, white, cx, |this, window, cx| {
                                    this.back(&super::Back, window, cx)
                                }))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .truncate()
                                                .text_size(sp(16.))
                                                .text_color(white)
                                                .child(SharedString::from(entry.name.clone())),
                                        )
                                        .child(
                                            div()
                                                .text_size(sp(12.))
                                                .text_color(white.opacity(0.7))
                                                .child(format!("{} / {}", at + 1, entries.len())),
                                        ),
                                )
                                .when(shareable, |bar| {
                                    bar.child(self.button("viewer-share", Icon::Share, white, cx, move |this, _, cx| {
                                        this.share_picture(path.clone(), cx)
                                    }))
                                }),
                        )
                    })
            }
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

    /// Follows one finger over a picture: the pictures go with it, a swipe
    /// turns to the next, a tap shows or hides the bar.
    fn fingers(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                window.on_mouse_event(move |event: &TouchEvent, phase, _, cx| {
                    let Some(files) = this.upgrade().filter(|_| phase == DispatchPhase::Bubble) else {
                        return;
                    };
                    files.update(cx, |files, cx| {
                        let Some(Viewer::Picture { finger, bars, offset, at, entries, .. }) = &mut files.viewer
                        else {
                            return;
                        };
                        if files.dialog.is_some() {
                            return;
                        }
                        let width = f32::from(bounds.size.width);
                        if event.phase == TouchPhase::Started {
                            if finger.is_none() && bounds.contains(&event.position) {
                                *finger = Some((event.id, event.position, false));
                            }
                            return;
                        }
                        let Some((_, from, drags)) = finger.as_mut().filter(|(id, ..)| *id == event.id) else {
                            return;
                        };
                        let from = *from;
                        let across = f32::from(event.position.x - from.x);
                        let down = f32::from(event.position.y - from.y);
                        if !*drags && across.abs() > mobile::dp(10.) && across.abs() > down.abs() {
                            *drags = true;
                        }
                        let drags = *drags;
                        let end = if across > 0.0 { *at == 0 } else { *at + 1 == entries.len() };
                        let dragged = if end { across * GIVE } else { across };
                        match event.phase {
                            TouchPhase::Started => {}
                            TouchPhase::Moved => {
                                if drags {
                                    *offset = Way::at(dragged);
                                    cx.notify();
                                }
                            }
                            TouchPhase::Cancelled => {
                                *finger = None;
                                if drags {
                                    files.turn(0, dragged, width, cx);
                                }
                            }
                            TouchPhase::Ended => {
                                *finger = None;
                                if drags {
                                    let step = match across {
                                        across if across.abs() < mobile::dp(SWIPE) => 0,
                                        across if across < 0.0 => 1,
                                        _ => -1,
                                    };
                                    files.turn(step, dragged, width, cx);
                                } else if across.abs().max(down.abs()) < mobile::dp(10.)
                                    && (!*bars || f32::from(from.y) > mobile::dp(64.))
                                {
                                    *bars = !*bars;
                                    cx.notify();
                                }
                            }
                        }
                    });
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full()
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
        div()
            .id(id)
            .flex_none()
            .size(dp(mobile::TOUCH))
            .flex()
            .items_center()
            .justify_center()
            .relative()
            .rounded_full()
            .cursor_pointer()
            .active(move |style| style.bg(ink.opacity(0.14)))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.pulse(id);
                action(this, window, cx)
            }))
            .children(self.pulsing(id, mobile::TOUCH, ink))
            .child(icon(glyph, dp(24.), ink))
    }

    /// Has a circle go out from the button `id`.
    pub(super) fn pulse(&mut self, id: &'static str) {
        self.moves.pulse = Some((id, self.look.tween(moves::PULSE)));
    }

    /// The circle that goes out from the button `id`, `size` dp wide.
    pub(super) fn pulsing(&self, id: &'static str, size: f32, ink: gpui::Hsla) -> Option<Div> {
        let now = Instant::now();
        let (_, tween) = self.moves.pulse.as_ref().filter(|(pressed, tween)| *pressed == id && tween.running(now))?;
        let gone = larks_look::decelerate(tween.progress(now));
        let wide = size * (0.6 + 0.9 * gone);
        Some(
            div()
                .absolute()
                .left(dp((size - wide) / 2.))
                .top(dp((size - wide) / 2.))
                .size(dp(wide))
                .rounded_full()
                .bg(ink.opacity(0.32 * (1. - gone))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fits_in_the_middle() {
        assert_eq!(fit(200., 100., (100., 200.)), [0., 75., 100., 50.]);
        assert_eq!(fit(50., 100., (100., 100.)), [25., 0., 50., 100.]);
    }
}
