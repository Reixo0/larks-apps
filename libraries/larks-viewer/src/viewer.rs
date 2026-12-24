//! The viewer: photos and videos in a strip, a swipe apart, or a song on a
//! page of its own, over the whole window. It is a view of its own; whoever
//! has it draws it over the rest, says what to open, and hears of `Event`s.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use gpui::{Bounds, Context, Entity, EventEmitter, IntoElement, Pixels, Render, Subscription, Window, div, prelude::*, px};
use larks_look::{Look, mobile};

use crate::Pulse;
use crate::entries::{Entry, Kind};
use crate::media::{self, Playback};
use crate::moves::{self, Shown, Way};
use crate::strip::Strip;

/// What is asked of whoever has the viewer.
#[derive(Clone, Debug)]
pub enum Event {
    /// Its own way out was taken; `close` it then.
    Back,
    Share(Entry),
    OpenWith(Entry),
    Details(Entry),
    Delete(Entry),
}

/// What the viewer offers to do with what it shows.
pub struct Tools {
    pub share: Rc<dyn Fn(&Entry) -> bool>,
    /// A row of them at the bottom, with details and deleting.
    pub row: bool,
}

/// Where the thumbnails of a page are, for a picture to grow out of and go
/// back to, and how round they are, of their width.
#[derive(Default)]
pub struct Faces {
    now: HashMap<PathBuf, Bounds<Pixels>>,
    last: HashMap<PathBuf, Bounds<Pixels>>,
    pub round: f32,
}

impl Faces {
    /// To be called as the page is drawn anew, before any `insert`.
    pub fn turn(&mut self) {
        self.last = std::mem::take(&mut self.now);
    }

    pub fn insert(&mut self, path: PathBuf, bounds: Bounds<Pixels>) {
        self.now.insert(path, bounds);
    }

    pub(crate) fn of(&self, path: &Path) -> Option<[f32; 4]> {
        let face = self.last.get(path)?;
        Some([face.origin.x, face.origin.y, face.size.width, face.size.height].map(f32::from))
    }
}

pub(crate) enum What {
    Strip(Strip),
    Song { entry: Entry, scrub: Option<(gpui::TouchId, f32)> },
}

/// The window, and the screen it is on.
#[derive(Default)]
pub(crate) struct Stage {
    pub size: (f32, f32),
    pub scale: f32,
    /// The window when it leaves the status bar free, and how high that is.
    bare: (f32, f32),
    pub status: f32,
}

impl Stage {
    fn measure(&mut self, size: (f32, f32), scale: f32, full: bool) {
        self.size = size;
        self.scale = scale;
        if !full {
            // Until it is known, a phone's is taken to be Larks's.
            if self.bare == (0.0, 0.0) && size.0 < size.1 * 0.7 && size.0 < 700.0 {
                self.status = mobile::STATUS_STRIP;
            }
            self.bare = size;
        } else if self.bare.0 == size.0 && size.1 > self.bare.1 {
            self.status = size.1 - self.bare.1;
        }
    }

    /// How high the screen is, and how much of it is above the window. What
    /// is placed by it does not move when the window comes to cover it all.
    pub fn high(&self) -> (f32, f32) {
        let above = if self.bare == self.size { self.status } else { 0.0 };
        (self.size.1 + above, above)
    }
}

pub struct Viewer {
    pub(crate) look: Look,
    pub(crate) playback: Entity<Playback>,
    pub(crate) what: Option<What>,
    /// On its way out.
    gone: Option<What>,
    pub(crate) way: Way,
    pub(crate) bars: Shown<()>,
    pub(crate) pulse: Pulse,
    pub(crate) faces: Rc<RefCell<Faces>>,
    pub(crate) stage: Stage,
    /// Whether the window was made to cover the status bar.
    full: bool,
    /// Something lies over it, which touches are for.
    blocked: bool,
    pub(crate) tools: Tools,
    _changes: Subscription,
}

impl EventEmitter<Event> for Viewer {}

impl Viewer {
    pub fn new(look: Look, tools: Tools, cx: &mut Context<Self>) -> Self {
        let playback = media::playback(cx);
        Self {
            look,
            _changes: cx.observe(&playback, |_, _, cx| cx.notify()),
            playback,
            what: None,
            gone: None,
            way: Way::at(0.0),
            bars: Shown::new(),
            pulse: Pulse::default(),
            faces: Rc::default(),
            stage: Stage::default(),
            full: false,
            blocked: false,
            tools,
        }
    }

    pub fn faces(&self) -> Rc<RefCell<Faces>> {
        self.faces.clone()
    }

    pub fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        self.look = look;
        cx.notify();
    }

    /// Says whether something lies over it.
    pub fn block(&mut self, blocked: bool) {
        self.blocked = blocked;
    }

    pub(crate) fn touchable(&self) -> bool {
        !self.blocked
    }

    pub fn is_open(&self) -> bool {
        self.what.is_some()
    }

    /// The one that shows.
    pub fn showing(&self) -> Option<&Entry> {
        match self.what.as_ref()? {
            What::Strip(strip) => Some(strip.entry()),
            What::Song { entry, .. } => Some(entry),
        }
    }

    /// Whether it covers all there is.
    fn covers(&self, now: Instant) -> bool {
        self.what.is_some() && !self.way.running(now) && self.way.value(now) == 1.0
    }

    /// Shows the pictures and videos of `entries`, the one at `at` first. A
    /// video that is opened plays.
    pub fn open(&mut self, entries: Vec<Entry>, at: usize, cx: &mut Context<Self>) {
        self.drop_all(cx);
        self.way = Way::at(0.0);
        self.what = Some(What::Strip(Strip::new(entries, at)));
        self.opened(cx);
    }

    /// Shows the page of `song`, which `Playback` plays.
    pub fn open_song(&mut self, song: Entry, cx: &mut Context<Self>) {
        self.drop_all(cx);
        self.what = Some(What::Song { entry: song, scrub: None });
        self.way = Way::at(0.0);
        self.way.go(1.0, self.look.tween(moves::SLIDE), Instant::now());
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        let Some(mut what) = self.what.take() else {
            return;
        };
        if let What::Strip(strip) = &mut what {
            strip.let_go();
        }
        self.way.go(0.0, self.look.tween(moves::COME), Instant::now());
        let older = self.gone.replace(what);
        self.end(older, cx);
        cx.notify();
    }

    /// The window is out of sight: a video waits, a song plays on.
    pub fn look_away(&mut self, cx: &mut Context<Self>) {
        if self.video().is_some() {
            self.playback.update(cx, |playback, cx| playback.hold(true, cx));
        }
    }

    fn drop_all(&mut self, cx: &mut Context<Self>) {
        let (what, gone) = (self.what.take(), self.gone.take());
        self.end(what, cx);
        self.end(gone, cx);
    }

    /// Lets go of what is out of sight: a video ends with it.
    fn end(&mut self, what: Option<What>, cx: &mut Context<Self>) {
        let Some(What::Strip(strip)) = what else {
            return;
        };
        if strip.plays {
            self.stop(&strip.entry().path, cx);
        }
        for image in strip.images.into_values().flatten() {
            cx.drop_image(image, None);
        }
    }

    /// Stops the video at `path`, if it is what plays.
    pub(crate) fn stop(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.playback.update(cx, |playback, cx| {
            if playback.entry().is_some_and(|plays| plays.kind == Kind::Video && plays.path == path) {
                playback.close(cx);
            }
        });
    }

    /// The video that plays in it.
    pub(crate) fn video(&self) -> Option<&Entry> {
        match &self.what {
            Some(What::Strip(strip)) if strip.plays => Some(strip.entry()),
            _ => None,
        }
    }

    fn follow(&mut self, now: Instant, cx: &mut Context<Self>) {
        let mut over = false;
        match &mut self.what {
            Some(What::Song { entry, .. }) => match self.playback.read(cx).entry() {
                // The next song took its place, or it was stopped from the shade.
                Some(plays) if plays.path != entry.path => *entry = plays.clone(),
                Some(_) => {}
                None => over = true,
            },
            Some(What::Strip(_)) => self.follow_strip(now, cx),
            None => {}
        }
        if over {
            self.close(cx);
        }
        let bars = matches!(&self.what, Some(What::Strip(strip)) if strip.bars);
        self.bars.follow(bars.then_some(()), &self.look, (moves::COME, moves::GO), now);
        if self.gone.is_some() && !self.way.running(now) {
            let gone = self.gone.take();
            self.end(gone, cx);
        }
    }

    fn animating(&self, now: Instant) -> bool {
        self.way.running(now)
            || self.bars.way.running(now)
            || self.pulse.running(now)
            || matches!(&self.what, Some(What::Strip(strip)) if strip.animating(now))
    }

    /// What it asks of the window: the whole screen once it is there, so the
    /// bars come and go over it, and that it stays on for a video.
    fn watch_window(&mut self, window: &Window, now: Instant, cx: &mut Context<Self>) {
        window.keep_screen_on(self.video().is_some() && !self.playback.read(cx).held());
        let full = matches!(self.what, Some(What::Strip(_))) && self.covers(now);
        if full != self.full {
            self.full = full;
            if window.is_fullscreen() != full {
                window.toggle_fullscreen();
            }
        }
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let size = window.viewport_size();
        let size = (f32::from(size.width), f32::from(size.height));
        self.stage.measure(size, window.scale_factor(), window.is_fullscreen());
        self.follow(now, cx);
        self.watch_window(window, now, cx);
        if self.animating(now) {
            window.request_animation_frame();
        }
        let live = self.what.is_some();
        let Some(what) = self.what.as_ref().or(self.gone.as_ref()) else {
            return div().absolute();
        };
        let there = self.way.value(now);
        let layer = div().absolute().inset_0().occlude();
        let layer = match what {
            What::Strip(strip) if strip.waiting => layer,
            What::Strip(strip) => self.strip_layer(layer, strip, there, now, cx),
            // Rises from the bar it comes from.
            What::Song { scrub, .. } => layer
                .top(px(size.1 * (1. - there)))
                .bottom(px(-size.1 * (1. - there)))
                .child(self.song(scrub.map(|(_, part)| part), size, cx)),
        };
        // What leaves is not touched anymore.
        layer.when(!live, |layer| layer.child(div().absolute().inset_0().occlude()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_covers_the_status_bar_stays_in_place() {
        let mut stage = Stage::default();
        stage.measure((600., 1300.), 2., false);
        assert_eq!(stage.high(), (1300. + mobile::STATUS_STRIP, mobile::STATUS_STRIP));
        stage.measure((600., 1340.), 2., true);
        assert_eq!((stage.high(), stage.status), ((1340., 0.), 40.));
        stage.measure((600., 1300.), 2., false);
        assert_eq!(stage.high(), (1340., 40.));
        // On a monitor nothing is taken to be above it.
        let mut wide = Stage::default();
        wide.measure((1200., 800.), 1., false);
        assert_eq!(wide.high(), (800., 0.));
    }

    #[test]
    fn faces_are_those_of_the_last_drawing() {
        let mut faces = Faces::default();
        let bounds = Bounds::new(gpui::point(px(1.), px(2.)), gpui::size(px(3.), px(4.)));
        faces.insert("/a".into(), bounds);
        assert!(faces.of(Path::new("/a")).is_none());
        faces.turn();
        assert_eq!(faces.of(Path::new("/a")), Some([1., 2., 3., 4.]));
        faces.turn();
        assert!(faces.of(Path::new("/a")).is_none());
    }
}
