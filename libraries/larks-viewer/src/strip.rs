//! Photos and videos side by side. A finger takes them across to the next
//! one or down and away, two fingers or a double tap bring a photo closer,
//! and a video plays in its place in the strip.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Context, DispatchPhase, Div, FontWeight, Hsla, ObjectFit, Pixels, Point, RenderImage, SharedString, Stateful,
    TouchEvent, TouchId, TouchPhase, Transformation, canvas, div, img, percentage, prelude::*, px,
};
use larks_look::words::{fill, tr};
use larks_look::{lerp, mobile};
use larks_look_gpui::{Icon, dp, icon, solid, sp, weight};

use crate::button;
use crate::entries::{Entry, Kind};
use crate::moves::{self, Way};
use crate::pictures;
use crate::taps::{SKIP, Skip, TWICE, Tap, Taps, side};
use crate::viewer::{Event, Viewer, What};

/// How far a finger goes for the next one, and down to leave, dp.
const SWIPE: f32 = 56.0;
const LEAVE: f32 = 96.0;
/// How far one goes before it is no tap, dp.
const SLOP: f32 = 10.0;
/// Between two of them while they pass, dp.
const GAP: f32 = 16.0;
/// How far one gives at either end of the strip.
const GIVE: f32 = 0.3;
/// How long the opening waits for the picture, so that it is the picture
/// itself that grows.
const WAIT: Duration = Duration::from_millis(200);
/// How long the buttons stay over a video that plays.
const STAY: Duration = Duration::from_secs(3);
/// How close a double tap brings a photo, how close fingers can, and from
/// where on it is read again with more in it.
const CLOSER: f32 = 2.5;
const CLOSEST: f32 = 6.0;
const SHARPER: f32 = 1.3;
/// The bar at the top, a video's line at the bottom, the row of tools and
/// the row of a video's buttons, dp.
pub(crate) const TOP: f32 = 64.0;
const LINE: f32 = 76.0;
const TOOLS: f32 = 60.0;
const ROW: f32 = 96.0;
/// How far from the middle the outer ones of those buttons reach, and the
/// one that starts it.
const BUTTONS: f32 = 116.0;
const START: f32 = 40.0;

struct Finger {
    id: TouchId,
    from: Point<Pixels>,
    at: Point<Pixels>,
    since: Instant,
    /// It is no tap anymore.
    moved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Across,
    Down,
    /// Over a photo that is close: what of it the finger holds.
    Over((f32, f32)),
}

/// A photo that is closer than it fits: how much, and its top left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Near {
    zoom: f32,
    corner: (f32, f32),
}

pub(crate) struct Strip {
    entries: Vec<Entry>,
    at: usize,
    /// This one and its neighbours, and those asked for.
    pub images: HashMap<usize, Result<Arc<RenderImage>, ()>>,
    asked: HashSet<usize>,
    /// Those read again to be seen from close.
    sharp: HashSet<PathBuf>,
    /// How far they are from their places, and down.
    offset: Way,
    fall: Way,
    /// Not to be seen until its picture is there.
    pub waiting: bool,
    pub bars: bool,
    /// When it was last touched: a video's bars go some time after.
    touched: Instant,
    fingers: Vec<Finger>,
    drag: Option<Drag>,
    near: Option<Near>,
    /// Two fingers: how far apart they were at which zoom, and what of the
    /// photo is between them.
    pinch: Option<(f32, f32, (f32, f32))>,
    /// A double tap on its way: the zoom, what it was on, and where.
    going: Option<(Way, (f32, f32), (f32, f32))>,
    taps: Taps,
    /// The video here is what `Playback` plays.
    pub plays: bool,
    /// The finger on its line, and the part of the way it is at.
    pub scrub: Option<(TouchId, f32)>,
}

/// Where a picture of `width` by `height` goes in the middle of a window, as
/// large as fits: left, top, width and height.
fn fit(width: f32, height: f32, window: (f32, f32)) -> [f32; 4] {
    let scale = (window.0 / width.max(1.)).min(window.1 / height.max(1.));
    let (width, height) = (width * scale, height * scale);
    [(window.0 - width) / 2., (window.1 - height) / 2., width, height]
}

/// The top left corner of a photo of `size`, for what is at `held` of it (in
/// parts of its sides) to be under `finger`: never leaving room at a side it
/// can fill, and in the middle where it can't.
fn place(size: (f32, f32), room: (f32, f32), held: (f32, f32), finger: (f32, f32)) -> (f32, f32) {
    let along = |size: f32, room: f32, held: f32, finger: f32| {
        if size <= room { (room - size) / 2. } else { (finger - held * size).clamp(room - size, 0.0) }
    };
    (along(size.0, room.0, held.0, finger.0), along(size.1, room.1, held.1, finger.1))
}

impl Strip {
    pub fn new(entries: Vec<Entry>, at: usize) -> Self {
        let at = at.min(entries.len().saturating_sub(1));
        Self {
            entries,
            at,
            images: HashMap::new(),
            asked: HashSet::new(),
            sharp: HashSet::new(),
            offset: Way::at(0.0),
            fall: Way::at(0.0),
            waiting: true,
            bars: true,
            touched: Instant::now(),
            fingers: Vec::new(),
            drag: None,
            near: None,
            pinch: None,
            going: None,
            taps: Taps::default(),
            plays: false,
            scrub: None,
        }
    }

    pub fn entry(&self) -> &Entry {
        &self.entries[self.at]
    }

    /// No finger is on it anymore.
    pub fn let_go(&mut self) {
        self.fingers.clear();
        self.drag = None;
        self.pinch = None;
        self.scrub = None;
        self.waiting = false;
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.offset.running(now)
            || self.fall.running(now)
            || self.taps.running(now)
            || self.going.as_ref().is_some_and(|(way, ..)| way.running(now))
    }

    fn near(&self) -> std::ops::Range<usize> {
        self.at.saturating_sub(1)..(self.at + 2).min(self.entries.len())
    }

    /// Where the photo that shows is on the screen `room` without anything
    /// done to it.
    fn base(&self, room: (f32, f32)) -> Option<[f32; 4]> {
        let size = self.images.get(&self.at)?.as_ref().ok()?.size(0);
        Some(fit(size.width.0 as f32, size.height.0 as f32, room))
    }

    /// And where it is.
    fn rect(&self, room: (f32, f32)) -> Option<[f32; 4]> {
        let base = self.base(room)?;
        Some(match self.near {
            Some(Near { zoom, corner }) => [corner.0, corner.1, base[2] * zoom, base[3] * zoom],
            None => base,
        })
    }

    /// What of the photo is under `finger`, in parts of its sides.
    fn under(&self, finger: (f32, f32), room: (f32, f32)) -> Option<(f32, f32)> {
        let [x, y, width, height] = self.rect(room)?;
        Some((((finger.0 - x) / width).clamp(0., 1.), ((finger.1 - y) / height).clamp(0., 1.)))
    }

    fn bring(&mut self, zoom: f32, held: (f32, f32), finger: (f32, f32), room: (f32, f32)) {
        let Some([_, _, width, height]) = self.base(room) else {
            return;
        };
        self.near = (zoom > 1.001)
            .then(|| Near { zoom, corner: place((width * zoom, height * zoom), room, held, finger) });
    }

    fn zoom(&self) -> f32 {
        self.near.map_or(1.0, |near| near.zoom)
    }

    /// Takes out the one at `index`; whether any is left.
    fn remove(&mut self, index: usize) -> bool {
        self.entries.remove(index);
        let shift = |old: usize| if old > index { old - 1 } else { old };
        self.images = self.images.drain().map(|(old, image)| (shift(old), image)).collect();
        // Whatever was on its way is asked for again.
        self.asked = self.images.keys().copied().collect();
        self.at = shift(self.at).min(self.entries.len().saturating_sub(1));
        !self.entries.is_empty()
    }
}

impl Viewer {
    fn strip(&mut self) -> Option<&mut Strip> {
        match &mut self.what {
            Some(What::Strip(strip)) => Some(strip),
            _ => None,
        }
    }

    /// The screen, for what is placed on it.
    fn room(&self) -> (f32, f32) {
        (self.stage.size.0, self.stage.high().0)
    }

    pub(crate) fn opened(&mut self, cx: &mut Context<Self>) {
        if self.strip().is_some_and(|strip| strip.entry().kind == Kind::Video) {
            self.play_here(cx);
        }
        self.load(cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(WAIT).await;
            let _ = this.update(cx, |this, cx| this.grow(cx));
        })
        .detach();
    }

    /// Lets the opened picture come, if it still waits.
    fn grow(&mut self, cx: &mut Context<Self>) {
        if self.strip().is_some_and(|strip| std::mem::take(&mut strip.waiting)) {
            self.way.go(1.0, self.look.tween(moves::SLIDE), Instant::now());
            cx.notify();
        }
    }

    fn play_here(&mut self, cx: &mut Context<Self>) {
        let Some(strip) = self.strip() else {
            return;
        };
        strip.plays = true;
        strip.touched = Instant::now();
        let entry = strip.entry().clone();
        self.playback.update(cx, |playback, cx| playback.play(vec![entry], 0, cx));
        cx.notify();
    }

    /// Reads the picture that shows and those beside it, and drops the rest.
    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(strip) = self.strip() else {
            return;
        };
        let near = strip.near();
        strip.asked.retain(|index| near.contains(index));
        let far: Vec<usize> = strip.images.keys().filter(|index| !near.contains(index)).copied().collect();
        for image in far.iter().filter_map(|index| strip.images.remove(index)).flatten() {
            cx.drop_image(image, None);
        }
        let wanted = [Some(strip.at), strip.at.checked_add(1), strip.at.checked_sub(1)];
        for index in wanted.into_iter().flatten().filter(|index| near.contains(index)) {
            if strip.asked.insert(index) {
                Self::read(strip.entries[index].clone(), false, cx);
            }
        }
        cx.notify();
    }

    fn read(entry: Entry, closer: bool, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let read = entry.clone();
            let whole = cx.background_spawn(async move { pictures::whole(&read, closer) }).await;
            let _ = this.update(cx, |this, cx| {
                let Some(strip) = this.strip() else {
                    return;
                };
                // Swiped past, deleted, or another folder's by now.
                let index = strip.asked.iter().copied().find(|index| strip.entries[*index].path == entry.path);
                let Some(index) = index.filter(|_| whole.is_some() || !closer) else {
                    return;
                };
                let shown = strip.at == index;
                if let Some(Ok(old)) = strip.images.insert(index, whole.ok_or(())) {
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

    /// Reads a photo that is close again, with more in it.
    fn sharpen(&mut self, cx: &mut Context<Self>) {
        let Some(strip) = self.strip().filter(|strip| strip.zoom() > SHARPER) else {
            return;
        };
        let entry = strip.entry().clone();
        let shrunk = matches!(strip.images.get(&strip.at), Some(Ok(image)) if pictures::shrunk(image));
        if shrunk && strip.sharp.insert(entry.path.clone()) {
            Self::read(entry, true, cx);
        }
    }

    /// Lets go of them at `dragged`: to the one `step` further if there is
    /// one, or back into place.
    fn turn(&mut self, step: isize, dragged: f32, cx: &mut Context<Self>) {
        let (tween, width) = (self.look.tween(moves::COME), self.stage.size.0);
        let Some(strip) = self.strip() else {
            return;
        };
        let next = strip.at.checked_add_signed(step).filter(|next| *next < strip.entries.len() && step != 0);
        let mut from = dragged;
        let mut left = None;
        if let Some(next) = next {
            left = std::mem::take(&mut strip.plays).then(|| strip.entry().path.clone());
            let was = strip.entry().path.clone();
            // It is read again if it is looked at from close once more.
            strip.sharp.remove(&was);
            strip.at = next;
            strip.near = None;
            strip.going = None;
            strip.scrub = None;
            strip.taps = Taps::default();
            from += step as f32 * (width + mobile::dp(GAP));
        }
        strip.offset = Way::at(from);
        strip.offset.go(0.0, tween, Instant::now());
        if let Some(left) = left {
            self.stop(&left, cx);
        }
        self.load(cx);
    }

    /// The buttons beside a video's: the one before or after it, which plays
    /// if it is a video. Going back a little way in starts it again.
    pub(crate) fn step(&mut self, step: isize, cx: &mut Context<Self>) {
        let far = self.playback.read(cx).at() > crate::media::AGAIN;
        let first = self.strip().is_none_or(|strip| strip.at == 0);
        if step < 0 && (far || first) {
            return self.playback.update(cx, |playback, cx| playback.go(0.0, cx));
        }
        self.turn(step, 0.0, cx);
        if self.strip().is_some_and(|strip| strip.entry().kind == Kind::Video && !strip.plays) {
            self.play_here(cx);
        }
    }

    pub(crate) fn has_next(&self) -> bool {
        matches!(&self.what, Some(What::Strip(strip)) if strip.at + 1 < strip.entries.len())
    }

    /// Takes `path` out, which was deleted; the next one comes in its place.
    /// Whether anything is left to show.
    pub fn remove(&mut self, path: &std::path::Path, cx: &mut Context<Self>) -> bool {
        let (tween, width) = (self.look.tween(moves::COME), self.stage.size.0);
        let Some(strip) = self.strip() else {
            return false;
        };
        let Some(index) = strip.entries.iter().position(|entry| entry.path == path) else {
            return true;
        };
        // The last one stays to be drawn while it closes.
        if strip.entries.len() == 1 {
            return false;
        }
        let shown = index == strip.at;
        let last = index + 1 == strip.entries.len();
        if let Some(Ok(image)) = strip.images.remove(&index) {
            cx.drop_image(image, None);
        }
        strip.remove(index);
        if shown {
            strip.let_go();
            strip.near = None;
            strip.going = None;
            strip.plays = false;
            let from = width + mobile::dp(GAP);
            strip.offset = Way::at(if last { -from } else { from });
            strip.offset.go(0.0, tween, Instant::now());
            self.stop(path, cx);
        }
        self.load(cx);
        true
    }

    pub(crate) fn follow_strip(&mut self, now: Instant, cx: &mut Context<Self>) {
        let (room, scale) = (self.room(), self.stage.scale);
        let playback = self.playback.read(cx);
        let plays = playback.entry().map(|entry| entry.path.clone());
        let goes = !playback.held() && playback.picture.is_some() && !playback.blind;
        let Some(strip) = self.strip() else {
            return;
        };
        if strip.taps.alone(now) {
            strip.bars = !strip.bars;
            strip.touched = now;
        }
        if let Some((way, held, finger)) = strip.going {
            strip.bring(way.value(now), held, finger, room);
            if !way.running(now) {
                strip.going = None;
            }
        }
        // Something else was started, or it was stopped.
        strip.plays &= plays.is_some_and(|path| path == strip.entry().path);
        if strip.plays && strip.scrub.is_none() {
            if !goes {
                strip.bars = true;
            } else if strip.bars && now.saturating_duration_since(strip.touched) > STAY {
                strip.bars = false;
            }
        }
        if strip.plays {
            let window = ((room.0 * scale) as u32, (room.1 * scale) as u32);
            self.playback.update(cx, |playback, cx| playback.fit(window, cx));
        }
        if self.strip().is_some_and(|strip| strip.pinch.is_none() && strip.going.is_none()) {
            self.sharpen(cx);
        }
    }

    /// Lets the buttons over a video stay a while longer.
    pub(crate) fn touch(&mut self) {
        if let Some(strip) = self.strip() {
            strip.touched = Instant::now();
        }
    }

    /// How high the bar at the bottom is, dp above the gesture bar.
    fn low(&self, strip: &Strip) -> f32 {
        (if strip.plays { LINE } else { 0. }) + if self.tools.row { TOOLS } else { 0. }
    }

    /// Whether a finger that comes down at `at` is for a button.
    fn taken(&self, strip: &Strip, at: (f32, f32)) -> bool {
        let ((width, height), (high, above)) = (self.stage.size, self.stage.high());
        let away = ((at.0 - width / 2.).abs(), (at.1 - (high / 2. - above)).abs());
        if strip.entry().kind == Kind::Video && !strip.plays {
            let start = mobile::dp(START);
            if away.0 < start && away.1 < start {
                return true;
            }
        }
        let low = self.low(strip);
        strip.bars
            && (at.1 < self.stage.status - above + mobile::dp(TOP)
                || low > 0. && at.1 > height - mobile::GESTURE_INSET - mobile::dp(low)
                || strip.plays && away.0 < mobile::dp(BUTTONS) && away.1 < mobile::dp(ROW / 2.))
    }

    /// Follows the fingers on what shows.
    fn fingers(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                window.on_mouse_event(move |event: &TouchEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble
                        && let Some(viewer) = this.upgrade()
                    {
                        viewer.update(cx, |viewer, cx| viewer.finger(event, cx));
                    }
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }

    fn finger(&mut self, event: &TouchEvent, cx: &mut Context<Self>) {
        if !self.touchable() {
            // Whatever came over it has the fingers now.
            if let Some(strip) = self.strip().filter(|strip| !strip.fingers.is_empty()) {
                strip.let_go();
                self.settle(cx);
            }
            return;
        }
        let (room, above) = (self.room(), self.stage.high().1);
        // On the screen, not in the window.
        let on = |at: Point<Pixels>| (f32::from(at.x), f32::from(at.y) + above);
        if event.phase == TouchPhase::Started {
            let at = (f32::from(event.position.x), f32::from(event.position.y));
            let taken = match &self.what {
                Some(What::Strip(strip)) => strip.waiting || strip.fingers.is_empty() && self.taken(strip, at),
                _ => true,
            };
            let Some(strip) = self.strip().filter(|strip| !taken && strip.fingers.len() < 2) else {
                return;
            };
            let (position, since) = (event.position, Instant::now());
            strip.fingers.push(Finger { id: event.id, from: position, at: position, since, moved: false });
            if let [a, b] = &mut strip.fingers[..] {
                (a.moved, b.moved) = (true, true);
                let (a, b) = (on(a.at), on(b.at));
                strip.drag = None;
                strip.going = None;
                let middle = ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
                let held = strip.under(middle, room).filter(|_| strip.entry().kind == Kind::Image);
                strip.pinch = held.map(|held| ((a.0 - b.0).hypot(a.1 - b.1).max(1.), strip.zoom(), held));
                self.settle(cx);
            }
            return;
        }
        let Some(strip) = self.strip() else {
            return;
        };
        let Some(index) = strip.fingers.iter().position(|finger| finger.id == event.id) else {
            return;
        };
        if event.phase == TouchPhase::Moved {
            strip.fingers[index].at = event.position;
            if let [a, b] = &strip.fingers[..] {
                let (a, b) = (on(a.at), on(b.at));
                if let Some((apart, zoom, held)) = strip.pinch {
                    let zoom = (zoom * (a.0 - b.0).hypot(a.1 - b.1) / apart).clamp(1., CLOSEST);
                    strip.bring(zoom, held, ((a.0 + b.0) / 2., (a.1 + b.1) / 2.), room);
                    cx.notify();
                }
                return;
            }
            let finger = &mut strip.fingers[0];
            let (from, at) = (on(finger.from), on(finger.at));
            let (across, down) = (at.0 - from.0, at.1 - from.1);
            if !finger.moved && across.abs().max(down.abs()) > mobile::dp(SLOP) {
                finger.moved = true;
                strip.drag = if strip.near.is_some() {
                    strip.going = None;
                    strip.under(from, room).map(Drag::Over)
                } else if across.abs() > down.abs() {
                    Some(Drag::Across)
                } else {
                    (down > 0.).then_some(Drag::Down)
                };
            }
            match strip.drag {
                Some(Drag::Across) => {
                    let end = if across > 0. { strip.at == 0 } else { strip.at + 1 == strip.entries.len() };
                    strip.offset = Way::at(if end { across * GIVE } else { across });
                }
                Some(Drag::Down) => strip.fall = Way::at(down.max(0.)),
                Some(Drag::Over(held)) => strip.bring(strip.zoom(), held, at, room),
                None => return,
            }
            cx.notify();
            return;
        }
        let finger = strip.fingers.remove(index);
        if let Some(left) = strip.fingers.first_mut() {
            // The other goes on alone, from where it is.
            left.from = left.at;
            let from = on(left.at);
            strip.pinch = None;
            strip.drag = strip.near.and_then(|_| strip.under(from, room)).map(Drag::Over);
            return;
        }
        let ended = event.phase == TouchPhase::Ended;
        let (from, at) = (on(finger.from), on(event.position));
        let (across, down) = (at.0 - from.0, at.1 - from.1);
        match strip.drag.take() {
            Some(Drag::Across) => {
                let step = match across {
                    across if !ended || across.abs() < mobile::dp(SWIPE) => 0,
                    across if across < 0.0 => 1,
                    _ => -1,
                };
                let dragged = strip.offset.value(Instant::now());
                self.turn(step, dragged, cx);
            }
            Some(Drag::Down) if ended && down > mobile::dp(LEAVE) => cx.emit(Event::Back),
            Some(Drag::Down) => self.settle(cx),
            Some(Drag::Over(_)) => {}
            None if ended && !finger.moved && finger.since.elapsed() < 2 * TWICE => self.tap(from, cx),
            None => {}
        }
    }

    /// Puts what was dragged back into its place.
    fn settle(&mut self, cx: &mut Context<Self>) {
        let tween = self.look.tween(moves::COME);
        if let Some(strip) = self.strip() {
            let now = Instant::now();
            for way in [&mut strip.offset, &mut strip.fall] {
                let mut back = Way::at(way.value(now));
                back.go(0.0, tween, now);
                *way = back;
            }
            cx.notify();
        }
    }

    fn tap(&mut self, at: (f32, f32), cx: &mut Context<Self>) {
        let (room, tween, now) = (self.room(), self.look.tween(moves::SLIDE), Instant::now());
        let Some(strip) = self.strip() else {
            return;
        };
        if strip.plays {
            let side = side(at.0, room.0);
            match strip.taps.tap(side, now) {
                Tap::Toggle => {
                    strip.bars = !strip.bars;
                    strip.touched = now;
                }
                Tap::Wait => {}
                Tap::Skip => {
                    strip.bars = false;
                    self.playback.update(cx, |playback, cx| playback.go(playback.at() + side as f64 * SKIP, cx));
                }
            }
        } else if strip.entry().kind == Kind::Image {
            if strip.taps.twice(now)
                && let Some(held) = strip.under(at, room)
            {
                let mut way = Way::at(strip.zoom());
                way.go(if strip.near.is_some() { 1.0 } else { CLOSER }, tween, now);
                strip.going = Some((way, held, at));
            }
        } else {
            strip.bars = !strip.bars;
        }
        cx.notify();
    }

    pub(crate) fn strip_layer(&self, layer: Div, strip: &Strip, there: f32, now: Instant, cx: &mut Context<Self>) -> Div {
        let white = gpui::white();
        let entry = strip.entry();
        let (width, _) = self.stage.size;
        let (high, above) = self.stage.high();
        let middle = high / 2. - above;
        // The status bar's room, for the buttons to stay out of.
        let top = self.stage.status - above;
        // Dragged down, it gives way to what is behind it.
        let fallen = (strip.fall.value(now) / (high * 0.6)).min(1.);
        let bars = self.bars.get(now).map_or(0.0, |(_, bars)| bars) * there * (1. - (fallen * 6.).min(1.));
        let shade = gpui::black().opacity(0.5);
        let video = entry.kind == Kind::Video;
        let start = (video && !strip.plays).then(|| {
            div().absolute().left(px(width / 2. - mobile::dp(36.))).top(px(middle - mobile::dp(36.))).child(
                self.disc("start", Icon::Play, shade, white, white, cx, |this, cx| this.play_here(cx))
                    .opacity(there * (1. - fallen)),
            )
        });
        let fault = strip.plays.then(|| self.fault(cx)).flatten();
        let several = strip.entries.len() > 1;
        layer
            .bg(gpui::black().opacity(there * (1. - 0.8 * fallen)))
            .child(self.fingers(cx))
            .child(self.drawn(strip, there, fallen, now, cx))
            .children(start)
            .children(fault.map(|text| {
                div()
                    .absolute()
                    .left(dp(32.))
                    .right(dp(32.))
                    .top(px(middle + mobile::dp(ROW / 2.)))
                    .text_center()
                    .text_size(sp(14.))
                    .text_color(white.opacity(there))
                    .child(text)
            }))
            .children(strip.taps.sign(now).map(|(skip, shown)| self.skipped(skip, shown * there, (width, high), middle, now)))
            .when(bars > 0.0, |layer| {
                let bar = div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(top + mobile::dp(TOP)))
                    .pt(px(top))
                    .px(dp(4.))
                    .flex()
                    .items_center()
                    .bg(shade)
                    .child(self.asks("viewer-back", Icon::Back, white, cx, |_| Event::Back))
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
                            .when(several, |words| {
                                words.child(
                                    div()
                                        .text_size(sp(12.))
                                        .text_color(white.opacity(0.7))
                                        .child(format!("{} / {}", strip.at + 1, strip.entries.len())),
                                )
                            }),
                    )
                    .when(!self.tools.row && (self.tools.share)(entry), |bar| {
                        bar.child(self.asks("viewer-share", Icon::Share, white, cx, Event::Share))
                    })
                    .child(self.asks("viewer-open", Icon::More, white, cx, Event::OpenWith));
                let low = self.low(strip);
                let scrubbed = strip.scrub.map(|(_, part)| part);
                layer.child(
                    div()
                        .absolute()
                        .inset_0()
                        .opacity(bars)
                        .child(bar)
                        .when(strip.plays, |layer| {
                            layer.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .top(px(middle - mobile::dp(ROW) / 2.))
                                    .h(dp(ROW))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(self.controls(white, shade, white, cx)),
                            )
                        })
                        .when(low > 0., |layer| {
                            layer.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .bottom_0()
                                    .h(px(mobile::GESTURE_INSET + mobile::dp(low)))
                                    .pb(px(mobile::GESTURE_INSET))
                                    .flex()
                                    .flex_col()
                                    .justify_end()
                                    .bg(shade)
                                    .text_color(white)
                                    .when(strip.plays, |bar| {
                                        bar.child(self.progress(scrubbed, white, white.opacity(0.35), cx))
                                    })
                                    .when(self.tools.row, |bar| bar.child(self.tool_row(entry, white, cx))),
                            )
                        }),
                )
            })
    }

    /// The one that shows, and its neighbours while they pass, at `there` of
    /// the way from its thumbnail to the whole screen.
    fn drawn(&self, strip: &Strip, there: f32, fallen: f32, now: Instant, cx: &Context<Self>) -> Div {
        let room = self.room();
        let (_, above) = self.stage.high();
        let offset = strip.offset.value(now);
        let plays = strip.plays.then(|| self.playback.read(cx).picture.clone()).flatten();
        let faces = self.faces.borrow();
        div().absolute().inset_0().overflow_hidden().children(strip.near().filter_map(|index| {
            let shown = index == strip.at;
            // Its neighbours are out of sight but for a swipe.
            if !shown && (there < 1.0 || offset == 0.0) {
                return None;
            }
            let left = offset + (index as f32 - strip.at as f32) * (room.0 + mobile::dp(GAP));
            let image = match (plays.as_ref().filter(|_| shown), strip.images.get(&index)) {
                (Some(playing), _) => playing,
                (None, Some(Ok(image))) => image,
                (None, failed) => {
                    // A video says itself why it does not play.
                    let words = failed.filter(|_| strip.entries[index].kind == Kind::Image);
                    return Some(
                        div()
                            .absolute()
                            .left(px(left))
                            .top_0()
                            .w(px(room.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(gpui::white().opacity(there))
                            .text_size(sp(14.))
                            .children(words.map(|_| tr("This picture can't be shown"))),
                    );
                }
            };
            let size = image.size(0);
            let mut whole = fit(size.width.0 as f32, size.height.0 as f32, room);
            if shown && let Some(rect) = strip.near.and_then(|_| strip.rect(room)) {
                whole = rect;
            }
            whole[1] -= above;
            if shown && fallen > 0. {
                let small = 1. - 0.4 * fallen;
                whole[0] += whole[2] * (1. - small) / 2.;
                whole[1] += whole[3] * (1. - small) / 2. + strip.fall.value(now);
                whole[2] *= small;
                whole[3] *= small;
            }
            let face = faces.of(&strip.entries[index].path).filter(|_| there < 1.0);
            let (rect, round, solid) = match face {
                Some(face) => {
                    let rect: [f32; 4] = std::array::from_fn(|side| lerp(face[side], whole[side], there));
                    (rect, face[2] * faces.round * (1. - there), 1.0)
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

    /// A button that asks something of whoever has the viewer, about what
    /// shows.
    pub(crate) fn asks(
        &self,
        id: &'static str,
        glyph: Icon,
        ink: Hsla,
        cx: &mut Context<Self>,
        event: impl Fn(Entry) -> Event + 'static,
    ) -> Stateful<Div> {
        button(id, glyph, ink, &self.pulse).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.pulse.go(id, &this.look);
            this.ask(&event, cx);
        }))
    }

    fn ask(&mut self, event: &impl Fn(Entry) -> Event, cx: &mut Context<Self>) {
        let entry = match &self.what {
            Some(What::Strip(strip)) => strip.entry().clone(),
            Some(What::Song { entry, .. }) => entry.clone(),
            None => return,
        };
        let event = event(entry);
        // A video waits while something else is looked at.
        if !matches!(event, Event::Back) {
            self.look_away(cx);
        }
        cx.emit(event);
        cx.notify();
    }

    fn tool_row(&self, entry: &Entry, ink: Hsla, cx: &mut Context<Self>) -> Div {
        let tool = |id: &'static str, glyph, label: &'static str, event: fn(Entry) -> Event, cx: &mut Context<Self>| {
            div()
                .id(id)
                .relative()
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
                    this.ask(&event, cx);
                }))
                .child(
                    div().relative().size(dp(24.)).children(self.pulse.ring(id, 24., ink)).child(icon(glyph, dp(24.), ink)),
                )
                .child(div().text_size(sp(12.)).child(tr(label)))
        };
        div()
            .flex_none()
            .h(dp(TOOLS))
            .flex()
            .when((self.tools.share)(entry), |row| row.child(tool("tool-share", Icon::Share, "Share", Event::Share, cx)))
            .child(tool("tool-details", Icon::Info, "Details", Event::Details, cx))
            .child(tool("tool-delete", Icon::Delete, "Delete", Event::Delete, cx))
    }

    /// The sign of a skip: a round part of the side that was tapped, with
    /// arrows and how far it went in all.
    fn skipped(&self, skip: Skip, shown: f32, (wide, high): (f32, f32), middle: f32, now: Instant) -> Div {
        let white = gpui::white();
        let across = wide * 0.4;
        let round = high.max(wide) * 1.2;
        let back = skip.side < 0;
        // Each tap lights it up again.
        let fresh = 1. - (now.saturating_duration_since(skip.last).as_secs_f32() / 0.3).min(1.);
        let step = now.saturating_duration_since(skip.since).as_secs_f32() / 0.2;
        let arrows = (0..3).map(|index| {
            let turn = if back { 2 - index } else { index };
            let lit = 1. - ((step - turn as f32).rem_euclid(4.) / 3.).min(1.);
            let arrow = icon(Icon::Play, dp(20.), white.opacity(0.25 + 0.75 * lit));
            if back { arrow.with_transformation(Transformation::rotate(percentage(0.5))) } else { arrow }
        });
        let words = fill("{seconds} seconds", &[("seconds", &skip.seconds.to_string())]);
        let disc = div()
            .absolute()
            .top(px(middle - round / 2.))
            .size(px(round))
            .rounded_full()
            .bg(white.opacity(0.14 + 0.14 * fresh));
        let sign = div()
            .absolute()
            .top(px(middle - mobile::dp(24.)))
            .w(px(across * 0.92))
            .flex()
            .flex_col()
            .items_center()
            .gap(dp(4.))
            .text_color(white)
            .text_size(sp(14.))
            .font_weight(weight(FontWeight::MEDIUM))
            .child(div().flex().children(arrows))
            .child(words);
        let (disc, sign) = if back {
            (disc.left(px(across - round)), sign.left_0())
        } else {
            (disc.right(px(across - round)), sign.right_0())
        };
        div().absolute().inset_0().overflow_hidden().opacity(shown).child(disc).child(sign)
    }

    /// Why it can't be played, if it can't.
    pub(crate) fn fault(&self, cx: &Context<Self>) -> Option<String> {
        let playback = self.playback.read(cx);
        let codec = playback.info.iter().flatten().find_map(|info| Some(info.video.as_ref()?.codec.to_uppercase()));
        match codec {
            Some(codec) if playback.blind => {
                Some(fill("This phone can't show {codec} videos yet", &[("codec", &codec)]))
            }
            _ => playback.failed.then(|| tr("This file can't be played").to_owned()),
        }
    }

    pub(crate) fn accent(&self) -> Hsla {
        solid(self.look.accent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(count: usize, at: usize) -> Strip {
        let entry = |index: usize| Entry {
            path: format!("/{index}").into(),
            name: index.to_string(),
            kind: Kind::Image,
            size: 1,
            modified: std::time::SystemTime::UNIX_EPOCH,
            hidden: false,
            link: false,
        };
        Strip::new((0..count).map(entry).collect(), at)
    }

    #[test]
    fn a_picture_fits_in_the_middle() {
        assert_eq!(fit(200., 100., (100., 200.)), [0., 75., 100., 50.]);
        assert_eq!(fit(50., 100., (100., 100.)), [25., 0., 50., 100.]);
    }

    #[test]
    fn what_is_held_stays_under_the_finger_and_no_side_is_left_empty() {
        let room = (100., 200.);
        // Taller than the screen by now, and still not as wide: in the middle.
        assert_eq!(place((80., 400.), room, (0.5, 0.5), (50., 100.)), (10., -100.));
        assert_eq!(place((200., 400.), room, (0.5, 0.25), (50., 100.)), (-50., 0.));
        assert_eq!(place((200., 400.), room, (0., 0.), (90., 190.)), (0., 0.));
        assert_eq!(place((200., 400.), room, (1., 1.), (10., 10.)), (-100., -200.));
    }

    #[test]
    fn the_one_after_a_deleted_one_takes_its_place() {
        let mut strip = strip(4, 1);
        strip.images = [(0, Err(())), (2, Err(()))].into();
        strip.asked = [0, 1, 2].into();
        assert!(strip.remove(1));
        assert_eq!((strip.at, strip.entry().name.as_str()), (1, "2"));
        // What was read stays with its picture; the rest is asked for anew.
        assert!(strip.images.contains_key(&1) && !strip.images.contains_key(&2));
        assert_eq!(strip.asked, [0, 1].into());
        strip.at = 2;
        assert!(strip.remove(2));
        assert_eq!(strip.entry().name, "2");
    }
}
