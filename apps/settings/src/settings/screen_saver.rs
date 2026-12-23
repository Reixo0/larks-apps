//! The screen saver's cards: what a charging phone shows instead of a dark
//! screen, and a look at it.

use gpui::{
    AnyElement, Context, Div, FontWeight, SharedString, div, linear_color_stop, linear_gradient,
    prelude::*,
};
use larks_look::words::{fill, tr};
use larks_look_gpui::{Icon, dp, icon, say, solid, sp, weight};

use super::page::FAINT;
use super::{GUTTER, Layer, Settings};
use crate::{catalog, larks};

const KIND: &str = "display.screenSaverKind";

/// The cards: their name, and what the settings call the ones Larks has.
const SAVERS: [(&str, Option<&str>); 4] = [
    ("Clock", Some("clock")),
    ("Colors", Some("colors")),
    ("Photos", None),
    ("StandBy", None),
];

impl Settings {
    fn saver_on(&self) -> bool {
        catalog::find("display.saver.use").is_some_and(|item| self.on(item))
    }

    fn saver_kind(&self) -> &str {
        self.kept(KIND)
            .and_then(serde_json::Value::as_str)
            .filter(|kind| SAVERS.iter().any(|(_, key)| *key == Some(*kind)))
            .unwrap_or("clock")
    }

    pub(super) fn saver_summary(&self) -> SharedString {
        if !self.saver_on() {
            return tr("Off").into();
        }
        let kind = self.saver_kind();
        let name = SAVERS
            .iter()
            .find(|(_, key)| *key == Some(kind))
            .map_or("Clock", |(name, _)| *name);
        fill("On / {name}", &[("name", tr(name))]).into()
    }

    /// Two cards beside each other, as wide as the page, `width` lp.
    pub(super) fn saver_picker(&self, width: f32, layer: Layer, cx: &mut Context<Self>) -> Div {
        let on = self.saver_on();
        let gap = 16.0;
        let card = (width / f32::from(dp(1.)) - 2.0 * GUTTER - gap) / 2.0;
        // Rows of two, which a rounding of their widths cannot break.
        let rows: Vec<Div> = SAVERS
            .chunks(2)
            .map(|pair| {
                div().flex().gap(dp(gap)).children(
                    pair.iter()
                        .map(|&(name, key)| self.saver_card(name, key, on, card, layer, cx))
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        div()
            .child(
                div()
                    .px(dp(8.))
                    .pt(dp(16.))
                    .pb(dp(12.))
                    .text_size(sp(14.))
                    .font_weight(weight(FontWeight::MEDIUM))
                    .text_color(solid(self.look.accent_text))
                    .child(say("Choose a screen saver")),
            )
            .child(div().flex().flex_col().gap(dp(gap)).children(rows))
    }

    fn saver_card(
        &self,
        name: &'static str,
        key: Option<&'static str>,
        on: bool,
        width: f32,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Div {
        let look = &self.look;
        let chosen = on && key == Some(self.saver_kind());
        let usable = on && key.is_some();
        let (fill, ink) = if chosen {
            (look.container, look.on_container)
        } else {
            (look.palette.raised, look.palette.foreground)
        };
        let side = width - 16.0;
        let picture = div().size(dp(side)).child(self.saver_picture(name));
        let choose = div()
            .id(name)
            .w(dp(width))
            .p(dp(8.))
            .rounded(dp(28.))
            .bg(solid(fill))
            .text_color(solid(ink))
            .when(!usable, |card| card.opacity(FAINT))
            .child(picture)
            .child(
                div()
                    .px(dp(8.))
                    .pt(dp(16.))
                    .pb(dp(8.))
                    .text_size(sp(16.))
                    .child(say(name)),
            );
        let choose = self.live(choose, layer.live() && usable && !chosen, cx, {
            move |this, _, cx| {
                let Some(key) = key else { return };
                this.change(
                    "Screen saver",
                    move |document| larks::put(document, KIND, serde_json::json!(key)),
                    cx,
                );
            }
        });
        div().relative().child(choose).children(chosen.then(|| {
            let look_at = div()
                .id("display.saver.preview")
                .absolute()
                .top(dp(8.))
                .right(dp(8.))
                .size(dp(48.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(dp(32.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(solid(look.accent))
                        .child(icon(Icon::Eye, dp(20.), solid(look.on_accent))),
                );
            self.live(look_at, layer.live(), cx, |this, _, cx| {
                let link = this.larks.link.clone();
                cx.spawn(async move |this, cx| {
                    if link.preview_saver().await.is_err() {
                        let _ = this.update(cx, |this, cx| {
                            this.note(tr("Larks does not answer"), cx);
                        });
                    }
                })
                .detach();
            })
        }))
    }

    fn saver_picture(&self, name: &str) -> AnyElement {
        let look = &self.look;
        let dark = || {
            div()
                .size_full()
                .rounded(dp(20.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .bg(gpui::rgb(0x0010_1316))
                .text_color(gpui::rgb(0x00e0_e2e6))
        };
        match name {
            "Colors" => div()
                .size_full()
                .rounded(dp(20.))
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(gpui::rgb(0x0048_9a3c), 0.),
                    linear_color_stop(gpui::rgb(0x00a8_3240), 1.),
                ))
                .child(div().size_full().rounded(dp(20.)).bg(linear_gradient(
                    45.,
                    linear_color_stop(gpui::rgba(0x2f6f_c000), 0.35),
                    linear_color_stop(gpui::rgba(0x2f6f_c0ff), 1.),
                )))
                .into_any_element(),
            "Photos" => div()
                .size_full()
                .rounded(dp(20.))
                .flex()
                .items_center()
                .justify_center()
                .bg(solid(look.container))
                .child(icon(Icon::Photos, dp(48.), solid(look.on_container)))
                .into_any_element(),
            "StandBy" => dark()
                .child(div().text_size(dp(14.)).child("THU 20"))
                .child(
                    div()
                        .text_size(dp(52.))
                        .font_weight(FontWeight::BOLD)
                        .child("9:41"),
                )
                .into_any_element(),
            _ => dark()
                .child(div().text_size(dp(50.)).child("5:20"))
                .child(div().text_size(dp(12.)).child("Mon, 4 July"))
                .into_any_element(),
        }
    }
}
