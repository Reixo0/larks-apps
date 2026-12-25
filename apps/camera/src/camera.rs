//! The Camera window. A camera is judged on its picture, so it keeps to
//! Larks's mobile materials (larks/docs/MOBILE_APP_MATERIALS.md) as an
//! opaque window: always the dark palette on black, raised islands for the
//! controls, glass only over its own picture. The preview is centred, the
//! top pill holds the timer and the grid, the lenses sit on the preview, and
//! the last photo, the shutter and the camera switch are centred under it.
//! The last photo opens in the app for photos, Gallery.

use larks_look::words::{fill, tr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use larks_look::mobile::GESTURE_INSET;
use larks_look::{Appearance, INSET, Look, SettingsWatch, Tween, decelerate, floating, motion, palette};
use larks_look_gpui::{weight, sp, Icon, Toast, chip, color, dp, icon, island, solid};
use gpui::{
    App, AsyncApp, AsyncWindowContext, ClickEvent, Context, DispatchPhase, FocusHandle, Focusable, Font, FontWeight,
    ObjectFit, RenderImage, SharedString, Stateful, Subscription, Task, TouchEvent, TouchId, TouchPhase, Transformation,
    WeakEntity, Window, actions, canvas, div, img, prelude::*, px, radians, relative,
};

use braun::client::Info;
use braun::proto::Flash;

use crate::engine::{Command, Commands, Event, Facing};
use crate::library;
use crate::zoom;

actions!(camera, [Back]);

/// The top pill, which holds the timer and the grid, dp.
const BAR: f32 = 44.0;
/// The shutter: a ring, a gap and the release disc, dp.
const SHUTTER: f32 = 80.0;
const RING: f32 = 4.0;
const RELEASE: f32 = 64.0;
const RELEASE_PRESSED: f32 = 56.0;
const RELEASE_BUSY: f32 = 44.0;
/// The stop square the shutter shows during the timer, dp.
const STOP: f32 = 26.0;
/// The last photo and the camera switch, dp.
const SIDE: f32 = 52.0;
const SIDE_RADIUS: f32 = 12.0;
const ICON: f32 = 24.0;
/// Room under the preview for a chip above the shutter, dp.
const CHIP_ROOM: f32 = 30.0;
/// The lens buttons on the preview, dp, and their glass.
const ZOOM: f32 = 38.0;
const ZOOM_TINT: f32 = 0.35;
/// The crops each way's own camera offers.
const ZOOMS: [f32; 2] = [1.0, 2.0];
/// The timer's choices, seconds; 0 is off.
const TIMERS: [u32; 3] = [0, 3, 10];
/// The last photo grows from this part of its size when a photo is saved.
const ARRIVAL_FROM: f32 = 0.5;
/// The focus mark, dp: it lands this much larger and settles.
const MARK: f32 = 64.0;
const MARK_LAND: f32 = 1.3;
/// How long it and the brightness beside it stay after they were touched, and
/// how much of that they take to go.
const MARK_FOR: Duration = Duration::from_millis(3000);
const MARK_GOES: Duration = Duration::from_millis(300);
/// The brightness: a line beside the mark, dp, with a sun on it, which a
/// finger moves up and down anywhere on the preview.
const BIAS_LINE: f32 = 132.0;
const SUN: f32 = 22.0;
/// The most stops brighter or darker, and how far a finger goes for them, dp.
const BIAS: f32 = 2.0;
const BIAS_REACH: f32 = 160.0;
/// How far a finger moves before it is a drag, dp.
const SLOP: f32 = 8.0;
/// The rule-of-thirds lines.
const GRID_ALPHA: f32 = 0.4;
/// Tint over the blurred last frame while the camera opens.
const OPENING_TINT: f32 = 0.35;
/// The preview blinks dark this deep when the burst starts.
const BLINK: f32 = 0.75;
/// One turn of the developing arc.
const SPIN: Duration = Duration::from_millis(900);

enum State {
    Opening,
    Live,
    Failed(SharedString),
}

struct Mark {
    x: f32,
    y: f32,
    /// When it was last touched.
    at: Instant,
    settle: Tween,
}

/// A finger on the preview.
struct Finger {
    id: TouchId,
    from: (f32, f32),
    at: (f32, f32),
}

/// What the fingers on the preview do.
#[derive(Clone, Copy, PartialEq)]
enum Doing {
    Nothing,
    /// The brightness, from what it was.
    Bias(f32),
    /// The zoom: how far apart they were and what it was.
    Pinch(f32, f32),
}

pub struct Camera {
    look: Look,
    font: Font,
    focus_handle: FocusHandle,
    commands: Commands,
    library: async_channel::Sender<PathBuf>,
    /// The window can be seen; Larks suspends it otherwise.
    shown: bool,
    /// What the camera was last told: closed (true) or open.
    closed: bool,

    /// The cameras braun offers.
    cameras: Vec<Info>,
    /// The camera open or opening.
    camera: Option<String>,
    facing: Facing,
    /// How many times as tall as it is wide the open camera's frame is,
    /// upright.
    aspect: f32,
    /// The open camera can focus.
    lens: bool,
    state: State,
    preview: Option<Arc<RenderImage>>,
    /// The main camera's zoom that shows the same.
    zoom: f32,
    /// How much of the open camera's frame that crops.
    crop: f32,
    /// Stops brighter than metered.
    bias: f32,
    /// The crop or the brightness the camera has yet to hear of.
    stale: bool,
    fingers: Vec<Finger>,
    doing: Doing,
    flash_mode: Flash,
    grid: bool,
    /// Seconds the timer waits; 0 is off.
    timer: u32,
    /// When the timer takes the photo.
    countdown: Option<Instant>,
    _countdown: Option<Task<()>>,
    /// The burst is being taken.
    capturing: bool,
    /// Photos being developed.
    developing: usize,
    flash: Option<Tween>,
    mark: Option<Mark>,
    /// The switch's half turn when the cameras change.
    turn: Option<Tween>,
    /// The last photo growing into its place when it is saved.
    arrival: Option<Tween>,
    /// A photo was taken whose thumbnail has yet to come in.
    arriving: bool,
    toast: Option<Toast>,

    /// The last photo, and its thumbnail once it is there.
    last: Option<PathBuf>,
    thumbnail: Option<(PathBuf, Arc<RenderImage>)>,

    _events: Task<()>,
    _loaded: Task<()>,
    _settings: Task<()>,
    _visibility: Subscription,
}

impl Focusable for Camera {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// Larks's look as the camera wears it: dark and opaque whatever the
/// appearance, so nothing but the picture colours what is seen.
fn camera_look() -> Look {
    let mut look = Look::load();
    look.appearance = Appearance::Dark;
    look.palette = palette::DARK;
    look.window_alpha = 1.0;
    look.panel_alpha = 1.0;
    look
}

impl Camera {
    pub fn new(
        commands: Commands,
        events: async_channel::Receiver<Event>,
        library: async_channel::Sender<PathBuf>,
        loaded: async_channel::Receiver<(PathBuf, Arc<RenderImage>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let look = camera_look();
        let mut camera = Self {
            font: gpui::font(look.font_family(&cx.text_system().all_font_names())),
            look,
            focus_handle: cx.focus_handle(),
            commands,
            library,
            shown: true,
            closed: false,
            cameras: Vec::new(),
            camera: None,
            facing: Facing::Back,
            aspect: 4.0 / 3.0,
            lens: false,
            state: State::Opening,
            preview: None,
            zoom: 1.0,
            crop: 1.0,
            bias: 0.0,
            stale: false,
            fingers: Vec::new(),
            doing: Doing::Nothing,
            flash_mode: Flash::Off,
            grid: false,
            timer: 0,
            countdown: None,
            _countdown: None,
            capturing: false,
            developing: 0,
            flash: None,
            mark: None,
            turn: None,
            arrival: None,
            arriving: false,
            toast: None,
            last: None,
            thumbnail: None,
            _events: cx.spawn_in(window, async move |this, cx| Self::follow(this, events, cx).await),
            _loaded: cx.spawn_in(window, async move |this, cx| Self::follow_library(this, loaded, cx).await),
            _settings: cx.spawn(async move |this, cx| Self::follow_settings(this, cx).await),
            // Larks suspends a window no one can see; the camera closes
            // with it.
            _visibility: cx.observe_window_visibility(window, |this, visibility, window, cx| {
                this.shown = visibility.is_visible();
                this.fingers.clear();
                this.doing = Doing::Nothing;
                if this.shown {
                    // The last photo may have been deleted meanwhile.
                    this.find_last(window, cx);
                } else {
                    this.cancel_countdown();
                }
                this.sync_camera();
            }),
        };
        camera.find_last(window, cx);
        camera
    }

    async fn follow(this: WeakEntity<Self>, events: async_channel::Receiver<Event>, cx: &mut AsyncWindowContext) {
        while let Ok(event) = events.recv().await {
            if this
                .update_in(cx, |view, window, cx| view.event(event, window, cx))
                .is_err()
            {
                return;
            }
        }
    }

    async fn follow_library(
        this: WeakEntity<Self>,
        loaded: async_channel::Receiver<(PathBuf, Arc<RenderImage>)>,
        cx: &mut AsyncWindowContext,
    ) {
        while let Ok((path, image)) = loaded.recv().await {
            if this
                .update_in(cx, |view, window, cx| view.loaded(path, image, window, cx))
                .is_err()
            {
                return;
            }
        }
    }

    /// Takes Larks's look afresh whenever its settings change.
    async fn follow_settings(this: WeakEntity<Self>, cx: &mut AsyncApp) {
        let mut watch = match SettingsWatch::new() {
            Ok(watch) => watch,
            Err(error) => return eprintln!("camera: following Larks's settings: {error}"),
        };
        loop {
            if let Err(error) = watch.changed().await {
                return eprintln!("camera: following Larks's settings: {error}");
            }
            let look = cx.background_spawn(async { camera_look() }).await;
            let taken = this.update(cx, |view, cx| {
                view.font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
                view.look = look;
                cx.notify();
            });
            if taken.is_err() {
                return;
            }
        }
    }

    fn event(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            // Opening lasts until the first frame: the last frame shown
            // stays blurred until then.
            Event::Cameras(cameras) => {
                // The camera thread opens the main back camera until told
                // otherwise.
                if self.camera.is_none() {
                    self.camera = Facing::Back.camera(&cameras).map(|camera| camera.id.clone());
                }
                self.cameras = cameras;
            }
            Event::Opened { id, aspect, lens } => {
                if let Some(camera) = self.cameras.iter().find(|camera| camera.id == id) {
                    self.facing = Facing::of(camera);
                }
                self.camera = Some(id);
                self.aspect = aspect;
                self.lens = lens;
            }
            Event::Preview(image) => {
                if let Some(old) = self.preview.replace(image) {
                    let _ = window.drop_image(old);
                }
                self.state = State::Live;
                self.tell();
            }
            Event::Captured => self.capturing = false,
            Event::Saved(path) => {
                self.developing = self.developing.saturating_sub(1);
                self.last = Some(path.clone());
                let _ = self.library.try_send(path);
                self.arriving = true;
            }
            Event::PhotoFailed(error) => {
                self.capturing = false;
                self.developing = self.developing.saturating_sub(1);
                self.note(error);
            }
            Event::Failed(error) => self.state = State::Failed(error.into()),
        }
        cx.notify();
    }

    fn loaded(&mut self, path: PathBuf, image: Arc<RenderImage>, window: &mut Window, cx: &mut Context<Self>) {
        // A newer photo's may be on its way.
        let old = if self.last.as_ref() == Some(&path) {
            if std::mem::take(&mut self.arriving) {
                self.arrival = Some(self.look.tween(motion::NEW_MESSAGE));
            }
            self.thumbnail.replace((path, image)).map(|(_, old)| old)
        } else {
            Some(image)
        };
        if let Some(old) = old {
            let _ = window.drop_image(old);
        }
        cx.notify();
    }

    /// Looks for the last photo there is, and has its thumbnail made.
    fn find_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.last = library::newest();
        if self.thumbnail.as_ref().map(|(path, _)| path) == self.last.as_ref() {
            return;
        }
        match &self.last {
            Some(path) => drop(self.library.try_send(path.clone())),
            None => {
                if let Some((_, old)) = self.thumbnail.take() {
                    let _ = window.drop_image(old);
                }
            }
        }
        cx.notify();
    }

    /// Opens the last photo in the app for photos.
    fn open_last(&mut self, cx: &mut Context<Self>) {
        self.cancel_countdown();
        if let Some(path) = &self.last {
            cx.open_url(&library::address(path));
        }
        cx.notify();
    }

    fn note(&mut self, text: impl Into<SharedString>) {
        self.toast = Some(Toast::new(&self.look, text, "Camera"));
    }

    /// Opens the camera while the window is seen, and closes it otherwise.
    fn sync_camera(&mut self) {
        let closed = !self.shown;
        if closed != self.closed && self.commands.try_send(Command::Hide(closed)).is_ok() {
            self.closed = closed;
            if !closed {
                self.state = State::Opening;
            }
        }
    }

    /// The shutter: the photo now, or after the timer; during the timer, a
    /// stop.
    fn release(&mut self, cx: &mut Context<Self>) {
        if self.countdown.is_some() {
            self.cancel_countdown();
            cx.notify();
        } else if self.timer > 0 {
            if matches!(self.state, State::Live) && !self.capturing {
                self.start_countdown(cx);
            }
        } else {
            self.shoot(cx);
        }
    }

    fn start_countdown(&mut self, cx: &mut Context<Self>) {
        self.countdown = Some(Instant::now() + Duration::from_secs(self.timer.into()));
        self._countdown = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(100)).await;
                let waiting = this.update(cx, |view, cx| {
                    let Some(end) = view.countdown else {
                        return false;
                    };
                    cx.notify();
                    if Instant::now() < end {
                        return true;
                    }
                    view.countdown = None;
                    view.shoot(cx);
                    false
                });
                if !matches!(waiting, Ok(true)) {
                    return;
                }
            }
        }));
        cx.notify();
    }

    fn cancel_countdown(&mut self) {
        self.countdown = None;
        self._countdown = None;
    }

    fn shoot(&mut self, cx: &mut Context<Self>) {
        if self.capturing || !matches!(self.state, State::Live) {
            return;
        }
        self.tell();
        if self.commands.try_send(Command::Shoot).is_ok() {
            self.capturing = true;
            self.developing += 1;
            self.flash = Some(self.look.tween(motion::OUT));
            cx.notify();
        }
    }

    /// Turns to the other way's own camera.
    fn switch(&mut self, cx: &mut Context<Self>) {
        let next = self.facing.other();
        let Some(id) = next.camera(&self.cameras).map(|camera| camera.id.clone()) else {
            return;
        };
        if self.open(id) {
            self.facing = next;
            self.zoom = 1.0;
            self.crop = 1.0;
            self.stale = true;
            self.turn = Some(self.look.tween(motion::SLIDE));
            cx.notify();
        }
    }

    /// Opens camera `id`, unless a burst is being taken; true if asked.
    fn open(&mut self, id: String) -> bool {
        if self.capturing || self.commands.try_send(Command::Open(id.clone())).is_err() {
            return false;
        }
        self.camera = Some(id);
        self.state = State::Opening;
        self.mark = None;
        // Another camera, another picture: metered as it is.
        self.bias = 0.0;
        self.stale = true;
        true
    }

    /// Tells the camera the crop and the brightness, if it has not heard:
    /// once a frame, for a finger changes them far more often.
    fn tell(&mut self) {
        if self.stale
            && self.commands.try_send(Command::Zoom(self.crop)).is_ok()
            && self.commands.try_send(Command::Bias(self.bias)).is_ok()
        {
            self.stale = false;
        }
    }

    /// The cameras facing this way to zoom with, and the main camera's zoom
    /// that shows all of each: this way's own first, then each other the
    /// device places against the main one.
    fn cameras_to_zoom(&self) -> Vec<(String, f32)> {
        let Some(own) = self.facing.camera(&self.cameras) else {
            return Vec::new();
        };
        let mut cameras = vec![(own.id.clone(), own.zoom.unwrap_or(1.0))];
        cameras.extend(
            self.facing
                .cameras(&self.cameras)
                .filter(|camera| camera.id != own.id)
                .filter_map(|camera| Some((camera.id.clone(), camera.zoom?))),
        );
        cameras
    }

    /// The zooms with a button, least first: this way's own camera at each
    /// of `ZOOMS` and each other's own.
    fn buttons(&self) -> Vec<f32> {
        let cameras = self.cameras_to_zoom();
        let Some(((_, own), others)) = cameras.split_first() else {
            return Vec::new();
        };
        let mut zooms: Vec<f32> = ZOOMS.iter().map(|crop| own * crop).collect();
        zooms.extend(others.iter().map(|(_, zoom)| *zoom));
        zooms.sort_by(f32::total_cmp);
        zooms
    }

    /// Shows `wanted`, with the camera that is best for it; while `pinching`
    /// the open one is kept a little longer.
    fn zoom_to(&mut self, wanted: f32, pinching: bool, cx: &mut Context<Self>) {
        let cameras = self.cameras_to_zoom();
        let bases: Vec<f32> = cameras.iter().map(|(_, base)| *base).collect();
        let now = cameras.iter().position(|(id, _)| self.camera.as_ref() == Some(id)).filter(|_| pinching);
        let Some((at, crop)) = zoom::camera(&bases, now, wanted) else {
            return;
        };
        let (id, base) = &cameras[at];
        if self.camera.as_ref() != Some(id) && !self.open(id.clone()) {
            return;
        }
        self.zoom = base * crop;
        if crop != self.crop {
            self.crop = crop;
            self.mark = None;
        }
        self.stale = true;
        cx.notify();
    }

    /// A tap on the preview: focuses there, on a camera that can, and offers
    /// the brightness.
    fn focus_at(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        if !matches!(self.state, State::Live) || self.lens && self.commands.try_send(Command::Focus(x, y)).is_err() {
            return;
        }
        if self.bias != 0.0 {
            self.bias = 0.0;
            self.stale = true;
        }
        self.mark = Some(Mark { x, y, at: Instant::now(), settle: self.look.tween(motion::LIFT) });
        cx.notify();
    }

    fn marked(&self, now: Instant) -> Option<&Mark> {
        self.mark.as_ref().filter(|mark| now.saturating_duration_since(mark.at) < MARK_FOR)
    }

    /// A finger on the preview, `bounds`: one changes the brightness while
    /// that is offered, two zoom.
    fn finger(&mut self, event: &TouchEvent, bounds: (f32, f32, f32, f32), cx: &mut Context<Self>) {
        let at = (f32::from(event.position.x), f32::from(event.position.y));
        match event.phase {
            TouchPhase::Started => {
                let (left, top, width, height) = bounds;
                let inside = (left..left + width).contains(&at.0) && (top..top + height).contains(&at.1);
                if !inside || self.fingers.len() == 2 {
                    return;
                }
                self.fingers.push(Finger { id: event.id, from: at, at });
                if let [a, b] = &self.fingers[..] {
                    self.doing = Doing::Pinch(apart(a, b), self.zoom);
                }
            }
            TouchPhase::Moved => {
                let Some(finger) = self.fingers.iter_mut().find(|finger| finger.id == event.id) else {
                    return;
                };
                finger.at = at;
                match (&self.fingers[..], self.doing) {
                    ([a, b], Doing::Pinch(from, zoom)) => {
                        let zoom = zoom * apart(a, b) / from;
                        self.zoom_to(zoom, true, cx);
                    }
                    ([only], Doing::Nothing) => {
                        let (across, down) = (at.0 - only.from.0, at.1 - only.from.1);
                        if self.marked(Instant::now()).is_some()
                            && down.abs() > f32::from(dp(SLOP))
                            && down.abs() > across.abs()
                        {
                            // From here on, not from where it came down.
                            self.fingers[0].from = at;
                            self.doing = Doing::Bias(self.bias);
                        }
                    }
                    ([only], Doing::Bias(before)) => {
                        let up = (only.from.1 - at.1) / f32::from(dp(BIAS_REACH)) * BIAS;
                        self.bias = (before + up).clamp(-BIAS, BIAS);
                        self.stale = true;
                        if let Some(mark) = &mut self.mark {
                            mark.at = Instant::now();
                        }
                        cx.notify();
                    }
                    _ => {}
                }
            }
            _ => {
                let before = self.fingers.len();
                self.fingers.retain(|finger| finger.id != event.id);
                // The one left of two does nothing more.
                if self.fingers.is_empty() {
                    self.doing = Doing::Nothing;
                } else if before == 2 {
                    self.doing = Doing::Pinch(1.0, self.zoom);
                }
            }
        }
    }

    fn back(&mut self, _: &Back, _: &mut Window, cx: &mut Context<Self>) {
        self.cancel_countdown();
        cx.notify();
    }

    /// The open camera's photos can have the light on.
    fn has_flash(&self) -> bool {
        self.cameras.iter().any(|camera| Some(&camera.id) == self.camera.as_ref() && camera.flash)
    }

    fn turn_flash(&mut self, cx: &mut Context<Self>) {
        let next = match self.flash_mode {
            Flash::Off => Flash::Auto,
            Flash::Auto => Flash::On,
            Flash::On => Flash::Off,
        };
        if self.commands.try_send(Command::Flash(next)).is_ok() {
            self.flash_mode = next;
            cx.notify();
        }
    }

    /// The preview's place: centred in the window, as wide as the window
    /// allows, in the camera's upright aspect, leaving room for the top
    /// pill above and the controls below.
    fn preview_bounds(&self, width: f32, height: f32) -> (f32, f32, f32, f32) {
        let aspect = self.aspect;
        let above = 2.0 * INSET + f32::from(dp(BAR));
        let below = GESTURE_INSET + f32::from(dp(SHUTTER + 2.0 * CHIP_ROOM));
        let room = (height - above - below).max(0.0);
        let mut preview_width = width - 2.0 * INSET;
        let mut preview_height = preview_width * aspect;
        if preview_height > room {
            preview_height = room;
            preview_width = preview_height / aspect;
        }
        let top = ((height - preview_height) / 2.0).clamp(above, (height - below - preview_height).max(above));
        ((width - preview_width) / 2.0, top, preview_width, preview_height)
    }

    fn animating(&self, now: Instant) -> bool {
        let running = |tween: &Option<Tween>| tween.is_some_and(|tween| tween.running(now));
        self.toast.as_ref().is_some_and(|toast| toast.showing(now))
            || running(&self.flash)
            || running(&self.turn)
            || running(&self.arrival)
            || self.developing > 0
            || self.marked(now).is_some()
    }

    /// A raised round control: its pressed fill is the control colour.
    fn round(&self, id: &'static str, diameter: f32) -> Stateful<gpui::Div> {
        let pressed = solid(self.look.palette.control);
        island(&self.look)
            .id(id)
            .flex_none()
            .size(dp(diameter))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .active(move |control| control.bg(pressed))
    }

    fn top_bar(&self, top: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let look = &self.look;
        let tint = |on: bool| solid(if on { look.accent } else { look.palette.foreground });
        let pressed = solid(look.palette.control);
        let button = |id: &'static str| {
            div()
                .id(id)
                .h_full()
                .min_w(dp(BAR))
                .px(dp(10.))
                .flex()
                .items_center()
                .justify_center()
                .gap(dp(6.))
                .rounded_full()
                .cursor_pointer()
                .active(move |button| button.bg(pressed))
        };
        let flash = self.has_flash().then(|| {
            let (glyph, on) = match self.flash_mode {
                Flash::Off => (Icon::FlashOff, false),
                Flash::Auto => (Icon::FlashAuto, true),
                Flash::On => (Icon::FlashOn, true),
            };
            button("flash")
                .child(icon(glyph, dp(20.), tint(on)))
                .on_click(cx.listener(|this, _, _, cx| this.turn_flash(cx)))
        });
        let timer_on = self.timer > 0;
        let timer = button("timer")
            .child(icon(Icon::Timer, dp(20.), tint(timer_on)))
            .when(timer_on, |button| {
                button
                    .text_color(tint(true))
                    .text_size(sp(14.))
                    .font_weight(weight(FontWeight::SEMIBOLD))
                    .child(fill("{seconds} s", &[("seconds", &self.timer.to_string())]))
            })
            .on_click(cx.listener(|this, _, _, cx| {
                let at = TIMERS.iter().position(|&timer| timer == this.timer).unwrap_or(0);
                this.timer = TIMERS[(at + 1) % TIMERS.len()];
                cx.notify();
            }));
        let grid = button("grid")
            .child(icon(Icon::Gridlines, dp(20.), tint(self.grid)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.grid = !this.grid;
                cx.notify();
            }));
        div()
            .absolute()
            .top(px(top))
            .left_0()
            .right_0()
            .h(dp(BAR))
            .flex()
            .justify_center()
            .child(
                island(look)
                    .h_full()
                    .rounded_full()
                    .p(dp(2.))
                    .flex()
                    .items_center()
                    .gap(dp(2.))
                    .children(flash)
                    .child(timer)
                    .child(grid),
            )
    }

    fn preview(&self, bounds: (f32, f32, f32, f32), now: Instant, cx: &mut Context<Self>) -> impl IntoElement {
        let (left, top, width, height) = bounds;
        let look = &self.look;
        // GPUI clips to rectangles: everything inside takes the radius too.
        let radius = px(look.group_radius());
        let layer = || div().absolute().inset_0().rounded(radius);
        let mut area = div()
            .id("preview")
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .h(px(height))
            .rounded(radius)
            .bg(solid(look.palette.canvas))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                let at = event.position();
                let x = (f32::from(at.x) - left) / width;
                let y = (f32::from(at.y) - top) / height;
                this.focus_at(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0), cx);
            }));
        if let Some(image) = &self.preview
            && !matches!(self.state, State::Failed(_))
        {
            area = area.child(img(image.clone()).size_full().rounded(radius).object_fit(ObjectFit::Cover));
            if matches!(self.state, State::Opening) {
                area = area.child(
                    layer()
                        .backdrop_blur(px(floating::BACKDROP_BLUR))
                        .bg(color(look.palette.glass, OPENING_TINT)),
                );
            }
        }
        if self.grid {
            let line = || div().absolute().bg(color(0xffffff, GRID_ALPHA));
            for third in [1.0 / 3.0, 2.0 / 3.0] {
                area = area
                    .child(line().top(px(height * third)).left_0().right_0().h(px(1.)))
                    .child(line().left(px(width * third)).top_0().bottom_0().w(px(1.)));
            }
        }
        if let Some(flash) = self.flash.filter(|flash| flash.running(now)) {
            let t = flash.progress(now);
            area = area.child(layer().bg(color(0x000000, BLINK * (1.0 - t))));
        }
        if let Some(mark) = self.marked(now) {
            let left = MARK_FOR.saturating_sub(now - mark.at).as_secs_f32() / MARK_GOES.as_secs_f32();
            let alpha = 0.9 * left.min(1.0);
            let land = MARK_LAND + (1.0 - MARK_LAND) * decelerate(mark.settle.progress(now));
            let size = f32::from(dp(MARK)) * land;
            area = area.child(
                div()
                    .absolute()
                    .left(px(mark.x * width - size / 2.0))
                    .top(px(mark.y * height - size / 2.0))
                    .size(px(size))
                    .rounded_full()
                    .border(dp(1.5))
                    .border_color(color(0xffffff, alpha)),
            );
            area = area.child(self.brightness(mark, (width, height), alpha));
        }
        if let Some(end) = self.countdown {
            let left = end.saturating_duration_since(now).as_secs_f32().ceil().max(1.0);
            area = area.child(
                layer().flex().items_center().justify_center().child(
                    div()
                        .text_size(sp(120.))
                        .font_weight(weight(FontWeight::LIGHT))
                        .text_color(solid(0xffffff))
                        .child(format!("{left}")),
                ),
            );
        }
        let message = match &self.state {
            State::Failed(error) => Some(error.clone()),
            State::Opening | State::Live => None,
        };
        area = area.children(message.map(|message| {
            div().absolute().inset_0().flex().items_center().justify_center().p(dp(24.)).child(
                island(look)
                    .p(dp(16.))
                    .text_size(sp(15.))
                    .text_color(solid(look.palette.foreground))
                    .child(message),
            )
        }));
        let this = cx.entity().downgrade();
        let fingers = canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                window.on_mouse_event(move |event: &TouchEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        let _ = this.update(cx, |this, cx| this.finger(event, bounds, cx));
                    }
                });
            },
        );
        area.child(fingers.absolute().size_0()).child(self.lens_buttons(cx))
    }

    /// The brightness beside the mark, on whichever side has room: a line
    /// with the sun at it, broken around it.
    fn brightness(&self, mark: &Mark, (width, height): (f32, f32), alpha: f32) -> impl IntoElement {
        let (line, sun, beside) = (f32::from(dp(BIAS_LINE)), f32::from(dp(SUN)), f32::from(dp(MARK / 2. + 22.)));
        let across = mark.x * width + if mark.x * width + beside + sun < width { beside } else { -beside };
        let top = (mark.y * height - line / 2.0).clamp(0.0, (height - line).max(0.0));
        // From the top: the sun at its middle when nothing is changed.
        let at = (line - sun) * (0.5 - self.bias / (2.0 * BIAS));
        let gap = f32::from(dp(3.));
        let part = |from: f32, to: f32| {
            div()
                .absolute()
                .left(px(sun / 2.0 - f32::from(dp(0.75))))
                .top(px(from))
                .w(dp(1.5))
                .h(px((to - from).max(0.0)))
                .rounded_full()
                .bg(color(0xffffff, alpha * 0.7))
        };
        div()
            .absolute()
            .left(px(across - sun / 2.0))
            .top(px(top))
            .w(px(sun))
            .h(px(line))
            .child(part(0.0, at - gap))
            .child(part(at + sun + gap, line))
            .child(div().absolute().top(px(at)).child(icon(Icon::Sun, dp(SUN), color(0xffffff, alpha))))
    }

    /// The lenses on the preview, on glass over the picture: .6, 1 and 2
    /// with an ultrawide.
    fn lens_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = &self.look;
        let zooms = self.buttons();
        // The last one the zoom has reached shows it.
        let reached = zooms.iter().rposition(|&zoom| zoom <= self.zoom * 1.001).unwrap_or(0);
        let buttons = zooms.into_iter().enumerate().map(|(index, zoom)| {
            let chosen = index == reached;
            div()
                .id(("lens", index))
                .h(dp(ZOOM))
                .min_w(dp(ZOOM))
                .px(dp(6.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(chosen, |button| button.bg(color(look.palette.glass, ZOOM_TINT)))
                .text_size(sp(if chosen { 13. } else { 12. }))
                .font_weight(weight(FontWeight::SEMIBOLD))
                .text_color(solid(if chosen { look.accent } else { look.palette.foreground }))
                .child(zoom::label(if chosen { self.zoom } else { zoom }, chosen))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.zoom_to(zoom, false, cx);
                }))
        });
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(dp(12.))
            .flex()
            .justify_center()
            .child(
                div()
                    .occlude()
                    .p(dp(3.))
                    .gap(dp(4.))
                    .flex()
                    .rounded_full()
                    .backdrop_blur(px(floating::BACKDROP_BLUR))
                    .bg(color(look.palette.glass, ZOOM_TINT))
                    .children(buttons),
            )
    }

    /// The last photo, the shutter and the switch, centred in the room
    /// between the preview and the gesture zone.
    fn controls(&self, room: (f32, f32), now: Instant, cx: &mut Context<Self>) -> impl IntoElement {
        let look = &self.look;
        let foreground = look.palette.foreground;
        let ready = matches!(self.state, State::Live) && !self.capturing;
        let newest = self.thumbnail.as_ref().filter(|_| self.last.is_some()).map(|(_, image)| image.clone());
        let last = newest.map(|thumbnail| {
            let grow = self.arrival.map_or(1.0, |arrival| decelerate(arrival.progress(now)));
            let size = SIDE * (ARRIVAL_FROM + (1.0 - ARRIVAL_FROM) * grow);
            let radius = dp(SIDE_RADIUS * size / SIDE);
            div()
                .id("last")
                .flex_none()
                .size(dp(SIDE))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .active(|last| last.opacity(0.7))
                .child(
                    div()
                        .relative()
                        .size(dp(size))
                        .child(img(thumbnail).size_full().rounded(radius).object_fit(ObjectFit::Cover))
                        .when(self.developing > 0, |frame| frame.child(self.developing_arc(radius))),
                )
                .on_click(cx.listener(|this, _, _, cx| this.open_last(cx)))
        });
        let disc = if self.countdown.is_some() {
            div().size(dp(STOP)).rounded(dp(6.)).bg(solid(foreground))
        } else {
            let release = if self.capturing { RELEASE_BUSY } else { RELEASE };
            div()
                .size(dp(release))
                .rounded_full()
                .bg(color(foreground, if ready { 1.0 } else { 0.4 }))
        };
        let shutter = div()
            .id("shutter")
            .group("shutter")
            .flex_none()
            .size(dp(SHUTTER))
            .rounded_full()
            .border(dp(RING))
            .border_color(solid(foreground))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(div().id("release").child(disc).when(ready && self.countdown.is_none(), |disc| {
                disc.group_active("shutter", |disc| disc.size(dp(RELEASE_PRESSED)))
            }))
            .on_click(cx.listener(|this, _, _, cx| this.release(cx)));
        let turn = self.turn.map_or(0.0, |turn| decelerate(turn.progress(now)));
        let flip = self
            .round("flip", SIDE)
            .child(
                icon(Icon::Flip, dp(ICON), solid(foreground))
                    .with_transformation(Transformation::rotate(radians(std::f32::consts::PI * turn))),
            )
            .on_click(cx.listener(|this, _, _, cx| this.switch(cx)));
        let (top, bottom) = room;
        let side = |child: Option<Stateful<gpui::Div>>| div().flex_1().flex().justify_center().children(child);
        div()
            .absolute()
            .left(px(INSET))
            .right(px(INSET))
            .top(px(top))
            .h(px(bottom - top))
            .flex()
            .items_center()
            .child(side(last))
            .child(shutter)
            .child(side(Some(flip)))
    }

    /// A turning arc over the last photo while photos are developed.
    fn developing_arc(&self, radius: gpui::Pixels) -> impl IntoElement {
        let turn = epoch().elapsed().as_secs_f32() / SPIN.as_secs_f32();
        div()
            .absolute()
            .inset_0()
            .rounded(radius)
            .bg(color(0x000000, 0.45))
            .flex()
            .items_center()
            .justify_center()
            .child(
                icon(Icon::Progress, dp(ICON), solid(0xffffff))
                    .with_transformation(Transformation::rotate(radians(std::f32::consts::TAU * turn.fract()))),
            )
    }

    /// A chip a gutter under the preview while photos are developing.
    fn developing(&self, top: f32) -> Option<impl IntoElement> {
        let text: SharedString = match () {
            _ if self.developing > 1 => fill("Developing {count} photos", &[("count", &self.developing.to_string())]).into(),
            _ if self.developing > 0 => tr("Developing").into(),
            _ => return None,
        };
        Some(
            div()
                .absolute()
                .top(px(top + INSET))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(chip(&self.look).bg(solid(self.look.palette.raised)).child(text)),
        )
    }

    fn camera_screen(&self, window: &Window, now: Instant, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        let height = f32::from(size.height);
        let bounds = self.preview_bounds(f32::from(size.width), height);
        let below = bounds.1 + bounds.3;
        let bar_top = ((bounds.1 - f32::from(dp(BAR))) / 2.0).max(INSET);
        div()
            .size_full()
            .relative()
            .child(self.top_bar(bar_top, cx))
            .child(self.preview(bounds, now, cx))
            .children(self.developing(below))
            .child(self.controls((below, height - GESTURE_INSET), now, cx))
    }
}

fn apart(a: &Finger, b: &Finger) -> f32 {
    (a.at.0 - b.at.0).hypot(a.at.1 - b.at.1).max(1.0)
}

/// A fixed instant for motion that only turns, such as the developing arc.
fn epoch() -> Instant {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

impl Render for Camera {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.animating(now) {
            window.request_animation_frame();
        }
        let screen = self.camera_screen(window, now, cx).into_any_element();
        div()
            .size_full()
            .relative()
            .key_context("Camera")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .bg(solid(0x000000))
            .font(self.font.clone())
            .font_weight(larks_look_gpui::weight(gpui::FontWeight::NORMAL))
            .text_color(solid(self.look.palette.foreground))
            .line_height(relative(1.3))
            .child(screen)
            .children(self.toast.as_ref().and_then(|toast| toast.over(&self.look, now, 0.)))
    }
}
