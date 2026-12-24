//! A PDF: its pages one under the other, as wide as the window; two fingers
//! or a double tap bring them closer.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Context, DispatchPhase, Div, ObjectFit, Pixels, Point, RenderImage, ScrollHandle, SharedString, TouchEvent,
    TouchId, TouchPhase, canvas, div, img, point, prelude::*, px,
};
use larks_look::mobile;
use larks_look::words::tr;
use larks_look_gpui::{Icon, dp, solid, sp};

use super::Files;
use super::viewer::{Viewer, drop_pictures};
use crate::entries::Entry;
use crate::moves::{self, Way};
use crate::pdf::{self, Fault};

/// The bar at the top, and the space around the pages, dp.
const BAR: f32 = 64.0;
const GAP: f32 = 8.0;
const CLOSEST: f32 = 5.0;
/// How close a double tap brings them.
const CLOSER: f32 = 2.5;
/// Pages drawn at once, and the closest they are drawn sharp for.
const DRAWN: usize = 2;
const SHARPEST: f32 = 3.0;
const TWICE: Duration = Duration::from_millis(300);

/// Where the pages are when they are as wide as the window: how far down
/// each begins and how high it is.
#[derive(Clone, Debug, Default, PartialEq)]
struct Sheet {
    pages: Vec<(f32, f32)>,
    width: f32,
    height: f32,
}

impl Sheet {
    fn new(sizes: &[(f32, f32)], width: f32, gap: f32) -> Self {
        let across = (width - 2. * gap).max(1.0);
        let mut down = gap;
        let pages = sizes
            .iter()
            .map(|(wide, high)| {
                let page = (down, across * high / wide);
                down += page.1 + gap;
                page
            })
            .collect();
        Self { pages, width, height: down }
    }

    /// The pages that show between `top` and `bottom`.
    fn between(&self, top: f32, bottom: f32) -> Range<usize> {
        let first = self.pages.partition_point(|(from, high)| from + high < top);
        let last = self.pages.partition_point(|(from, _)| *from < bottom);
        first..last.max(first)
    }
}

/// Where the sheet goes for what is at `held` in it, at no zoom, to be under
/// `finger`: its top left, never leaving room at a side it can fill.
fn place(sheet: (f32, f32), room: (f32, f32), zoom: f32, held: (f32, f32), finger: (f32, f32)) -> (f32, f32) {
    let along = |size: f32, room: f32, held: f32, finger: f32| {
        (finger - held * zoom).clamp((room - size * zoom).min(0.0), 0.0)
    };
    (along(sheet.0, room.0, held.0, finger.0), along(sheet.1, room.1, held.1, finger.1))
}

pub struct Pages {
    pub(super) entry: Entry,
    sizes: Option<Result<Vec<(f32, f32)>, Fault>>,
    sheet: Sheet,
    scroll: ScrollHandle,
    zoom: f32,
    /// The pages drawn, and how wide, px; none that could not be.
    drawn: HashMap<usize, (u32, Option<Arc<RenderImage>>)>,
    drawing: HashMap<usize, u32>,
    fingers: HashMap<TouchId, (Point<Pixels>, Point<Pixels>, Instant)>,
    /// Two fingers: how far apart they were at which zoom, and what of the
    /// sheet is between them.
    pinch: Option<(f32, f32, (f32, f32))>,
    /// A double tap on its way: the zoom, what it was on, and where.
    going: Option<(Way, (f32, f32), (f32, f32))>,
    tapped: Option<(Instant, Point<Pixels>)>,
}

impl Pages {
    pub(super) fn images(self) -> impl Iterator<Item = Arc<RenderImage>> {
        self.drawn.into_values().filter_map(|(_, image)| image)
    }

    pub(super) fn moves(&self, now: Instant) -> bool {
        self.going.as_ref().is_some_and(|(way, ..)| way.running(now))
    }

    fn offset(&self) -> (f32, f32) {
        let offset = self.scroll.offset();
        (f32::from(offset.x), f32::from(offset.y))
    }

    /// What of the sheet, at no zoom, is under `finger`.
    fn under(&self, finger: (f32, f32)) -> (f32, f32) {
        let (x, y) = self.offset();
        ((finger.0 - x) / self.zoom, (finger.1 - y) / self.zoom)
    }

    fn bring(&mut self, zoom: f32, held: (f32, f32), finger: (f32, f32), room: (f32, f32)) {
        self.zoom = zoom;
        let (x, y) = place((self.sheet.width, self.sheet.height), room, zoom, held, finger);
        self.scroll.set_offset(point(px(x), px(y)));
    }

    /// The pages that show in `room`.
    fn shown(&self, room: (f32, f32)) -> Range<usize> {
        let top = -self.offset().1 / self.zoom;
        self.sheet.between(top, top + room.1 / self.zoom)
    }

    /// The page to draw next, if any, and how wide. Those that show come
    /// first, then the ones beside them, unless they are close and so large.
    fn next(&self, room: (f32, f32), scale: f32) -> Option<(usize, u32)> {
        if self.drawing.len() >= DRAWN || self.pinch.is_some() || self.going.is_some() {
            return None;
        }
        let across = (self.sheet.width - 2. * mobile::dp(GAP)) * scale;
        let width = (across * self.zoom.min(SHARPEST)).round().max(1.0) as u32;
        let shown = self.shown(room);
        let beside = [shown.end, shown.start.wrapping_sub(1)].into_iter().filter(|_| self.zoom < 1.5);
        shown.clone().chain(beside).filter(|index| *index < self.sheet.pages.len()).find_map(|index| {
            let there = self.drawn.get(&index).is_some_and(|(drawn, _)| *drawn == width);
            (!there && !self.drawing.contains_key(&index)).then_some((index, width))
        })
    }
}

impl Files {
    pub(super) fn view_pages(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let path = entry.path.clone();
        drop_pictures(self.viewer.take(), cx);
        self.viewer = Some(Viewer::Pages(Pages {
            entry,
            sizes: None,
            sheet: Sheet::default(),
            scroll: ScrollHandle::new(),
            zoom: 1.0,
            drawn: HashMap::new(),
            drawing: HashMap::new(),
            fingers: HashMap::new(),
            pinch: None,
            going: None,
            tapped: None,
        }));
        self.moves.viewer = Way::at(0.0);
        self.moves.viewer.go(1.0, self.look.tween(moves::SLIDE), Instant::now());
        cx.spawn(async move |this, cx| {
            let read = path.clone();
            let sizes = cx.background_spawn(async move { pdf::pages(&read) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Viewer::Pages(pages)) = &mut this.viewer
                    && pages.entry.path == path
                {
                    pages.sizes = Some(sizes);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// The room for the pages, under the bar.
    fn pages_room(&self) -> (f32, f32) {
        let ((width, height), _) = self.extent;
        (width, (height - mobile::dp(BAR)).max(1.0))
    }

    pub(super) fn follow_pages(&mut self, now: Instant, cx: &mut Context<Self>) {
        let (room, scale) = (self.pages_room(), self.extent.1);
        let Some(Viewer::Pages(pages)) = &mut self.viewer else {
            return;
        };
        let Some(Ok(sizes)) = &pages.sizes else {
            return;
        };
        if pages.sheet.width != room.0 {
            // The window turned: the same place stays at the top.
            let was = std::mem::replace(&mut pages.sheet, Sheet::new(sizes, room.0, mobile::dp(GAP)));
            let part = -pages.offset().1 / (was.height * pages.zoom).max(1.0);
            let held = (0.0, part * pages.sheet.height);
            pages.bring(pages.zoom, held, (0.0, 0.0), room);
        }
        if let Some((way, held, finger)) = pages.going {
            pages.bring(way.value(now), held, finger, room);
            if !way.running(now) {
                pages.going = None;
            }
        }
        // Far from what shows, the pages are let go.
        let shown = pages.shown(room);
        let near = shown.start.saturating_sub(2)..shown.end + 2;
        let far: Vec<usize> = pages.drawn.keys().filter(|index| !near.contains(index)).copied().collect();
        for image in far.iter().filter_map(|index| pages.drawn.remove(index)?.1) {
            cx.drop_image(image, None);
        }
        while let Some((index, width)) = pages.next(room, scale) {
            pages.drawing.insert(index, width);
            let (path, size) = (pages.entry.path.clone(), sizes_of(pages, index));
            cx.spawn(async move |this, cx| {
                let read = path.clone();
                let image = cx.background_spawn(async move { pdf::page(&read, index, width, size) }).await;
                let _ = this.update(cx, |this, cx| {
                    let Some(Viewer::Pages(pages)) = &mut this.viewer else {
                        return;
                    };
                    if pages.entry.path != path || pages.drawing.remove(&index).is_none() {
                        return;
                    }
                    if let Some((_, Some(old))) = pages.drawn.insert(index, (width, image)) {
                        cx.drop_image(old, None);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(super) fn pages_layer(
        &self,
        layer: Div,
        pages: &Pages,
        there: f32,
        window: (f32, f32),
        cx: &mut Context<Self>,
    ) -> Div {
        let (ink, faint) = (self.ink(), self.faint());
        let room = (window.0, (window.1 - mobile::dp(BAR)).max(1.0));
        let shown = pages.shown(room);
        let several = pages.sheet.pages.len() > 1;
        let count = several.then(|| {
            // The page over the middle is the one that is read.
            let middle = (-pages.offset().1 + room.1 / 2.) / pages.zoom;
            let at = pages.sheet.between(middle, middle + 1.).start.min(pages.sheet.pages.len() - 1);
            format!("{} / {}", at + 1, pages.sheet.pages.len())
        });
        let fault = match &pages.sizes {
            Some(Err(Fault::Locked)) => Some("This PDF needs a password, which Files can't ask for yet"),
            Some(Err(Fault::Broken)) => Some("This PDF can't be read"),
            Some(Err(Fault::Missing)) => Some("What shows PDFs isn't installed"),
            _ => None,
        };
        let zoom = pages.zoom;
        let gap = mobile::dp(GAP) * zoom;
        let sheet = div()
            .flex_none()
            .relative()
            .w(px(pages.sheet.width * zoom))
            .h(px(pages.sheet.height * zoom + mobile::GESTURE_INSET))
            .children(shown.map(|index| {
                let (top, height) = pages.sheet.pages[index];
                let image = pages.drawn.get(&index).and_then(|(_, image)| image.clone());
                div()
                    .absolute()
                    .left(px(gap))
                    .top(px(top * zoom))
                    .w(px(pages.sheet.width * zoom - 2. * gap))
                    .h(px(height * zoom))
                    .bg(gpui::white())
                    .children(image.map(|image| img(image).size_full().object_fit(ObjectFit::Fill)))
            }));
        let app = pages.entry.clone();
        layer
            .left(px(window.0 * (1. - there)))
            .right(px(-window.0 * (1. - there)))
            .bg(solid(self.look.palette.canvas))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .h(dp(BAR))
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
                            .child(
                                div()
                                    .truncate()
                                    .text_size(sp(18.))
                                    .child(SharedString::from(pages.entry.name.clone())),
                            )
                            .children(count.map(|count| div().text_size(sp(12.)).text_color(faint).child(count))),
                    )
                    .child(self.button("viewer-open", Icon::More, ink, cx, move |this, _, cx| {
                        this.open_with(app.clone(), cx)
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(
                        div()
                            .id("pages")
                            .size_full()
                            .overflow_scroll()
                            .track_scroll(&pages.scroll)
                            .bg(solid(self.look.key))
                            .when(fault.is_none(), |body| body.child(sheet)),
                    )
                    .child(self.pinches(cx))
                    .children(fault.map(|fault| {
                        div()
                            .absolute()
                            .inset_0()
                            .p(dp(32.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_center()
                            .text_size(sp(16.))
                            .text_color(faint)
                            .child(tr(fault))
                    })),
            )
    }

    /// Two fingers on the pages, and double taps.
    fn pinches(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                window.on_mouse_event(move |event: &TouchEvent, phase, _, cx| {
                    let Some(files) = this.upgrade().filter(|_| phase == DispatchPhase::Bubble) else {
                        return;
                    };
                    files.update(cx, |files, cx| {
                        let tween = files.look.tween(moves::COME);
                        let busy = files.dialog.is_some();
                        let Some(Viewer::Pages(pages)) = &mut files.viewer else {
                            return;
                        };
                        let now = Instant::now();
                        let here = |at: Point<Pixels>| {
                            (f32::from(at.x - bounds.left()), f32::from(at.y - bounds.top()))
                        };
                        match event.phase {
                            TouchPhase::Started => {
                                if !busy && bounds.contains(&event.position) && pages.fingers.len() < 2 {
                                    pages.fingers.insert(event.id, (event.position, event.position, now));
                                }
                            }
                            TouchPhase::Moved => {
                                if let Some((_, at, _)) = pages.fingers.get_mut(&event.id) {
                                    *at = event.position;
                                }
                            }
                            TouchPhase::Ended | TouchPhase::Cancelled => {
                                let Some((from, _, since)) = pages.fingers.remove(&event.id) else {
                                    return;
                                };
                                let near = |a: Point<Pixels>, b: Point<Pixels>, far: f32| {
                                    f32::from(a.x - b.x).hypot(f32::from(a.y - b.y)) < mobile::dp(far)
                                };
                                let tap = event.phase == TouchPhase::Ended
                                    && pages.pinch.is_none()
                                    && since.elapsed() < TWICE
                                    && near(from, event.position, 10.);
                                if pages.pinch.take().is_some() {
                                    pages.tapped = None;
                                    cx.notify();
                                } else if tap {
                                    let before = pages.tapped.replace((now, from));
                                    if before.is_some_and(|(when, at)| now - when < TWICE && near(at, from, 48.)) {
                                        pages.tapped = None;
                                        let mut way = Way::at(pages.zoom);
                                        way.go(if pages.zoom > 1.05 { 1.0 } else { CLOSER }, tween, now);
                                        pages.going = Some((way, pages.under(here(from)), here(from)));
                                        cx.notify();
                                    }
                                }
                                return;
                            }
                        }
                        let ends: Vec<(f32, f32)> = pages.fingers.values().map(|(_, at, _)| here(*at)).collect();
                        let [a, b] = ends[..] else {
                            return;
                        };
                        let apart = (a.0 - b.0).hypot(a.1 - b.1).max(1.0);
                        let middle = ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
                        let began = (apart, pages.zoom, pages.under(middle));
                        let (from, zoom, held) = *pages.pinch.get_or_insert(began);
                        // Shown by the next drawing, whatever the list made
                        // of the finger it follows.
                        let way = Way::at((zoom * apart / from).clamp(1.0, CLOSEST));
                        pages.going = Some((way, held, middle));
                        cx.notify();
                    });
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }
}

fn sizes_of(pages: &Pages, index: usize) -> (f32, f32) {
    match &pages.sizes {
        Some(Ok(sizes)) => sizes[index],
        _ => (1.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_lie_under_each_other_as_wide_as_the_window() {
        let sheet = Sheet::new(&[(100., 200.), (200., 100.)], 120., 10.);
        assert_eq!(sheet.pages, [(10., 200.), (220., 50.)]);
        assert_eq!(sheet.height, 280.);
        assert_eq!(sheet.between(0., 100.), 0..1);
        assert_eq!(sheet.between(205., 230.), 0..2);
        assert_eq!(sheet.between(215., 400.), 1..2);
        assert_eq!(sheet.between(900., 1000.), 2..2);
    }

    #[test]
    fn what_is_under_the_finger_stays_there_and_no_side_is_left_empty() {
        let (sheet, room) = ((100., 1000.), (100., 200.));
        assert_eq!(place(sheet, room, 2., (50., 400.), (50., 100.)), (-50., -700.));
        assert_eq!(place(sheet, room, 1., (50., 0.), (90., 100.)), (0., 0.));
        assert_eq!(place(sheet, room, 1., (0., 1000.), (0., 0.)), (0., -800.));
        assert_eq!(place((100., 50.), room, 1., (0., 40.), (0., 0.)), (0., 0.));
    }
}
