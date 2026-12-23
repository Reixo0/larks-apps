//! The digits of the PIN's keys, which widen while their key is pressed.
//! `digits.txt` holds each one's outline twice, from Google Sans Flex (SIL
//! Open Font License 1.1): bold at its own width and at 127 % of it. The two
//! go through the same points, so any width between them can be drawn.

use std::sync::OnceLock;

use gpui::{
    FillOptions, FillRule, Hsla, PathBuilder, PathStyle, Pixels, canvas, point, prelude::*, px,
};

/// Font units to an em, and how tall a digit is in them.
const EM: f32 = 2000.0;
const TALL: f32 = 1432.0;

struct Digit {
    /// M, L, Q and Z, as in an SVG path.
    steps: &'static str,
    advance: [f32; 2],
    /// Across and up, for the narrow and the wide one.
    points: [Vec<f32>; 2],
}

fn digits() -> &'static [Digit] {
    static DIGITS: OnceLock<Vec<Digit>> = OnceLock::new();
    DIGITS.get_or_init(|| read(include_str!("digits.txt")).unwrap_or_default())
}

fn read(text: &'static str) -> Option<Vec<Digit>> {
    let numbers = |line: &str| -> Option<Vec<f32>> {
        line.split(',').map(|each| each.parse().ok()).collect()
    };
    let lines: Vec<&str> = text.lines().collect();
    lines
        .chunks(3)
        .map(|lines| {
            let [head, narrow, wide] = lines else {
                return None;
            };
            let mut head = head.split(' ');
            Some(Digit {
                steps: head.next()?,
                advance: [head.next()?.parse().ok()?, head.next()?.parse().ok()?],
                points: [numbers(narrow)?, numbers(wide)?],
            })
        })
        .collect()
}

/// `digit` in text of `size`, `wide` of the way to its widest, its middle in
/// the element's.
pub(super) fn digit(digit: usize, size: Pixels, wide: f32, ink: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let Some(shape) = digits().get(digit) else {
                return;
            };
            let unit = f32::from(size) / EM;
            let between = |[narrow, broad]: [f32; 2]| larks_look::lerp(narrow, broad, wide);
            let left = between(shape.advance) / 2.0;
            let middle = bounds.center();
            let mut spots = shape.points[0]
                .chunks_exact(2)
                .zip(shape.points[1].chunks_exact(2))
                .map(|(narrow, broad)| {
                    let x = between([narrow[0], broad[0]]) - left;
                    let y = TALL / 2.0 - between([narrow[1], broad[1]]);
                    middle + point(px(x * unit), px(y * unit))
                });
            // Its strokes lie over each other.
            let mut path = PathBuilder::default().with_style(PathStyle::Fill(FillOptions {
                fill_rule: FillRule::NonZero,
            }));
            for step in shape.steps.chars() {
                if step == 'Z' {
                    path.close();
                    continue;
                }
                let Some(spot) = spots.next() else {
                    return;
                };
                match step {
                    'M' => path.move_to(spot),
                    'L' => path.line_to(spot),
                    _ => {
                        let Some(to) = spots.next() else {
                            return;
                        };
                        path.curve_to(to, spot);
                    }
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, ink);
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_digit_has_the_points_its_steps_take() {
        assert_eq!(digits().len(), 10);
        for digit in digits() {
            let points: usize = digit
                .steps
                .chars()
                .map(|step| match step {
                    'M' | 'L' => 1,
                    'Q' => 2,
                    'Z' => 0,
                    other => panic!("{other}"),
                })
                .sum();
            assert_eq!(digit.points[0].len(), points * 2);
            assert_eq!(digit.points[1].len(), points * 2);
            assert!(digit.advance[1] > digit.advance[0]);
        }
    }
}
