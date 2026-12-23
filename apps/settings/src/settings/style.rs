//! Android's Wallpaper and style: the lock and home screens as they look
//! now, side by side, over what changes each; the pages for the lock
//! screen's clock and shortcuts, which try a choice out on the picture until
//! Apply; and a wallpaper tried out before it is set.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, Div, FontWeight, ObjectFit, RenderImage, ScrollEvent, Stateful,
    TouchPhase, Window, div, img, prelude::*, px,
};
use larks_look::{Tween, lerp};
use larks_look_gpui::{Icon, dp, icon, say, solid, sp, weight};
use serde_json::{Value, json};

use super::page::FAINT;
use super::{Dialog, GUTTER, INSET, Layer, Screen, Settings, bar};
use crate::catalog::{self, Source};
use crate::larks;
use crate::wallpaper::{self, Choice, Placement, Target};

/// The page's parts, dp: Android's, measured.
const HEAD_TOP: f32 = 56.7;
const LABEL: f32 = 30.8;
const TALL: f32 = 530.;
const SHORT: f32 = 300.;
const BETWEEN: f32 = 16.;
const UNDER_PREVIEW: f32 = 12.;
const WALLS_TALL: f32 = 196.;
const WALLS_SHORT: f32 = 48.;
const WALLS_NARROW: f32 = 180.;
const WALLS_GAP: f32 = 4.;
const TILES: f32 = 132.;
const TILE: f32 = 60.;
const CORNER: f32 = 8.;
/// The tallest a preview is, in shares of the page, on another screen.
const TALL_SHARE: f32 = 0.612;
const SHORT_SHARE: f32 = 0.347;
/// How much of the screen beside the shown one is covered.
const SHADE: f32 = 0.6;
/// A slide from one screen to the other, in milliseconds.
const TURN: u64 = 300;
/// The part of a page a finger moves before it turns.
const TURNS_AT: f32 = 0.2;
/// How long to wait for the shell's picture, asking the folder meanwhile.
pub(super) const PICTURE_WAIT: Duration = Duration::from_millis(40);
pub(super) const PICTURE_TRIES: usize = 50;
/// The shell takes a new wallpaper up in this time.
const WALLPAPER_SETTLES: Duration = Duration::from_millis(900);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Face {
    #[default]
    Lock,
    Home,
}

impl Face {
    fn place(self) -> f32 {
        match self {
            Face::Lock => 0.0,
            Face::Home => 1.0,
        }
    }
}

/// A picture the shell drew, with its size.
pub(super) type Picture = (Arc<RenderImage>, (u32, u32));

/// A wallpaper tried out, and its picture once read.
struct Tried {
    choice: Choice,
    picture: Option<(PathBuf, (u32, u32))>,
}

#[derive(Default)]
pub(super) struct Style {
    face: Face,
    /// The slide to `face`, from where it began.
    turn: Option<(f32, Tween)>,
    /// Where the screens are under a finger, and whether it moves them.
    held: Option<(f32, bool)>,
    /// The lock screen, whole, and its face without the wallpaper.
    lock: Option<Picture>,
    bare: Option<Picture>,
    asks: u64,
    /// What to ask the shell for once it has answered.
    wanted: Option<Value>,
    asking: bool,
    /// Chosen on the Clock and Shortcuts pages, not applied yet.
    clock: Option<f32>,
    shortcuts: [Option<usize>; 2],
    right: bool,
    tried: Option<Tried>,
}

/// Where the screens are between lock (0) and home (1).
fn place(style: &Style, now: Instant) -> f32 {
    if let Some((at, true)) = style.held {
        return at;
    }
    let to = style.face.place();
    style.turn.as_ref().map_or(to, |(from, turn)| {
        lerp(*from, to, larks_look::ease_out_cubic(turn.progress(now)))
    })
}

/// The screen a finger that began on `face` leaves showing.
fn released(face: Face, at: f32) -> Face {
    match at - face.place() {
        moved if moved > TURNS_AT => Face::Home,
        moved if moved < -TURNS_AT => Face::Lock,
        _ => face,
    }
}

/// How far the head has folded, `scrolled` of the way it folds over.
fn folded(scrolled: f32, over: f32) -> f32 {
    if over <= 0.0 {
        return 0.0;
    }
    (scrolled / over).clamp(0.0, 1.0)
}

pub(super) fn folder() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(|runtime| PathBuf::from(runtime).join("larks/home-picture"))
}

/// The shell's PNG as GPUI draws it.
pub(super) fn decoded(file: &PathBuf) -> Option<Picture> {
    let mut picture = image::open(file).ok()?.into_rgba8();
    let size = picture.dimensions();
    for pixel in picture.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let frame = image::Frame::new(picture);
    Some((Arc::new(RenderImage::new(vec![frame])), size))
}

/// The shortcuts Android lists, in its order: its name, icon and which of
/// ours it is, if we have it.
const SHORTCUTS: [(&str, Icon, Option<usize>); 10] = [
    ("None", Icon::LinkOff, Some(0)),
    ("Calendar", Icon::Calendar, None),
    ("Device controls", Icon::Home, None),
    ("Mute", Icon::BellOff, Some(4)),
    ("QR code scanner", Icon::QrScan, None),
    ("Calculator", Icon::Calculator, None),
    ("Camera", Icon::Camera, Some(2)),
    ("Do not disturb", Icon::ModeDnd, Some(3)),
    ("Now Playing", Icon::NowPlaying, None),
    ("Flashlight", Icon::Flashlight, Some(1)),
];
const SHORTCUT_KEYS: [&str; 2] = ["lockdisplay.shortcuts.left", "lockdisplay.shortcuts.right"];
const CLOCK_KEY: &str = "style.clock.size";

fn shortcut(option: usize) -> Option<(&'static str, Icon)> {
    SHORTCUTS
        .iter()
        .find(|(.., ours)| *ours == Some(option))
        .map(|&(name, glyph, _)| (name, glyph))
}

/// A tab at the foot of a picker: its name, its icon while it is on, whether
/// it is, and what a tap does; None for one that has no page yet.
pub(super) struct Tab {
    pub id: &'static str,
    pub label: &'static str,
    pub glyph: Icon,
    pub on: bool,
    pub pick: Option<Rc<dyn Fn(&mut Settings, &mut Context<Settings>)>>,
}

impl Settings {
    pub(super) fn style_animating(&self, now: Instant) -> bool {
        self.style
            .turn
            .as_ref()
            .is_some_and(|(_, turn)| turn.running(now))
    }

    /// Whether the page `id` is one of these, drawn whole.
    pub(super) fn is_style_page(id: &str) -> bool {
        ["style", "style.clock", "lockdisplay.shortcuts"].contains(&id)
    }

    /// Fills a page of these as it opens, nothing tried out.
    pub(super) fn read_style(&mut self, cx: &mut Context<Self>) {
        self.style.clock = None;
        self.style.shortcuts = [None; 2];
        self.style.held = None;
        self.ask_lock_picture(cx);
        if self.screen.is_page("style") {
            self.read_home_preview(cx);
            self.read_wallpapers(Target::Home, cx);
        }
    }

    /// Asks the shell for the lock screen, as tried out here.
    fn ask_lock_picture(&mut self, cx: &mut Context<Self>) {
        let mut request = json!({});
        if self.screen == Screen::WallpaperPreview {
            request["wall"] = json!(false);
        }
        if let Some(scale) = self.style.clock {
            request["clockScale"] = json!(scale);
        }
        for (ix, side) in ["left", "right"].into_iter().enumerate() {
            if let Some(word) = self.style.shortcuts[ix].and_then(|option| {
                match catalog::find(SHORTCUT_KEYS[ix])?.source {
                    Source::Words(_, words) => words.get(option),
                    _ => None,
                }
            }) {
                request[side] = json!(word);
            }
        }
        self.style.wanted = Some(request);
        self.next_lock_picture(cx);
    }

    /// One request at a time: a slider moves faster than the shell draws.
    fn next_lock_picture(&mut self, cx: &mut Context<Self>) {
        if self.style.asking {
            return;
        }
        let (Some(folder), Some(mut request)) = (folder(), self.style.wanted.take()) else {
            return;
        };
        self.style.asking = true;
        self.style.asks += 1;
        // New since Settings began, too: the shell answers a request once.
        let ask = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64)
            + self.style.asks;
        request["ask"] = json!(ask);
        let bare = request["wall"] == json!(false);
        cx.spawn(async move |this, cx| {
            let answer = folder.join(format!("lock-{ask}.png"));
            let mut picture = None;
            if std::fs::write(folder.join("lock-request"), request.to_string()).is_ok() {
                for _ in 0..PICTURE_TRIES {
                    cx.background_executor().timer(PICTURE_WAIT).await;
                    if answer.exists() {
                        let file = answer.clone();
                        picture = cx
                            .background_spawn(async move {
                                let picture = decoded(&file);
                                let _ = std::fs::remove_file(&file);
                                picture
                            })
                            .await;
                        break;
                    }
                }
            }
            let _ = this.update(cx, |view, cx| {
                view.style.asking = false;
                if picture.is_some() {
                    let kept = if bare {
                        &mut view.style.bare
                    } else {
                        &mut view.style.lock
                    };
                    if let Some((old, _)) = std::mem::replace(kept, picture) {
                        cx.drop_image(old, None);
                    }
                    cx.notify();
                }
                view.next_lock_picture(cx);
            });
        })
        .detach();
    }

    fn turn_to(&mut self, face: Face, cx: &mut Context<Self>) {
        let from = place(&self.style, Instant::now());
        self.style.held = None;
        self.style.face = face;
        self.style.turn = Some((from, self.look.tween(TURN)));
        cx.notify();
    }

    /// A finger across the screens moves them; `pitch` is from one to the
    /// other.
    fn pager_scrolled(
        &mut self,
        event: &ScrollEvent,
        pitch: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let delta = event.delta.pixel_delta(window.line_height());
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        if event.touch_phase == TouchPhase::Started {
            self.style.held = Some((place(&self.style, Instant::now()), false));
        }
        let Some((at, moving)) = self.style.held else {
            // What is left of a flick across does not scroll the page.
            if dx.abs() > dy.abs() {
                cx.stop_propagation();
            }
            return;
        };
        let moving = moving || dx.abs() > dy.abs();
        if moving {
            self.style.held = Some(((at - dx / pitch).clamp(0.0, 1.0), true));
            cx.stop_propagation();
            cx.notify();
        } else if dy != 0.0 {
            // It began down the page, and stays there.
            self.style.held = None;
        }
        if matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled)
            && let Some((at, moving)) = self.style.held
        {
            if moving {
                self.turn_to(released(self.style.face, at), cx);
            }
            self.style.held = None;
        }
    }

    /// Pictures are cut square: a frame in the colour around them rounds
    /// them, just wide enough to reach their corners.
    fn rounding(corner: f32, around: gpui::Hsla) -> Div {
        let wide = (corner * 0.45).ceil();
        div()
            .absolute()
            .top(px(-wide))
            .left(px(-wide))
            .right(px(-wide))
            .bottom(px(-wide))
            .rounded(px(corner + wide))
            .border(px(wide))
            .border_color(around)
    }

    /// The lock screen as it is, or its face over a wallpaper tried out.
    fn lock_layers(&self, size: (f32, f32), tried: bool) -> Vec<AnyElement> {
        let mut layers = Vec::new();
        if tried {
            layers.extend(self.tried_layer(size));
        }
        let picture = if tried {
            &self.style.bare
        } else {
            &self.style.lock
        };
        layers.extend(picture.as_ref().map(|(picture, _)| {
            img(picture.clone())
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .object_fit(ObjectFit::Fill)
                .into_any_element()
        }));
        layers
    }

    fn tried_layer(&self, size: (f32, f32)) -> Option<AnyElement> {
        let (file, picture) = self.style.tried.as_ref()?.picture.as_ref()?;
        let [left, top, w, h] = Placement::default().frame(size, *picture);
        Some(
            img(file.clone())
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(w))
                .h(px(h))
                .object_fit(ObjectFit::Fill)
                .into_any_element(),
        )
    }

    /// A screen, `width` by `height`, made of `layers`.
    pub(super) fn screen_card(
        &self,
        (width, height): (f32, f32),
        corner: f32,
        layers: Vec<AnyElement>,
    ) -> Div {
        div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .overflow_hidden()
                    .bg(solid(self.look.palette.raised))
                    .children(layers),
            )
            .child(Self::rounding(corner, larks_look_gpui::backing(&self.look)))
    }

    /// Lock and home side by side, `height` tall in a page `width` wide, the
    /// shown one in the middle; `labels` is how plainly the other's name
    /// shows, None for no names.
    #[allow(clippy::too_many_arguments)]
    fn pager(
        &self,
        width: f32,
        (card, height): (f32, f32),
        corner: f32,
        labels: Option<f32>,
        tried: bool,
        now: Instant,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let at = place(&self.style, now);
        let pitch = card + f32::from(dp(BETWEEN));
        let middle = (width - card) / 2.0;
        let label = labels.map_or(0.0, |_| f32::from(dp(LABEL)));
        let canvas = self.look.palette.canvas;
        let screens = [
            ("style.lock", "Lock screen", Face::Lock),
            ("style.home", "Home screen", Face::Home),
        ]
        .map(|(id, name, face)| {
            let away = (face.place() - at).abs();
            let picture = match face {
                Face::Lock => self.screen_card(
                    (card, height),
                    corner,
                    self.lock_layers((card, height), tried),
                ),
                Face::Home if tried => {
                    let mut layers: Vec<_> = self.tried_layer((card, height)).into_iter().collect();
                    layers.extend(self.home_layer());
                    self.screen_card((card, height), corner, layers)
                }
                Face::Home => self.home_preview((card, height)),
            };
            let shade = div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(larks_look_gpui::color(canvas, SHADE * away));
            let screen = div()
                .id(id)
                .absolute()
                .top_0()
                .left(px(middle + (face.place() - at) * pitch))
                .w(px(card))
                .children(labels.map(|plain| {
                    div()
                        .h(px(label))
                        .text_center()
                        .text_size(sp(14.))
                        .font_weight(weight(FontWeight::MEDIUM))
                        .opacity(lerp(1.0, 0.45 * plain, away))
                        .child(say(name))
                }))
                .child(picture.child(shade));
            if layer.live() && self.dialog.is_none() && away > 0.5 {
                screen.on_click(cx.listener(move |this, _, _, cx| this.turn_to(face, cx)))
            } else {
                screen
            }
        });
        let pager = div()
            .id("style.pager")
            .relative()
            .w(px(width))
            .h(px(label + height))
            .overflow_hidden()
            .children(screens);
        if layer.live() {
            pager.on_scroll(cx.listener(move |this, event, window, cx| {
                this.pager_scrolled(event, pitch, window, cx)
            }))
        } else {
            pager
        }
    }

    /// The whole of Wallpaper and style, `width` by `height`: the screens
    /// and the wallpapers fold up as the rows come up under them.
    pub(super) fn style_screen(
        &mut self,
        (width, height): (f32, f32),
        layer: Layer,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let m = |value: f32| f32::from(dp(value));
        let scroll = self.scrolls.entry("style").or_default().clone();
        let tall = m(TALL).min(height * TALL_SHARE);
        let short = m(SHORT).min(height * SHORT_SHARE);
        let over = tall - short + m(WALLS_TALL - WALLS_SHORT);
        let fold = folded(-f32::from(scroll.offset().y), over);
        let top = m(HEAD_TOP) - INSET;
        let shape = self.home_shape().unwrap_or(width / height);
        let preview = lerp(tall, short, fold);
        let head =
            |preview: f32, walls: f32| m(LABEL) + preview + m(UNDER_PREVIEW) + walls + m(WALLS_GAP);
        let walls = lerp(m(WALLS_TALL), m(WALLS_SHORT), fold);
        let pager = self.pager(
            width,
            (preview * shape, preview),
            m(CORNER),
            Some(fold),
            false,
            now,
            layer,
            cx,
        );
        let at = place(&self.style, now);
        let (shown, seen) = if at < 0.5 {
            (Face::Lock, 1.0 - 2.0 * at)
        } else {
            (Face::Home, 2.0 * at - 1.0)
        };
        let rows = self.style_rows(shown, layer, cx);
        let head_shown = div()
            .id("style.head")
            .absolute()
            .top(px(top))
            .left_0()
            .w(px(width))
            .h(px(head(preview, walls)))
            .bg(larks_look_gpui::backing(&self.look))
            // The rows go under it, and take no taps there.
            .block_mouse_except_scroll()
            .child(pager)
            .child(
                div()
                    .pt(dp(UNDER_PREVIEW))
                    .flex()
                    .justify_center()
                    .child(self.walls_card(width, walls, fold, layer, cx)),
            );
        let list = div()
            .id("style.rows")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .child(
                div()
                    // Enough to fold the head whatever the rows are.
                    .min_h(px(height - INSET + over))
                    .px(dp(GUTTER))
                    .pt(px(top + head(tall, m(WALLS_TALL))))
                    .pb(px(self.list_bottom(now)))
                    .child(rows.opacity(seen)),
            );
        div()
            .size_full()
            .relative()
            .child(list)
            .child(head_shown)
            .into_any_element()
    }

    /// The first of your wallpapers over a button for all of them, which is
    /// what is left of it once the head has folded.
    fn walls_card(
        &self,
        width: f32,
        height: f32,
        fold: f32,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Div {
        let live = layer.live() && self.dialog.is_none();
        let wide = width - 2.0 * f32::from(dp(GUTTER));
        let raised = solid(self.look.palette.raised);
        let corner = f32::from(dp(28.));
        let face = self.style.face;
        let tiles = self
            .wallpapers
            .choices
            .iter()
            .filter_map(|choice| Some((choice, self.wallpapers.thumbs.get(&choice.resource)?)))
            .take(3)
            .zip([172., 114.7, 40.3])
            .map(|((choice, thumb), wide)| {
                let tile = div()
                    .id(gpui::SharedString::from(choice.resource.clone()))
                    .relative()
                    .flex_none()
                    .w(dp(wide))
                    .h(dp(TILES))
                    .overflow_hidden()
                    .child(img(thumb.clone()).size_full().object_fit(ObjectFit::Cover))
                    .child(Self::rounding(
                        corner.min(f32::from(dp(wide)) / 2.0),
                        raised,
                    ));
                let choice = choice.clone();
                self.live(tile, live && fold < 0.3, cx, move |this, window, cx| {
                    this.try_wallpaper(choice.clone(), window, cx)
                })
            });
        let button = div()
            .id("style.walls")
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(dp(WALLS_SHORT))
            .flex()
            .items_center()
            .justify_center()
            .gap(dp(11.))
            .text_color(solid(self.look.accent_text))
            .text_size(sp(15.))
            .font_weight(weight(FontWeight::MEDIUM))
            .child(icon(Icon::Frame, dp(20.), solid(self.look.accent_text)))
            .child(say(if fold > 0.5 {
                "Wallpapers"
            } else {
                "More wallpapers"
            }));
        div()
            .relative()
            .flex_none()
            .w(px(lerp(wide, f32::from(dp(WALLS_NARROW)), fold)))
            .h(px(height))
            .rounded(px(corner.min(height / 2.0)))
            .overflow_hidden()
            .bg(raised)
            .when(fold < 0.5, |card| {
                card.child(
                    div()
                        .absolute()
                        .top(dp(16.))
                        .left(dp(16.))
                        .right(dp(16.))
                        .flex()
                        .justify_center()
                        .gap(dp(8.))
                        .opacity(1.0 - 2.0 * fold)
                        .children(tiles),
                )
            })
            .child(self.live(button, live, cx, move |this, window, cx| {
                this.wallpapers.target = match face {
                    Face::Lock => Target::Lock,
                    Face::Home => Target::Home,
                };
                this.open(Screen::Wallpapers, window, cx)
            }))
    }

    /// What changes `face`: a card each, with a small drawing of how it is.
    fn style_rows(&self, face: Face, layer: Layer, cx: &mut Context<Self>) -> Div {
        let accent = solid(self.look.accent);
        let plain = solid(self.look.palette.foreground);
        let glyph = |glyph: Icon, size: f32| icon(glyph, dp(size), plain).into_any_element();
        let rows: Vec<(&'static str, Option<AnyElement>)> = match face {
            Face::Lock => {
                let digits = |digits: &'static str| {
                    div()
                        .h(dp(20.))
                        .text_size(sp(22.))
                        .line_height(sp(20.))
                        .font_weight(weight(FontWeight::SEMIBOLD))
                        .child(digits)
                };
                let clock = div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(digits("09"))
                    .child(digits("30"));
                let sides = div().flex().gap(dp(4.)).children(
                    (0..2)
                        .filter_map(|side| shortcut(self.shortcut_shown(side)))
                        .map(|(_, each)| icon(each, dp(20.), plain)),
                );
                vec![
                    ("style.pack", Some(glyph(Icon::Wand, 24.))),
                    ("style.clock", Some(clock.into_any_element())),
                    ("style.shortcuts", Some(sides.into_any_element())),
                    ("style.notifications", None),
                    ("style.more", None),
                ]
            }
            Face::Home => vec![
                ("style.pack", Some(glyph(Icon::Wand, 24.))),
                (
                    "style.accent",
                    Some(
                        div()
                            .size(dp(36.))
                            .rounded_full()
                            .bg(accent)
                            .into_any_element(),
                    ),
                ),
                (
                    "style.contrast",
                    Some(icon(Icon::Eye, dp(40.), accent).into_any_element()),
                ),
                (
                    "style.icons",
                    Some(
                        div()
                            .size(dp(44.))
                            .rounded_full()
                            .bg(gpui::black())
                            .into_any_element(),
                    ),
                ),
            ],
        };
        let last = rows.len() - 1;
        let cards = rows
            .into_iter()
            .enumerate()
            .filter_map(|(ix, (key, drawing))| {
                let item = catalog::find(key)?;
                let soon = matches!(item.source, Source::Fixed);
                let detail = match key {
                    "style.shortcuts" => {
                        let names: Vec<_> = (0..2)
                            .filter_map(|side| shortcut(self.shortcut_shown(side)))
                            .map(|(name, _)| larks_look::words::tr(name))
                            .collect();
                        Some(names.join(", ").into())
                    }
                    "style.contrast" => Some(self.shown(item)),
                    "style.accent" => None,
                    _ => self.detail(item),
                };
                let words = div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(sp(18.))
                            .font_weight(weight(FontWeight::MEDIUM))
                            .child(say(item.title)),
                    )
                    .children(detail.map(|detail| {
                        div()
                            .text_size(sp(14.))
                            .text_color(solid(self.look.palette.secondary))
                            .child(say(detail))
                    }));
                let row = div()
                    .id(key)
                    .flex()
                    .items_center()
                    .gap(dp(16.))
                    .pl(dp(16.))
                    .pr(dp(16.))
                    .min_h(dp(if drawing.is_some() { 84. } else { 77.7 }))
                    .child(words.when(soon, |words| words.opacity(FAINT)))
                    .children(drawing.map(|drawing| {
                        div()
                            .flex_none()
                            .size(dp(TILE))
                            .rounded(dp(20.))
                            .bg(solid(self.look.palette.canvas))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(div().when(soon, |all| all.opacity(FAINT)).child(drawing))
                    }));
                let card = self.card(row, (ix == 0, ix == last));
                Some(
                    self.live(card, layer.live() && !soon, cx, move |this, window, cx| {
                        this.act(item, window, cx)
                    }),
                )
            });
        self.cards().children(cards.collect::<Vec<_>>())
    }

    fn shortcut_shown(&self, side: usize) -> usize {
        self.style.shortcuts[side].unwrap_or_else(|| self.shortcut_kept(side))
    }

    fn shortcut_kept(&self, side: usize) -> usize {
        catalog::find(SHORTCUT_KEYS[side])
            .and_then(|item| self.picked(item))
            .unwrap_or(0)
    }

    /// The bar of a page that tries things out: X leaves them, Apply keeps
    /// them.
    pub(super) fn picker_top(
        &self,
        title: &'static str,
        ready: bool,
        layer: Layer,
        cx: &mut Context<Self>,
        apply: fn(&mut Self, &mut Context<Self>),
    ) -> Div {
        self.top_row()
            .child(self.round_button("back", Icon::Close, layer, cx))
            .child(self.title(title))
            .child(self.live(
                self.top_pill("Apply", ready),
                layer.live() && ready,
                cx,
                move |this, _, cx| apply(this, cx),
            ))
    }

    fn top_pill(&self, label: &'static str, ready: bool) -> Stateful<Div> {
        let palette = &self.look.palette;
        let (fill, text) = if ready {
            (solid(self.look.accent), solid(self.look.on_accent))
        } else {
            (
                solid(palette.foreground).opacity(0.1),
                solid(palette.foreground).opacity(0.38),
            )
        };
        div()
            .id("picker.apply")
            .flex_none()
            .h(dp(48.))
            .px(dp(16.))
            .flex()
            .items_center()
            .rounded_full()
            .bg(fill)
            .text_color(text)
            .text_size(sp(14.))
            .font_weight(weight(FontWeight::MEDIUM))
            .child(say(label))
    }

    /// The tabs at a picker's foot.
    pub(super) fn picker_tabs(&self, tabs: Vec<Tab>, layer: Layer, cx: &mut Context<Self>) -> Div {
        let palette = &self.look.palette;
        let tabs = tabs.into_iter().map(|tab| {
            let color = solid(if tab.on {
                palette.foreground
            } else {
                palette.secondary
            });
            let shown = div()
                .id(tab.id)
                .h(dp(40.))
                .flex_auto()
                .flex()
                .items_center()
                .justify_center()
                .gap(dp(9.))
                .rounded_full()
                .when(tab.on, |shown| {
                    shown
                        .bg(solid(palette.track))
                        .child(icon(tab.glyph, dp(18.), color))
                })
                .text_color(color)
                .text_size(sp(15.))
                .font_weight(weight(FontWeight::MEDIUM))
                .child(say(tab.label));
            match tab.pick {
                Some(pick) => self
                    .live(shown, layer.live(), cx, move |this, _, cx| pick(this, cx))
                    .into_any_element(),
                None => shown.opacity(FAINT).into_any_element(),
            }
        });
        let tabs: Vec<_> = tabs.collect();
        div()
            .mx(dp(17.5))
            .h(dp(63.6))
            .px(dp(11.6))
            .rounded_full()
            .bg(solid(palette.control))
            .flex()
            .items_center()
            .children(tabs)
    }

    /// The clock's and the shortcuts' page: the lock screen over what
    /// changes it and the tabs. It does not scroll.
    fn picker_screen(
        &self,
        (width, height): (f32, f32),
        sheet_height: f32,
        sheet: Div,
        tabs: Div,
    ) -> AnyElement {
        let gap = f32::from(dp(8.));
        let top = bar(&self.screen).content - INSET + f32::from(dp(8.));
        let foot = f32::from(dp(8.4));
        let controls = sheet_height + gap + f32::from(dp(63.6));
        let wide = width > height;
        let tall = if wide {
            height - INSET - top - foot
        } else {
            height - INSET - top - controls - foot - f32::from(dp(12.))
        }
        .max(0.0);
        let shape = self
            .style
            .lock
            .as_ref()
            .map_or(width / height, |(_, (w, h))| *w as f32 / *h as f32);
        let size = (tall * shape, tall);
        let picture = self.screen_card(size, f32::from(dp(CORNER)), self.lock_layers(size, false));
        let below = div()
            .flex()
            .flex_col()
            .gap(px(gap))
            .child(sheet.h(px(sheet_height)))
            .child(tabs);
        let page = div()
            .size_full()
            .px(dp(GUTTER))
            .pt(px(top))
            .pb(px(foot))
            .flex()
            .justify_between();
        if wide {
            page.gap(dp(GUTTER))
                .items_center()
                .child(div().flex_none().child(picture))
                .child(below.flex_1().min_w_0())
        } else {
            page.flex_col()
                .child(div().flex().justify_center().child(picture))
                .child(below)
        }
        .into_any_element()
    }

    fn picker_sheet(&self) -> Div {
        div()
            .rounded(dp(28.))
            .overflow_hidden()
            .bg(solid(self.look.palette.raised))
            .flex()
            .flex_col()
    }

    fn clock_range(&self) -> Option<(&'static str, f32, f32)> {
        match catalog::find(CLOCK_KEY)?.source {
            Source::Range(path, low, high) => Some((path, low as f32, high as f32)),
            _ => None,
        }
    }

    fn clock_kept(&self) -> f32 {
        let start = 1.0;
        self.clock_range()
            .and_then(|(path, ..)| self.kept(path)?.as_f64())
            .map_or(start, |scale| scale as f32)
    }

    pub(super) fn clock_top(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let ready = self
            .style
            .clock
            .is_some_and(|scale| (scale - self.clock_kept()).abs() > 0.001);
        self.picker_top("Clock", ready, layer, cx, |this, cx| {
            let (Some(scale), Some((path, ..))) = (this.style.clock.take(), this.clock_range())
            else {
                return;
            };
            let scale = (f64::from(scale) * 1000.0).round() / 1000.0;
            this.change(
                "Clock",
                move |document| larks::put(document, path, json!(scale)),
                cx,
            );
        })
    }

    pub(super) fn clock_screen(
        &self,
        size: (f32, f32),
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (_, low, high) = self.clock_range().unwrap_or(("", 0.65, 1.4));
        let scale = self.style.clock.unwrap_or_else(|| self.clock_kept());
        let level = ((scale - low) / (high - low)).clamp(0.0, 1.0);
        let slider = self.slider(
            CLOCK_KEY,
            catalog::SliderLook::Side,
            level,
            layer.live() && self.dialog.is_none(),
            cx,
            Rc::new(move |this: &mut Self, level, _, cx| {
                let scale = lerp(low, high, level.clamp(0.0, 1.0));
                this.style.clock = Some((scale * 100.0).round() / 100.0);
                this.ask_lock_picture(cx);
                cx.notify();
            }),
        );
        let line = div()
            .flex()
            .child(
                div()
                    .flex_1()
                    .text_size(sp(18.))
                    .font_weight(weight(FontWeight::MEDIUM))
                    .child(say("Clock size")),
            )
            .child(
                div()
                    .text_color(solid(self.look.palette.secondary))
                    .child(format!("{:.0}%", scale * 100.0)),
            );
        let sheet = self
            .picker_sheet()
            .justify_center()
            .px(dp(20.))
            .gap(dp(4.))
            .child(line)
            .child(slider);
        let tab = |id, label, glyph, on: bool| Tab {
            id,
            label,
            glyph,
            on,
            pick: None,
        };
        let mut size_tab = tab("clock.size", "Size", Icon::TextSize, true);
        size_tab.pick = Some(Rc::new(|_, _| {}));
        let tabs = self.picker_tabs(
            vec![
                tab("clock.style", "Style", Icon::Clock, false),
                tab("clock.color", "Color", Icon::Palette, false),
                size_tab,
            ],
            layer,
            cx,
        );
        self.picker_screen(size, f32::from(dp(104.)), sheet, tabs)
    }

    pub(super) fn shortcuts_top(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let ready = (0..2).any(|side| self.shortcut_shown(side) != self.shortcut_kept(side));
        self.picker_top("Shortcuts", ready, layer, cx, |this, cx| {
            let tried = std::mem::take(&mut this.style.shortcuts);
            let words: Vec<_> = (0..2)
                .filter_map(|side| match catalog::find(SHORTCUT_KEYS[side])?.source {
                    Source::Words(path, words) => Some((path, *words.get(tried[side]?)?)),
                    _ => None,
                })
                .collect();
            this.change(
                "Shortcuts",
                move |document| {
                    for &(path, word) in &words {
                        larks::put(document, path, json!(word));
                    }
                },
                cx,
            );
        })
    }

    pub(super) fn shortcuts_screen(
        &self,
        size: (f32, f32),
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let side = usize::from(self.style.right);
        let shown = self.shortcut_shown(side);
        let tile = |(name, glyph, ours): (&'static str, Icon, Option<usize>),
                    cx: &mut Context<Self>| {
            let on = ours == Some(shown);
            let (fill, color) = if on {
                (self.look.accent, self.look.on_accent)
            } else {
                (self.look.palette.canvas, self.look.palette.foreground)
            };
            let tile = div()
                .id(name)
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_center()
                .gap(dp(8.))
                .child(
                    div()
                        .size(dp(60.))
                        .rounded(dp(if on { 20. } else { 30. }))
                        .bg(solid(fill))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(glyph, dp(24.), solid(color))),
                )
                .child(
                    div()
                        .text_center()
                        .text_size(sp(12.))
                        .line_height(sp(15.))
                        .font_weight(weight(FontWeight::MEDIUM))
                        .child(say(name)),
                );
            match ours {
                Some(option) => self
                    .live(tile, layer.live(), cx, move |this, _, cx| {
                        this.style.shortcuts[side] = Some(option);
                        this.ask_lock_picture(cx);
                        cx.notify();
                    })
                    .into_any_element(),
                None => tile.opacity(FAINT).into_any_element(),
            }
        };
        let mut sheet = self.picker_sheet().p(dp(16.)).gap(dp(10.));
        for row in SHORTCUTS.chunks(5) {
            let tiles: Vec<_> = row.iter().map(|&each| tile(each, cx)).collect();
            sheet = sheet.child(div().h(dp(104.)).flex().children(tiles));
        }
        let tab = |right: bool, id, label| Tab {
            id,
            label,
            glyph: shortcut(self.shortcut_shown(usize::from(right)))
                .map_or(Icon::LinkOff, |(_, glyph)| glyph),
            on: self.style.right == right,
            pick: Some(Rc::new(move |this: &mut Self, cx: &mut Context<Self>| {
                this.style.right = right;
                cx.notify();
            })),
        };
        let tabs = self.picker_tabs(
            vec![
                tab(false, "shortcuts.left", "Left shortcut"),
                tab(true, "shortcuts.right", "Right shortcut"),
            ],
            layer,
            cx,
        );
        self.picker_screen(size, f32::from(dp(250.)), sheet, tabs)
    }

    /// Opens a wallpaper under the lock and home screens, before it is set.
    pub(super) fn try_wallpaper(
        &mut self,
        choice: Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let file = choice
            .file
            .clone()
            .or_else(|| choice.resource.strip_prefix("file:").map(PathBuf::from));
        self.style.tried = Some(Tried {
            choice: choice.clone(),
            picture: None,
        });
        self.open_aside(Screen::WallpaperPreview, window, cx);
        cx.spawn(async move |this, cx| {
            let picture = cx
                .background_spawn(async move { wallpaper::preview(&file?) })
                .await;
            let _ = this.update(cx, |view, cx| {
                if let Some(tried) = &mut view.style.tried
                    && tried.choice.resource == choice.resource
                {
                    tried.picture = picture;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Fills the wallpaper's preview as it opens.
    pub(super) fn read_tried(&mut self, cx: &mut Context<Self>) {
        self.style.clock = None;
        self.style.shortcuts = [None; 2];
        self.ask_lock_picture(cx);
        self.read_home_preview(cx);
    }

    pub(super) fn tried_top(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        self.top_row()
            .child(self.back_button(layer, cx))
            .child(self.title("Preview"))
            .child(self.live(
                self.top_pill("Next", true),
                layer.live(),
                cx,
                |this, _, cx| {
                    this.show(
                        Dialog::Pick {
                            title: "Set wallpaper".into(),
                            options: vec![
                                "Home screen".into(),
                                "Lock screen".into(),
                                "Home and lock screens".into(),
                            ],
                            picked: usize::MAX,
                            pick: Rc::new(|this, option, window, cx| {
                                this.set_tried(option != 1, option != 0, window, cx)
                            }),
                        },
                        cx,
                    )
                },
            ))
    }

    pub(super) fn tried_screen(
        &self,
        (width, height): (f32, f32),
        layer: Layer,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let top = bar(&self.screen).content - INSET - f32::from(dp(4.));
        let tall = (height - INSET - top - f32::from(dp(72.))).max(0.0);
        let shape = self.home_shape().unwrap_or(width / height);
        // As much of the other screen shows beside it as on Android.
        let tall = tall.min((width * 0.77) / shape);
        div()
            .size_full()
            .pt(px(top))
            .child(self.pager(
                width,
                (tall * shape, tall),
                f32::from(dp(18.)),
                None,
                true,
                now,
                layer,
                cx,
            ))
            .into_any_element()
    }

    /// Sets the wallpaper tried out, on one screen or both, and goes back to
    /// Wallpaper and style.
    fn set_tried(&mut self, home: bool, lock: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tried) = self.style.tried.take() else {
            return;
        };
        let choice = tried.choice;
        let depth = lock && self.lock_has_depth();
        self.style.face = if home { Face::Home } else { Face::Lock };
        self.style.turn = None;
        cx.spawn(async move |this, cx| {
            let set = cx
                .background_spawn(async move {
                    wallpaper::set_on(&choice, home, lock)?;
                    if let (true, Some(file)) = (depth, choice.file.as_ref()) {
                        wallpaper::make_depth(file);
                    }
                    Ok::<_, std::io::Error>(())
                })
                .await;
            // The shell shows it a moment later.
            cx.background_executor().timer(WALLPAPER_SETTLES).await;
            let _ = this.update(cx, |view, cx| {
                match set {
                    Ok(()) => view.note("Wallpaper set", cx),
                    Err(error) => view.note(
                        larks_look::words::fill(
                            "Could not set the wallpaper: {why}",
                            &[("why", &error.to_string())],
                        ),
                        cx,
                    ),
                }
                if view.screen.is_page("style") {
                    view.read_style(cx);
                }
            });
        })
        .detach();
        self.detours.clear();
        if let Some(page) = catalog::page("style") {
            self.open_at(Screen::Page(page), true, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Kind;

    #[test]
    fn a_short_push_goes_back() {
        assert_eq!(released(Face::Lock, 0.1), Face::Lock);
        assert_eq!(released(Face::Lock, 0.3), Face::Home);
        assert_eq!(released(Face::Home, 0.9), Face::Home);
        assert_eq!(released(Face::Home, 0.6), Face::Lock);
    }

    #[test]
    fn the_head_folds_no_further_than_whole() {
        assert_eq!(folded(-20.0, 100.0), 0.0);
        assert_eq!(folded(50.0, 100.0), 0.5);
        assert_eq!(folded(500.0, 100.0), 1.0);
        assert_eq!(folded(500.0, 0.0), 0.0);
    }

    #[test]
    fn every_shortcut_of_ours_has_a_tile() {
        for key in SHORTCUT_KEYS {
            let item = catalog::find(key).unwrap();
            let (Kind::Choice(names, _), Source::Words(_, words)) = (&item.kind, &item.source) else {
                panic!("{key} is no choice");
            };
            assert_eq!(names.len(), words.len());
            for (ix, name) in names.iter().enumerate() {
                assert_eq!(shortcut(ix).map(|(name, _)| name), Some(*name));
            }
        }
        assert!(matches!(
            catalog::find(CLOCK_KEY).map(|item| item.source),
            Some(Source::Range(..))
        ));
    }
}
