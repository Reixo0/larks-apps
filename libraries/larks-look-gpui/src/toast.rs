//! Android's toast: what just happened, on a pill with the app's icon over
//! the bottom of the screen. Sizes and times are those of SystemUI's
//! text_toast and ToastDefaultAnimation, measured on Android 17; the colours
//! are EvolutionX's, which follow the theme.

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use gpui::{Context, Div, RenderImage, SharedString, Task, div, img, prelude::*, px, relative};
use larks_look::{INSET, Look, mobile};

use crate::{dp, say, solid, sp};

/// Android's short and long toasts, and the length a text turns long at.
const SHORT: Duration = Duration::from_millis(2000);
const LONG: Duration = Duration::from_millis(3500);
const LONG_TEXT: usize = 60;
/// Coming and going, in milliseconds.
const IN: f32 = 333.;
const OUT: f32 = 250.;
const SMALL: f32 = 0.9;
/// In dp: above the bottom of the screen, the widest, corners and icon.
const BOTTOM: f32 = 48.;
const WIDTH: f32 = 320.;
const RADIUS: f32 = 28.;
const ICON: f32 = 24.;
/// Two lines come to Android's 59.5 dp with this over and under them.
const PAD: f32 = 13.4;
/// The icon's picture, in pixels: the screen's own at Android's 468 dpi.
const ICON_PIXELS: u32 = 70;

pub struct Toast {
    text: SharedString,
    icon: Option<Arc<RenderImage>>,
    at: Instant,
    stay: Duration,
    /// Larks's animation speed; zero is no motion.
    speed: f32,
}

/// How a toast is drawn at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    scale: f32,
    pill: f32,
    content: f32,
}

impl Toast {
    /// `text`, said by the app `app` as its icon is named (`Settings`).
    pub fn new(look: &Look, text: impl Into<SharedString>, app: &str) -> Self {
        let text = say(text);
        // An app only ever shows its own.
        static PICTURE: OnceLock<Option<Arc<RenderImage>>> = OnceLock::new();
        let icon = PICTURE.get_or_init(|| {
            let file = format!("/usr/share/icons/hicolor/512x512/apps/org.larks.{app}.png");
            picture(Path::new(&file))
        });
        Self {
            stay: if text.chars().count() > LONG_TEXT { LONG } else { SHORT },
            text,
            icon: icon.clone(),
            at: Instant::now(),
            speed: look.duration_scale.max(0.),
        }
    }

    /// Draws the view again when the toast is to leave; keep the task as long
    /// as the toast.
    pub fn wake<T: 'static>(&self, cx: &mut Context<T>) -> Task<()> {
        let stay = self.stay;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(stay).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
    }

    /// Whether it is on the screen at all.
    pub fn showing(&self, now: Instant) -> bool {
        self.pose(now).is_some()
    }

    /// Whether it is coming or going.
    pub fn animating(&self, now: Instant) -> bool {
        let age = now.saturating_duration_since(self.at);
        self.showing(now) && (age >= self.stay || millis(age) < IN * self.speed)
    }

    fn pose(&self, now: Instant) -> Option<Pose> {
        let age = now.saturating_duration_since(self.at);
        let Some(leaving) = age.checked_sub(self.stay) else {
            let at = if self.speed > 0. { millis(age) / self.speed } else { IN };
            return Some(arriving(at));
        };
        let at = if self.speed > 0. { millis(leaving) / self.speed } else { OUT };
        (at < OUT).then(|| departing(at))
    }

    /// The toast over the whole view, above a keyboard `keyboard` high.
    pub fn over(&self, look: &Look, now: Instant, keyboard: f32) -> Option<Div> {
        let Pose { scale, pill, content } = self.pose(now)?;
        let at = |value: f32| dp(value * scale);
        let bottom = if keyboard > 0. {
            mobile::dp(BOTTOM).max(keyboard + INSET)
        } else {
            mobile::dp(BOTTOM)
        };
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(bottom))
                .flex()
                .justify_center()
                .child(
                    div()
                        .max_w(at(WIDTH))
                        .min_h(at(44.))
                        .px(at(16.))
                        .flex()
                        .items_center()
                        .gap(at(10.))
                        .rounded(at(RADIUS))
                        .bg(solid(look.toast))
                        .shadow_md()
                        .opacity(pill)
                        .text_color(solid(look.on_toast))
                        .text_size(sp(14. * scale))
                        .line_height(relative(1.17))
                        .children(self.icon.clone().map(|icon| {
                            img(icon)
                                .flex_none()
                                .size(at(ICON))
                                .opacity(content)
                        }))
                        .child(
                            div()
                                .min_w_0()
                                .py(at(PAD))
                                .line_clamp(2)
                                .opacity(content)
                                .child(self.text.clone()),
                        ),
                ),
        )
    }
}

/// The icon at the size it is drawn. Drawn from its 512 pixels, which the
/// toolkit does not blend, its edges would be ragged.
fn picture(file: &Path) -> Option<Arc<RenderImage>> {
    let whole = image::open(file).ok()?.into_rgba8();
    let filter = image::imageops::FilterType::Lanczos3;
    let mut small = image::imageops::resize(&whole, ICON_PIXELS, ICON_PIXELS, filter);
    // The toolkit takes blue first.
    for pixel in small.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(small)])))
}

fn millis(time: Duration) -> f32 {
    time.as_secs_f32() * 1000.
}

fn along(at: f32, delay: f32, length: f32) -> f32 {
    ((at - delay) / length).clamp(0., 1.)
}

fn arriving(at: f32) -> Pose {
    Pose {
        scale: SMALL + (1. - SMALL) * path((0., 0.), (0., 1.), along(at, 0., IN)),
        pill: along(at, 0., 66.),
        content: along(at, 50., 283.),
    }
}

fn departing(at: f32) -> Pose {
    Pose {
        scale: 1. - (1. - SMALL) * path((0.3, 0.), (1., 1.), along(at, 0., OUT)),
        pill: 1. - along(at, 150., 100.),
        content: 1. - along(at, 0., 166.),
    }
}

/// Android's PathInterpolator with two control points.
fn path(one: (f32, f32), two: (f32, f32), x: f32) -> f32 {
    let bezier = |a: f32, b: f32, t: f32| {
        let rest = 1. - t;
        3. * rest * rest * t * a + 3. * rest * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0_f32, 1_f32);
    for _ in 0..20 {
        let middle = (low + high) / 2.;
        if bezier(one.0, two.0, middle) < x {
            low = middle;
        } else {
            high = middle;
        }
    }
    bezier(one.1, two.1, (low + high) / 2.)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(speed: f32) -> Toast {
        Toast { text: "Copied".into(), icon: None, at: Instant::now(), stay: SHORT, speed }
    }

    #[test]
    fn it_comes_stays_and_goes() {
        let toast = toast(1.);
        let at = |ms| toast.at + Duration::from_millis(ms);
        assert!(toast.animating(at(10)));
        assert!(toast.showing(at(1000)) && !toast.animating(at(1000)));
        assert!(toast.animating(at(2100)));
        assert!(!toast.showing(at(2300)) && !toast.animating(at(2300)));
        let whole = toast.pose(at(1000)).unwrap();
        assert!((whole.scale - 1.).abs() < 0.001 && whole.pill == 1. && whole.content == 1.);
    }

    #[test]
    fn without_motion_it_is_there_at_once() {
        let toast = toast(0.);
        assert!(!toast.animating(toast.at));
        assert_eq!(toast.pose(toast.at).unwrap().pill, 1.);
        assert!(!toast.showing(toast.at + SHORT));
    }

    #[test]
    fn it_grows_and_shrinks_between_nine_tenths_and_whole() {
        assert!((arriving(0.).scale - SMALL).abs() < 0.01);
        assert!((departing(OUT).scale - SMALL).abs() < 0.01);
        assert!((departing(0.).scale - 1.).abs() < 0.01);
    }
}
