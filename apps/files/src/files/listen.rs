//! A video over the whole window, a song on a page of its own, and the bar
//! of the song that plays while the files show. What plays is `Playback`'s.

use std::time::{Duration, Instant};

use gpui::{
    Context, DispatchPhase, Div, FontWeight, ObjectFit, SharedString, Stateful, TouchEvent, TouchPhase, Transformation, Window,
    canvas, div, img, percentage, prelude::*, px, relative,
};
use larks_look::mobile;
use larks_look::words::{fill, tr};
use larks_look_gpui::{Icon, dp, icon, solid, sp, weight};

use super::Files;
use super::draw::looks;
use super::viewer::{Viewer, drop_pictures, fit};
use crate::entries::{Entry, Kind};
use crate::moves::{self, Way};
use crate::player::time;

/// How high the bar of the song that plays is, dp.
pub const BAR: f32 = 64.0;
/// How long the buttons stay over a video that plays.
const STAY: Duration = Duration::from_secs(3);
/// Between the two taps that skip, and the seconds they skip.
const TWICE: Duration = Duration::from_millis(300);
const SKIP: f64 = 10.0;
/// The line's room for a finger, and how far it is from the window's sides.
const TOUCHED: f32 = 48.0;
const SIDE: f32 = 24.0;
/// The buttons' row over a video, and what lies at its top and bottom.
const ROW: f32 = 96.0;
const TOP: f32 = 64.0;
/// How far from the middle the outer ones of the buttons reach.
const BUTTONS: f32 = 116.0;
const LOW: f32 = 112.0;

/// How long skips add up, and how long their sign then takes to go.
const STACK: Duration = Duration::from_millis(800);
const FADE: Duration = Duration::from_millis(250);

/// The taps on a video, and what they skip.
#[derive(Default)]
pub struct Taps {
    /// One that waits for a second.
    first: Option<(Instant, isize)>,
    skip: Option<Skip>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Skip {
    side: isize,
    seconds: u32,
    since: Instant,
    last: Instant,
}

#[derive(Debug, PartialEq)]
enum Tap {
    /// Shows or hides the buttons.
    Toggle,
    Wait,
    Skip,
}

impl Taps {
    /// Two at a side skip, and each one after them skips on.
    fn tap(&mut self, side: isize, now: Instant) -> Tap {
        let first = self.first.take();
        if side == 0 {
            return Tap::Toggle;
        }
        match &mut self.skip {
            Some(skip) if skip.side == side && now - skip.last < STACK => {
                skip.seconds += SKIP as u32;
                skip.last = now;
                return Tap::Skip;
            }
            _ => {}
        }
        if first.is_some_and(|(when, at)| at == side && now - when < TWICE) {
            self.skip = Some(Skip { side, seconds: SKIP as u32, since: now, last: now });
            return Tap::Skip;
        }
        self.first = Some((now, side));
        Tap::Wait
    }

    /// Whether the first tap stayed alone and counts as one.
    fn alone(&mut self, now: Instant) -> bool {
        self.first.take_if(|(when, _)| now.saturating_duration_since(*when) >= TWICE).is_some()
    }

    /// What was skipped, and how much its sign shows.
    fn sign(&self, now: Instant) -> Option<(Skip, f32)> {
        let skip = self.skip?;
        let idle = now.saturating_duration_since(skip.last);
        let gone = idle.saturating_sub(STACK).as_secs_f32() / FADE.as_secs_f32();
        let come = now.saturating_duration_since(skip.since).as_secs_f32() / 0.1;
        (gone < 1.0).then(|| (skip, come.min(1.0 - gone)))
    }

    pub fn running(&self, now: Instant) -> bool {
        self.first.is_some() || self.sign(now).is_some()
    }
}

/// What a tap at `x` of `width` skips when it is the second: the thirds at
/// the sides go back and on.
fn side(x: f32, width: f32) -> isize {
    match x / width.max(1.0) {
        part if part < 1.0 / 3.0 => -1,
        part if part > 2.0 / 3.0 => 1,
        _ => 0,
    }
}

impl Files {
    pub(super) fn listen(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let same = self.playback.read(cx).song().is_some_and(|song| song.path == entry.path);
        if !same {
            let mut list: Vec<Entry> = self.shown().iter().filter(|each| each.kind == entry.kind).cloned().collect();
            let index = list.iter().position(|each| each.path == entry.path).unwrap_or_else(|| {
                list = vec![entry.clone()];
                0
            });
            self.playback.update(cx, |playback, cx| playback.play(list, index, cx));
        }
        self.show_media(entry, cx);
    }

    fn show_media(&mut self, entry: Entry, cx: &mut Context<Self>) {
        drop_pictures(self.viewer.take(), cx);
        self.viewer = Some(Viewer::Media {
            entry,
            bars: true,
            touched: Instant::now(),
            scrub: None,
            finger: None,
            taps: Taps::default(),
        });
        self.moves.viewer = Way::at(0.0);
        self.moves.viewer.go(1.0, self.look.tween(moves::SLIDE), Instant::now());
        cx.notify();
    }

    /// Whether the bar of a song shows.
    pub(super) fn playing(&self, cx: &Context<Self>) -> bool {
        self.picker.is_none() && self.keyboard == 0.0 && self.playback.read(cx).song().is_some()
    }

    /// The window is out of sight: a video waits, a song plays on.
    pub(super) fn look_away(&mut self, cx: &mut Context<Self>) {
        if matches!(&self.viewer, Some(Viewer::Media { entry, .. }) if entry.kind == Kind::Video) {
            self.playback.update(cx, |playback, cx| playback.hold(true, cx));
        }
    }

    pub(super) fn follow_media(&mut self, now: Instant, cx: &mut Context<Self>) {
        let ((width, _), scale) = self.extent;
        let (height, _) = self.stage();
        let Some(Viewer::Media { entry, bars, touched, scrub, taps, .. }) = &mut self.viewer else {
            return;
        };
        let playback = self.playback.read(cx);
        // The next song took its place, or it was stopped from the shade.
        match playback.entry() {
            Some(plays) if plays.path != entry.path => *entry = plays.clone(),
            Some(_) => {}
            None => return self.close_viewer(),
        }
        if entry.kind != Kind::Video {
            return;
        }
        if taps.alone(now) {
            *bars = !*bars;
            *touched = now;
        }
        let plays = !playback.held() && playback.picture.is_some() && !playback.blind;
        if *bars && plays && scrub.is_none() && now.duration_since(*touched) > STAY {
            *bars = false;
        } else if !plays && scrub.is_none() {
            *bars = true;
        }
        let window = ((width * scale) as u32, (height * scale) as u32);
        self.playback.update(cx, |playback, cx| playback.fit(window, cx));
    }

    /// Notes how high the status bar is, by what the window grows over it.
    pub(super) fn measure(&mut self, full: bool) {
        let (width, height) = self.extent.0;
        if !full {
            self.bare = (width, height);
        } else if self.bare.0 == width && height > self.bare.1 {
            self.status = height - self.bare.1;
        }
    }

    /// How high the screen is, and how much of it is above the window. What
    /// is placed by it does not move when the window comes to cover it all.
    fn stage(&self) -> (f32, f32) {
        let (width, height) = self.extent.0;
        let above = if self.bare == (width, height) { self.status } else { 0.0 };
        (height + above, above)
    }

    /// What a video asks of the window: the whole screen for as long as it is
    /// there, so nothing moves, and that it stays on.
    pub(super) fn watch_window(&mut self, window: &Window, cx: &mut Context<Self>) {
        let video = match &self.viewer {
            Some(Viewer::Media { entry, .. }) => entry.kind == Kind::Video,
            _ => false,
        };
        window.keep_screen_on(video && !self.playback.read(cx).held());
        if video != self.full {
            self.full = video;
            if window.is_fullscreen() != video {
                window.toggle_fullscreen();
            }
        }
    }

    /// The viewer `gone` is out of sight: a video ends with it.
    pub(super) fn unwatch(&mut self, gone: Option<&Viewer>, cx: &mut Context<Self>) {
        if let Some(Viewer::Media { entry, .. }) = gone {
            let path = &entry.path;
            self.playback.update(cx, |playback, cx| {
                if entry.kind == Kind::Video && playback.entry().is_some_and(|plays| plays.path == *path) {
                    playback.close(cx);
                }
            });
        }
    }

    pub(super) fn media_layer(
        &self,
        layer: Div,
        viewer: &Viewer,
        there: f32,
        window: (f32, f32),
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Div {
        let Viewer::Media { entry, scrub, taps, .. } = viewer else {
            return layer;
        };
        let scrubbed = scrub.map(|(_, part)| part);
        if entry.kind == Kind::Video {
            self.video(layer, entry, taps, scrubbed, there, window, now, cx)
        } else {
            // Rises from the bar it comes from.
            layer.top(px(window.1 * (1. - there))).bottom(px(-window.1 * (1. - there))).child(self.song(
                entry, scrubbed, window, cx,
            ))
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn video(
        &self,
        layer: Div,
        entry: &Entry,
        taps: &Taps,
        scrubbed: Option<f32>,
        there: f32,
        window: (f32, f32),
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Div {
        let white = gpui::white();
        let (high, above) = self.stage();
        let middle = high / 2. - above;
        // The status bar's room, for the buttons to stay out of.
        let top = self.status - above;
        let playback = self.playback.read(cx);
        let picture = playback.picture.as_ref().map(|image| {
            let size = image.size(0);
            let [x, y, width, height] = fit(size.width.0 as f32, size.height.0 as f32, (window.0, high));
            img(image.clone())
                .absolute()
                .left(px(x))
                .top(px(y - above))
                .w(px(width))
                .h(px(height))
                .object_fit(ObjectFit::Fill)
        });
        let fault = self.fault(cx);
        let bars = self.moves.bars.get(now).map_or(0.0, |(_, bars)| bars) * there;
        let app = entry.clone();
        let shade = gpui::black().opacity(0.5);
        layer
            .bg(gpui::black().opacity(there))
            .child(self.taps(cx))
            .child(div().absolute().inset_0().opacity(there).children(picture))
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
            .children(taps.sign(now).map(|(skip, shown)| self.skipped(skip, shown * there, (window.0, high), middle, now)))
            .when(bars > 0.0, |layer| {
                layer.child(
                    div()
                        .absolute()
                        .inset_0()
                        .opacity(bars)
                        .child(
                            div()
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
                                .child(self.button("viewer-back", Icon::Back, white, cx, |this, window, cx| {
                                    this.back(&super::Back, window, cx)
                                }))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(sp(16.))
                                        .text_color(white)
                                        .child(SharedString::from(entry.name.clone())),
                                )
                                .child(self.button("viewer-open", Icon::More, white, cx, move |this, _, cx| {
                                    this.playback.update(cx, |playback, cx| playback.hold(true, cx));
                                    this.open_with(app.clone(), cx)
                                })),
                        )
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .top(px(middle - mobile::dp(ROW) / 2.))
                                .h(dp(ROW))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(self.buttons(white, shade, white, cx)),
                        )
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(dp(LOW))
                                .pb(px(mobile::GESTURE_INSET))
                                .flex()
                                .flex_col()
                                .justify_end()
                                .bg(shade)
                                .text_color(white)
                                .child(self.progress(scrubbed, white, white.opacity(0.35), cx)),
                        ),
                )
            })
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
    fn fault(&self, cx: &Context<Self>) -> Option<String> {
        let playback = self.playback.read(cx);
        let codec = playback.info.iter().flatten().find_map(|info| Some(info.video.as_ref()?.codec.to_uppercase()));
        match codec {
            Some(codec) if playback.blind => {
                Some(fill("This phone can't show {codec} videos yet", &[("codec", &codec)]))
            }
            _ => playback.failed.then(|| tr("This file can't be played").to_owned()),
        }
    }

    fn song(&self, entry: &Entry, scrubbed: Option<f32>, (width, height): (f32, f32), cx: &mut Context<Self>) -> Div {
        let (ink, faint) = (self.ink(), self.faint());
        let wide = width > height;
        let dp1 = mobile::dp(1.);
        let room = if wide { (height - 2. * TOP * dp1).min(width * 0.4) } else { (width - 64. * dp1).min(height * 0.45) };
        let app = entry.clone();
        let playback = self.playback.read(cx);
        let artist = self.fault(cx).or_else(|| playback.artist()).unwrap_or_default();
        let words = div()
            .px(dp(SIDE))
            .child(
                div()
                    .truncate()
                    .text_size(sp(22.))
                    .font_weight(weight(FontWeight::MEDIUM))
                    .child(SharedString::from(playback.title())),
            )
            .child(div().mt(dp(4.)).min_h(sp(22.)).truncate().text_size(sp(16.)).text_color(faint).child(artist));
        let cover = self.cover(room, 28. * dp1, cx);
        let accent = solid(self.look.accent);
        let controls = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .child(words)
            .child(div().mt(dp(16.)).child(self.progress(scrubbed, accent, solid(self.look.palette.track), cx)))
            .child(
                div()
                    .mt(dp(8.))
                    .flex()
                    .justify_center()
                    .child(self.buttons(ink, accent, solid(self.look.on_accent), cx)),
            );
        let body = div().flex_1().min_h_0().flex().pb(px(mobile::GESTURE_INSET));
        let cover = div().flex_none().flex().items_center().justify_center().child(cover);
        let body = if wide { body.pl(dp(32.)) } else { body.flex_col().pt(dp(16.)) }.child(cover).child(controls);
        div()
            .size_full()
            .bg(solid(self.look.palette.canvas))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .h(dp(TOP))
                    .px(dp(4.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.button("viewer-back", Icon::Back, ink, cx, |this, window, cx| {
                        this.back(&super::Back, window, cx)
                    }))
                    .child(self.button("viewer-open", Icon::More, ink, cx, move |this, _, cx| {
                        this.open_with(app.clone(), cx)
                    })),
            )
            .child(body)
    }

    /// The song's cover, or its icon without one.
    fn cover(&self, side: f32, round: f32, cx: &Context<Self>) -> Div {
        let square = div().flex_none().size(px(side)).rounded(px(round)).overflow_hidden();
        match &self.playback.read(cx).cover {
            Some((_, image)) => {
                square.child(img(image.clone()).size_full().rounded(px(round)).object_fit(ObjectFit::Cover))
            }
            None => {
                let (glyph, dark, light, ink) = looks(Kind::Audio);
                self.tile(glyph, dark, light, ink, side / mobile::dp(1.)).rounded(px(round))
            }
        }
    }

    /// The one before, play or hold, and the next.
    fn buttons(&self, ink: gpui::Hsla, disc: gpui::Hsla, on_disc: gpui::Hsla, cx: &mut Context<Self>) -> Div {
        let playback = self.playback.read(cx);
        let (held, next) = (playback.held(), playback.has_next());
        let step = |id, glyph, step: isize, ready: bool, cx: &mut Context<Self>| {
            let button = self.button(id, glyph, ink, cx, move |this, _, cx| {
                this.touch_media();
                this.playback.update(cx, |playback, cx| playback.step(step, cx))
            });
            if ready { button } else { button.opacity(0.38) }
        };
        div()
            .flex()
            .items_center()
            .gap(dp(24.))
            .child(step("previous", Icon::SkipPrevious, -1, true, cx))
            .child(
                div()
                    .id("play")
                    .relative()
                    .size(dp(72.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(disc)
                    .cursor_pointer()
                    .active(|style| style.opacity(0.8))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.pulse("play");
                        this.toggle_media(cx);
                    }))
                    .children(self.pulsing("play", 72., ink))
                    .child(icon(if held { Icon::Play } else { Icon::Pause }, dp(36.), on_disc)),
            )
            .child(step("next", Icon::SkipNext, 1, next, cx))
    }

    fn toggle_media(&mut self, cx: &mut Context<Self>) {
        self.touch_media();
        self.playback.update(cx, |playback, cx| playback.hold(!playback.held(), cx));
    }

    /// Lets the buttons over a video stay a while longer.
    fn touch_media(&mut self) {
        if let Some(Viewer::Media { touched, .. }) = &mut self.viewer {
            *touched = Instant::now();
        }
    }

    /// How far it is, for a finger to move, and the time in words under it.
    fn progress(&self, scrubbed: Option<f32>, done: gpui::Hsla, rest: gpui::Hsla, cx: &mut Context<Self>) -> Div {
        let playback = self.playback.read(cx);
        let length = playback.length();
        let part = scrubbed.unwrap_or(if length > 0.0 { (playback.at() / length) as f32 } else { 0.0 });
        let at = scrubbed.map_or(playback.at(), |part| f64::from(part) * length);
        let knob = if scrubbed.is_some() { 20. } else { 14. };
        let bar = |ink| div().absolute().left_0().top(dp(TOUCHED / 2. - 2.)).h(dp(4.)).rounded_full().bg(ink);
        div()
            .px(dp(SIDE))
            .child(
                div()
                    .relative()
                    .h(dp(TOUCHED))
                    .child(bar(rest).w_full())
                    .child(bar(done).w(relative(part)))
                    .child(
                        div()
                            .absolute()
                            .left(relative(part))
                            .top(dp((TOUCHED - knob) / 2.))
                            .ml(dp(-knob / 2.))
                            .size(dp(knob))
                            .rounded_full()
                            .bg(done),
                    )
                    .when(length > 0.0, |line| line.child(self.scrubs(cx))),
            )
            .child(
                div()
                    .mt(dp(-8.))
                    .flex()
                    .justify_between()
                    .text_size(sp(12.))
                    .child(time(at))
                    .child(if length > 0.0 { time(length) } else { String::new() }),
            )
    }

    /// Follows a finger on the line; the file goes there once it lifts.
    fn scrubs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                window.on_mouse_event(move |event: &TouchEvent, phase, _, cx| {
                    let Some(files) = this.upgrade().filter(|_| phase == DispatchPhase::Bubble) else {
                        return;
                    };
                    files.update(cx, |files, cx| {
                        if files.dialog.is_some() {
                            return;
                        }
                        let Some(Viewer::Media { scrub, touched, .. }) = &mut files.viewer else {
                            return;
                        };
                        let part = f32::from(event.position.x - bounds.left()) / f32::from(bounds.size.width).max(1.0);
                        let part = part.clamp(0.0, 1.0);
                        match (event.phase, *scrub) {
                            (TouchPhase::Started, None) if bounds.contains(&event.position) => {
                                *scrub = Some((event.id, part));
                            }
                            (TouchPhase::Moved, Some((id, _))) if id == event.id => *scrub = Some((id, part)),
                            (TouchPhase::Cancelled, Some((id, _))) if id == event.id => *scrub = None,
                            (TouchPhase::Ended, Some((id, _))) if id == event.id => {
                                *scrub = None;
                                *touched = Instant::now();
                                files.playback.update(cx, |playback, cx| {
                                    playback.go(f64::from(part) * playback.length(), cx)
                                });
                            }
                            _ => return,
                        }
                        cx.notify();
                    });
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }

    /// Taps on a video: one shows or hides the buttons, two at a side skip.
    fn taps(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let (high, above) = self.stage();
        let (middle, top) = (high / 2. - above, self.status - above);
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                window.on_mouse_event(move |event: &TouchEvent, phase, _, cx| {
                    let Some(files) = this.upgrade().filter(|_| phase == DispatchPhase::Bubble) else {
                        return;
                    };
                    files.update(cx, |files, cx| {
                        if files.dialog.is_some() {
                            return;
                        }
                        let Some(Viewer::Media { bars, touched, finger, taps, .. }) = &mut files.viewer else {
                            return;
                        };
                        let now = Instant::now();
                        if event.phase == TouchPhase::Started {
                            let (y, height) = (f32::from(event.position.y), f32::from(bounds.size.height));
                            // The buttons have their own say.
                            let taken = *bars
                                && (y < top + mobile::dp(TOP)
                                    || y > height - mobile::dp(LOW)
                                    || (y - middle).abs() < mobile::dp(ROW / 2.)
                                        && (f32::from(event.position.x - bounds.center().x)).abs() < mobile::dp(BUTTONS));
                            if finger.is_none() && !taken {
                                *finger = Some((event.id, event.position, now));
                            }
                            return;
                        }
                        let Some((_, from, since)) = finger.take_if(|(id, ..)| {
                            *id == event.id && matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled)
                        }) else {
                            return;
                        };
                        let far = f32::from(event.position.x - from.x).abs().max(f32::from(event.position.y - from.y).abs());
                        if event.phase != TouchPhase::Ended || far > mobile::dp(10.) || since.elapsed() > 2 * TWICE {
                            return;
                        }
                        let at = side(f32::from(from.x), f32::from(bounds.size.width));
                        match taps.tap(at, now) {
                            Tap::Toggle => {
                                *bars = !*bars;
                                *touched = now;
                            }
                            Tap::Wait => {}
                            Tap::Skip => {
                                *bars = false;
                                files.playback.update(cx, |playback, cx| {
                                    playback.go(playback.at() + at as f64 * SKIP, cx)
                                });
                            }
                        }
                        cx.notify();
                    });
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }

    /// The song that plays, over the row at the bottom.
    pub(super) fn player_bar(&self, now: Instant, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let (_, there) = self.moves.player.get(now)?;
        let playback = self.playback.read(cx);
        let (held, length) = (playback.held(), playback.length());
        let part = if length > 0.0 { (playback.at() / length) as f32 } else { 0.0 };
        let artist = playback.artist();
        let title = SharedString::from(playback.title());
        let ink = self.ink();
        let height = mobile::dp(BAR);
        let cover = self.cover(mobile::dp(44.), mobile::dp(10.), cx);
        Some(
            div()
                .id("player")
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(self.base() - height * (1. - there)))
                .h(px(height))
                .opacity(there)
                .occlude()
                .bg(solid(self.look.palette.control))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    let song = this.playback.read(cx).song().cloned();
                    if let Some(song) = song {
                        this.show_media(song, cx);
                    }
                }))
                .child(
                    div()
                        .size_full()
                        .pl(dp(16.))
                        .pr(dp(4.))
                        .flex()
                        .items_center()
                        .gap(dp(12.))
                        .child(cover)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().text_size(sp(15.)).child(title))
                                .children(artist.map(|artist| {
                                    div().truncate().text_size(sp(13.)).text_color(self.faint()).child(artist)
                                })),
                        )
                        .child(self.button("bar-play", if held { Icon::Play } else { Icon::Pause }, ink, cx, |this, _, cx| {
                            this.toggle_media(cx)
                        }))
                        .child(self.button("bar-close", Icon::Close, ink, cx, |this, _, cx| {
                            this.playback.update(cx, |playback, cx| playback.close(cx))
                        })),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .bottom_0()
                        .h(dp(2.))
                        .w(relative(part))
                        .bg(solid(self.look.accent)),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taps_at_a_side_add_up_and_one_alone_counts_later() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut taps = Taps::default();
        assert_eq!(taps.tap(1, at(0)), Tap::Wait);
        assert!(!taps.alone(at(100)));
        assert_eq!(taps.tap(1, at(200)), Tap::Skip);
        assert_eq!(taps.tap(1, at(800)), Tap::Skip);
        assert_eq!(taps.sign(at(900)).map(|(skip, _)| (skip.side, skip.seconds)), Some((1, 20)));
        // The other side begins anew, and an old tap is no first one.
        assert_eq!(taps.tap(-1, at(1000)), Tap::Wait);
        assert!(taps.alone(at(1400)) && !taps.alone(at(1500)));
        assert_eq!(taps.tap(1, at(3000)), Tap::Wait);
        assert!(taps.sign(at(3000)).is_none());
        assert_eq!(taps.tap(0, at(3100)), Tap::Toggle);
        assert!(!taps.running(at(3200)));
    }

    #[test]
    fn the_sides_skip_and_the_middle_does_not() {
        assert_eq!([side(10., 300.), side(150., 300.), side(290., 300.)], [-1, 0, 1]);
    }
}
