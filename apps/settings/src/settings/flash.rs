//! Android's Flash notifications and Notification cooldown pages: their
//! drawings, and the screen flash's colours with their preview. Larks's shell
//! flashes the screen, larksd the camera's light.

use std::time::Duration;

use gpui::{Context, Div, FontWeight, Stateful, Window, div, prelude::*, px, rgba};
use larks_look_gpui::{Icon, dp, icon, say, solid, sp, weight};
use serde_json::{Value, json};

use super::{Dialog, Settings};
use crate::larks;

const KEY: &str = "notifications.screenFlashColor";

/// How long Android shows the colour being picked.
const PREVIEW: Duration = Duration::from_secs(5);

/// Android's colours (ScreenFlashNotificationColor), in its order: Larks's
/// word, the name, the disc, and what lies over the screen (RGBA).
const COLORS: [(&str, &str, u32, u32); 12] = [
    ("blue", "Blue", 0x0000fe, 0x0000fe4d),
    ("azure", "Azure", 0x0080ff, 0x0080ff66),
    ("cyan", "Cyan", 0x00ffff, 0x00ffff4d),
    ("springGreen", "Spring green", 0x00ff7f, 0x00ff7f66),
    ("green", "Green", 0x00ff01, 0x00ff0166),
    ("chartreuse", "Chartreuse green", 0x80ff00, 0x80ff0066),
    ("yellow", "Yellow", 0xffff00, 0xffff0066),
    ("orange", "Orange", 0xff7f00, 0xff7f0066),
    ("red", "Red", 0xfe0000, 0xfe000066),
    ("rose", "Rose", 0xff017e, 0xff017e4d),
    ("magenta", "Magenta", 0xff00fe, 0xff00fe4d),
    ("violet", "Violet", 0x7f00ff, 0x7f00ff66),
];
const YELLOW: usize = 6;

fn place(kept: Option<&Value>) -> usize {
    kept.and_then(Value::as_str)
        .and_then(|word| COLORS.iter().position(|color| color.0 == word))
        .unwrap_or(YELLOW)
}

impl Settings {
    /// The kept colour's place and name.
    pub(super) fn flash_color(&self) -> (usize, &'static str) {
        let at = place(self.kept(KEY));
        (at, COLORS[at].1)
    }

    pub(super) fn ask_flash_color(&mut self, cx: &mut Context<Self>) {
        let (picked, _) = self.flash_color();
        self.show(Dialog::Flash { picked }, cx);
    }

    pub(super) fn keep_flash_color(
        &mut self,
        picked: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss(window, cx);
        let word = COLORS[picked].0;
        self.change(
            "Screen flash color",
            move |document| larks::put(document, KEY, json!(word)),
            cx,
        );
    }

    /// Lays the colour over the page, as the flash does.
    fn preview_flash(&mut self, picked: usize, cx: &mut Context<Self>) {
        let ends = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PREVIEW).await;
            let _ = this.update(cx, |view, cx| {
                view.flashing = None;
                cx.notify();
            });
        });
        self.flashing = Some((COLORS[picked].3, ends));
        cx.notify();
    }

    pub(super) fn flash_shown(&self) -> Option<Stateful<Div>> {
        let (color, _) = self.flashing.as_ref()?;
        Some(div().id("flash").absolute().inset_0().bg(rgba(*color)))
    }

    pub(super) fn flash_dialog(
        &self,
        island: Stateful<Div>,
        picked: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let rows: Vec<_> = COLORS
            .chunks(4)
            .enumerate()
            .map(|(row, colors)| {
                let discs: Vec<_> = colors
                    .iter()
                    .enumerate()
                    .map(|(column, &(word, _, disc, _))| {
                        let at = row * 4 + column;
                        div()
                            .id(word)
                            .size(dp(48.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border(dp(2.))
                            .border_color(if at == picked {
                                solid(self.look.palette.foreground)
                            } else {
                                gpui::transparent_black()
                            })
                            .child(
                                div()
                                    .size(dp(40.))
                                    .rounded_full()
                                    .border(px(1.))
                                    .border_color(solid(self.look.palette.secondary))
                                    .bg(solid(disc)),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some((Dialog::Flash { picked }, _)) = &mut this.dialog {
                                    *picked = at;
                                }
                                if this.flashing.is_some() {
                                    this.preview_flash(at, cx);
                                }
                                cx.notify();
                            }))
                    })
                    .collect();
                div().flex().justify_between().children(discs)
            })
            .collect();
        let preview = self.dialog_button(
            "flash.preview",
            "Preview",
            false,
            true,
            cx,
            move |this, _, cx| this.preview_flash(picked, cx),
        );
        self.form(island)
            .child(self.dialog_title("Screen flash color"))
            .child(
                div()
                    .pt(dp(16.))
                    .flex()
                    .flex_col()
                    .gap(dp(14.))
                    .children(rows),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .child(preview.border_color(gpui::transparent_black()))
                    .child(self.answers("Save", true, cx)),
            )
    }

    /// The alarm, the camera's light and the bell.
    pub(super) fn flash_drawing(&self) -> Div {
        let look = &self.look;
        let side = |glyph: Icon| {
            div()
                .flex_none()
                .size(dp(100.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(dp(34.))
                .bg(solid(look.container))
                .child(icon(glyph, dp(52.), solid(look.on_container)))
        };
        let light = div()
            .flex_none()
            .size(dp(140.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(solid(look.accent).opacity(0.4))
            .child(
                div()
                    .size(dp(108.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(solid(look.accent))
                    .child(icon(Icon::Flashlight, dp(60.), solid(look.on_accent))),
            );
        div()
            .py(dp(48.))
            .flex()
            .items_center()
            .justify_center()
            .gap(dp(8.))
            .child(side(Icon::Clock).mb(dp(90.)))
            .child(light)
            .child(side(Icon::Bell).mt(dp(110.)))
    }

    /// A dark screen's corner with the time and what came.
    pub(super) fn cooldown_drawing(&self) -> Div {
        let mark = |round: f32| {
            div()
                .flex_none()
                .size(dp(38.))
                .rounded(dp(round))
                .bg(gpui::white())
        };
        div()
            .mb(dp(26.))
            .h(dp(276.))
            .rounded(dp(28.))
            .bg(gpui::black())
            .px(dp(26.))
            .pt(dp(26.))
            .flex()
            .items_start()
            .child(
                div()
                    .h(dp(48.))
                    .flex()
                    .items_center()
                    .gap(dp(10.))
                    .text_color(gpui::white())
                    .child(
                        div()
                            .pr(dp(6.))
                            .text_size(sp(44.))
                            .font_weight(weight(FontWeight::NORMAL))
                            .child(say("9:30")),
                    )
                    .child(mark(12.))
                    .child(mark(14.))
                    .child(mark(16.))
                    .child(mark(19.))
                    .child(div().size(dp(16.)).rounded_full().bg(gpui::white())),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flash_color_is_found_by_its_word() {
        assert_eq!(place(None), YELLOW);
        assert_eq!(place(Some(&json!("violet"))), 11);
        assert_eq!(place(Some(&json!("mauve"))), YELLOW);
        for (_, _, disc, over) in COLORS {
            assert_eq!(over >> 8, disc);
        }
    }
}
