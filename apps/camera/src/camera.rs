//! The Camera window, laid out as the Pixel's camera (`place`): the picture
//! as wide as the phone, the flash and the timer over it, the zooms on it,
//! and under it the last photo, the shutter and the switch, then the
//! settings, photo or video, and the brightness. A camera is judged on its
//! picture, so it is always dark, on black. The screen stays upright however
//! the phone is held (`tilt`), and what is on it turns instead. The last
//! photo opens in the app for photos, Gallery.

use larks_look::words::tr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use larks_look::mobile::GESTURE_INSET;
use larks_look::{Appearance, Look, SettingsWatch, Tween, decelerate, floating, motion, palette};
use larks_look_gpui::{weight, sp, Icon, Toast, color, dp, icon, island, solid};
use gpui::{
    App, AsyncApp, AsyncWindowContext, ClickEvent, Context, DispatchPhase, FocusHandle, Focusable, Font, FontWeight,
    Hsla, ObjectFit, RenderImage, SharedString, Stateful, Subscription, Task, TextAlign, TextRun, TouchEvent, TouchId,
    TouchPhase, Transformation, WeakEntity, Window, actions, canvas, div, img, point, prelude::*, px, radians, relative,
};

use braun::client::Info;
use braun::proto::Flash;

use crate::engine::{Command, Commands, Event, Facing};
use crate::library;
use crate::place::{self, Place, Rect};
use crate::tilt;
use crate::zoom;

actions!(camera, [Back]);

/// What can be touched over the picture, dp.
const BAR: f32 = 44.0;
/// The shutter: a dark ring around the release disc, dp.
const SHUTTER: f32 = 90.0;
const RING: u32 = 0x3C3C3C;
const RELEASE: f32 = 78.0;
const RELEASE_PRESSED: f32 = 70.0;
const RELEASE_BUSY: f32 = 60.0;
/// The stop square the shutter shows during the timer, dp.
const STOP: f32 = 26.0;
/// The release for a video, dp, and its square while one is recorded.
const RECORD: u32 = 0xE5_3935;
const RECORD_SIZE: f32 = 62.0;
const RECORD_STOP: f32 = 34.0;
/// How long the video is, on the picture, dp.
const TIME: (f32, f32) = (76.0, 30.0);
const TIME_AWAY: f32 = 12.0;
/// A video's long side to its short one.
const WIDE: f32 = 16.0 / 9.0;
/// The last photo and the camera switch, dp, and how far their middles are
/// from the shutter's.
const SIDE: f32 = 59.0;
const SIDE_RADIUS: f32 = 14.0;
const SIDE_AWAY: f32 = 129.0;
const ICON: f32 = 24.0;
/// The room beside the row at the bottom, dp.
const MARGIN: f32 = 18.0;
/// The settings: their height, the rows in them and their choices, dp.
const PANEL: f32 = 380.0;
const PANEL_INSET: f32 = 20.0;
const PANEL_TITLE: f32 = 28.0;
const PANEL_ROWS: f32 = 92.0;
const PANEL_ROW: f32 = 84.0;
const CHOICE: f32 = 46.0;
const CHOICE_PITCH: f32 = 54.0;
/// A finger drags them away this far, dp.
const PANEL_AWAY: f32 = 28.0;
/// The brightness over the zooms, dp, and how near its middle it snaps to.
const ADJUST: f32 = 300.0;
const ADJUST_START: f32 = 44.0;
const ADJUST_END: f32 = 24.0;
const ADJUST_SNAP: f32 = 0.12;
/// The lens buttons on the preview, dp, and their glass.
const ZOOM: f32 = 46.0;
const ZOOM_AWAY: f32 = 11.0;
const ZOOM_TINT: f32 = 0.35;
/// The crops each way's own camera offers.
const ZOOMS: [f32; 2] = [1.0, 2.0];
/// The timer's choices, seconds; 0 is off.
const TIMERS: [u32; 4] = [0, 3, 5, 10];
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

/// The video, from the shutter until its file is there.
#[derive(Clone, Copy, PartialEq)]
enum Film {
    None,
    /// Asked for, and to be cut as soon as it has begun if so.
    Asked { cut: bool },
    Since(Instant),
    /// The picture has ended; the file has not.
    Ending,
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
    /// The brightness, on its slider.
    Slide,
    /// The settings away.
    Dismiss,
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
    /// The shutter records videos.
    video: bool,
    film: Film,
    /// The burst is being taken.
    capturing: bool,
    /// Photos being developed.
    developing: usize,
    flash: Option<Tween>,
    mark: Option<Mark>,
    /// The settings are open, and their way there or back.
    panel: bool,
    panel_moves: Option<Tween>,
    /// The brightness has its slider out.
    adjusting: bool,
    /// How many degrees clockwise from upright the phone is held.
    held: u32,
    /// Where what is on the screen turned from, and on its way.
    angle_from: f32,
    turning: Option<Tween>,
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
    /// It turned as the phone is held, and how far.
    turned: Option<(u32, Arc<RenderImage>)>,
    /// Whether the window is seen, for the orientation's.
    seen: async_channel::Sender<bool>,

    _held: Task<()>,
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
        window.hold_upright(true);
        let (seen, shown) = async_channel::unbounded();
        let _ = seen.try_send(true);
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
            video: false,
            film: Film::None,
            capturing: false,
            developing: 0,
            flash: None,
            mark: None,
            panel: false,
            panel_moves: None,
            adjusting: false,
            held: 0,
            angle_from: 0.0,
            turning: None,
            turn: None,
            arrival: None,
            arriving: false,
            toast: None,
            last: None,
            thumbnail: None,
            turned: None,
            seen,
            _held: cx.spawn(async move |this, cx| tilt::follow(this, shown, cx).await),
            _events: cx.spawn_in(window, async move |this, cx| Self::follow(this, events, cx).await),
            _loaded: cx.spawn_in(window, async move |this, cx| Self::follow_library(this, loaded, cx).await),
            _settings: cx.spawn(async move |this, cx| Self::follow_settings(this, cx).await),
            // Larks suspends a window no one can see; the camera closes
            // with it.
            _visibility: cx.observe_window_visibility(window, |this, visibility, window, cx| {
                let shown = visibility.is_visible();
                if shown != this.shown {
                    let _ = this.seen.try_send(shown);
                }
                this.shown = shown;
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
            Event::Recording => {
                let cut = self.film == Film::Asked { cut: true };
                self.film = Film::Since(Instant::now());
                if cut {
                    self.cut();
                }
            }
            Event::Ended => self.film = Film::Ending,
            Event::Filmed(filmed) => {
                self.film = Film::None;
                match filmed {
                    Ok(path) => {
                        self.last = Some(path.clone());
                        let _ = self.library.try_send(path);
                        self.arriving = true;
                    }
                    Err(error) => self.note(error),
                }
            }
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
            self.forget_turned(window);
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
                self.forget_turned(window);
                if let Some((_, old)) = self.thumbnail.take() {
                    let _ = window.drop_image(old);
                }
            }
        }
        cx.notify();
    }

    fn forget_turned(&mut self, window: &mut Window) {
        if let Some((_, old)) = self.turned.take() {
            let _ = window.drop_image(old);
        }
    }

    /// The last photo's thumbnail, upright as the phone is held.
    fn turn_thumbnail(&mut self, window: &mut Window) {
        if self.turned.as_ref().is_some_and(|(turn, _)| *turn == self.held) {
            return;
        }
        self.forget_turned(window);
        let Some((_, image)) = self.thumbnail.as_ref().filter(|_| self.held != 0) else {
            return;
        };
        let size = image.size(0);
        let turned = image.as_bytes(0).and_then(|pixels| {
            let (pixels, width, height) =
                place::turned(pixels, size.width.0 as usize, size.height.0 as usize, self.held);
            image::RgbaImage::from_raw(width as u32, height as u32, pixels)
        });
        self.turned = turned.map(|image| (self.held, Arc::new(RenderImage::new([image::Frame::new(image)]))));
    }

    /// The phone is held `turn` degrees clockwise from upright from now on.
    pub fn held(&mut self, turn: u32, cx: &mut Context<Self>) {
        if turn == self.held {
            return;
        }
        self.angle_from = self.angle(Instant::now());
        self.held = turn;
        self.turning = Some(self.look.tween(motion::SLIDE));
        self.stale = true;
        self.tell();
        cx.notify();
    }

    /// The angle what is on the screen has now, clockwise.
    fn angle(&self, now: Instant) -> f32 {
        let to = place::angle(self.angle_from, self.held);
        let t = self.turning.map_or(1.0, |turning| decelerate(turning.progress(now)));
        self.angle_from + (to - self.angle_from) * t
    }

    /// Opens the settings, or puts them away.
    fn show_panel(&mut self, open: bool, cx: &mut Context<Self>) {
        if open != self.panel {
            self.panel = open;
            self.panel_moves = Some(self.look.tween(motion::SLIDE));
            cx.notify();
        }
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
        if self.filming() {
            self.cut();
            cx.notify();
        } else if self.countdown.is_some() {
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

    /// A video is being recorded, or about to be: its camera stays.
    fn filming(&self) -> bool {
        matches!(self.film, Film::Asked { .. } | Film::Since(_))
    }

    /// Ends the video.
    fn cut(&mut self) {
        match &mut self.film {
            Film::Asked { cut } => *cut = true,
            Film::Since(_) => {
                if self.commands.try_send(Command::Cut).is_ok() {
                    self.film = Film::Ending;
                }
            }
            Film::None | Film::Ending => {}
        }
    }

    /// The shutter takes photos, or records videos.
    fn choose_mode(&mut self, video: bool, cx: &mut Context<Self>) {
        if video == self.video || self.film != Film::None {
            return;
        }
        self.cancel_countdown();
        self.video = video;
        self.mark = None;
        cx.notify();
    }

    /// How many times as tall as it is wide what is taken is.
    fn shape(&self) -> f32 {
        if self.video { WIDE } else { self.aspect }
    }

    fn shoot(&mut self, cx: &mut Context<Self>) {
        if self.capturing || !matches!(self.state, State::Live) {
            return;
        }
        self.tell();
        if self.video {
            if self.film == Film::None && self.commands.try_send(Command::Record).is_ok() {
                self.film = Film::Asked { cut: false };
                cx.notify();
            }
            return;
        }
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
        if self.capturing || self.filming() || self.commands.try_send(Command::Open(id.clone())).is_err() {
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

    /// Tells the camera the crop, the brightness and how the phone is held, if
    /// it has not heard:
    /// once a frame, for a finger changes them far more often.
    fn tell(&mut self) {
        if self.stale
            && self.commands.try_send(Command::Zoom(self.crop)).is_ok()
            && self.commands.try_send(Command::Bias(self.bias)).is_ok()
            && self.commands.try_send(Command::Turn(self.held)).is_ok()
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
        // A video is one camera's.
        if self.filming() {
            cameras.retain(|(id, _)| Some(id) == self.camera.as_ref());
        }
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
        // A video shows the middle of what the camera sees.
        let seen = (self.aspect / self.shape()).min(1.0);
        let across = 0.5 + (x - 0.5) * seen;
        if !matches!(self.state, State::Live) || self.lens && self.commands.try_send(Command::Focus(across, y)).is_err() {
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

    /// The brightness at `at` on its slider, `slider`.
    fn slide(&mut self, slider: Rect, at: f32, cx: &mut Context<Self>) {
        let start = f32::from(dp(ADJUST_START));
        let part = ((at - slider.x - start) / (slider.w - start - f32::from(dp(ADJUST_END)))).clamp(0.0, 1.0);
        let bias = (part * 2.0 - 1.0) * BIAS;
        self.bias = if bias.abs() < ADJUST_SNAP { 0.0 } else { bias };
        self.stale = true;
        cx.notify();
    }

    /// How far a finger that went (`across`, `down`) on the screen went up, to
    /// who holds the phone.
    fn up(&self, across: f32, down: f32) -> f32 {
        match self.held {
            90 => -across,
            180 => down,
            270 => across,
            _ => -down,
        }
    }

    /// A finger on the preview: one changes the brightness while that is
    /// offered, two zoom. With the settings open, one drags them away.
    fn finger(&mut self, event: &TouchEvent, preview: Rect, covered: f32, height: f32, cx: &mut Context<Self>) {
        let at = (f32::from(event.position.x), f32::from(event.position.y));
        match event.phase {
            TouchPhase::Started => {
                if self.panel {
                    if self.fingers.is_empty() && at.1 >= height - panel_height() {
                        self.fingers.push(Finger { id: event.id, from: at, at });
                        self.doing = Doing::Dismiss;
                    }
                    return;
                }
                if !preview.has(at) || at.1 >= preview.bottom() - covered || self.fingers.len() == 2 || self.doing == Doing::Slide {
                    return;
                }
                if self.adjusting && self.fingers.is_empty() && slider(preview, covered).has(at) {
                    self.doing = Doing::Slide;
                    self.fingers.push(Finger { id: event.id, from: at, at });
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
                    ([_], Doing::Slide) => self.slide(slider(preview, covered), at.0, cx),
                    ([only], Doing::Dismiss) => {
                        if at.1 - only.from.1 > f32::from(dp(PANEL_AWAY)) {
                            self.show_panel(false, cx);
                        }
                    }
                    ([only], Doing::Nothing) => {
                        let (across, down) = (at.0 - only.from.0, at.1 - only.from.1);
                        let up = self.up(across, down).abs();
                        if self.marked(Instant::now()).is_some()
                            && up > f32::from(dp(SLOP))
                            && up >= across.abs().max(down.abs())
                        {
                            // From here on, not from where it came down.
                            self.fingers[0].from = at;
                            self.doing = Doing::Bias(self.bias);
                        }
                    }
                    ([only], Doing::Bias(before)) => {
                        let up = self.up(at.0 - only.from.0, at.1 - only.from.1) / f32::from(dp(BIAS_REACH)) * BIAS;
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

    /// Puts away what is open, else leaves. Photos still being developed are
    /// named by this window, so it only steps aside for them.
    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel {
            self.show_panel(false, cx);
        } else if self.countdown.is_some() {
            self.cancel_countdown();
        } else if self.adjusting {
            self.adjusting = false;
        } else if self.filming() {
            self.cut();
        } else if self.capturing || self.developing > 0 {
            window.minimize_window();
        } else {
            window.remove_window();
        }
        cx.notify();
    }

    /// The open camera's photos can have the light on.
    fn has_flash(&self) -> bool {
        self.cameras.iter().any(|camera| Some(&camera.id) == self.camera.as_ref() && camera.flash)
    }

    fn turn_flash(&mut self, next: Flash, cx: &mut Context<Self>) {
        if self.commands.try_send(Command::Flash(next)).is_ok() {
            self.flash_mode = next;
            cx.notify();
        }
    }

    fn animating(&self, now: Instant) -> bool {
        let running = |tween: &Option<Tween>| tween.is_some_and(|tween| tween.running(now));
        self.toast.as_ref().is_some_and(|toast| toast.showing(now))
            || running(&self.flash)
            || running(&self.turn)
            || running(&self.arrival)
            || running(&self.turning)
            || running(&self.panel_moves)
            || self.developing > 0
            || self.marked(now).is_some()
    }

    /// `glyph`, turned as the phone is held.
    fn glyph(&self, glyph: Icon, size: f32, tint: Hsla, now: Instant) -> impl IntoElement {
        icon(glyph, dp(size), tint).with_transformation(Transformation::rotate(radians(self.angle(now).to_radians())))
    }

    /// `text` on one line in the middle of `rect`, or from its start as it is
    /// read with `start`, turned `angle` degrees clockwise.
    fn text(&self, text: impl Into<SharedString>, rect: Rect, style: Type, angle: f32) -> impl IntoElement {
        let text = text.into();
        let mut font = self.font.clone();
        font.weight = weight(style.weight);
        let run = TextRun {
            len: text.len(),
            font,
            color: style.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let size = style.size;
        canvas(
            move |_, window, _| window.text_system().shape_line(text, size, &[run], None),
            move |bounds, line, window, cx| {
                let center = bounds.center();
                let across = (angle / 90.0).round() as i32 % 2 != 0;
                let along = if across { bounds.size.height } else { bounds.size.width };
                let tall = size * 1.3;
                let left = if style.start { along / 2. } else { line.width / 2. };
                let origin = point(center.x - left, center.y - tall / 2.);
                window.with_turned_text(radians(angle.to_radians()), center, |window| {
                    let _ = line.paint(origin, tall, TextAlign::Left, None, window, cx);
                });
            },
        )
        .absolute()
        .left(px(rect.x))
        .top(px(rect.y))
        .w(px(rect.w))
        .h(px(rect.h))
    }

    /// Something to touch, `rect`, with what it shows in its middle.
    fn button(&self, id: impl Into<gpui::ElementId>, rect: Rect) -> Stateful<gpui::Div> {
        div()
            .id(id)
            .absolute()
            .left(px(rect.x))
            .top(px(rect.y))
            .w(px(rect.w))
            .h(px(rect.h))
            .flex()
            .items_center()
            .justify_center()
            // It may be on the picture, which a tap focuses.
            .occlude()
            .cursor_pointer()
            .active(|button| button.opacity(0.7))
    }

    /// Over the picture: the flash, which a tap changes, and the timer while
    /// it is on, which a tap turns off.
    fn top_row(&self, place: &Place, now: Instant, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let look = &self.look;
        let size = f32::from(dp(BAR));
        let mut left = place.left + f32::from(dp(MARGIN - (BAR - ICON) / 2.));
        let mut row = Vec::new();
        let mut next = || {
            let rect = Rect::new(left, place.top_row - size / 2.0, size, size);
            left += size;
            rect
        };
        if self.has_flash() {
            let (glyph, on, then) = match self.flash_mode {
                // A video has the light on or off.
                Flash::Off | Flash::Auto if self.video => (Icon::FlashOff, false, Flash::On),
                Flash::Off => (Icon::FlashOff, false, Flash::Auto),
                Flash::Auto => (Icon::FlashAuto, true, Flash::On),
                Flash::On => (Icon::FlashOn, true, Flash::Off),
            };
            let tint = solid(if on { look.accent } else { look.palette.foreground });
            row.push(
                self.button("flash", next())
                    .child(self.glyph(glyph, ICON, tint, now))
                    .on_click(cx.listener(move |this, _, _, cx| this.turn_flash(then, cx)))
                    .into_any_element(),
            );
        }
        if self.timer > 0 && !self.filming() {
            row.push(
                self.button("timer", next())
                    .child(self.glyph(Icon::Timer, ICON, solid(look.accent), now))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.timer = 0;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        row
    }

    fn preview(&self, bounds: Rect, covered: f32, window_height: f32, now: Instant, cx: &mut Context<Self>) -> impl IntoElement {
        let Rect { x: left, y: top, w: width, h: height } = bounds;
        let look = &self.look;
        let layer = || div().absolute().inset_0();
        let mut area = div()
            .id("preview")
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .h(px(height))
            .bg(solid(look.palette.canvas))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                let at = event.position();
                if this.panel {
                    return this.show_panel(false, cx);
                }
                let slider = slider(bounds, covered);
                if this.adjusting && slider.has((f32::from(at.x), f32::from(at.y))) {
                    return this.slide(slider, f32::from(at.x), cx);
                }
                let x = (f32::from(at.x) - left) / width;
                let y = (f32::from(at.y) - top) / height;
                this.focus_at(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0), cx);
            }));
        if let Some(image) = &self.preview
            && !matches!(self.state, State::Failed(_))
        {
            area = area.child(img(image.clone()).size_full().object_fit(ObjectFit::Cover));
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
            area = area.child(self.brightness(mark, (width, height), alpha, now));
        }
        if let Some(end) = self.countdown {
            let left = end.saturating_duration_since(now).as_secs_f32().ceil().max(1.0);
            let style = Type { size: sp(120.), weight: FontWeight::LIGHT, color: solid(0xffffff), start: false };
            area = area.child(self.text(format!("{left}"), Rect::new(0., 0., width, height), style, self.angle(now)));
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
                        let _ = this.update(cx, |this, cx| this.finger(event, bounds, covered, window_height, cx));
                    }
                });
            },
        );
        if let Film::Since(since) = self.film {
            let one = f32::from(dp(1.));
            let (w, h) = place::seen(self.held, TIME.0 * one, TIME.1 * one);
            let rect = Rect::new((width - w) / 2.0, TIME_AWAY * one, w, h);
            let style = Type { size: sp(15.), weight: FontWeight::MEDIUM, color: solid(0xffffff), start: false };
            area = area.child(
                div()
                    .absolute()
                    .left(px(rect.x))
                    .top(px(rect.y))
                    .w(px(w))
                    .h(px(h))
                    .rounded_full()
                    .bg(solid(RECORD))
                    .child(self.text(length(now - since), Rect::new(0., 0., w, h), style, self.angle(now))),
            );
        }
        area.child(fingers.absolute().size_0())
            .when(self.adjusting, |area| area.child(self.slider(bounds, covered, now)))
            .child(self.lens_buttons(covered, now, cx))
    }

    /// The brightness beside the mark, on whichever side has room, as it is
    /// seen: a line with the sun at it, broken around it.
    fn brightness(&self, mark: &Mark, (width, height): (f32, f32), alpha: f32, now: Instant) -> impl IntoElement {
        let (line, sun, beside) = (f32::from(dp(BIAS_LINE)), f32::from(dp(SUN)), f32::from(dp(MARK / 2. + 22.)));
        // What is seen to the right of the mark, on the screen.
        let (right_x, right_y) = match self.held {
            90 => (0.0, -1.0),
            180 => (-1.0, 0.0),
            270 => (0.0, 1.0),
            _ => (1.0, 0.0),
        };
        let (at_x, at_y) = (mark.x * width, mark.y * height);
        let (to_x, to_y) = (at_x + right_x * (beside + sun), at_y + right_y * (beside + sun));
        let fits = (0.0..=width).contains(&to_x) && (0.0..=height).contains(&to_y);
        let away = if fits { beside } else { -beside };
        let (box_w, box_h) = place::seen(self.held, sun, line);
        let left = (at_x + right_x * away - box_w / 2.0).clamp(0.0, (width - box_w).max(0.0));
        let top = (at_y + right_y * away - box_h / 2.0).clamp(0.0, (height - box_h).max(0.0));
        // From its top: the sun at its middle when nothing is changed.
        let at = (line - sun) * (0.5 - self.bias / (2.0 * BIAS));
        let gap = f32::from(dp(3.));
        let thick = f32::from(dp(1.5));
        let place = |rect: Rect| {
            let rect = place::upright(rect, self.held, box_w, box_h);
            div().absolute().left(px(rect.x)).top(px(rect.y)).w(px(rect.w)).h(px(rect.h))
        };
        let part = |from: f32, to: f32| {
            place(Rect::new((sun - thick) / 2.0, from, thick, (to - from).max(0.0)))
                .rounded_full()
                .bg(color(0xffffff, alpha * 0.7))
        };
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(box_w))
            .h(px(box_h))
            .child(part(0.0, at - gap))
            .child(part(at + sun + gap, line))
            .child(place(Rect::new(0.0, at, sun, sun)).child(self.glyph(Icon::Sun, SUN, color(0xffffff, alpha), now)))
    }

    /// The brightness's slider, over the zooms.
    fn slider(&self, preview: Rect, covered: f32, now: Instant) -> impl IntoElement {
        let look = &self.look;
        let rect = slider(preview, covered);
        let start = f32::from(dp(ADJUST_START));
        let track = rect.w - start - f32::from(dp(ADJUST_END));
        let at = start + track * (0.5 + self.bias / (2.0 * BIAS));
        let (middle, thick, knob) = (rect.h / 2.0, f32::from(dp(4.)), f32::from(dp(20.)));
        let bar = |from: f32, to: f32, fill: Hsla| {
            div()
                .absolute()
                .left(px(from))
                .top(px(middle - thick / 2.0))
                .w(px(to - from))
                .h(px(thick))
                .rounded_full()
                .bg(fill)
        };
        let center = start + track / 2.0;
        div()
            .absolute()
            .left(px(rect.x - preview.x))
            .top(px(rect.y - preview.y))
            .w(px(rect.w))
            .h(px(rect.h))
            .rounded_full()
            .bg(color(look.palette.glass, 0.5))
            .child(
                div()
                    .absolute()
                    .left(px((start - f32::from(dp(20.))) / 2.0))
                    .top(px(middle - f32::from(dp(10.))))
                    .child(self.glyph(Icon::Sun, 20., solid(look.palette.foreground), now)),
            )
            .child(bar(start, start + track, color(0xffffff, 0.3)))
            .child(bar(center.min(at), center.max(at), solid(look.accent)))
            .child(
                div()
                    .absolute()
                    .left(px(at - knob / 2.0))
                    .top(px(middle - knob / 2.0))
                    .size(px(knob))
                    .rounded_full()
                    .bg(solid(look.accent)),
            )
    }

    /// The lenses on the preview, on glass over the picture: .6, 1 and 2
    /// with an ultrawide.
    fn lens_buttons(&self, covered: f32, now: Instant, cx: &mut Context<Self>) -> impl IntoElement {
        let look = &self.look;
        let angle = self.angle(now);
        let zooms = self.buttons();
        // The last one the zoom has reached shows it.
        let reached = zooms.iter().rposition(|&zoom| zoom <= self.zoom * 1.001).unwrap_or(0);
        let buttons = zooms.into_iter().enumerate().map(|(index, zoom)| {
            let chosen = index == reached;
            div()
                .id(("lens", index))
                .relative()
                .size(dp(ZOOM))
                .rounded_full()
                .cursor_pointer()
                .when(chosen, |button| button.bg(solid(look.accent)))
                .child(self.text(
                    zoom::label(if chosen { self.zoom } else { zoom }, chosen),
                    Rect::new(0., 0., f32::from(dp(ZOOM)), f32::from(dp(ZOOM))),
                    Type {
                        size: sp(if chosen { 14. } else { 13. }),
                        weight: FontWeight::SEMIBOLD,
                        color: solid(if chosen { look.on_accent } else { look.palette.foreground }),
                        start: false,
                    },
                    angle,
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.zoom_to(zoom, false, cx);
                }))
        });
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(f32::from(dp(ZOOM_AWAY)) + covered))
            .flex()
            .justify_center()
            .child(
                div()
                    .occlude()
                    .p(dp(1.))
                    .gap(dp(4.))
                    .flex()
                    .rounded_full()
                    .backdrop_blur(px(floating::BACKDROP_BLUR))
                    .bg(color(look.palette.glass, ZOOM_TINT))
                    .children(buttons),
            )
    }

    /// The last photo, the shutter and the switch.
    fn controls(&self, place: &Place, now: Instant, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let look = &self.look;
        let foreground = look.palette.foreground;
        let ready = matches!(self.state, State::Live) && !self.capturing;
        let middle = place.left + place.width / 2.0;
        let side = f32::from(dp(SIDE));
        let away = f32::from(dp(SIDE_AWAY)).min(place.width / 2.0 - side / 2.0 - f32::from(dp(8.)));
        let newest = self.thumbnail.as_ref().filter(|_| self.last.is_some()).map(|(_, image)| image);
        let newest = newest.map(|image| self.turned.as_ref().map_or(image, |(_, turned)| turned).clone());
        let last = newest.map(|thumbnail| {
            let grow = self.arrival.map_or(1.0, |arrival| decelerate(arrival.progress(now)));
            let size = SIDE * (ARRIVAL_FROM + (1.0 - ARRIVAL_FROM) * grow);
            let radius = dp(SIDE_RADIUS * size / SIDE);
            self.button("last", Rect::around(middle - away, place.shutter, side, side))
                .child(
                    div()
                        .relative()
                        .size(dp(size))
                        .child(img(thumbnail).size_full().rounded(radius).object_fit(ObjectFit::Cover))
                        .when(self.developing > 0, |frame| frame.child(self.developing_arc(radius))),
                )
                .on_click(cx.listener(|this, _, _, cx| this.open_last(cx)))
        });
        let filming = self.filming();
        let disc = if self.countdown.is_some() {
            div().size(dp(STOP)).rounded(dp(6.)).bg(solid(RING))
        } else if filming {
            div().size(dp(RECORD_STOP)).rounded(dp(8.)).bg(solid(RECORD))
        } else if self.video {
            let ready = ready && self.film == Film::None;
            div().size(dp(RECORD_SIZE)).rounded_full().bg(color(RECORD, if ready { 1.0 } else { 0.4 }))
        } else {
            let release = if self.capturing { RELEASE_BUSY } else { RELEASE };
            div()
                .size(dp(release))
                .rounded_full()
                .bg(color(foreground, if ready { 1.0 } else { 0.4 }))
        };
        let counting = self.countdown.is_some();
        let shutter = f32::from(dp(SHUTTER));
        let shutter = self
            .button("shutter", Rect::around(middle, place.shutter, shutter, shutter))
            .group("shutter")
            .rounded_full()
            .bg(solid(if counting { foreground } else { RING }))
            .child(div().id("release").child(disc).when(ready && !counting && !self.video, |disc| {
                disc.group_active("shutter", |disc| disc.size(dp(RELEASE_PRESSED)))
            }))
            .on_click(cx.listener(|this, _, _, cx| this.release(cx)));
        let turn = self.turn.map_or(0.0, |turn| decelerate(turn.progress(now)));
        let angle = self.angle(now).to_radians() + std::f32::consts::PI * turn;
        let flip = self
            .button("flip", Rect::around(middle + away, place.shutter, side, side))
            .rounded(dp(SIDE_RADIUS))
            .bg(solid(RING))
            .child(icon(Icon::Flip, dp(ICON), solid(foreground)).with_transformation(Transformation::rotate(radians(angle))))
            .on_click(cx.listener(|this, _, _, cx| this.switch(cx)));
        let mut controls = vec![shutter.into_any_element()];
        // While a video is recorded there is nothing but to end it.
        if !filming {
            controls.extend(last.map(IntoElement::into_any_element));
            controls.push(flip.into_any_element());
        }
        controls
    }

    /// The row at the bottom: the settings, photo or video, the brightness.
    fn bottom_row(&self, place: &Place, now: Instant, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let look = &self.look;
        let size = f32::from(dp(place::ROW));
        let margin = f32::from(dp(MARGIN)) + size / 2.0;
        let (left, right) = (place.left + margin, place.left + place.width - margin);
        let foreground = solid(look.palette.foreground);
        let round = |id, x, chosen: bool| {
            self.button(id, Rect::around(x, place.bottom_row, size, size))
                .rounded_full()
                .bg(solid(if chosen { look.accent } else { RING }))
        };
        let settings = round("settings", left, false)
            .child(self.glyph(Icon::Settings, ICON, foreground, now))
            .on_click(cx.listener(|this, _, _, cx| this.show_panel(true, cx)));
        let tint = if self.adjusting { solid(look.on_accent) } else if self.bias != 0.0 { solid(look.accent) } else { foreground };
        let brightness = round("brightness", right, self.adjusting)
            .child(self.glyph(Icon::Sun, ICON, tint, now))
            .on_click(cx.listener(|this, _, _, cx| {
                this.adjusting = !this.adjusting;
                this.mark = None;
                cx.notify();
            }));
        let middle = place.left + place.width / 2.0;
        let pill = Rect::around(middle, place.bottom_row, 2.0 * size - f32::from(dp(4.)), size);
        let inner = size - f32::from(dp(4.));
        let half = pill.w / 2.0 - f32::from(dp(2.));
        let modes = div()
            .absolute()
            .left(px(pill.x))
            .top(px(pill.y))
            .w(px(pill.w))
            .h(px(pill.h))
            .rounded_full()
            .bg(solid(RING))
            .child(
                div()
                    .absolute()
                    .left(px(if self.video { pill.w - inner - f32::from(dp(2.)) } else { f32::from(dp(2.)) }))
                    .top(dp(2.))
                    .size(px(inner))
                    .rounded_full()
                    .bg(solid(look.accent)),
            )
            .children([("photo", Icon::Camera, false), ("video", Icon::Video, true)].map(|(id, glyph, video)| {
                let tint = if video == self.video { look.on_accent } else { look.palette.foreground };
                let left = if video { pill.w / 2.0 } else { pill.w / 2.0 - half };
                self.button(id, Rect::new(left, 0.0, half, size))
                    .child(self.glyph(glyph, 22., solid(tint), now))
                    .on_click(cx.listener(move |this, _, _, cx| this.choose_mode(video, cx)))
            }));
        if self.filming() {
            return vec![brightness.into_any_element()];
        }
        vec![settings.into_any_element(), modes.into_any_element(), brightness.into_any_element()]
    }

    /// The settings, up from the bottom of the screen, reading as the phone is
    /// held.
    fn panel(&self, place: &Place, height: f32, now: Instant, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let moved = self.panel_moves.map_or(1.0, |moves| decelerate(moves.progress(now)));
        let out = if self.panel { moved } else { 1.0 - moved };
        if out <= 0.0 {
            return None;
        }
        let look = &self.look;
        let one = f32::from(dp(1.));
        let (width, inner) = (place.width, PANEL * one);
        let angle = -(self.held as f32);
        let (wide, _) = place::seen(self.held, width, inner);
        let at = |rect: Rect| place::upright(rect, self.held, width, inner);
        let style = |size: f32, weight: FontWeight, color: u32| Type { size: sp(size), weight, color: solid(color), start: true };
        let inset = PANEL_INSET * one;
        let mut sheet = div()
            .id("panel")
            .occlude()
            .absolute()
            .left(px(place.left))
            .top(px(height - panel_height() * out))
            .w(px(width))
            .h(px(panel_height()))
            .rounded_t(dp(28.))
            .bg(solid(look.sheet))
            .child(
                div()
                    .absolute()
                    .top(dp(10.))
                    .left(px(width / 2.0 - 16. * one))
                    .w(dp(32.))
                    .h(dp(4.))
                    .rounded_full()
                    .bg(solid(look.palette.outline)),
            )
            .child(self.text(
                if self.video { tr("Video settings") } else { tr("Photo settings") },
                at(Rect::new(inset, PANEL_TITLE * one, wide - 2.0 * inset, 28. * one)),
                style(20., FontWeight::MEDIUM, look.palette.foreground),
                angle,
            ));
        let flash = |flash| {
            Box::new(move |this: &mut Self, cx: &mut Context<Self>| this.turn_flash(flash, cx)) as Choose
        };
        let mut rows: Vec<(&'static str, String, Vec<(Face, bool, Choose)>)> = Vec::new();
        if self.has_flash() {
            let modes = [(Flash::Off, Icon::FlashOff), (Flash::Auto, Icon::FlashAuto), (Flash::On, Icon::FlashOn)];
            let flash_mode = match self.flash_mode {
                Flash::Auto if self.video => Flash::Off,
                mode => mode,
            };
            let value = match flash_mode {
                Flash::Off => tr("Off"),
                Flash::Auto => tr("Auto"),
                Flash::On => tr("On"),
            };
            rows.push((
                "Flash",
                value.to_string(),
                modes
                    .into_iter()
                    .filter(|(mode, _)| !self.video || *mode != Flash::Auto)
                    .map(|(mode, glyph)| (Face::Icon(glyph), mode == flash_mode, flash(mode)))
                    .collect(),
            ));
        }
        let seconds = |timer: u32| larks_look::words::fill("{seconds} s", &[("seconds", &timer.to_string())]);
        rows.push((
            "Timer",
            if self.timer == 0 { tr("Off").to_string() } else { seconds(self.timer) },
            TIMERS
                .map(|timer| {
                    let face = if timer == 0 { Face::Icon(Icon::Block) } else { Face::Text(timer.to_string()) };
                    let choose: Choose = Box::new(move |this, _| this.timer = timer);
                    (face, timer == self.timer, choose)
                })
                .into(),
        ));
        rows.push((
            "Grid",
            if self.grid { tr("On") } else { tr("Off") }.to_string(),
            [(false, Icon::Block), (true, Icon::Gridlines)]
                .map(|(grid, glyph)| {
                    let choose: Choose = Box::new(move |this, _| this.grid = grid);
                    (Face::Icon(glyph), grid == self.grid, choose)
                })
                .into(),
        ));
        for (row, (name, value, choices)) in rows.into_iter().enumerate() {
            let top = (PANEL_ROWS + PANEL_ROW * row as f32) * one;
            let first = wide - inset - (CHOICE + CHOICE_PITCH * (choices.len() - 1) as f32) * one;
            let room = first - inset - 8. * one;
            sheet = sheet
                .child(self.text(
                    tr(name),
                    at(Rect::new(inset, top, room, 22. * one)),
                    style(14., FontWeight::NORMAL, look.palette.foreground),
                    angle,
                ))
                .child(self.text(
                    value,
                    at(Rect::new(inset, top + 22. * one, room, 24. * one)),
                    style(16., FontWeight::MEDIUM, look.accent),
                    angle,
                ));
            for (index, (face, chosen, choose)) in choices.into_iter().enumerate() {
                let size = CHOICE * one;
                let rect = at(Rect::new(first + CHOICE_PITCH * one * index as f32, top, size, size));
                let tint = if chosen { look.on_accent } else { look.palette.foreground };
                let choice = self
                    .button((name, index), rect)
                    .rounded(dp(if chosen { CHOICE / 2. } else { 12. }))
                    .bg(solid(if chosen { look.accent } else { look.key }))
                    .child(match face {
                        Face::Icon(glyph) => self.glyph(glyph, 22., solid(tint), now).into_any_element(),
                        Face::Text(text) => {
                            let style = Type { size: sp(16.), weight: FontWeight::SEMIBOLD, color: solid(tint), start: false };
                            self.text(text, Rect::new(0., 0., size, size), style, angle).into_any_element()
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        choose(this, cx);
                        cx.notify();
                    }));
                sheet = sheet.child(choice);
            }
        }
        Some(sheet)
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

    fn camera_screen(&self, window: &Window, now: Instant, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        let height = f32::from(size.height);
        let place = place::place(f32::from(size.width), height, self.shape(), f32::from(dp(1.)), GESTURE_INSET);
        div()
            .size_full()
            .relative()
            .child(self.preview(place.preview, place.covered, height, now, cx))
            .children(self.top_row(&place, now, cx))
            .children(self.controls(&place, now, cx))
            .children(self.bottom_row(&place, now, cx))
            .children(self.panel(&place, height, now, cx))
    }
}

/// How a line of text looks.
struct Type {
    size: gpui::Pixels,
    weight: FontWeight,
    color: Hsla,
    /// From the start of its room, rather than in the middle.
    start: bool,
}

/// What a choice in the settings shows, and what it does.
enum Face {
    Icon(Icon),
    Text(String),
}

type Choose = Box<dyn Fn(&mut Camera, &mut Context<Camera>)>;

/// The settings' height with the shell's gesture zone under them.
fn panel_height() -> f32 {
    f32::from(dp(PANEL)) + GESTURE_INSET
}

/// Where the brightness's slider is on the picture at `preview`: over the
/// zooms.
fn slider(preview: Rect, covered: f32) -> Rect {
    let width = f32::from(dp(ADJUST)).min(preview.w - f32::from(dp(24.)));
    let height = f32::from(dp(BAR));
    let bottom = preview.bottom() - covered - f32::from(dp(ZOOM_AWAY + ZOOM + 2. + 10.));
    Rect::new(preview.x + (preview.w - width) / 2.0, bottom - height, width, height)
}

/// How long a video is, as its chip shows it.
fn length(time: Duration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes:02}:{seconds:02}") }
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
        self.turn_thumbnail(window);
        window.keep_screen_on(self.filming());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_says_how_long_it_is() {
        let length = |seconds| length(Duration::from_secs(seconds));
        assert_eq!((length(0), length(75), length(3605)), ("00:00".into(), "01:15".into(), "1:00:05".into()));
    }
}
