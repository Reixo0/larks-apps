//! What moves in the window. Each piece follows what the window's state says
//! and gets there from wherever it is, so nothing here can hold the state
//! back or outlive it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use larks_look::{Look, Tween, decelerate, lerp};

use crate::entries::Entry;

/// Milliseconds: a page or the drawer sliding, something small coming and
/// going, entries finding their new places (RecyclerView's 250).
pub const SLIDE: u64 = 300;
pub const COME: u64 = 220;
pub const GO: u64 = 150;
pub const SHUFFLE: u64 = 250;
/// The circle that goes out from a button that was pressed.
pub const PULSE: u64 = 450;
/// How far the page pushed aside moves, in widths.
const PARALLAX: f32 = 0.3;

/// A value on its way to another; turning back starts from where it is.
#[derive(Clone, Copy)]
pub struct Way {
    from: f32,
    to: f32,
    tween: Option<Tween>,
}

impl Way {
    pub fn at(value: f32) -> Self {
        Self { from: value, to: value, tween: None }
    }

    pub fn value(&self, now: Instant) -> f32 {
        self.tween.map_or(self.to, |tween| lerp(self.from, self.to, decelerate(tween.progress(now))))
    }

    pub fn go(&mut self, to: f32, tween: Tween, now: Instant) {
        if to != self.to {
            *self = Self { from: self.value(now), to, tween: Some(tween) };
        }
    }

    pub fn running(&self, now: Instant) -> bool {
        self.tween.is_some_and(|tween| tween.running(now))
    }
}

/// Something that is there or not, and stays to be drawn while it leaves.
pub struct Shown<T> {
    what: Option<T>,
    pub way: Way,
}

impl<T: Copy + PartialEq> Shown<T> {
    pub fn new() -> Self {
        Self { what: None, way: Way::at(0.0) }
    }

    /// Follows what is there now.
    pub fn follow(&mut self, what: Option<T>, look: &Look, (come, go): (u64, u64), now: Instant) {
        match what {
            Some(_) => {
                if self.what.is_some() && self.what != what {
                    self.way = Way::at(0.0);
                }
                self.what = what;
                self.way.go(1.0, look.tween(come), now);
            }
            None => {
                self.way.go(0.0, look.tween(go), now);
                if !self.way.running(now) {
                    self.what = None;
                }
            }
        }
    }

    /// Takes the place of what is there without a move.
    pub fn replace(&mut self, what: Option<T>) {
        self.what = what;
    }

    /// Puts it where a finger left it, to go on from there.
    pub fn place(&mut self, value: f32) {
        self.way = Way::at(value);
    }

    /// What to draw, and how much of it is there.
    pub fn get(&self, now: Instant) -> Option<(T, f32)> {
        self.what.map(|what| (what, self.way.value(now)))
    }
}

/// Something that is always there but not always the same: the new fades in.
pub struct Change<K> {
    key: Option<K>,
    way: Way,
}

impl<K: Copy + PartialEq> Change<K> {
    pub fn new() -> Self {
        Self { key: None, way: Way::at(1.0) }
    }

    pub fn follow(&mut self, key: K, look: &Look, now: Instant) {
        if self.key.is_some_and(|old| old != key) {
            self.way = Way::at(0.0);
            self.way.go(1.0, look.tween(COME), now);
        }
        self.key = Some(key);
    }

    pub fn value(&self, now: Instant) -> f32 {
        self.way.value(now)
    }

    pub fn running(&self, now: Instant) -> bool {
        self.way.running(now)
    }
}

/// Where the page that arrives and the one that leaves are, in widths to the
/// right, and how solid; `push` of the way through (Phone Settings' slide).
pub fn pages(push: f32, back: bool) -> ((f32, f32), (f32, f32)) {
    if back {
        ((-PARALLAX * (1.0 - push), push), (push, 1.0))
    } else {
        ((1.0 - push, 1.0), (-PARALLAX * push, 1.0 - push))
    }
}

/// Entries on the way from their old places on a screen to their new ones.
pub struct Shuffle {
    pub screen: u64,
    old: HashMap<PathBuf, usize>,
    tween: Tween,
}

/// The most rows an entry is seen to travel: one from far off comes from
/// just outside of the window.
const FAR: f32 = 16.0;

impl Shuffle {
    pub fn new(screen: u64, old: &[Entry], tween: Tween) -> Self {
        let old = old.iter().enumerate().map(|(index, entry)| (entry.path.clone(), index)).collect();
        Self { screen, old, tween }
    }

    pub fn running(&self, now: Instant) -> bool {
        self.tween.running(now)
    }

    /// How far the entry at `index` is from its place, in columns and rows,
    /// and how solid; one that is new fades in.
    pub fn pose(&self, path: &Path, index: usize, columns: usize, now: Instant) -> (f32, f32, f32) {
        let t = decelerate(self.tween.progress(now));
        let Some(&was) = self.old.get(path) else {
            return (0.0, 0.0, t);
        };
        let apart = |was: usize, is: usize| (was as f32 - is as f32).clamp(-FAR, FAR) * (1.0 - t);
        (apart(was % columns, index % columns), apart(was / columns, index / columns), 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn look() -> Look {
        Look::from_settings(&Default::default())
    }

    fn later(now: Instant, millis: u64) -> Instant {
        now + Duration::from_millis(millis)
    }

    #[test]
    fn turning_back_starts_from_where_it_is() {
        let (look, now) = (look(), Instant::now());
        let mut way = Way::at(0.0);
        way.go(1.0, look.tween(300), now);
        let mid = later(now, 60);
        let there = way.value(mid);
        assert!(there > 0.0 && there < 1.0);
        way.go(0.0, look.tween(300), mid);
        assert!((way.value(now) - there).abs() < 0.01);
        assert_eq!(way.value(later(now, 2000)), 0.0);
    }

    #[test]
    fn what_leaves_is_drawn_until_it_is_gone() {
        let (look, now) = (look(), Instant::now());
        let mut shown = Shown::new();
        shown.follow(Some('a'), &look, (COME, GO), now);
        let there = later(now, 1000);
        assert_eq!(shown.get(there), Some(('a', 1.0)));
        // Tweens start by the real clock: from here it is there, and leaves.
        shown.place(1.0);
        shown.follow(None, &look, (COME, GO), now);
        assert!(shown.get(later(now, 20)).is_some_and(|(what, there)| what == 'a' && there > 0.0));
        let gone = later(now, 2000);
        shown.follow(None, &look, (COME, GO), gone);
        assert_eq!(shown.get(gone), None);
    }

    #[test]
    fn pages_end_in_place() {
        for back in [false, true] {
            assert_eq!(pages(1.0, back).0, (0.0, 1.0));
        }
        assert_eq!(pages(0.0, false), ((1.0, 1.0), (0.0, 1.0)));
        assert_eq!(pages(0.0, true).1, (0.0, 1.0));
    }

    #[test]
    fn entries_go_from_their_old_place_and_new_ones_fade_in() {
        let entry = |name: &str| Entry {
            path: name.into(),
            name: name.into(),
            kind: crate::entries::Kind::Text,
            size: 0,
            modified: std::time::SystemTime::UNIX_EPOCH,
            hidden: false,
            link: false,
        };
        let now = Instant::now();
        let old: Vec<Entry> = (0..100).map(|index| entry(&index.to_string())).collect();
        let shuffle = Shuffle::new(1, &old, look().tween(SHUFFLE));
        let start = now;
        let (across, down, there) = shuffle.pose(Path::new("5"), 1, 3, start);
        assert!((across - 1.0).abs() < 0.01 && (down - 1.0).abs() < 0.01 && there == 1.0);
        assert!((shuffle.pose(Path::new("99"), 0, 1, start).1 - FAR).abs() < 0.01);
        assert!(shuffle.pose(Path::new("new"), 0, 1, start).2 < 0.01);
        assert_eq!(shuffle.pose(Path::new("5"), 1, 3, later(now, 1000)), (0.0, 0.0, 1.0));
    }
}
