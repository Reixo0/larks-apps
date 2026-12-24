//! LiveDisplay, as LineageParts has it: a picture to judge the screen's
//! colours by, the reading mode, and the calibration of red, green and blue.
//! The shell keeps both under `display` and gives them to the panel.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Context, Div, FontWeight, ObjectFit, Stateful, div, img, linear_color_stop, linear_gradient,
    prelude::*, px, relative,
};
use larks_look_gpui::{dp, say, solid, sp, weight};
use serde_json::{Value, json};

use super::{Dialog, GUTTER, Settings};
use crate::larks;

const KEY: &str = "display.colorCalibration";
/// The least of a colour, in percent, so that the screen never goes dark.
const LEAST: f32 = 10.0;
/// A slider's height, dp.
const SLIDER: f32 = 32.0;
const COLORS: [(&str, &str); 3] = [
    ("calibrate.red", "Red"),
    ("calibrate.green", "Green"),
    ("calibrate.blue", "Blue"),
];
/// The panel follows a finger this often.
const FOLLOW: Duration = Duration::from_millis(60);

/// How much of red, green and blue the screen shows, in percent.
pub(super) type Calibration = [u8; 3];

fn read(kept: Option<&Value>) -> Calibration {
    let each = |ix: usize| {
        kept.and_then(|kept| kept.get(ix))
            .and_then(Value::as_f64)
            .map_or(100, |percent| percent.round().clamp(f64::from(LEAST), 100.0) as u8)
    };
    [each(0), each(1), each(2)]
}

/// A slider's place, from 0 to 1, in percent and back.
fn percent(level: f32) -> u8 {
    (LEAST + level.clamp(0.0, 1.0) * (100.0 - LEAST)).round() as u8
}

fn level(percent: u8) -> f32 {
    ((f32::from(percent) - LEAST) / (100.0 - LEAST)).clamp(0.0, 1.0)
}

impl Settings {
    /// The home screen's wallpaper, uncut by anything on it.
    pub(super) fn live_display_picture(&self, width: f32) -> Div {
        let card = width - 2.0 * f32::from(dp(GUTTER));
        div()
            .w(px(card))
            .h(px(card / 1.2))
            .mb(dp(16.))
            .rounded(dp(2.))
            .overflow_hidden()
            .bg(solid(self.look.palette.raised))
            .children(self.theme_colors.wallpaper_file().map(|file| {
                img(file.to_owned())
                    .size_full()
                    .object_fit(ObjectFit::Cover)
            }))
    }

    pub(super) fn ask_calibration(&mut self, cx: &mut Context<Self>) {
        let now = read(self.kept(KEY));
        self.show(Dialog::Calibrate { old: now, now }, cx);
    }

    fn calibrate(&mut self, color: usize, to: f32, done: bool, cx: &mut Context<Self>) {
        let Some((Dialog::Calibrate { now, .. }, _)) = &mut self.dialog else {
            return;
        };
        let to = percent(to);
        let changed = now[color] != to;
        now[color] = to;
        let now = *now;
        let due = self
            .calibrated
            .is_none_or(|sent| sent.elapsed() >= FOLLOW);
        if done || (changed && due) {
            self.calibrated = Some(Instant::now());
            self.keep_calibration(now, cx);
        }
        cx.notify();
    }

    pub(super) fn keep_calibration(&mut self, to: Calibration, cx: &mut Context<Self>) {
        if read(self.kept(KEY)) != to {
            self.change(
                "Color calibration",
                move |document| larks::put(document, KEY, json!(to)),
                cx,
            );
        }
    }

    pub(super) fn calibration_dialog(
        &self,
        island: Stateful<Div>,
        now: Calibration,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let secondary = solid(self.look.palette.secondary);
        let accent = solid(self.look.accent);
        let sliders: Vec<_> = COLORS
            .iter()
            .enumerate()
            .map(|(ix, &(key, name))| {
                let at = level(now[ix]);
                let line = |filled: bool| {
                    div()
                        .absolute()
                        .top(dp(SLIDER / 2. - 1.))
                        .h(dp(2.))
                        .left_0()
                        .w(relative(if filled { at } else { 1. }))
                        .bg(if filled { accent } else { solid(self.look.palette.track) })
                };
                let track = div()
                    .relative()
                    .mx(dp(16.))
                    .h(dp(SLIDER))
                    .child(line(false))
                    .child(line(true))
                    .child(
                        div()
                            .absolute()
                            .left(relative(at))
                            .ml(-dp(6.))
                            .top(dp(SLIDER / 2. - 6.))
                            .size(dp(12.))
                            .rounded_full()
                            .bg(accent),
                    )
                    .child(Self::sliding_area(
                        key,
                        cx,
                        Rc::new(move |this, to, done, cx| this.calibrate(ix, to, done, cx)),
                    ));
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(sp(14.))
                            .text_color(secondary)
                            .child(say(name))
                            .child(format!("{}%", now[ix])),
                    )
                    .child(track)
            })
            .collect();
        let greys = div()
            .h(dp(20.))
            .mt(dp(12.))
            .bg(linear_gradient(
                90.,
                linear_color_stop(solid(0x000000), 0.),
                linear_color_stop(solid(0xffffff), 1.),
            ));
        let reset = div()
            .id("calibrate.reset")
            .flex_none()
            .h(dp(40.))
            .px(dp(8.))
            .flex()
            .items_center()
            .rounded_full()
            .text_size(sp(14.))
            .font_weight(weight(FontWeight::MEDIUM))
            .text_color(solid(self.look.accent_text))
            .child(say("Reset"));
        let reset = self.pressable(reset, cx, |this, _, cx| {
            if let Some((Dialog::Calibrate { now, .. }, _)) = &mut this.dialog {
                *now = [100; 3];
                this.keep_calibration([100; 3], cx);
            }
        });
        self.form(island)
            .child(self.dialog_title("Color calibration"))
            .child(div().h(dp(8.)))
            .children(sliders)
            .child(greys)
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .child(reset)
                    .child(self.answers("OK", true, cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_calibration_is_read_as_the_shell_reads_it() {
        assert_eq!(read(None), [100; 3]);
        assert_eq!(read(Some(&json!([100, 50, 3]))), [100, 50, 10]);
        assert_eq!(read(Some(&json!("red"))), [100; 3]);
    }

    #[test]
    fn a_slider_reaches_both_ends() {
        assert_eq!(percent(0.0), 10);
        assert_eq!(percent(1.0), 100);
        for each in 10..=100 {
            assert_eq!(percent(level(each)), each);
        }
    }
}
