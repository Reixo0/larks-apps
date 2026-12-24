//! The page of a song, and what a song and a video have in common: the
//! buttons and the line that says how far it is.

use gpui::{
    App, Context, DispatchPhase, Div, FontWeight, Hsla, ObjectFit, SharedString, Stateful, TouchEvent, TouchPhase,
    canvas, div, img, prelude::*, px, relative,
};
use larks_look::{Look, mobile};
use larks_look_gpui::{Icon, dp, icon, solid, sp, weight};

use crate::entries::Kind;
use crate::media::Playback;
use crate::player::time;
use crate::strip::TOP;
use crate::viewer::{Event, Viewer, What};
use crate::{button, looks, tile};

/// The line's room for a finger, and how far it is from the window's sides.
const TOUCHED: f32 = 48.0;
const SIDE: f32 = 24.0;

/// The cover of the song that plays, or its icon without one.
pub fn cover(look: &Look, playback: &Playback, side: f32, round: f32) -> Div {
    match &playback.cover {
        Some((_, image)) => div()
            .flex_none()
            .size(px(side))
            .rounded(px(round))
            .overflow_hidden()
            .child(img(image.clone()).size_full().rounded(px(round)).object_fit(ObjectFit::Cover)),
        None => tile(look, looks(Kind::Audio), side / mobile::dp(1.)).rounded(px(round)),
    }
}

impl Viewer {
    pub(crate) fn song(&self, scrubbed: Option<f32>, (width, height): (f32, f32), cx: &mut Context<Self>) -> Div {
        let ink = solid(self.look.palette.foreground);
        let faint = solid(self.look.palette.secondary);
        let wide = width > height;
        let dp1 = mobile::dp(1.);
        let room = if wide { (height - 2. * TOP * dp1).min(width * 0.4) } else { (width - 64. * dp1).min(height * 0.45) };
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
        let cover = cover(&self.look, playback, room, 28. * dp1);
        let accent = self.accent();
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
                    .child(self.controls(ink, accent, solid(self.look.on_accent), cx)),
            );
        let body = div().flex_1().min_h_0().flex().pb(px(mobile::GESTURE_INSET));
        let cover = div().flex_none().flex().items_center().justify_center().child(cover);
        let body = if wide { body.pl(dp(32.)) } else { body.flex_col().pt(dp(16.)) }.child(cover).child(controls);
        div()
            .size_full()
            .bg(solid(self.look.palette.canvas))
            .text_color(ink)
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
                    .child(self.asks("viewer-back", Icon::Back, ink, cx, |_| Event::Back))
                    .child(self.asks("viewer-open", Icon::More, ink, cx, Event::OpenWith)),
            )
            .child(body)
    }

    /// The large round button that plays.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn disc(
        &self,
        id: &'static str,
        glyph: Icon,
        disc: Hsla,
        on_disc: Hsla,
        ink: Hsla,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .relative()
            .size(dp(72.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(disc)
            .cursor_pointer()
            .active(|style| style.opacity(0.8))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.pulse.go(id, &this.look);
                action(this, cx);
            }))
            .children(self.pulse.ring(id, 72., ink))
            .child(icon(glyph, dp(36.), on_disc))
    }

    /// The one before, play or hold, and the next.
    pub(crate) fn controls(&self, ink: Hsla, disc: Hsla, on_disc: Hsla, cx: &mut Context<Self>) -> Div {
        let song = matches!(self.what, Some(What::Song { .. }));
        let playback = self.playback.read(cx);
        let held = playback.held();
        let next = if song { playback.has_next() } else { self.has_next() };
        let step = |id, glyph, step: isize, ready: bool, cx: &mut Context<Self>| {
            let button = button(id, glyph, ink, &self.pulse).on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.pulse.go(id, &this.look);
                if song {
                    this.playback.update(cx, |playback, cx| playback.step(step, cx));
                } else {
                    this.touch();
                    this.step(step, cx);
                }
            }));
            if ready { button } else { button.opacity(0.38) }
        };
        let play = self.disc("play", if held { Icon::Play } else { Icon::Pause }, disc, on_disc, ink, cx, |this, cx| {
            this.touch();
            this.playback.update(cx, |playback, cx| playback.hold(!playback.held(), cx));
        });
        div()
            .flex()
            .items_center()
            .gap(dp(24.))
            .child(step("previous", Icon::SkipPrevious, -1, true, cx))
            .child(play)
            .child(step("next", Icon::SkipNext, 1, next, cx))
    }

    /// How far it is, for a finger to move, and the time in words under it.
    pub(crate) fn progress(&self, scrubbed: Option<f32>, done: Hsla, rest: Hsla, cx: &mut Context<Self>) -> Div {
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
                window.on_mouse_event(move |event: &TouchEvent, phase, _, cx: &mut App| {
                    let Some(viewer) = this.upgrade().filter(|_| phase == DispatchPhase::Bubble) else {
                        return;
                    };
                    viewer.update(cx, |viewer, cx| {
                        if !viewer.touchable() {
                            return;
                        }
                        let scrub = match &mut viewer.what {
                            Some(What::Strip(strip)) => &mut strip.scrub,
                            Some(What::Song { scrub, .. }) => scrub,
                            None => return,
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
                                viewer.touch();
                                viewer.playback.update(cx, |playback, cx| {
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
}
