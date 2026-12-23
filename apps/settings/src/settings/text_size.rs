//! Display size and text, and the picture on Extra dim: how large and heavy
//! text is, how large everything is, and a preview of both.

use gpui::{Context, Div, FontWeight, div, prelude::*};
use larks_look_gpui::{Icon, dp, icon, say, solid, sp, weight};
use std::rc::Rc;

use super::{Dialog, Layer, Settings};
use crate::catalog::DISPLAY_SCALES;
use crate::larks;

/// The preview's pages, as config_text_reading_preview_samples has them.
const PREVIEWS: [&str; 3] = ["Home screen", "Message", "Email"];
/// The home preview's apps, by the desktop entries Larks brings; another
/// installed one fills the last place.
const APPS: [&str; 5] = ["Calls", "Messages", "Camera", "Settings", "Sensors"];
/// The panel's scale at Android's default display size.
const DEFAULT_SIZE: usize = 2;

impl Settings {
    /// The display size the panel's scale is nearest to.
    pub(super) fn display_size(&self) -> Option<usize> {
        let scale = self.larks.output.as_ref()?.scale;
        let away = |size: &usize| (DISPLAY_SCALES[*size] - scale).abs();
        (0..DISPLAY_SCALES.len()).min_by(|a, b| away(a).total_cmp(&away(b)))
    }

    /// Draws everything at the size `option`: Larks, its apps and Android's.
    pub(super) fn set_display_size(&mut self, option: usize, cx: &mut Context<Self>) {
        let Some(output) = self.larks.output.clone() else {
            return;
        };
        let scale = DISPLAY_SCALES[option];
        if (output.scale - scale).abs() < 0.005 {
            self.grid.retain(|(key, _)| *key != "display.size.scale");
            return cx.notify();
        }
        let link = self.larks.link.clone();
        cx.spawn(async move |this, cx| {
            let set = match link.try_scale(&output.name, scale).await {
                // The slider under the finger is there to go back with.
                Ok(token) => link.keep(token).await,
                Err(refusal) => Err(refusal),
            };
            let panel = Self::read_panel(link).await;
            let _ = this.update(cx, |view, cx| {
                view.take_panel(panel, cx);
                view.grid.retain(|(key, _)| *key != "display.size.scale");
                if let Err(larks::Refusal(said)) = set {
                    view.note(
                        larks_look::words::fill(
                            "Could not change the size: {why}",
                            &[("why", &said)],
                        ),
                        cx,
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The button under the page, which asks first.
    pub(super) fn reset_sizes_button(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let ink = solid(self.look.on_container);
        let button = div()
            .id("display.size.reset")
            .h(dp(40.))
            .px(dp(16.))
            .flex()
            .items_center()
            .gap(dp(8.))
            .rounded_full()
            .bg(solid(self.look.container))
            .text_size(sp(14.))
            .font_weight(weight(FontWeight::MEDIUM))
            .text_color(ink)
            .child(icon(Icon::Reset, dp(20.), ink))
            .child(say("Reset settings"));
        div()
            .pt(dp(16.))
            .flex()
            .child(self.live(button, layer.live(), cx, |this, _, cx| {
                this.show(
                    Dialog::Confirm {
                        title: "Reset display size and text?".into(),
                        consequence: "Your display size and text preferences will reset to the \
                                      phone's original settings"
                            .into(),
                        action: "Reset",
                        confirm: Rc::new(|this, _, cx| this.reset_sizes(cx)),
                    },
                    cx,
                )
            }))
    }

    fn reset_sizes(&mut self, cx: &mut Context<Self>) {
        self.change(
            "Display size and text",
            |document| {
                larks::put(document, "display.fontSize", serde_json::json!(100));
                larks::put(document, "display.boldText", serde_json::json!(false));
            },
            cx,
        );
        self.set_display_size(DEFAULT_SIZE, cx);
        self.note(
            larks_look::words::tr("Display size and text settings have been reset"),
            cx,
        );
    }

    /// What the sizes come to: a home screen, a chat and a letter, to leaf
    /// through.
    pub(super) fn text_preview(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let look = &self.look;
        let accent = solid(look.accent_text);
        let page = self.text_preview;
        let body = match page {
            0 => self.home_sample(),
            1 => self.chat_sample(),
            _ => Self::mail_sample(),
        };
        let mut turn = |id: &'static str, to: Option<usize>, flip: bool| {
            let arrow = icon(Icon::Chevron, dp(24.), accent).when(flip, |arrow| {
                arrow.with_transformation(gpui::Transformation::rotate(gpui::percentage(0.5)))
            });
            let button = div()
                .id(id)
                .size(dp(48.))
                .flex()
                .items_center()
                .justify_center()
                .when(to.is_none(), |button| button.opacity(super::page::FAINT))
                .child(arrow);
            self.live(
                button,
                layer.live() && to.is_some(),
                cx,
                move |this, _, cx| {
                    this.text_preview = to.unwrap_or_default();
                    cx.notify();
                },
            )
        };
        let back = turn("preview.back", page.checked_sub(1), true);
        let next = turn(
            "preview.next",
            Some(page + 1).filter(|&next| next < PREVIEWS.len()),
            false,
        );
        let dots = (0..PREVIEWS.len()).map(|dot| {
            div().size(dp(6.)).rounded_full().bg(if dot == page {
                accent
            } else {
                solid(look.palette.secondary)
            })
        });
        div()
            .h(dp(328.))
            .mb(dp(24.))
            .rounded(dp(28.))
            .overflow_hidden()
            .bg(solid(if look.appearance == larks_look::Appearance::Light {
                0xffffff
            } else {
                0
            }))
            .pt(dp(12.))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .text_size(sp(12.))
                    .text_color(accent)
                    .child(say("Preview")),
            )
            .child(
                div()
                    .text_size(sp(16.))
                    .font_weight(weight(FontWeight::MEDIUM))
                    .text_color(accent)
                    .child(say(PREVIEWS[page])),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(body),
            )
            .child(
                div()
                    .flex_none()
                    .pb(dp(10.))
                    .flex()
                    .items_center()
                    .gap(dp(12.))
                    .child(back)
                    .child(div().flex().gap(dp(8.)).children(dots))
                    .child(next),
            )
    }

    fn home_sample(&self) -> Div {
        let ids = APPS.map(|name| format!("org.larks.{name}.desktop"));
        let others = self
            .installed
            .apps
            .iter()
            .filter(|app| !ids.contains(&app.id.to_string()));
        let mut apps = ids
            .iter()
            .filter_map(|id| self.installed.apps.iter().find(|app| app.id == *id))
            .chain(others);
        let mut row = || {
            div()
                .flex()
                .justify_center()
                .children(apps.by_ref().take(3).map(|app| {
                    div()
                        .w(dp(116.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(dp(6.))
                        .child(self.app_picture(app, 62.))
                        .child(div().text_size(sp(12.)).truncate().child(app.name.clone()))
                }))
        };
        let (first, second) = (row(), row());
        div()
            .pt(dp(14.))
            .flex()
            .flex_col()
            .gap(dp(12.))
            .child(first)
            .child(second)
    }

    fn chat_sample(&self) -> Div {
        let look = &self.look;
        let said = |text: &'static str, mine: bool| {
            let (fill, ink) = if mine {
                (look.accent, look.on_accent)
            } else {
                (look.container, look.on_container)
            };
            let face = div()
                .flex_none()
                .size(dp(40.))
                .rounded_full()
                .bg(solid(fill))
                .flex()
                .items_center()
                .justify_center()
                .text_color(solid(ink))
                .child(if mine { "B" } else { "A" });
            let bubble = div()
                .max_w(dp(230.))
                .px(dp(16.))
                .py(dp(10.))
                .rounded(dp(20.))
                .bg(solid(fill))
                .text_color(solid(ink))
                .text_size(sp(16.))
                .child(say(text));
            let row = div().flex().items_end().gap(dp(8.));
            if mine {
                row.justify_end().child(bubble).child(face)
            } else {
                row.child(face).child(bubble)
            }
        };
        div()
            .px(dp(20.))
            .pt(dp(20.))
            .flex()
            .flex_col()
            .gap(dp(16.))
            .child(said("Any weekend plans?", false))
            .child(said("Heading to the beach. Want to join?", true))
    }

    fn mail_sample() -> Div {
        div()
            .px(dp(24.))
            .pt(dp(14.))
            .flex()
            .flex_col()
            .gap(dp(6.))
            .child(div().text_size(sp(18.)).child(say("From: Bill")))
            .child(
                div()
                    .text_size(sp(14.))
                    .font_weight(weight(FontWeight::MEDIUM))
                    .child(say("Subject: Hot air balloon designs")),
            )
            .child(div().pt(dp(6.)).text_size(sp(14.)).child(say(
                "Good morning!\n\nI just wanted to check how the designs are coming. Will they \
                 be ready before we start building the new balloons?",
            )))
    }

    /// Extra dim's two speech bubbles.
    pub(super) fn dim_drawing(&self) -> Div {
        let look = &self.look;
        let part = |glyph: Icon, ink: u32| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .child(icon(glyph, dp(300.), solid(ink)))
        };
        let pale = larks_look::lerp_rgb(look.accent, look.palette.secondary, 0.6);
        div().flex().justify_center().pt(dp(42.)).pb(dp(52.)).child(
            div()
                .relative()
                .w(dp(300.))
                .h(dp(212.))
                .child(part(Icon::DimBubble, look.accent))
                .child(part(Icon::DimShapes, look.on_accent))
                .child(part(Icon::DimBubbleTwo, pale))
                .child(part(Icon::DimShapesTwo, look.on_accent)),
        )
    }
}
