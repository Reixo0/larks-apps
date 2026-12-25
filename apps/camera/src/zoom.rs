//! Which camera shows a zoom, and how much of its frame. Zooms are the main
//! camera's: 1 is all of its frame, and an ultrawide's own is .6 or so.

/// The most the last camera's frame is cropped.
pub const MOST: f32 = 8.0;
/// How far a pinch goes past where the next camera would take over before it
/// does: opening it takes a moment, so it should not go back and forth.
const PAST: f32 = 1.08;

/// The least and the most zoom of cameras that show `bases`, one or more.
pub fn range(bases: &[f32]) -> (f32, f32) {
    let least = bases.iter().copied().fold(f32::MAX, f32::min);
    let most = bases.iter().copied().fold(f32::MIN, f32::max);
    (least, most * MOST)
}

/// The camera, by its place in `bases`, to show `zoom` with, and the crop of
/// its frame. A pinch stays on camera `now` for a little longer.
pub fn camera(bases: &[f32], now: Option<usize>, zoom: f32) -> Option<(usize, f32)> {
    if bases.is_empty() {
        return None;
    }
    let (least, most) = range(bases);
    let zoom = zoom.clamp(least, most);
    // The narrowest that still sees all of it.
    let best = |zoom: f32| {
        (0..bases.len())
            .filter(|&at| bases[at] <= zoom * 1.001)
            .max_by(|&a, &b| bases[a].total_cmp(&bases[b]))
            .unwrap_or(0)
    };
    let mut at = best(zoom);
    if let Some(now) = now.filter(|&now| now < bases.len() && bases[now] < bases[at])
        && bases[best(zoom / PAST)] <= bases[now]
    {
        at = now;
    }
    Some((at, (zoom / bases[at]).max(1.0)))
}

/// A zoom as a button shows it: ".6" and "2", and chosen "0.6×" and "2×".
pub fn label(zoom: f32, chosen: bool) -> String {
    let tenths = (zoom * 10.0).round() / 10.0;
    let number = if tenths.fract() == 0.0 { format!("{tenths:.0}") } else { format!("{tenths:.1}") };
    if chosen { format!("{number}×") } else { number.trim_start_matches('0').to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACK: [f32; 2] = [1.0, 0.6];

    #[test]
    fn each_zoom_has_the_camera_that_sees_it_best() {
        assert_eq!(camera(&BACK, None, 1.0), Some((0, 1.0)));
        assert_eq!(camera(&BACK, None, 2.0), Some((0, 2.0)));
        assert_eq!(camera(&BACK, None, 0.6), Some((1, 1.0)));
        let (at, crop) = camera(&BACK, None, 0.9).unwrap();
        assert!(at == 1 && (crop - 1.5).abs() < 1e-3);
        assert_eq!(camera(&[], None, 1.0), None);
    }

    #[test]
    fn zooms_end_where_the_cameras_do() {
        assert_eq!(camera(&BACK, None, 0.1), Some((1, 1.0)));
        assert_eq!(camera(&BACK, None, 100.0), Some((0, MOST)));
        assert_eq!(range(&BACK), (0.6, MOST));
        assert_eq!(range(&[1.0]), (1.0, MOST));
    }

    #[test]
    fn a_pinch_changes_cameras_once() {
        // From the ultrawide, only once well past 1.
        assert_eq!(camera(&BACK, Some(1), 1.02).unwrap().0, 1);
        assert_eq!(camera(&BACK, Some(1), 1.1).unwrap().0, 0);
        // And back as soon as the main camera cannot show it.
        assert_eq!(camera(&BACK, Some(0), 1.02).unwrap().0, 0);
        assert_eq!(camera(&BACK, Some(0), 0.97).unwrap().0, 1);
        assert_eq!(camera(&BACK, Some(0), 3.0).unwrap().0, 0);
    }

    #[test]
    fn labels() {
        assert_eq!((label(0.6, false), label(0.6, true)), (".6".into(), "0.6×".into()));
        assert_eq!((label(2.0, false), label(1.449, true)), ("2".into(), "1.4×".into()));
        assert_eq!(label(0.99, true), "1×");
    }
}
