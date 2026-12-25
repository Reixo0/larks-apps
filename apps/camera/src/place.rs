//! Where everything is, as on the Pixel's camera: the picture as wide as the
//! phone, and under it the shutter between the last photo and the switch,
//! then the row with the settings, photo or video, and the brightness. All
//! in the window's pixels.

/// A rectangle: left, top, width, height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn around(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self::new(x - w / 2.0, y - h / 2.0, w, h)
    }

    pub fn has(&self, (x, y): (f32, f32)) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

/// The room over the picture, dp: at most, and at least.
const ABOVE: f32 = 60.0;
const ABOVE_LEAST: f32 = 48.0;
/// The room under a picture the shutter is on: the row, and as much over it as
/// under.
const BELOW_ON: f32 = 2.0 * ROW_GAP + ROW;
/// The shutter, and from it to the picture's end when it is on it.
const SHUTTER: f32 = 90.0;
const SHUTTER_GAP: f32 = 12.0;
/// The room under it at least: the shutter, the row and what is between.
const BELOW: f32 = 196.0;
/// The row at the bottom, and its distance from the gesture zone.
pub const ROW: f32 = 50.0;
const ROW_GAP: f32 = 10.0;
/// The widest the controls spread, on a window wider than a phone.
const SPREAD: f32 = 430.0;

pub struct Place {
    pub preview: Rect,
    /// Where the controls are, from side to side.
    pub left: f32,
    pub width: f32,
    /// The middles of the rows of controls, from the top.
    pub top_row: f32,
    pub shutter: f32,
    pub bottom_row: f32,
    /// How much of the picture, from its end up, the shutter's row is on.
    pub covered: f32,
}

/// The places in a window `width` x `height` whose picture is `aspect` times
/// as tall as it is wide. `dp` is one dp, `gesture` the zone at the bottom
/// that is the shell's.
pub fn place(width: f32, height: f32, aspect: f32, dp: f32, gesture: f32) -> Place {
    let room = (height - gesture - (ABOVE_LEAST + BELOW) * dp).max(0.0);
    let tall = (width * aspect).min(room);
    let wide = tall / aspect;
    let above = (height - gesture - BELOW * dp - tall).clamp(ABOVE_LEAST * dp, ABOVE * dp);
    let preview = Rect::new((width - wide) / 2.0, above, wide, tall);
    let bottom_row = height - gesture - (ROW_GAP + ROW / 2.0) * dp;
    let spread = width.min(SPREAD * dp);
    let full = width * aspect;
    if full > room && full <= height - gesture - BELOW_ON * dp {
        // As wide as the phone it leaves too little room under it: what is
        // over it and the shutter go on it.
        let preview = Rect::new(0.0, 0.0, width, full);
        let covered = (SHUTTER + SHUTTER_GAP) * dp;
        return Place {
            preview,
            left: (width - spread) / 2.0,
            width: spread,
            top_row: ABOVE_LEAST / 2.0 * dp,
            shutter: preview.bottom() - covered + SHUTTER / 2.0 * dp,
            bottom_row: (preview.bottom() + height - gesture) / 2.0,
            covered,
        };
    }
    Place {
        preview,
        left: (width - spread) / 2.0,
        width: spread,
        top_row: above / 2.0,
        shutter: (preview.bottom() + bottom_row - ROW / 2.0 * dp) / 2.0,
        bottom_row,
        covered: 0.0,
    }
}

/// Where `rect` of a panel that reads upright to who holds the phone `turn`
/// degrees clockwise is on the panel, `width` x `height` on the screen.
pub fn upright(rect: Rect, turn: u32, width: f32, height: f32) -> Rect {
    let Rect { x, y, w, h } = rect;
    match turn {
        // The screen's left is up: what is to the right is further up it.
        90 => Rect::new(y, height - x - w, h, w),
        180 => Rect::new(width - x - w, height - y - h, w, h),
        270 => Rect::new(width - y - h, x, h, w),
        _ => rect,
    }
}

/// The panel's size as who holds the phone sees it.
pub fn seen(turn: u32, width: f32, height: f32) -> (f32, f32) {
    if turn % 180 == 90 { (height, width) } else { (width, height) }
}

/// The angle things on the screen turn to, clockwise, to be upright on a
/// phone held `turn` degrees clockwise: the one nearest to `from`, so they
/// go the short way.
pub fn angle(from: f32, turn: u32) -> f32 {
    let to = -(turn as f32);
    let mut way = (to - from) % 360.0;
    if way > 180.0 {
        way -= 360.0;
    } else if way < -180.0 {
        way += 360.0;
    }
    from + way
}

/// An image turned to be upright on a phone held `turn` degrees clockwise.
pub fn turned(pixels: &[u8], width: usize, height: usize, turn: u32) -> (Vec<u8>, usize, usize) {
    let (out_width, out_height) = if turn % 180 == 90 { (height, width) } else { (width, height) };
    let mut out = vec![0; pixels.len()];
    for y in 0..height {
        for x in 0..width {
            let (ox, oy) = match turn {
                90 => (y, width - 1 - x),
                180 => (width - 1 - x, height - 1 - y),
                270 => (height - 1 - y, x),
                _ => (x, y),
            };
            let (from, to) = ((y * width + x) * 4, (oy * out_width + ox) * 4);
            out[to..to + 4].copy_from_slice(&pixels[from..from + 4]);
        }
    }
    (out, out_width, out_height)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DP: f32 = 234.0 / 160.0;
    const GESTURE: f32 = 52.0;

    fn apart(place: &Place, height: f32) {
        let half = 45.0 * DP;
        assert!(place.preview.y >= 48.0 * DP - 0.1, "{:?}", place.preview);
        assert!(place.shutter - half >= place.preview.bottom(), "shutter on the picture");
        assert!(place.shutter + half <= place.bottom_row - 25.0 * DP + 0.1, "shutter on the row");
        assert!(place.bottom_row + 25.0 * DP <= height - GESTURE);
    }

    #[test]
    fn the_picture_is_as_wide_as_the_phone() {
        let height = 1344.0 - 48.0;
        let place = place(608.0, height, 4.0 / 3.0, DP, GESTURE);
        assert_eq!((place.preview.x, place.preview.w), (0.0, 608.0));
        assert_eq!((place.left, place.width), (0.0, 608.0));
        apart(&place, height);
    }

    #[test]
    fn a_video_is_as_wide_as_the_phone_too() {
        let height = 1344.0 - 48.0;
        let place = place(608.0, height, 16.0 / 9.0, DP, GESTURE);
        assert_eq!((place.preview.x, place.preview.w), (0.0, 608.0));
        assert!(place.shutter + 45.0 * DP < place.preview.bottom());
        assert!(place.bottom_row - 25.0 * DP > place.preview.bottom());
        assert!(place.bottom_row + 25.0 * DP <= height - GESTURE);
    }

    #[test]
    fn everything_keeps_apart_in_any_window() {
        for (width, height) in [(1344.0, 560.0), (1600.0, 900.0), (400.0, 700.0), (540.0, 1100.0)] {
            for aspect in [4.0 / 3.0, 16.0 / 9.0] {
                let place = place(width, height, aspect, DP, GESTURE);
                if place.covered == 0.0 {
                    apart(&place, height);
                } else {
                    assert_eq!(place.preview.w, width);
                    assert!(place.shutter + 45.0 * DP < place.preview.bottom());
                    assert!(place.bottom_row - 25.0 * DP > place.preview.bottom());
                    assert!(place.bottom_row + 25.0 * DP <= height - GESTURE);
                }
                assert!((place.preview.h / place.preview.w - aspect).abs() < 0.01);
                assert!(place.preview.x >= 0.0);
            }
        }
    }

    #[test]
    fn panels_read_upright() {
        let first = Rect::new(10.0, 20.0, 30.0, 5.0);
        // A panel 100 x 60 on the screen. Held with its left edge up, the
        // panel's top left as seen is its bottom left on the screen.
        assert_eq!(upright(first, 0, 100.0, 60.0), first);
        assert_eq!(upright(first, 90, 100.0, 60.0), Rect::new(20.0, 20.0, 5.0, 30.0));
        assert_eq!(upright(first, 180, 100.0, 60.0), Rect::new(60.0, 35.0, 30.0, 5.0));
        assert_eq!(upright(first, 270, 100.0, 60.0), Rect::new(75.0, 10.0, 5.0, 30.0));
        for turn in [0, 90, 180, 270] {
            let (w, h) = seen(turn, 100.0, 60.0);
            assert_eq!(upright(Rect::new(0.0, 0.0, w, h), turn, 100.0, 60.0), Rect::new(0.0, 0.0, 100.0, 60.0));
        }
    }

    #[test]
    fn things_turn_the_short_way() {
        assert_eq!(angle(0.0, 90), -90.0);
        assert_eq!(angle(0.0, 270), 90.0);
        assert_eq!(angle(-90.0, 180), -180.0);
        assert_eq!(angle(90.0, 180), 180.0);
        assert_eq!(angle(-180.0, 270), -270.0);
        assert_eq!(angle(-270.0, 0), -360.0);
    }

    #[test]
    fn images_turn_with_their_pixels() {
        // a b
        // c d
        // e f, held left edge up: the left column is the top, read from e.
        let of = |text: &str| text.bytes().flat_map(|b| [b; 4]).collect::<Vec<_>>();
        let image = of("abcdef");
        assert_eq!(turned(&image, 2, 3, 0), (image.clone(), 2, 3));
        assert_eq!(turned(&image, 2, 3, 90), (of("bdface"), 3, 2));
        assert_eq!(turned(&image, 2, 3, 180), (of("fedcba"), 2, 3));
        assert_eq!(turned(&image, 2, 3, 270), (of("ecafdb"), 3, 2));
    }
}
