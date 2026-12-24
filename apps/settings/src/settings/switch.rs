//! Android's switch: the knob crosses in SwitchCompat's 250 ms, everything
//! blending as it goes, and swells while a finger rests on its row
//! (MaterialSwitch's pressed thumb).

use std::time::{Duration, Instant};

use gpui::{App, Bounds, Pixels, Point, TouchId, Window, canvas, div, prelude::*, px};
use larks_look::{Look, Tween, lerp, lerp_rgb};
use larks_look_gpui::{Icon, dp, icon, solid};

/// SwitchCompat's THUMB_ANIMATION_DURATION.
const CROSS: u64 = 250;
/// mtrl_switch_thumb_pressed_duration.
const SWELL: u64 = 100;
/// ViewConfiguration's tap timeout: a finger that scrolls presses nothing.
const TAP: Duration = Duration::from_millis(100);
/// A switch that changes this soon after it came was not flipped: what it
/// stands for had not been read yet.
const SETTLING: Duration = Duration::from_millis(400);
/// The knob at rest and pressed, dp.
const KNOB: f32 = 24.0;
const PRESSED: f32 = 28.0;

/// A finger on something that can be tapped.
#[derive(Clone, Copy)]
pub(super) struct Held {
    pub(super) finger: TouchId,
    pub(super) bounds: Bounds<Pixels>,
    pub(super) start: Point<Pixels>,
    pub(super) since: Instant,
}

impl Held {
    /// Whether the finger has gone so far that it scrolls.
    pub(super) fn strayed(&self, to: Point<Pixels>) -> bool {
        let slop = dp(8.0);
        (to.x - self.start.x).abs() > slop || (to.y - self.start.y).abs() > slop
    }
}

/// AccelerateDecelerateInterpolator.
fn cross(t: f32) -> f32 {
    ((t + 1.0) * std::f32::consts::PI).cos() / 2.0 + 0.5
}

/// A value on its way from one place to another.
struct Way {
    from: f32,
    to: f32,
    tween: Option<Tween>,
}

impl Way {
    fn at(to: f32) -> Self {
        Self { from: to, to, tween: None }
    }

    fn value(&self, now: Instant, ease: fn(f32) -> f32) -> f32 {
        self.tween
            .as_ref()
            .map_or(self.to, |tween| lerp(self.from, self.to, ease(tween.progress(now))))
    }

    /// Sets out for `to` from wherever it is.
    fn go(&mut self, to: f32, tween: Tween, now: Instant, ease: fn(f32) -> f32) {
        if self.to != to {
            *self = Self { from: self.value(now, ease), to, tween: Some(tween) };
        }
    }

    fn running(&self, now: Instant) -> bool {
        self.tween.as_ref().is_some_and(|tween| tween.running(now))
    }
}

struct State {
    born: Instant,
    level: Way,
    swell: Way,
    /// Where it was drawn last, to know the finger's row from the others.
    bounds: Bounds<Pixels>,
}

#[derive(IntoElement)]
pub(super) struct Switch {
    on: bool,
    held: Option<Held>,
    /// Off and on: the track, and the knob with the outline.
    track: (u32, u32),
    knob: (u32, u32),
    accent: u32,
    outline: u32,
    cross: Tween,
    swell: Tween,
}

impl Switch {
    pub(super) fn new(on: bool, held: Option<Held>, look: &Look) -> Self {
        Self {
            on,
            held,
            track: (look.palette.control, look.accent),
            knob: (look.palette.outline, look.on_accent),
            accent: look.accent,
            outline: look.palette.outline,
            cross: look.tween(CROSS),
            swell: look.tween(SWELL),
        }
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = Instant::now();
        let target = f32::from(u8::from(self.on));
        let state = window.use_keyed_state("switch", cx, |_, _| State {
            born: now,
            level: Way::at(target),
            swell: Way::at(0.0),
            bounds: Bounds::default(),
        });
        let (level, swell, moving) = state.update(cx, |state, _| {
            if now.duration_since(state.born) < SETTLING {
                state.level = Way::at(target);
            }
            state.level.go(target, self.cross, now, cross);
            let under = self
                .held
                .filter(|held| held.bounds.contains(&state.bounds.center()));
            let pressed = under.is_some_and(|held| now.duration_since(held.since) >= TAP);
            state.swell.go(
                f32::from(u8::from(pressed)),
                self.swell,
                now,
                larks_look::decelerate,
            );
            (
                state.level.value(now, cross),
                state.swell.value(now, larks_look::decelerate),
                state.level.running(now)
                    || state.swell.running(now)
                    || (under.is_some() && !pressed),
            )
        });
        if moving {
            window.request_animation_frame();
        }

        let mix = |(off, on)| solid(lerp_rgb(off, on, level));
        // The mark is the new state's at once.
        let mark = if self.on { Icon::Check } else { Icon::Close };
        let knob = lerp(KNOB, PRESSED, swell);
        // Inside the 2 dp outline the knob's middle goes from 14 to 34 dp.
        let inset = (KNOB - knob) / 2.0;
        div()
            .flex_none()
            .relative()
            .w(dp(52.))
            .h(dp(32.))
            .rounded_full()
            .bg(mix(self.track))
            .border(dp(2.))
            .border_color(mix((self.outline, self.accent)))
            .child(
                div()
                    .absolute()
                    .top(dp(2. + inset))
                    .left(dp(2. + inset + 20. * level))
                    .size(dp(knob))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(mix(self.knob))
                    .child(icon(mark, dp(16.), mix(self.track))),
            )
            .child(
                canvas(
                    move |bounds, _, cx| state.update(cx, |state, _| state.bounds = bounds),
                    |_, _, _, _| (),
                )
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tween(millis: u64) -> Tween {
        Look::from_settings(&serde_json::json!({})).tween(millis)
    }

    #[test]
    fn the_knob_crosses_as_androids_does() {
        assert!(cross(0.0).abs() < 1e-6);
        assert!((cross(0.5) - 0.5).abs() < 1e-6);
        assert!((cross(1.0) - 1.0).abs() < 1e-6);
        // Slow to leave and slow to arrive.
        assert!(cross(0.1) < 0.05 && cross(0.9) > 0.95);
    }

    #[test]
    fn a_switch_flipped_back_halfway_turns_where_it_is() {
        let mut way = Way::at(0.0);
        let start = Instant::now();
        way.go(1.0, tween(CROSS), start, cross);
        let now = start + Duration::from_millis(100);
        let halfway = way.value(now, cross);
        assert!((0.0..1.0).contains(&halfway));
        way.go(0.0, tween(CROSS), now, cross);
        assert_eq!((way.from, way.to), (halfway, 0.0));
        assert_eq!(way.value(now + Duration::from_secs(5), cross), 0.0);
    }

    #[test]
    fn a_finger_that_scrolls_holds_nothing() {
        let held = Held {
            finger: TouchId::default(),
            bounds: Bounds::default(),
            start: gpui::point(px(100.), px(100.)),
            since: Instant::now(),
        };
        assert!(!held.strayed(gpui::point(px(101.), px(102.))));
        assert!(held.strayed(gpui::point(px(100.), px(140.))));
    }
}
