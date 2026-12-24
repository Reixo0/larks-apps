//! What Android puts on some pages besides rows: a drawing of what the page
//! changes, tiles or radio marks to pick from, and notes under the rows.

use std::time::Duration;

use gpui::{Animation, AnimationExt, Context, Div, FontWeight, Stateful, div, prelude::*, px};
use larks_look_gpui::{Icon, control_fill, dp, icon, say, solid, sp, weight};

use super::page::FAINT;
use super::panel::screen_off;
use super::parts::{ROW_FOOT, ROW_GAP, ROW_HEIGHT, ROW_PAD, RUN_GAP};
use super::{Layer, Screen, Settings};
use crate::catalog::{self, Item};

/// The room between a drawing and what is around it.
const ROOM: f32 = 24.0;
/// How long the lists of the refresh rate drawing take to go down and up.
const SCROLL: Duration = Duration::from_millis(3200);
/// The steps the slower list takes on the way.
const FEW_FRAMES: f32 = 36.0;

/// How far down the lists are, `delta` of the way through: down, a rest, up,
/// a rest, each move easing in and out.
fn scrolled(delta: f32) -> f32 {
    let ease = |at: f32| at * at * (3.0 - 2.0 * at);
    match delta {
        at if at < 0.4 => ease(at / 0.4),
        at if at < 0.5 => 1.0,
        at if at < 0.9 => 1.0 - ease((at - 0.5) / 0.4),
        _ => 0.0,
    }
}

impl Settings {
    /// The `parts` of page `id`, with what Android has around its rows.
    pub(super) fn formed(
        &self,
        id: &str,
        mut parts: Vec<Div>,
        width: f32,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        match id {
            "hotspot.security" => parts = self.hotspot_security_form(layer, cx),
            "hotspot.speed" => parts = self.hotspot_speed_form(cx),
            "hotspot.devices" => self.hotspot_devices_form(&mut parts),
            "display.rate" => parts.insert(0, self.rates_drawing()),
            "display.livedisplay" => parts.insert(0, self.live_display_picture(width)),
            "display.dim" => {
                parts.insert(0, self.dim_drawing());
                parts.insert(
                    0,
                    self.intro("Make your screen dimmer so that it's more comfortable to read"),
                );
                parts.push(self.footer(
                    "Extra dim can be helpful when:\n\u{2022} Your phone's default minimum \
                     brightness is still too bright\n\u{2022} You're using your phone in dark \
                     situations, like at night or in a dark room before bed",
                ));
            }
            "display.saver" => {
                let at = parts.len() - 1;
                parts.insert(at, self.saver_picker(width, layer, cx));
            }
            "display.size" => {
                parts.insert(0, self.text_preview(layer, cx));
                parts.push(self.reset_sizes_button(layer, cx));
            }
            "display.timeout" => {
                if let Some(rows) = self.timeout_rows(layer, cx) {
                    parts = vec![rows];
                }
                parts.push(self.footer("Longer screen timeout will use more battery."));
            }
            "display.contrast" => {
                parts[0] = self.contrast_form(layer, cx);
                parts.push(
                    self.footer("Some apps may not support all color and text contrast settings"),
                );
            }
            "display.blurs" => parts.insert(0, self.blurs_drawing()),
            "notifications.cooldown" => {
                parts.insert(0, self.cooldown_drawing());
                parts.insert(
                    0,
                    self.intro(
                        "When you receive many notifications within a short time, your device \
                         will lower its volume and minimize alerts for up to 1 minute. Calls, \
                         alarms and priority conversations are not affected.\n\nNotifications \
                         received during the cooldown can be found by pulling down from the top \
                         of the screen.",
                    ),
                );
            }
            "notifications.flash" => {
                parts.insert(0, self.flash_drawing());
                parts.insert(
                    0,
                    self.intro(
                        "Flash the camera light or the screen when you receive notifications or \
                         when alarms sound",
                    ),
                );
                parts.push(self.footer(
                    "Use flash notifications with caution if you're light sensitive",
                ));
            }
            "display.adaptive" => {
                parts.insert(0, self.brightness_drawing());
                parts.push(self.footer(
                    "Your screen brightness will automatically adjust to your environment and \
                     activities. You can move the slider manually to help adaptive brightness \
                     learn your preferences.",
                ));
            }
            "display.aod" => {
                parts.insert(0, self.aod_drawing());
                parts.insert(
                    0,
                    self.intro("Shows the time, date and more when the screen is off"),
                );
            }
            "navigation" => parts.insert(0, self.navigation_drawing()),
            "homescreen.grid" => {
                parts.insert(0, self.grid_preview(width));
                parts.push(self.apply_button(layer, cx));
            }
            "homescreen.popup" => parts = self.menu_form(layer, cx),
            "dock" => {
                if let Some(preview) = self.dock_preview(width) {
                    parts.splice(1..1, [self.chip_row("Preview"), preview]);
                }
            }
            "glance" => {
                if let Some(preview) = self.glance_preview() {
                    parts.splice(1..1, [self.chip_row("Preview"), preview]);
                }
            }
            "notifications.lockscreen" => {
                parts.insert(1, self.lockscreen_form());
            }
            "language" => {
                parts[1] = self.languages_form(layer, cx);
                parts.insert(
                    0,
                    self.intro(
                        "Your device, apps and websites use the first supported language from \
                         your preferred language list.",
                    ),
                );
            }
            _ => {}
        }
        parts
    }

    /// One of a few rows to pick from: a radio mark, then what it does. One
    /// with a page of its own has a gear past a line, which opens it.
    pub(super) fn radio_row(
        &self,
        item: &'static Item,
        ends: (bool, bool),
        live: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let on = self.on(item);
        let mark = div()
            .flex_none()
            .w(dp(40.))
            .flex()
            .justify_center()
            .child(self.radio(on));
        let row = div()
            .id(item.key)
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .min_h(dp(ROW_HEIGHT))
            .pl(dp(ROW_PAD))
            .py(dp(ROW_FOOT))
            .child(mark)
            .child(self.text_column(item.title, self.detail(item)));
        let page = catalog::sub_page(item.key);
        // Android has these settings too; ours have no page yet.
        let geared = page.is_some()
            || (item.key != "display.dark.standard" && !item.key.starts_with("gestures."));
        if !geared {
            return self.card(row.pr(dp(ROW_PAD)), ends);
        }
        let gear = div()
            .id((item.key, 1usize))
            .flex_none()
            .h(dp(ROW_HEIGHT))
            .flex()
            .items_center()
            .gap(dp(18.))
            .pl(dp(4.))
            .pr(dp(ROW_PAD + 4.))
            .child(
                div()
                    .w(dp(1.))
                    .h(dp(40.))
                    .bg(solid(self.look.palette.separator)),
            )
            .child(icon(Icon::Settings, dp(24.), solid(self.look.accent)));
        let gear = self.live(gear, live && page.is_some(), cx, move |this, window, cx| {
            if let Some(page) = page {
                this.open(Screen::Page(page), window, cx)
            }
        });
        self.card(row.child(self.chevron()).child(gear), ends)
    }

    /// The timeouts, one to a card, and the page's own row under them.
    fn timeout_rows(&self, layer: Layer, cx: &mut Context<Self>) -> Option<Div> {
        let (options, kept) = self.timeouts()?;
        let rows = options.into_iter().enumerate().map(|(ix, seconds)| {
            let picked = seconds == kept;
            let row = div()
                .id(("timeout", ix))
                .flex()
                .items_center()
                .gap(dp(ROW_GAP))
                .min_h(dp(ROW_HEIGHT))
                .px(dp(ROW_PAD))
                .child(
                    div()
                        .flex_none()
                        .w(dp(40.))
                        .flex()
                        .justify_center()
                        .child(self.radio(picked)),
                )
                .child(self.text_column(screen_off(seconds), None));
            let row = self.live(row, layer.live() && !picked, cx, move |this, _, cx| {
                this.set_screen_off(seconds, cx)
            });
            self.card(row, (ix == 0, false))
        });
        let rows: Vec<_> = rows.collect();
        let attention = catalog::find("display.timeout.attention")?;
        Some(
            self.cards()
                .children(rows)
                .child(self.setting(attention, false, true, layer, cx)),
        )
    }

    /// Lawnchair's Apply under the home grid, faint with nothing to apply.
    fn apply_button(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let changed = !self.grid.is_empty();
        let button = div()
            .id("apply grid")
            .h(dp(48.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(solid(self.look.accent))
            .text_color(solid(self.look.on_accent))
            .font_weight(weight(FontWeight::MEDIUM))
            .when(!changed, |button| button.opacity(FAINT))
            .child(say("Apply"));
        div().pt(dp(RUN_GAP)).child(self.live(
            button,
            layer.live() && changed,
            cx,
            |this, _, cx| this.apply_grid(cx),
        ))
    }

    /// A tile to pick, `size` dp across, its name under it; the picked one
    /// has an edge and a check.
    fn pick_tile(&self, drawing: impl IntoElement, name: &'static str, size: f32, on: bool) -> Div {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(dp(8.))
            .child(
                div()
                    .relative()
                    .size(dp(size))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(dp(22.))
                    .bg(solid(self.look.palette.raised))
                    .border(dp(2.))
                    .border_color(solid(if on {
                        self.look.accent
                    } else {
                        self.look.palette.raised
                    }))
                    .child(drawing)
                    .children(on.then(|| {
                        div()
                            .absolute()
                            .right(dp(8.))
                            .bottom(dp(8.))
                            .size(dp(20.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(solid(self.look.accent))
                            .child(icon(Icon::Check, dp(14.), solid(self.look.on_accent)))
                    })),
            )
            .child(
                div()
                    .text_size(sp(14.))
                    .font_weight(weight(FontWeight::MEDIUM))
                    .child(say(name)),
            )
    }

    /// The contrast page's head: what it does, a preview in the colours as
    /// they are now, and an eye for each level.
    fn contrast_form(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let Some(item) = catalog::find("display.contrast.level") else {
            return div();
        };
        let picked = self.picked(item);
        let look = &self.look;
        let eyes = [look.container, look.palette.secondary, look.accent];
        let tiles = catalog::CONTRASTS
            .iter()
            .zip(eyes)
            .enumerate()
            .map(|(ix, (name, ink))| {
                let tile = self
                    .pick_tile(
                        icon(Icon::Eye, dp(56.), solid(ink)),
                        name,
                        94.,
                        picked == Some(ix),
                    )
                    .id(("contrast", ix));
                self.live(
                    tile,
                    layer.live() && picked != Some(ix),
                    cx,
                    move |this, window, cx| this.pick_option(item, ix, window, cx),
                )
            });
        let tiles: Vec<_> = tiles.collect();
        div()
            .child(self.intro(
                "Higher contrast makes text, buttons and icons stand out more. Choose the \
                 contrast that looks best to you.",
            ))
            .child(self.contrast_preview())
            .child(
                div()
                    .py(dp(ROOM - 4.))
                    .flex()
                    .justify_center()
                    .gap(dp(20.))
                    .children(tiles),
            )
    }

    /// A message as an app shows it, for the contrast page.
    fn contrast_preview(&self) -> Div {
        let look = &self.look;
        let palette = &look.palette;
        let quiet = solid(palette.secondary);
        let circle = |glyph: Icon, fill: gpui::Hsla, ink: gpui::Hsla| {
            div()
                .flex_none()
                .size(dp(38.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(fill)
                .child(icon(glyph, dp(22.), ink))
        };
        let message = div()
            .p(dp(16.))
            .flex()
            .flex_col()
            .gap(dp(10.))
            .rounded(dp(18.))
            .bg(solid(palette.raised))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(12.))
                    .child(circle(
                        Icon::Person,
                        control_fill(look),
                        solid(palette.foreground),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .text_size(sp(14.))
                            .child(say("Helen, Adam"))
                            .child(
                                div()
                                    .text_size(sp(12.))
                                    .text_color(quiet)
                                    .child(say("2 days ago")),
                            ),
                    )
                    .child(circle(
                        Icon::Starred,
                        solid(look.accent),
                        solid(look.on_accent),
                    )),
            )
            .child(div().text_size(sp(17.)).child(say("Business trip report")))
            .child(div().text_size(sp(13.)).text_color(quiet).child(say(
                "For further assistance, please reach out to myself or Helen.",
            )))
            .child(
                div().flex().child(
                    div()
                        .px(dp(12.))
                        .py(dp(6.))
                        .rounded(dp(8.))
                        .bg(solid(look.container))
                        .text_size(sp(13.))
                        .text_color(solid(look.on_container))
                        .child(say("Client expenses")),
                ),
            );
        div()
            .mx(dp(16.))
            .p(dp(16.))
            .flex()
            .flex_col()
            .gap(dp(12.))
            .rounded(dp(26.))
            .border(dp(1.))
            .border_color(solid(palette.separator))
            .child(
                div()
                    .flex()
                    .justify_center()
                    .text_size(sp(15.))
                    .child(say("Preview")),
            )
            .child(message)
    }

    /// A phone's outline, `width` by `height` dp, around `inside`.
    fn phone(&self, width: f32, height: f32, inside: impl IntoElement) -> Div {
        div()
            .flex_none()
            .w(dp(width))
            .h(dp(height))
            .overflow_hidden()
            .rounded(dp(18.))
            .border(dp(3.))
            .border_color(solid(self.look.palette.outline))
            .bg(solid(self.look.palette.canvas))
            .child(inside)
    }

    /// A drawing on a card of its own, in the middle.
    fn stage(&self, drawing: impl IntoElement) -> Div {
        div()
            .mb(dp(RUN_GAP))
            .py(dp(ROOM))
            .flex()
            .justify_center()
            .rounded(px(self.look.group_radius()))
            .bg(solid(self.look.palette.raised))
            .child(drawing)
    }

    /// A bar `width` by `height` dp in `ink`, its corners `round` dp.
    fn block(&self, width: f32, height: f32, round: f32, ink: u32) -> Div {
        div()
            .flex_none()
            .w(dp(width))
            .h(dp(height))
            .rounded(dp(round))
            .bg(solid(ink))
    }

    /// Two lists scrolling, the first in few steps, the second smoothly.
    fn rates_drawing(&self) -> Div {
        const HEIGHT: f32 = 233.0;
        // Three times the blocks below; two screens to go.
        const TRAVEL: f32 = 262.0;
        let ink = self.look.palette.canvas;
        let list = || {
            div()
                .absolute()
                .left_0()
                .right_0()
                .px(dp(8.))
                .flex()
                .flex_col()
                .gap(dp(5.))
                .children((0..3).map(|_| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(dp(5.))
                        .child(self.block(88., 44., 4., ink))
                        .child(self.block(88., 10., 3., ink))
                        .child(self.block(88., 10., 3., ink))
                        .child(self.block(44., 10., 3., ink))
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .child(self.block(42., 42., 4., ink))
                                .child(self.block(42., 42., 21., ink)),
                        )
                        .child(self.block(88., 10., 3., ink))
                }))
        };
        let screen = |name: &'static str, frames: Option<f32>| {
            div()
                .relative()
                .w(dp(104.))
                .h(dp(HEIGHT))
                .overflow_hidden()
                .rounded(dp(8.))
                .bg(control_fill(&self.look))
                .child(list().with_animation(
                    name,
                    Animation::new(SCROLL).repeat(),
                    move |list, delta| {
                        let delta = match frames {
                            Some(frames) => (delta * frames).floor() / frames,
                            None => delta,
                        };
                        list.top(dp(8. - TRAVEL * scrolled(delta)))
                    },
                ))
        };
        div()
            .py(dp(ROOM))
            .flex()
            .justify_center()
            .gap(dp(88.))
            .child(screen("few frames", Some(FEW_FRAMES)))
            .child(screen("all frames", None))
    }

    /// Quick settings over the wallpaper's colour.
    fn blurs_drawing(&self) -> Div {
        let look = &self.look;
        let tile = || {
            div()
                .w(dp(70.))
                .h(dp(26.))
                .px(dp(8.))
                .flex()
                .items_center()
                .gap(dp(6.))
                .rounded_full()
                .bg(solid(look.palette.raised))
                .child(self.block(10., 10., 5., look.on_container))
                .child(self.block(30., 4., 2., look.palette.secondary))
        };
        let inside = div()
            .size_full()
            .rounded(dp(15.))
            .p(dp(10.))
            .pt(dp(28.))
            .flex()
            .flex_col()
            .items_center()
            .gap(dp(10.))
            .bg(solid(look.container))
            .children((0..4).map(|_| div().flex().gap(dp(8.)).child(tile()).child(tile())))
            .child(
                div()
                    .w(dp(148.))
                    .rounded_full()
                    .bg(solid(look.palette.raised))
                    .child(self.block(88., 26., 13., look.accent)),
            );
        self.stage(self.phone(178., 256., inside))
    }

    /// A phone's brightness slider between night and lamp light.
    fn brightness_drawing(&self) -> Div {
        let look = &self.look;
        let quiet = solid(look.palette.secondary);
        let slider = div()
            .size_full()
            .rounded(dp(15.))
            .flex()
            .flex_col()
            .items_center()
            .pt(dp(64.))
            .child(
                div()
                    .w(dp(92.))
                    .rounded_full()
                    .bg(solid(look.palette.track))
                    .child(self.block(48., 12., 6., look.accent)),
            );
        self.stage(
            div()
                .flex()
                .items_center()
                .gap(dp(36.))
                .child(icon(Icon::ModeBedtime, dp(48.), quiet))
                .child(self.phone(116., 200., slider))
                .child(icon(Icon::Light, dp(48.), quiet)),
        )
    }

    fn aod_drawing(&self) -> Div {
        let time = div()
            .size_full()
            .rounded(dp(15.))
            .bg(solid(0))
            .flex()
            .justify_center()
            .pt(dp(40.))
            .text_size(sp(22.))
            .text_color(solid(0xffffff))
            .child(say("09:30"));
        div()
            .pb(dp(ROOM))
            .flex()
            .justify_center()
            .child(self.phone(104., 190., time))
    }

    /// A chat with the navigation pill under it.
    fn navigation_drawing(&self) -> Div {
        let look = &self.look;
        let said = |width: f32, height: f32, mine: bool| {
            div()
                .w_full()
                .flex()
                .when(mine, |row| row.justify_end())
                .child(self.block(
                    width,
                    height,
                    5.,
                    if mine {
                        look.accent
                    } else {
                        look.palette.track
                    },
                ))
        };
        let chat = div()
            .size_full()
            .rounded(dp(15.))
            .p(dp(10.))
            .flex()
            .flex_col()
            .gap(dp(8.))
            .child(self.block(108., 20., 5., look.palette.raised))
            .child(said(80., 34., true))
            .child(said(64., 11., false))
            .child(said(36., 11., true))
            .child(said(80., 24., true))
            .child(said(54., 11., false))
            .child(said(80., 24., true))
            .child(div().flex_1())
            .child(self.block(108., 14., 7., look.palette.raised))
            .child(div().flex().justify_center().child(self.block(
                24.,
                3.,
                2.,
                look.palette.foreground,
            )));
        div()
            .pt(dp(8.))
            .pb(dp(ROOM + 8.))
            .flex()
            .justify_center()
            .child(self.phone(134., 254., chat))
    }

    /// The lock screen as it is, and Android's two layouts for it. Larks has
    /// the full list only.
    fn lockscreen_form(&self) -> Div {
        let look = &self.look;
        let shown = catalog::find("notifications.lockscreen.use").is_some_and(|item| self.on(item));
        let card = || self.block(108., 24., 8., look.on_container);
        let inside = div()
            .size_full()
            .rounded(dp(15.))
            .p(dp(12.))
            .pt(dp(24.))
            .flex()
            .flex_col()
            .gap(dp(6.))
            .bg(solid(look.container))
            .text_color(solid(look.on_container))
            .child(
                div()
                    .pb(dp(6.))
                    .text_size(sp(24.))
                    .font_weight(weight(FontWeight::BOLD))
                    .child(say("09:30")),
            )
            .when(shown, |screen| {
                screen.child(card()).child(card()).child(card())
            });
        let lines = |count: usize| {
            div()
                .flex()
                .flex_col()
                .gap(dp(3.))
                .children((0..count).map(move |_| self.block(22., 2.5, 1., self.look.accent)))
        };
        div()
            .pt(dp(RUN_GAP))
            .child(self.stage(self.phone(138., 210., inside)))
            .child(
                div()
                    .pt(dp(8.))
                    .flex()
                    .justify_center()
                    .gap(dp(16.))
                    .child(
                        self.pick_tile(lines(2), "Compact", 72., false)
                            .opacity(FAINT),
                    )
                    .child(self.pick_tile(lines(5), "Full list", 72., true)),
            )
    }

    /// The language Larks speaks, numbered as Android's list, and the way to
    /// another.
    fn languages_form(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let Some(item) = catalog::find("language.system") else {
            return div();
        };
        let number = div()
            .flex_none()
            .w(dp(40.))
            .flex()
            .justify_center()
            .text_size(sp(20.))
            .child("1");
        let row = div()
            .id(item.key)
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .min_h(dp(ROW_HEIGHT))
            .px(dp(ROW_PAD))
            .py(dp(ROW_FOOT))
            .child(number)
            .child(self.text_column(self.shown(item), Some("System language".into())));
        let row = self.live(row, layer.live(), cx, move |this, _, cx| {
            this.choose(item, cx)
        });
        let ink = solid(self.look.on_container);
        let add = div()
            .id("add a language")
            .h(dp(48.))
            .px(dp(20.))
            .flex()
            .items_center()
            .gap(dp(10.))
            .rounded_full()
            .bg(solid(self.look.container))
            .text_color(ink)
            .font_weight(weight(FontWeight::MEDIUM))
            .child(icon(Icon::Add, dp(20.), ink))
            .child(say("Add a language"));
        let add = self.live(add, layer.live(), cx, move |this, _, cx| {
            this.choose(item, cx)
        });
        div()
            .child(self.card(row, (true, true)))
            .child(div().pt(dp(14.)).flex().child(add))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_end_where_they_begin() {
        assert_eq!(scrolled(0.0), 0.0);
        assert_eq!(scrolled(0.45), 1.0);
        assert_eq!(scrolled(1.0), 0.0);
        for step in 0..=100 {
            assert!((0.0..=1.0).contains(&scrolled(step as f32 / 100.0)));
        }
    }
}
