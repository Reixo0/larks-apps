//! The bar at the right edge that shows how far a page is scrolled: there
//! while the page moves, then fading, as Android's.

use std::time::{Duration, Instant};

use gpui::{Div, div, prelude::*, px};
use larks_look_gpui::{dp, solid};

use super::{Settings, bar};

const WIDTH: f32 = 4.0;
/// ViewConfiguration's scroll bar delay and fade.
const DELAY: Duration = Duration::from_millis(300);
const FADE: Duration = Duration::from_millis(250);
/// Android's grey over the page.
const ALPHA: f32 = 0.35;
/// Clear of the screen's round corner.
const FOOT: f32 = 24.0;
const SHORTEST: f32 = 48.0;

/// Which screen is followed, how far it was scrolled and when it last moved.
#[derive(Default)]
pub(super) struct Scrollbar {
    screen: &'static str,
    at: f32,
    moved: Option<Instant>,
}

impl Scrollbar {
    /// Notes where `screen` is. One just opened does not show the bar.
    fn follow(&mut self, screen: &'static str, at: f32, now: Instant) {
        if screen != self.screen {
            *self = Self { screen, at, moved: None };
        } else if (at - self.at).abs() > 0.5 {
            self.at = at;
            self.moved = Some(now);
        }
    }

    fn opacity(&self, now: Instant) -> f32 {
        let Some(moved) = self.moved else {
            return 0.0;
        };
        let since = now.saturating_duration_since(moved);
        1.0 - (since.saturating_sub(DELAY).as_secs_f32() / FADE.as_secs_f32()).min(1.0)
    }

    pub(super) fn showing(&self, now: Instant) -> bool {
        self.opacity(now) > 0.0
    }
}

/// Where the thumb starts on a track and how long it is, for a page that is
/// scrolled by `at` of `most`.
fn thumb(track: f32, at: f32, most: f32) -> (f32, f32) {
    let length = (track * track / (track + most)).max(SHORTEST).min(track);
    ((track - length) * (at / most).clamp(0.0, 1.0), length)
}

impl Settings {
    pub(super) fn follow_scrollbar(&mut self, now: Instant) {
        let at = self.scrolled(&self.screen).unwrap_or(0.0);
        self.scrollbar.follow(self.screen.key(), at, now);
    }

    /// The bar, on a page `height` high.
    pub(super) fn scroll_thumb(&self, height: f32, now: Instant) -> Option<Div> {
        let opacity = self.scrollbar.opacity(now);
        let most = f32::from(self.scrolls.get(self.screen.key())?.max_offset().y);
        if opacity <= 0.0 || most <= 1.0 {
            return None;
        }
        let top = bar(&self.screen).height;
        let track = height - top - f32::from(dp(FOOT));
        let (from, length) = thumb(track, self.scrollbar.at, most);
        Some(
            div()
                .absolute()
                .right_0()
                .top(px(top + from))
                .w(dp(WIDTH))
                .h(px(length))
                .bg(solid(self.look.palette.foreground))
                .opacity(ALPHA * opacity),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_ends_at_the_track_s_end() {
        assert_eq!(thumb(800.0, 0.0, 800.0), (0.0, 400.0));
        assert_eq!(thumb(800.0, 800.0, 800.0), (400.0, 400.0));
        let (from, length) = thumb(800.0, 90_000.0, 90_000.0);
        assert_eq!((from + length, length), (800.0, SHORTEST));
    }

    #[test]
    fn it_shows_only_after_moving() {
        let now = Instant::now();
        let mut bar = Scrollbar::default();
        bar.follow("a", 30.0, now);
        assert!(!bar.showing(now));
        bar.follow("a", 60.0, now);
        assert!(bar.showing(now + DELAY));
        assert!(!bar.showing(now + DELAY + FADE));
        // Another page opens without it.
        bar.follow("b", 10.0, now);
        assert!(!bar.showing(now));
    }
}
