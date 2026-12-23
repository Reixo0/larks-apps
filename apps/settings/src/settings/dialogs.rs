//! Dialogs as Android's: a card in the middle of the dimmed screen, over the
//! keyboard while it is up. Picking one option, confirming what
//! cannot be undone, and the passwords and names Wi-Fi asks for.

use larks_look::words::fill;
use std::time::Instant;

use larks_look::decelerate;
use larks_look_gpui::input::TextInput;
use larks_look_gpui::{Icon, dp, icon, say, solid};
use gpui::{
    Context, Div, Entity, Focusable, FontWeight, SharedString, Stateful, Window, div, prelude::*,
    px,
};

use super::bound::PinRequest;
use super::page::FAINT;
use super::{Dialog, Settings};
use crate::bluetooth::Ask;
use crate::larks;
use crate::lock;
use crate::wifi::{self, Security};

/// A SIM PIN: 4 to 8 digits.
fn pin(typed: &str) -> bool {
    (4..=8).contains(&typed.len()) && typed.bytes().all(|b| b.is_ascii_digit())
}

/// The shortest password each kind of network takes.
fn shortest(security: Security) -> usize {
    match security {
        Security::Wep => 5,
        _ => 8,
    }
}

/// How long a dialog and the dark behind it take to come or go.
pub(super) const FADE: u64 = 150;
/// The dark behind a dialog.
const SCRIM: f32 = 0.6;
/// Android's sizes for a dialog, in dp: the room beside it, its corners and
/// what is inside.
const MARGIN: f32 = 26.0;
const CORNER: f32 = 28.0;
const PAD: f32 = 24.0;
const TOP: f32 = 18.0;
const TITLE_LINE: f32 = 32.0;
const OPTION: f32 = 48.0;
const OPTION_PAD: f32 = 25.0;
const OPTION_GAP: f32 = 26.0;
/// The longest title Android's larger size has room for.
const LONG_TITLE: usize = 26;

impl Settings {
    /// The dialog over everything else, and the one that just closed while it
    /// fades. A tap beside the dialog closes it.
    pub(super) fn dialog_layers(&self, now: Instant, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let fields = |dialog: &Dialog| {
            !matches!(
                dialog,
                Dialog::Pick { .. } | Dialog::Chips { .. } | Dialog::Confirm { .. }
            )
        };
        let mut layers = Vec::new();
        // A field shows once: not in what leaves and in what comes.
        let closing = self
            .closing
            .as_ref()
            .filter(|(dialog, _)| self.dialog.is_none() || !fields(dialog));
        let both = [(closing, false), (self.dialog.as_ref(), true)];
        let room = f32::max(self.keyboard.height(now), f32::from(dp(PAD)));
        // Between two dialogs the dark stays as it is.
        let dark = both
            .iter()
            .filter_map(|(each, live)| {
                let (dialog, tween) = (*each)?;
                let there = tween.segment(0, FADE).progress(now);
                (!matches!(dialog, Dialog::Brightness))
                    .then_some(if *live { there } else { 1.0 - there })
            })
            .fold(0.0, f32::max);
        if dark > 0.0 || self.dialog.as_ref().is_some_and(|(each, _)| !matches!(each, Dialog::Brightness)) {
            let scrim = div()
                .id("scrim")
                .absolute()
                .inset_0()
                .bg(gpui::black().opacity(SCRIM * dark));
            layers.push(if self.dialog.is_some() {
                scrim
                    .occlude()
                    .on_click(cx.listener(|this, _, window, cx| this.dismiss(window, cx)))
            } else {
                scrim
            });
        }
        for (each, live) in both {
            let Some((dialog, tween)) = each else { continue };
            if matches!(dialog, Dialog::Brightness) {
                continue;
            }
            let there = decelerate(tween.segment(0, FADE).progress(now));
            layers.push(
                div()
                    .id(if live { "dialog-place" } else { "closing-place" })
                    .absolute()
                    .inset_0()
                    .px(dp(MARGIN))
                    .pt(dp(8.))
                    .pb(px(room))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .opacity(if live { there } else { 1.0 - there })
                    .child(self.dialog_card(dialog, cx)),
            );
        }
        layers
    }

    fn dialog_card(&self, dialog: &Dialog, cx: &mut Context<Self>) -> Stateful<Div> {
        let island = div()
            .id("dialog")
            .occlude()
            .max_h_full()
            .rounded(dp(CORNER))
            .bg(solid(self.look.palette.control))
            .shadow_lg()
            .flex()
            .flex_col()
            .on_click(|_, _, cx| cx.stop_propagation())
            // A list in the dialog scrolls; the page behind it does not.
            .on_scroll(|_, _, cx| cx.stop_propagation());
        match dialog {
            // Its own place, at the top: `brightness_popup`.
            Dialog::Brightness => island,
            Dialog::Pick {
                title,
                options,
                picked,
                ..
            } => {
                let rows = options.iter().enumerate().map(|(ix, option)| {
                    let row = div()
                        .id(ix)
                        .flex_none()
                        .min_h(dp(OPTION))
                        .py(dp(4.))
                        .flex()
                        .items_center()
                        .gap(dp(OPTION_GAP))
                        .px(dp(OPTION_PAD))
                        .child(self.radio(ix == *picked))
                        .child(div().flex_1().min_w_0().child(say(option.clone())));
                    self.pressable(row, cx, move |this, window, cx| this.pick(ix, window, cx))
                });
                island
                    .child(self.list_title(title.clone()))
                    // Long lists (the date formats) scroll inside the dialog.
                    .child(
                        div()
                            .id("pick-rows")
                            .min_h_0()
                            .overflow_y_scroll()
                            .pb(dp(8.))
                            .children(rows),
                    )
            }
            Dialog::Chips {
                title,
                picked,
                logos,
                ..
            } => self.chips_dialog(island, title, *picked, *logos, cx),
            Dialog::PickMany {
                title,
                options,
                picked,
                ..
            } => {
                let rows = options.iter().enumerate().map(|(ix, option)| {
                    let row = div()
                        .id(ix)
                        .flex_none()
                        .min_h(dp(OPTION))
                        .flex()
                        .items_center()
                        .gap(dp(OPTION_GAP))
                        .px(dp(OPTION_PAD))
                        .child(self.check(picked.get(ix).copied().unwrap_or(false)))
                        .child(say(option.clone()));
                    self.pressable(row, cx, move |this, _, cx| this.tick(ix, cx))
                });
                island
                    .child(self.list_title(title.clone()))
                    .child(
                        div()
                            .id("tick-rows")
                            .min_h_0()
                            .overflow_y_scroll()
                            .pb(dp(8.))
                            .children(rows),
                    )
            }
            Dialog::Confirm {
                title,
                consequence,
                action,
                ..
            } => self
                .form(island)
                .child(self.dialog_title(title.clone()))
                .child(self.said(consequence.clone(), false))
                .child(self.answers(action, true, cx)),
            Dialog::Password { network, error } => {
                let typed = self.password.read(cx).text().chars().count();
                let said: SharedString = match error {
                    Some(error) => (*error).into(),
                    None => format!(
                        "{} · {}",
                        say(network.security.label()),
                        say("Enter the password")
                    )
                    .into(),
                };
                self.form(island)
                    .child(self.dialog_title(network.name.clone()))
                    .child(self.said(said, error.is_some()))
                    .child(self.dialog_field(&self.password, true, cx))
                    .child(self.answers(
                        "Join",
                        typed >= shortest(network.security),
                        cx,
                    ))
            }
            Dialog::Pin { error } => {
                let tries = super::cellular::tries(self.mobile.state.pin_retries);
                let said: SharedString = match error {
                    Some(error) => format!("{} · {tries}", say(*error)).into(),
                    None => tries.into(),
                };
                let ready = pin(self.pin.read(cx).text());
                self.form(island)
                    .child(self.dialog_title("Unlock the SIM"))
                    .child(self.said(said, error.is_some()))
                    .child(self.dialog_field(&self.pin, true, cx))
                    .child(self.answers("Unlock", ready, cx))
            }
            Dialog::Pairing { name, request } => {
                let (said, code, ready, action) = self.pairing_dialog(name, request, cx);
                let typed = matches!(request.ask, Ask::PinCode | Ask::Passkey);
                let answers = match action {
                    Some(action) => self.answers(action, ready, cx),
                    None => self.dialog_buttons([self.cancel_button(cx)]),
                };
                self.form(island)
                    .child(self.dialog_title(fill("Pair with {name}", &[("name", name)])))
                    .child(self.said(said, false))
                    .children(code)
                    .when(typed, |form| {
                        form.child(self.dialog_field(&self.code_field, false, cx))
                    })
                    .child(answers)
            }
            Dialog::Keep { value, back, .. } => self
                .form(island)
                .child(self.dialog_title(fill("Keep {rate}?", &[("rate", value.as_ref())])))
                .child(self.said(
                    fill(
                        "Goes back to {rate} in {count} seconds",
                        &[
                            ("rate", back.as_ref()),
                            ("count", &larks::KEEP.as_secs().to_string()),
                        ],
                    ),
                    false,
                ))
                .child(self.answers("Keep", true, cx)),
            Dialog::LockPin { error, fingers } => {
                let ready = !self.password.read(cx).text().is_empty() && self.new_pin_typed(cx);
                let said = error.unwrap_or(if *fingers {
                    "Fingerprints need a PIN. Your account password, then 4 to 16 digits twice"
                } else {
                    "Your account password, then 4 to 16 digits twice"
                });
                self.form(island)
                    .child(self.dialog_title("Set a PIN"))
                    .child(self.said(said, error.is_some()))
                    .child(self.dialog_field(&self.password, true, cx))
                    .child(self.dialog_field(&self.new_pin, false, cx))
                    .child(self.dialog_field(&self.pin_again, false, cx))
                    .child(self.answers("Set", ready && !self.lock.busy, cx))
            }
            Dialog::ChangePin { error } => {
                let ready =
                    lock::may_be_pin(self.current_pin.read(cx).text()) && self.new_pin_typed(cx);
                let said = error.unwrap_or("The PIN set now, then 4 to 16 new digits twice");
                self.form(island)
                    .child(self.dialog_title("Change the PIN"))
                    .child(self.said(said, error.is_some()))
                    .child(self.dialog_field(&self.current_pin, true, cx))
                    .child(self.dialog_field(&self.new_pin, false, cx))
                    .child(self.dialog_field(&self.pin_again, false, cx))
                    .child(self.answers("Change", ready && !self.lock.busy, cx))
            }
            Dialog::CheckPin { error } => {
                let ready = lock::may_be_pin(self.current_pin.read(cx).text());
                let said = error.unwrap_or("Fingerprints change only after the PIN");
                self.form(island)
                    .child(self.dialog_title("Enter the PIN"))
                    .child(self.said(said, error.is_some()))
                    .child(self.dialog_field(&self.current_pin, true, cx))
                    .child(self.answers("Next", ready && !self.lock.busy, cx))
            }
            Dialog::ClearPin { error } => {
                let ready = !self.password.read(cx).text().is_empty();
                let fingers = self
                    .fingers
                    .enrolled
                    .as_ref()
                    .is_some_and(|fingers| !fingers.is_empty());
                let said = error.unwrap_or(if fingers {
                    "Your account password. Fingerprints stop unlocking until a PIN is set"
                } else {
                    "Your account password; the lock screen then asks for it"
                });
                self.form(island)
                    .child(self.dialog_title("Use the password"))
                    .child(self.said(said, error.is_some()))
                    .child(self.dialog_field(&self.password, true, cx))
                    .child(self.answers("Remove PIN", ready && !self.lock.busy, cx))
            }
            Dialog::Text { item } => {
                let (title, message, action, empty_ok) = Self::text_words(item);
                let typed = !self.text_field.read(cx).text().trim().is_empty();
                self.form(island)
                    .child(self.dialog_title(title))
                    .child(self.said(message, false))
                    .child(self.dialog_field(&self.text_field, false, cx))
                    .child(self.answers(action, typed || empty_ok, cx))
            }
            Dialog::HotspotSsid => {
                let len = self.text_field.read(cx).text().trim().len();
                self.form(island)
                    .child(self.dialog_title("Hotspot name"))
                    .child(self.said("Network name shown to nearby devices", false))
                    .child(self.dialog_field(&self.text_field, false, cx))
                    .child(self.answers("Save", (1..=32).contains(&len), cx))
            }
            Dialog::HotspotPassword => {
                let len = self.text_field.read(cx).text().trim().len();
                self.form(island)
                    .child(self.dialog_title("Hotspot password"))
                    .child(self.said("At least 8 characters", false))
                    .child(self.dialog_field(&self.text_field, false, cx))
                    .child(self.answers("Save", (8..=63).contains(&len), cx))
            }
            Dialog::Dns { options, picked } => {
                let named = picked + 1 == options.len();
                if named && self.dns.follow.is_some_and(|until| Instant::now() < until) {
                    self.dns_scroll.scroll_to_bottom();
                }
                let ready = !named || !self.text_field.read(cx).text().trim().is_empty();
                let rows = options.iter().enumerate().map(|(ix, option)| {
                    div()
                        .id(("dns-mode", ix))
                        .flex_none()
                        .min_h(dp(OPTION))
                        .py(dp(4.))
                        .flex()
                        .items_center()
                        .gap(dp(OPTION_GAP))
                        .px(dp(OPTION_PAD))
                        .child(self.radio(ix == *picked))
                        .child(div().flex_1().min_w_0().child(say(option.clone())))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.point_dns(ix, window, cx)
                        }))
                });
                let rows: Vec<_> = rows.collect();
                let field = named.then(|| {
                    div()
                        .flex_none()
                        .px(dp(PAD))
                        .pb(dp(4.))
                        .child(
                            div()
                                .text_size(dp(12.))
                                .text_color(solid(self.look.accent_text))
                                .child(say("Enter hostname of DNS provider")),
                        )
                        .child(self.dialog_field(&self.text_field, false, cx))
                });
                island
                    .child(self.list_title("Select Private DNS Mode"))
                    .child(
                        div()
                            .id("dns-modes")
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.dns_scroll)
                            .children(rows)
                            .children(field),
                    )
                    .child(
                        self.answers("Save", ready, cx)
                            .pt(dp(12.))
                            .px(dp(PAD))
                            .pb(dp(16.)),
                    )
            }
            Dialog::Rename => {
                let named = !self.name_field.read(cx).text().trim().is_empty();
                self.form(island)
                    .child(self.dialog_title("Phone name"))
                    .child(self.said("What nearby devices see", false))
                    .child(self.dialog_field(&self.name_field, false, cx))
                    .child(self.answers("Rename", named, cx))
            }
            Dialog::Color {
                item,
                old,
                hsv,
                alpha,
            } => self.color_dialog(island, item, *old, *hsv, *alpha, cx),
            Dialog::Clock { date, error } => {
                let typed = !self.clock_field.read(cx).text().trim().is_empty();
                let said = match (error, date) {
                    (Some(error), _) => *error,
                    (None, true) => "Year, month and day: 2026-10-22",
                    (None, false) => "Hours and minutes: 17:45",
                };
                self.form(island)
                    .child(self.dialog_title(if *date { "Date" } else { "Time" }))
                    .child(self.said(said, error.is_some()))
                    .child(self.dialog_field(&self.clock_field, false, cx))
                    .child(self.answers("Set", typed, cx))
            }
            Dialog::Daily { item, error } => {
                let typed = !self.clock_field.read(cx).text().trim().is_empty();
                self.form(island)
                    .child(self.dialog_title(item.title))
                    .child(self.said(error.unwrap_or("Hours and minutes: 17:45"), error.is_some()))
                    .child(self.dialog_field(&self.clock_field, false, cx))
                    .child(self.answers("Set", typed, cx))
            }
            Dialog::Finger { finger } => {
                let named = !self.finger_field.read(cx).text().trim().is_empty();
                let form = self
                    .form(island)
                    .child(self.dialog_title(if finger.is_some() {
                        "Fingerprint"
                    } else {
                        "Add a fingerprint"
                    }))
                    .child(self.said("A name to tell it from the others", false))
                    .child(self.dialog_field(&self.finger_field, false, cx));
                match finger.clone() {
                    None => form.child(self.answers("Next", named, cx)),
                    Some(finger) => form.child(self.dialog_buttons([
                        self.dialog_button("remove", "Remove", false, true, cx, move |this, window, cx| {
                            this.dismiss(window, cx);
                            this.ask_remove_finger(finger.clone(), cx);
                        }),
                        self.dialog_button("answer", "Rename", true, named, cx, |this, window, cx| {
                            this.submit_dialog(window, cx)
                        }),
                    ])),
                }
            }
            Dialog::Hidden { error } => {
                let named = !self.hidden_name.read(cx).text().trim().is_empty();
                let typed = self.password.read(cx).text().chars().count();
                let said = error.unwrap_or("Leave the password empty for an open network");
                self.form(island)
                    .child(self.dialog_title("Add a hidden network"))
                    .child(self.said(said, error.is_some()))
                    .child(self.dialog_field(&self.hidden_name, false, cx))
                    .child(self.dialog_field(&self.password, true, cx))
                    .child(self.answers(
                        "Join",
                        named && (typed == 0 || typed >= shortest(Security::Personal)),
                        cx,
                    ))
            }
        }
    }

    /// A dialog of text, fields and answers.
    fn form(&self, island: Stateful<Div>) -> Stateful<Div> {
        island.px(dp(PAD)).pt(dp(TOP)).pb(dp(16.))
    }

    /// A dialog's title; a long one is smaller, as Android fits it.
    pub(super) fn dialog_title(&self, title: impl Into<SharedString>) -> Div {
        let title = say(title);
        let long = title.chars().count() > LONG_TITLE;
        div()
            .flex_none()
            .min_h(dp(TITLE_LINE))
            .flex()
            .items_center()
            .text_size(dp(if long { 20. } else { 24. }))
            .child(div().min_w_0().child(title))
    }

    /// The title over a list, which goes from edge to edge.
    pub(super) fn list_title(&self, title: impl Into<SharedString>) -> Div {
        self.dialog_title(title)
            .px(dp(PAD))
            .mt(dp(TOP))
            .mb(dp(7.))
    }

    /// What a dialog says under its title; in the error colour when it says
    /// what went wrong.
    fn said(&self, said: impl Into<SharedString>, wrong: bool) -> Div {
        let ink = if wrong {
            self.look.palette.error
        } else {
            self.look.palette.secondary
        };
        div()
            .pt(dp(8.))
            .text_size(dp(14.))
            .text_color(solid(ink))
            .child(say(said))
    }

    /// A text field in a dialog, over a line that takes the accent while it
    /// has the focus. A secret one ends in a button that shows what is typed,
    /// or hides it again.
    fn dialog_field(&self, input: &Entity<TextInput>, secret: bool, cx: &mut Context<Self>) -> Div {
        let reveal = secret.then(|| {
            let label = if self.revealed { "Hide" } else { "Show" };
            let button = div()
                .id("reveal")
                .flex_none()
                .h(dp(40.))
                .px(dp(12.))
                .flex()
                .items_center()
                .rounded_full()
                .text_size(dp(14.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(solid(self.look.accent_text))
                .child(say(label));
            let input = input.clone();
            self.pressable(button, cx, move |this, _, cx| {
                this.revealed = !this.revealed;
                let revealed = this.revealed;
                input.update(cx, |input, cx| input.set_secret(!revealed, cx));
                cx.notify();
            })
        });
        let focused = self.focused.as_ref() == Some(&input.focus_handle(cx));
        let (line, ink) = if focused {
            (2., self.look.accent)
        } else {
            (1., self.look.palette.outline)
        };
        div()
            .relative()
            .h(dp(44.))
            .pt(dp(2.))
            .flex()
            .items_center()
            .child(div().flex_1().min_w_0().child(input.clone()))
            .children(reveal)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(dp(2.))
                    .h(dp(line))
                    .bg(solid(ink)),
            )
    }

    /// One of a dialog's answers: a pill filled with the accent for what the
    /// dialog is for, an outlined one for the others.
    fn dialog_button(
        &self,
        id: &'static str,
        label: impl Into<SharedString>,
        filled: bool,
        ready: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let look = &self.look;
        let button = div()
            .id(id)
            .flex_none()
            .h(dp(40.))
            .px(dp(16.))
            .flex()
            .items_center()
            .rounded_full()
            .border(dp(1.))
            .text_size(dp(14.))
            .font_weight(FontWeight::MEDIUM)
            .child(say(label));
        let button = if filled {
            button
                .bg(solid(look.accent))
                .border_color(solid(look.accent))
                .text_color(solid(look.on_accent))
        } else {
            button
                .border_color(solid(look.palette.separator))
                .text_color(solid(look.accent_text))
        };
        if !ready {
            return button.opacity(FAINT);
        }
        button
            .cursor_pointer()
            .active(|style| style.opacity(0.8))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                action(this, window, cx)
            }))
    }

    fn cancel_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        self.dialog_button("cancel", "Cancel", false, true, cx, |this, window, cx| {
            this.dismiss(window, cx)
        })
    }

    /// A dialog's answers, at its end.
    fn dialog_buttons(&self, buttons: impl IntoIterator<Item = Stateful<Div>>) -> Div {
        div()
            .flex_none()
            .flex()
            .justify_end()
            .gap(dp(8.))
            .pt(dp(32.))
            .children(buttons)
    }

    /// Cancel, and the button that does what the dialog is for.
    fn answers(&self, action: &'static str, ready: bool, cx: &mut Context<Self>) -> Div {
        self.dialog_buttons([
            self.cancel_button(cx),
            self.dialog_button("answer", action, true, ready, cx, |this, window, cx| {
                this.submit_dialog(window, cx)
            }),
        ])
    }

    /// A radio mark: a ring, filled at its centre when `on`.
    pub(super) fn radio(&self, on: bool) -> Div {
        let ink = if on {
            self.look.accent
        } else {
            self.look.palette.secondary
        };
        div()
            .flex_none()
            .size(dp(22.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border(dp(2.))
            .border_color(solid(ink))
            .when(on, |radio| {
                radio.child(div().size(dp(10.)).rounded_full().bg(solid(ink)))
            })
    }

    /// A tick mark: a rounded square, filled with a check when `on`.
    pub(super) fn check(&self, on: bool) -> Div {
        let ink = if on {
            self.look.accent
        } else {
            self.look.palette.secondary
        };
        div()
            .flex_none()
            .size(dp(22.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(dp(6.))
            .border(dp(2.))
            .border_color(solid(ink))
            .when(on, |check| {
                check
                    .bg(solid(ink))
                    .child(icon(Icon::Check, dp(16.), solid(self.look.on_accent)))
            })
    }

    /// Ticks or unticks option `option` of the many-pick dialog, which stays
    /// open; the last ticked option stays.
    fn tick(&mut self, option: usize, cx: &mut Context<Self>) {
        let Some((Dialog::PickMany { picked, pick, .. }, _)) = self.dialog.as_mut() else {
            return;
        };
        let Some(mark) = picked.get_mut(option) else {
            return;
        };
        if *mark && picked.iter().filter(|mark| **mark).count() == 1 {
            return;
        }
        let mark = &mut picked[option];
        *mark = !*mark;
        let (picked, pick) = (picked.clone(), pick.clone());
        pick(self, &picked, cx);
        cx.notify();
    }

    /// Picks option `option` of the pick dialog, which closes.
    pub(super) fn pick(&mut self, option: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((dialog, _)) = &self.dialog else {
            return;
        };
        if let Dialog::Pick { pick, .. } | Dialog::Chips { pick, .. } = dialog {
            let pick = pick.clone();
            self.close_dialog();
            window.focus(&self.focus_handle, cx);
            pick(self, option, window, cx);
            cx.notify();
        }
    }

    /// The dialog's own button, or Enter in its field: does what the dialog
    /// is for, once what it asks for is there.
    pub(super) fn submit_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((dialog, _)) = self.dialog.clone() else {
            return;
        };
        let password = self.password.read(cx).text().to_owned();
        match dialog {
            Dialog::Brightness
            | Dialog::Pick { .. }
            | Dialog::Chips { .. }
            | Dialog::PickMany { .. } => {}
            Dialog::Confirm { confirm, .. } => {
                self.dismiss(window, cx);
                confirm(self, window, cx);
            }
            Dialog::Password { network, .. } => {
                if password.chars().count() >= shortest(network.security) {
                    self.join(network, Some(password), window, cx);
                }
            }
            Dialog::Pin { .. } => {
                let typed = self.pin.read(cx).text().to_owned();
                if pin(&typed) {
                    self.unlock(typed, window, cx);
                }
            }
            Dialog::Pairing { .. } => {
                let typed = self.code_field.read(cx).text().trim().to_owned();
                self.answer_pairing(Some(typed), window, cx);
            }
            Dialog::Keep { token, .. } => self.answer_keep(token, true, window, cx),
            Dialog::LockPin { fingers, .. } => {
                if password.is_empty() {
                    return;
                }
                match self.new_pin(cx) {
                    Ok(Some(pin)) => self.send_pin(
                        PinRequest::Set {
                            password,
                            pin,
                            fingers,
                        },
                        window,
                        cx,
                    ),
                    Ok(None) => {}
                    Err(differ) => self.ask_lock_pin(Some(differ), fingers, window, cx),
                }
            }
            Dialog::ChangePin { .. } => {
                let current = self.current_pin.read(cx).text().to_owned();
                if !lock::may_be_pin(&current) {
                    return;
                }
                match self.new_pin(cx) {
                    Ok(Some(pin)) => self.send_pin(PinRequest::Change { current, pin }, window, cx),
                    Ok(None) => {}
                    Err(differ) => self.ask_change_pin(Some(differ), window, cx),
                }
            }
            Dialog::CheckPin { .. } => {
                let pin = self.current_pin.read(cx).text().to_owned();
                if lock::may_be_pin(&pin) {
                    self.open_session(pin, window, cx);
                }
            }
            Dialog::ClearPin { .. } => {
                if !password.is_empty() {
                    self.send_pin(PinRequest::Clear { password }, window, cx);
                }
            }
            Dialog::Rename => {
                let name = self.name_field.read(cx).text().trim().to_owned();
                if !name.is_empty() {
                    self.rename(name, window, cx);
                }
            }
            Dialog::Clock { date, .. } => self.set_clock(date, window, cx),
            Dialog::Daily { item, .. } => self.set_daily(item, window, cx),
            Dialog::Text { item } => self.submit_text(item, window, cx),
            Dialog::HotspotSsid => self.submit_hotspot_ssid(window, cx),
            Dialog::HotspotPassword => self.submit_hotspot_password(window, cx),
            Dialog::Dns { options, picked } => self.submit_dns(picked, options.len(), window, cx),
            Dialog::Color { .. } => self.submit_hex(cx),
            Dialog::Finger { finger } => {
                let name = self.finger_field.read(cx).text().trim().to_owned();
                if !name.is_empty() {
                    self.dismiss(window, cx);
                    self.name_finger(finger, name, cx);
                }
            }
            Dialog::Hidden { .. } => {
                let name = self.hidden_name.read(cx).text().trim().to_owned();
                let typed = password.chars().count();
                if !name.is_empty() && (typed == 0 || typed >= shortest(Security::Personal)) {
                    let password = (typed > 0).then_some(password);
                    self.join_hidden(name, password, window, cx);
                }
            }
        }
    }

    /// Asks for `network`'s password, saying `error` when asked again.
    pub(super) fn ask_password(
        &mut self,
        network: wifi::Network,
        error: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_secrets(cx);
        self.show(Dialog::Password { network, error }, cx);
        window.focus(&self.password.focus_handle(cx), cx);
    }

    /// Asks for the SIM's PIN, saying `error` when asked again.
    pub(super) fn ask_pin(
        &mut self,
        error: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_secrets(cx);
        self.show(Dialog::Pin { error }, cx);
        window.focus(&self.pin.focus_handle(cx), cx);
    }

    /// Asks for a hidden network's name and password; after a failure,
    /// keeps the name and says `error`.
    pub(super) fn ask_hidden(
        &mut self,
        error: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_secrets(cx);
        if error.is_none() {
            self.hidden_name.update(cx, |input, cx| input.clear(cx));
        }
        self.show(Dialog::Hidden { error }, cx);
        window.focus(&self.hidden_name.focus_handle(cx), cx);
    }

    /// Both new PIN fields hold 4 to 16 digits.
    fn new_pin_typed(&self, cx: &Context<Self>) -> bool {
        lock::valid_pin(self.new_pin.read(cx).text())
            && lock::valid_pin(self.pin_again.read(cx).text())
    }

    /// The new PIN once typed the same twice; None while it is not typed
    /// yet, and why it is asked again when the two differ.
    fn new_pin(&self, cx: &Context<Self>) -> Result<Option<String>, &'static str> {
        let (pin, again) = (self.new_pin.read(cx).text(), self.pin_again.read(cx).text());
        if !self.new_pin_typed(cx) {
            Ok(None)
        } else if pin != again {
            Err("The two new PINs differ")
        } else {
            Ok(Some(pin.to_owned()))
        }
    }

    /// Empties the password and PIN fields and hides what they hold.
    pub(super) fn clear_secrets(&mut self, cx: &mut Context<Self>) {
        self.revealed = false;
        for field in [
            &self.password,
            &self.pin,
            &self.current_pin,
            &self.new_pin,
            &self.pin_again,
        ] {
            field.update(cx, |input, cx| {
                input.clear(cx);
                input.set_secret(true, cx);
            });
        }
    }
}
