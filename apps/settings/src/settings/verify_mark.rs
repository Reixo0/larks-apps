//! The round mark on the sensor and how it turns into a refusal or a tick:
//! the shapes and times of SystemUI's fingerprint_dialogue_* animations
//! (AOSP, Apache-2.0), on their own 80 x 80 grid at 60 frames a second.

use gpui::{
    BorderStyle, Bounds, Hsla, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, StrokeOptions,
    Window, canvas, point, prelude::*, px,
};

pub(super) const GRID: f32 = 80.0;
/// The longest change, ms (25 frames).
pub(super) const CHANGE: u64 = 417;
const FRAME: f32 = 1000.0 / 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
    Finger,
    Refused,
    Matched,
}

/// How much of each part stands at one moment, all 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Parts {
    disc: f32,
    /// The stretch of the finger's lines that is drawn, and how strongly.
    lines: (f32, f32),
    lines_alpha: f32,
    refused: f32,
    refused_ring: f32,
    /// The "!": its bar and its dot. Both overshoot a little.
    bar: f32,
    dot: f32,
    matched: f32,
    matched_ring: f32,
    tick: f32,
}

const NONE: Parts = Parts {
    disc: 0.0,
    lines: (0.0, 1.0),
    lines_alpha: 0.0,
    refused: 0.0,
    refused_ring: 0.0,
    bar: 0.0,
    dot: 0.0,
    matched: 0.0,
    matched_ring: 0.0,
    tick: 0.0,
};

fn still(shown: Shown) -> Parts {
    match shown {
        Shown::Finger => Parts {
            disc: 1.0,
            lines_alpha: 1.0,
            ..NONE
        },
        Shown::Refused => Parts {
            refused: 1.0,
            refused_ring: 1.0,
            bar: 1.0,
            dot: 1.0,
            ..NONE
        },
        Shown::Matched => Parts {
            matched: 1.0,
            matched_ring: 1.0,
            tick: 1.0,
            ..NONE
        },
    }
}

/// The parts `millis` into the change between two marks.
fn parts(from: Shown, to: Shown, millis: f32) -> Parts {
    let frame = millis / FRAME;
    let over = |start: f32, end: f32| ((frame - start) / (end - start)).clamp(0.0, 1.0);
    let gone = |start, end| 1.0 - over(start, end);
    // Up to 1.1, then back to 1.
    let pop = |start, top, end| over(start, top) * 1.1 - over(top, end) * 0.1;
    let unpop = |top: f32, end: f32| 1.0 + over(0.0, top) * 0.1 - over(top, end) * 1.1;
    let ticks = Parts {
        matched: over(10.0, 15.0),
        matched_ring: over(10.0, 20.0),
        tick: over(10.0, 20.0),
        ..NONE
    };
    match (from, to) {
        (Shown::Finger, Shown::Refused) => Parts {
            disc: gone(0.0, 5.0),
            lines: (over(0.0, 10.0), 1.0),
            lines_alpha: 1.0,
            refused: over(4.0, 9.0),
            refused_ring: over(4.0, 18.0),
            bar: pop(10.0, 16.0, 20.0),
            dot: pop(10.0, 16.0, 20.0),
            ..NONE
        },
        (Shown::Refused, Shown::Finger) => Parts {
            disc: over(4.0, 14.0),
            lines: (0.0, over(5.0, 20.0)),
            lines_alpha: 1.0,
            refused: gone(5.0, 10.0),
            refused_ring: gone(0.0, 10.0),
            bar: unpop(4.0, 10.0),
            dot: unpop(4.0, 10.0),
            ..NONE
        },
        (Shown::Finger, Shown::Matched) => Parts {
            disc: gone(0.0, 20.0),
            lines_alpha: gone(0.0, 10.0),
            ..ticks
        },
        (Shown::Refused, Shown::Matched) => Parts {
            refused: gone(5.0, 10.0),
            refused_ring: gone(0.0, 10.0),
            bar: unpop(4.0, 10.0),
            dot: unpop(4.0, 10.0),
            ..ticks
        },
        _ => still(to),
    }
}

type Spot = (f32, f32);

/// The finger's lines: a start, then cubic curves of three points each.
const LINES: [&[Spot]; 4] = [
    &[
        (30.18, 24.45),
        (31.64, 23.66),
        (33.23, 23.03),
        (34.94, 22.61),
        (36.54, 22.21),
        (38.24, 22.0),
        (40.0, 22.0),
        (41.72, 22.0),
        (43.38, 22.2),
        (44.96, 22.58),
        (46.7, 23.0),
        (48.33, 23.64),
        (49.82, 24.45),
    ],
    &[
        (26.91, 35.09),
        (28.14, 33.05),
        (30.12, 31.33),
        (32.56, 30.17),
        (33.59, 29.69),
        (34.69, 29.3),
        (35.86, 29.02),
        (37.17, 28.71),
        (38.56, 28.55),
        (40.0, 28.55),
        (41.42, 28.55),
        (42.8, 28.71),
        (44.1, 29.01),
        (45.56, 29.35),
        (46.92, 29.87),
        (48.14, 30.53),
        (50.26, 31.67),
        (51.98, 33.25),
        (53.09, 35.09),
    ],
    &[
        (29.3, 49.82),
        (28.55, 47.72),
        (28.55, 45.6),
        (28.55, 45.6),
        (28.55, 39.8),
        (33.47, 35.09),
        (40.0, 35.09),
        (46.53, 35.09),
        (51.45, 39.8),
        (51.45, 45.6),
        (51.45, 45.6),
        (51.45, 45.91),
        (51.45, 45.91),
        (51.45, 48.07),
        (49.7, 49.82),
        (47.54, 49.82),
        (45.94, 49.82),
        (44.52, 48.85),
        (43.93, 47.36),
        (43.93, 47.36),
        (42.62, 44.09),
        (42.62, 44.09),
        (42.03, 42.6),
        (40.59, 41.64),
        (39.0, 41.64),
        (36.84, 41.64),
        (35.09, 43.39),
        (35.09, 45.55),
        (35.09, 47.17),
        (35.53, 48.74),
        (36.34, 50.11),
        (36.88, 51.01),
        (37.59, 51.83),
        (38.43, 52.5),
        (38.43, 52.5),
        (39.18, 53.09),
        (39.18, 53.09),
    ],
    &[
        (48.18, 54.73),
        (47.14, 55.7),
        (45.95, 56.48),
        (44.64, 57.04),
        (43.83, 57.4),
        (42.96, 57.66),
        (42.07, 57.82),
        (41.4, 57.94),
        (40.7, 58.0),
        (40.0, 58.0),
        (39.1, 58.0),
        (38.22, 57.9),
        (37.38, 57.7),
        (36.59, 57.52),
        (35.82, 57.26),
        (35.09, 56.93),
        (33.89, 56.38),
        (32.78, 55.63),
        (31.82, 54.73),
    ],
];
const TICK: [Spot; 3] = [(17.44, 37.11), (35.44, 53.56), (62.6, 26.51)];

/// A curve as short straight pieces.
fn flat(curve: &[Spot]) -> Vec<Spot> {
    const PIECES: usize = 8;
    let mut spots = vec![curve[0]];
    let mut from = curve[0];
    for three in curve[1..].chunks_exact(3) {
        for piece in 1..=PIECES {
            let t = piece as f32 / PIECES as f32;
            let r = 1.0 - t;
            let at = |a: f32, b: f32, c: f32, d: f32| {
                r * r * r * a + 3.0 * r * r * t * b + 3.0 * r * t * t * c + t * t * t * d
            };
            spots.push((
                at(from.0, three[0].0, three[1].0, three[2].0),
                at(from.1, three[0].1, three[1].1, three[2].1),
            ));
        }
        from = three[2];
    }
    spots
}

/// The stretch of a line between two parts of its length.
fn stretch(line: &[Spot], (start, end): (f32, f32)) -> Vec<Spot> {
    let far = |a: Spot, b: Spot| (b.0 - a.0).hypot(b.1 - a.1);
    let whole: f32 = line.windows(2).map(|two| far(two[0], two[1])).sum();
    let (start, end) = (start * whole, end * whole);
    let mut spots = Vec::new();
    if end - start <= f32::EPSILON {
        return spots;
    }
    let mut passed = 0.0;
    for two in line.windows(2) {
        let long = far(two[0], two[1]);
        let (from, to) = (start.max(passed), end.min(passed + long));
        if long > 0.0 && from < to {
            let at = |along: f32| {
                let t = (along - passed) / long;
                (
                    two[0].0 + (two[1].0 - two[0].0) * t,
                    two[0].1 + (two[1].1 - two[0].1) * t,
                )
            };
            if spots.is_empty() {
                spots.push(at(from));
            }
            spots.push(at(to));
        }
        passed += long;
    }
    spots
}

pub(super) struct Inks {
    pub disc: Hsla,
    pub lines: Hsla,
    pub refused: Hsla,
    pub matched: Hsla,
}

/// The mark, `side` across, `millis` into its change.
pub(super) fn mark(
    side: Pixels,
    (from, to): (Shown, Shown),
    millis: f32,
    inks: Inks,
) -> impl IntoElement {
    let parts = parts(from, to, millis);
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| paint(bounds, &parts, &inks, window),
    )
    .size(side)
}

/// A ring `side` across, `part` of it filled from the top on.
pub(super) fn ring(
    side: Pixels,
    width: Pixels,
    part: f32,
    (track, ink): (Hsla, Hsla),
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            window.paint_quad(gpui::quad(
                bounds,
                side / 2.0,
                gpui::transparent_black(),
                width,
                track,
                BorderStyle::default(),
            ));
            let spots = arc(part);
            let Some((first, rest)) = spots.split_first() else {
                return;
            };
            let radius = (side - width) / 2.0;
            let place = |(x, y): Spot| bounds.center() + point(radius * x, radius * y);
            let mut path = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                line_width: width.into(),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            }));
            path.move_to(place(*first));
            for spot in rest {
                path.line_to(place(*spot));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, ink);
            }
        },
    )
    .size(side)
}

/// The first `part` of a circle of radius 1, clockwise from its top.
fn arc(part: f32) -> Vec<Spot> {
    let part = part.clamp(0.0, 1.0);
    if part <= 0.0 {
        return Vec::new();
    }
    let pieces = (part * 120.0).ceil() as usize;
    (0..=pieces)
        .map(|piece| {
            let turn = std::f32::consts::TAU * part * piece as f32 / pieces as f32;
            (turn.sin(), -turn.cos())
        })
        .collect()
}

fn paint(bounds: Bounds<Pixels>, parts: &Parts, inks: &Inks, window: &mut Window) {
    let unit = f32::from(bounds.size.width) / GRID;
    let place = |(x, y): Spot| bounds.origin + point(px(x * unit), px(y * unit));
    let clear = gpui::transparent_black();
    if parts.disc > 0.0 {
        window.paint_quad(gpui::quad(
            bounds,
            bounds.size.width / 2.0,
            inks.disc.opacity(parts.disc),
            px(0.0),
            clear,
            BorderStyle::default(),
        ));
    }
    // The rings lie on the disc's edge, inside it.
    for (width, alpha, ink) in [
        (2.5 * parts.refused_ring, parts.refused, inks.refused),
        (4.0 * parts.matched_ring, parts.matched, inks.matched),
    ] {
        if width > 0.0 && alpha > 0.0 {
            window.paint_quad(gpui::quad(
                bounds,
                bounds.size.width / 2.0,
                clear,
                px(width * unit),
                ink.opacity(alpha),
                BorderStyle::default(),
            ));
        }
    }
    // The "!", its bar growing from its foot and its dot from its middle.
    for (middle, half, alpha) in [
        (
            (39.95, 42.99 - 9.0 * parts.bar),
            (1.44, 9.0 * parts.bar),
            parts.bar,
        ),
        (
            (39.95, 50.5),
            (1.44 * parts.dot, 1.5 * parts.dot),
            parts.dot,
        ),
    ] {
        if alpha > 0.0 {
            let from = place((middle.0 - half.0, middle.1 - half.1));
            let to = place((middle.0 + half.0, middle.1 + half.1));
            window.paint_quad(gpui::fill(Bounds::from_corners(from, to), inks.refused));
        }
    }
    let mut line = |spots: &[Spot], width: f32, ink: Hsla| {
        let Some((first, rest)) = spots.split_first() else {
            return;
        };
        let mut path = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
            line_width: width * unit,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        }));
        path.move_to(place(*first));
        for spot in rest {
            path.line_to(place(*spot));
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, ink);
        }
    };
    if parts.lines_alpha > 0.0 {
        for curve in LINES {
            let spots = stretch(&flat(curve), parts.lines);
            line(&spots, 2.0, inks.lines.opacity(parts.lines_alpha));
        }
    }
    line(&stretch(&TICK, (0.0, parts.tick)), 4.0, inks.matched);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Shown; 3] = [Shown::Finger, Shown::Refused, Shown::Matched];

    #[test]
    fn every_change_ends_at_the_still_mark() {
        for from in ALL {
            for to in ALL {
                let end = parts(from, to, CHANGE as f32);
                let whole = still(to);
                for (a, b) in [
                    (end.disc, whole.disc),
                    (end.refused, whole.refused),
                    (end.matched, whole.matched),
                    (end.tick, whole.tick),
                    (end.bar, whole.bar),
                    (end.dot, whole.dot),
                ] {
                    assert!((a - b).abs() < 0.001, "{from:?} to {to:?}: {end:?}");
                }
                // The lines are gone or whole, whichever way they are hidden.
                let seen = |p: &Parts| p.lines_alpha * (p.lines.1 - p.lines.0);
                assert!(
                    (seen(&end) - seen(&whole)).abs() < 0.001,
                    "{from:?} to {to:?}"
                );
            }
        }
    }

    #[test]
    fn a_change_starts_from_the_mark_before() {
        let start = parts(Shown::Finger, Shown::Refused, 0.0);
        assert_eq!((start.disc, start.lines, start.bar), (1.0, (0.0, 1.0), 0.0));
        let start = parts(Shown::Refused, Shown::Finger, 0.0);
        assert_eq!((start.disc, start.refused, start.bar), (0.0, 1.0, 1.0));
    }

    #[test]
    fn an_arc_runs_clockwise_from_the_top() {
        assert!(arc(0.0).is_empty());
        let quarter = arc(0.25);
        let (start, end) = (quarter[0], quarter[quarter.len() - 1]);
        assert!((start.0, start.1 + 1.0) == (0.0, 0.0));
        assert!((end.0 - 1.0).abs() < 0.001 && end.1.abs() < 0.001);
    }

    #[test]
    fn a_stretch_keeps_to_its_part_of_the_line() {
        let line = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)];
        assert_eq!(
            stretch(&line, (0.25, 0.75)),
            [(5.0, 0.0), (10.0, 0.0), (10.0, 5.0)]
        );
        assert_eq!(stretch(&line, (0.0, 1.0)), line);
        assert!(stretch(&line, (1.0, 1.0)).is_empty());
        for curve in LINES {
            assert_eq!((curve.len() - 1) % 3, 0);
        }
    }
}
