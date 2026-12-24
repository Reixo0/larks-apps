//! The taps on what the viewer shows: two at a side of a video skip, and each
//! one after them skips on.

use std::time::{Duration, Instant};

/// Between the two taps that count as one thing, and the seconds they skip.
pub const TWICE: Duration = Duration::from_millis(300);
pub const SKIP: f64 = 10.0;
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
pub struct Skip {
    pub side: isize,
    pub seconds: u32,
    pub since: Instant,
    pub last: Instant,
}

#[derive(Debug, PartialEq)]
pub enum Tap {
    /// Shows or hides the buttons.
    Toggle,
    Wait,
    Skip,
}

impl Taps {
    /// Two at a side skip, and each one after them skips on.
    pub fn tap(&mut self, side: isize, now: Instant) -> Tap {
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

    /// Whether this tap on a picture is the second of two; else it waits.
    pub fn twice(&mut self, now: Instant) -> bool {
        let twice = self.first.take().is_some_and(|(when, _)| now - when < TWICE);
        if !twice {
            self.first = Some((now, 0));
        }
        twice
    }

    /// Whether the first tap stayed alone and counts as one.
    pub fn alone(&mut self, now: Instant) -> bool {
        self.first.take_if(|(when, _)| now.saturating_duration_since(*when) >= TWICE).is_some()
    }

    /// What was skipped, and how much its sign shows.
    pub fn sign(&self, now: Instant) -> Option<(Skip, f32)> {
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
pub fn side(x: f32, width: f32) -> isize {
    match x / width.max(1.0) {
        part if part < 1.0 / 3.0 => -1,
        part if part > 2.0 / 3.0 => 1,
        _ => 0,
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
    fn two_taps_on_a_picture_are_one_thing() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut taps = Taps::default();
        assert!(!taps.twice(at(0)) && taps.twice(at(200)));
        assert!(!taps.alone(at(900)));
        assert!(!taps.twice(at(1000)) && taps.alone(at(1400)));
    }

    #[test]
    fn the_sides_skip_and_the_middle_does_not() {
        assert_eq!([side(10., 300.), side(150., 300.), side(290., 300.)], [-1, 0, 1]);
    }
}
