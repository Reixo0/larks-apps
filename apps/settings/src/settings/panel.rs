//! The Display page: the panel's brightness, the dark or light appearance,
//! when the idle screen turns off, and the refresh rate. What the user
//! does goes to larksd through `larks::Link`; the appearance and timeout
//! come back through Larks's settings, the panel by reading it again.

use larks_look::words::fill;
use std::rc::Rc;

use larks_look_gpui::Icon;
use gpui::{Context, Div, SharedString, Window, prelude::*};

use super::{Dialog, Layer, Settings};
use crate::catalog::Section;
use crate::larks::{self, Output};

/// The slider's key while the finger holds it.
const BRIGHTNESS: &str = "display.brightness";
/// Seconds the idle screen may stay on; None for always.
const SCREEN_OFF: [Option<u32>; 8] = [
    Some(15),
    Some(30),
    Some(60),
    Some(2 * 60),
    Some(5 * 60),
    Some(10 * 60),
    Some(30 * 60),
    None,
];

/// The rate an idle screen drops to, in Hz, unless a higher one is asked.
const LOWEST_RATE: u32 = 60;

impl Settings {
    /// The Display page's islands: the brightness slider leads the first
    /// section, the rest are as the catalog has them.
    pub(super) fn display_page(
        &self,
        sections: &'static [Section],
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let display = &self.larks;
        if !display.read {
            return Vec::new();
        }
        if display.prefs().is_none() {
            return vec![self.missing(
                Icon::Display,
                "Display settings are not available",
                "Larks, which runs the screen, does not answer",
            )];
        }
        let live = layer.live();
        let mut parts = vec![self.first_title("Brightness")];
        let mut cards = self.cards();
        if let Some(level) = display.brightness {
            cards = cards.child(self.level_row(
                BRIGHTNESS,
                None,
                "Brightness level",
                None,
                level,
                live,
                (true, false),
                cx,
                Rc::new(|this, level, _, cx| this.set_brightness(level, cx)),
            ));
        }

        // The slider's own section goes on under it.
        let (first, rest) = sections.split_at(1);
        let alone = display.brightness.is_none();
        let items: Vec<_> = first
            .iter()
            .flat_map(|section| section.items)
            .filter(|item| self.shows(item))
            .collect();
        let count = items.len();
        cards = cards.children(items.into_iter().enumerate().map(|(ix, item)| {
            self.setting(item, alone && ix == 0, ix + 1 == count, layer, cx)
        }));
        parts.push(cards);
        parts.extend(self.sections(rest, false, layer, cx));
        parts
    }

    /// The screen's timeout as its row says it.
    pub(super) fn timeout_shown(&self) -> SharedString {
        match self.larks.prefs() {
            Some(prefs) => screen_off(prefs.screen_off),
            None => "Not available".into(),
        }
    }

    /// The panel's refresh rate as its row says it.
    pub(super) fn rate_shown(&self) -> SharedString {
        match &self.larks.output {
            Some(output) => hertz(output.rate),
            None => "Not available".into(),
        }
    }

    /// Reads the panel and its brightness again: on the Display page, every
    /// second, so the shade's slider shows here too.
    pub(super) async fn read_panel(link: larks::Link) -> Option<(Output, Option<f32>)> {
        let output = link.output().await.ok().flatten()?;
        Some((output, larks::backlight()))
    }

    pub(super) fn take_panel(
        &mut self,
        panel: Option<(Output, Option<f32>)>,
        cx: &mut Context<Self>,
    ) {
        let display = &mut self.larks;
        let (output, level) = panel.unzip();
        display.output = output;
        // The finger's level stands until it lets go.
        if self.sliding != Some(BRIGHTNESS) {
            display.brightness = level.flatten();
        }
        cx.notify();
    }

    /// Moves the slider to `level` at once; the panel follows, one request at
    /// a time, ending on the last level asked.
    fn set_brightness(&mut self, level: f32, cx: &mut Context<Self>) {
        let level = level.clamp(0.0, 1.0);
        self.larks.brightness = Some(level);
        self.larks.wanted = Some((level * 100.0).round() as u8);
        cx.notify();
        if self.larks.sending {
            return;
        }
        let (Some(output), link) = (self.larks.output.clone(), self.larks.link.clone()) else {
            return;
        };
        self.larks.sending = true;
        cx.spawn(async move |this, cx| {
            let mut sent = None;
            loop {
                let wanted = this.update(cx, |view, _| view.larks.wanted).ok().flatten();
                if wanted.is_none() || wanted == sent {
                    let _ = this.update(cx, |view, _| view.larks.sending = false);
                    return;
                }
                let percent = wanted.unwrap_or_default();
                if let Err(larks::Refusal(said)) = link.set_brightness(&output, percent).await {
                    eprintln!("settings: setting the brightness: {said}");
                }
                sent = wanted;
            }
        })
        .detach();
    }

    /// The timeouts to pick from, with the one kept if it is none of them,
    /// and which is kept.
    pub(super) fn timeouts(&self) -> Option<(Vec<Option<u32>>, Option<u32>)> {
        let kept = self.larks.prefs()?.screen_off;
        let mut options = SCREEN_OFF.to_vec();
        if !options.contains(&kept) {
            options.push(kept);
            options.sort_by_key(|seconds| seconds.unwrap_or(u32::MAX));
        }
        Some((options, kept))
    }

    /// The rate in Hz the idle screen drops to at most.
    fn minimum_rate(&self) -> u32 {
        self.kept("display.minimumRefreshRate")
            .and_then(serde_json::Value::as_u64)
            .map_or(LOWEST_RATE, |rate| rate as u32)
    }

    /// The rates to pick a minimum from: the panel's, from the lowest an
    /// idle screen uses up to the peak. In millihertz, lowest first.
    fn minimum_rates(&self) -> Vec<u32> {
        let Some(output) = &self.larks.output else {
            return Vec::new();
        };
        let mut rates: Vec<u32> = output
            .rates
            .iter()
            .copied()
            .filter(|&rate| rate + 500 >= LOWEST_RATE * 1000 && rate <= output.rate)
            .collect();
        rates.sort_unstable();
        rates
    }

    /// The rate the kept minimum comes to on this panel.
    fn minimum_picked(rates: &[u32], minimum: u32) -> Option<usize> {
        rates
            .iter()
            .position(|&rate| rate + 500 >= minimum * 1000)
            .or(rates.len().checked_sub(1))
    }

    pub(super) fn minimum_rate_shown(&self) -> SharedString {
        let rates = self.minimum_rates();
        match Self::minimum_picked(&rates, self.minimum_rate()) {
            Some(ix) => hertz(rates[ix]),
            None => "Not available".into(),
        }
    }

    pub(super) fn choose_minimum_rate(&mut self, cx: &mut Context<Self>) {
        let rates = self.minimum_rates();
        let Some(picked) = Self::minimum_picked(&rates, self.minimum_rate()) else {
            return;
        };
        self.show(
            Dialog::Pick {
                title: "Minimum refresh rate".into(),
                options: rates.iter().map(|&rate| hertz(rate)).collect(),
                picked,
                pick: Rc::new(move |this, option, _, cx| {
                    let hertz = (rates[option] + 500) / 1000;
                    this.change(
                        "Minimum refresh rate",
                        move |document| {
                            larks::put(
                                document,
                                "display.minimumRefreshRate",
                                serde_json::json!(hertz),
                            )
                        },
                        cx,
                    );
                }),
            },
            cx,
        );
    }

    pub(super) fn set_screen_off(&mut self, seconds: Option<u32>, cx: &mut Context<Self>) {
        self.change(
            "Screen timeout",
            move |document| larks::set_screen_off(document, seconds),
            cx,
        );
    }

    pub(super) fn choose_rate(&mut self, cx: &mut Context<Self>) {
        let Some(output) = self.larks.output.clone() else {
            return;
        };
        let picked = output
            .rates
            .iter()
            .position(|&rate| rate == output.rate)
            .unwrap_or(0);
        let rates = output.rates.clone();
        self.show(
            Dialog::Pick {
                title: "Peak refresh rate".into(),
                options: rates.iter().map(|&rate| hertz(rate)).collect(),
                picked,
                pick: Rc::new(move |this, option, _, cx| this.try_rate(&output, rates[option], cx)),
            },
            cx,
        );
    }

    /// Moves the panel to `rate` and asks whether to keep it. Larks goes
    /// back by itself if nobody answers, so a rate the panel cannot show
    /// does not leave the screen dark.
    fn try_rate(&mut self, output: &Output, rate: u32, cx: &mut Context<Self>) {
        if rate == output.rate {
            return;
        }
        let (link, output, back) = (self.larks.link.clone(), output.clone(), output.rate);
        cx.spawn(async move |this, cx| {
            let tried = link.try_rate(&output.name, rate).await;
            let _ = this.update(cx, |view, cx| match tried {
                Ok(token) => view.ask_keep(token, hertz(rate), hertz(back), cx),
                Err(larks::Refusal(said)) => view.note(
                    fill(
                        "Could not change the refresh rate: {why}",
                        &[("why", &said)],
                    ),
                    cx,
                ),
            });
        })
        .detach();
    }

    pub(super) fn ask_keep(
        &mut self,
        token: u64,
        value: SharedString,
        back: SharedString,
        cx: &mut Context<Self>,
    ) {
        self.show(Dialog::Keep { token, value, back }, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(larks::KEEP).await;
            // Larks has gone back on its own; the question is moot.
            let _ = this.update(cx, |view, cx| {
                if matches!(view.dialog, Some((Dialog::Keep { token: asked, .. }, _)) if asked == token)
                {
                    view.dialog = None;
                    view.reread_panel(cx);
                    view.reread_monitor(cx);
                }
            });
        })
        .detach();
    }

    /// Answers the refresh-rate question: keep the new rate, or go back.
    pub(super) fn answer_keep(
        &mut self,
        token: u64,
        keep: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dialog = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
        let link = self.larks.link.clone();
        cx.spawn(async move |this, cx| {
            let answered = if keep {
                link.keep(token).await
            } else {
                link.undo(token).await
            };
            let _ = this.update(cx, |view, cx| {
                if let Err(larks::Refusal(said)) = answered {
                    view.note(
                        fill("Could not answer Larks: {why}", &[("why", &said)]),
                        cx,
                    );
                }
                view.reread_panel(cx);
                view.reread_monitor(cx);
            });
        })
        .detach();
    }

    fn reread_panel(&mut self, cx: &mut Context<Self>) {
        let link = self.larks.link.clone();
        cx.spawn(async move |this, cx| {
            let panel = Self::read_panel(link).await;
            let _ = this.update(cx, |view, cx| view.take_panel(panel, cx));
        })
        .detach();
    }
}

/// A refresh rate as people say it: "120 Hz".
pub(super) fn hertz(millihertz: u32) -> SharedString {
    format!("{} Hz", (millihertz + 500) / 1000).into()
}

pub(super) fn screen_off(seconds: Option<u32>) -> SharedString {
    match seconds {
        None => "Never".into(),
        Some(60) => "1 minute".into(),
        Some(seconds) if seconds % 60 == 0 => {
            fill("{count} minutes", &[("count", &(seconds / 60).to_string())]).into()
        }
        Some(seconds) => fill("{count} seconds", &[("count", &seconds.to_string())]).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minimum_rate_is_one_the_panel_has() {
        let rates = [60_000, 90_000, 120_000, 144_000];
        let picked = |minimum| Settings::minimum_picked(&rates, minimum);
        assert_eq!(picked(60), Some(0));
        assert_eq!(picked(100), Some(2));
        // More than the peak: the peak.
        assert_eq!(picked(165), Some(3));
        assert_eq!(Settings::minimum_picked(&[], 60), None);
        // Panels say 59.94 for 60.
        assert_eq!(Settings::minimum_picked(&[59_940, 144_000], 60), Some(0));
    }
}
