//! Pieces every screen is built from: the placing of islands, presses and
//! buttons, icon tiles, rows, section chips and the top group's contents.

use std::time::Instant;

use gpui::{
    ClickEvent, Context, DispatchPhase, Div, Entity, FontWeight, SharedString, Stateful,
    TouchEvent, TouchPhase, Window, canvas, div, prelude::*, px,
};
use larks_look::mobile::TOUCH;
use larks_look::{Appearance, PRESSED_FILL, lerp_rgb, on};
use larks_look_gpui::{
    Icon, color, control_fill, control_radius, dp, icon, say, solid, sp, weight,
};

use super::page::FAINT;
use super::switch::{Held, Switch};
use super::{Back, Layer, Motion, Settings};
use larks_look_gpui::input::TextInput;

/// Size of an icon in a button, in dp.
pub(super) const ICON: f32 = 22.0;
/// A row's padding from its island's edge, in dp.
pub(super) const ROW_PAD: f32 = 16.0;
/// Between a row's icon and its text, in dp.
pub(super) const ROW_GAP: f32 = 12.0;
/// The least height of a row, and the room over and under its text, in dp.
pub(super) const ROW_HEIGHT: f32 = 72.0;
pub(super) const ROW_FOOT: f32 = 16.0;
/// The height of a row that is one line and a switch beside its link, in dp.
const LINK_HEIGHT: f32 = 53.7;
/// A page's coloured circle, and the box a setting's plain icon has the
/// middle of, so the text of both starts at one line; in dp.
const CIRCLE: f32 = 40.0;
/// Between two runs of cards with no title, in dp.
pub(super) const RUN_GAP: f32 = 18.0;
/// The font's own line height, which Android's text has.
pub(super) const LINE: f32 = 1.27;
/// Between two cards of a run, in dp, and the radius of the corners that
/// face each other there (settingslib_expressive_space_extrasmall1,
/// settingslib_expressive_radius_extrasmall2).
pub(super) const CARD_GAP: f32 = 2.0;
pub(super) const CARD_CORNER: f32 = 4.0;

/// The colours of a page's circle, Android's homepage_*_bg and _fg: the
/// circle in the dark and in the light appearance, and what is on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hue(u32, u32, u32);

impl Hue {
    const SKY: Self = Self(0x67D4FF, 0xBDE9FF, 0x004D68);
    const BLUE: Self = Self(0xA1C9FF, 0xD0E4FF, 0x04409F);
    const CYAN: Self = Self(0x60D5F3, 0xACEDFF, 0x004E5D);
    const GREEN: Self = Self(0x80DA88, 0xBEEFBB, 0x00522C);
    const YELLOW: Self = Self(0xFCBD00, 0xFFE07C, 0x6D3A01);
    const ORANGE: Self = Self(0xFFB683, 0xFFDCC3, 0x753403);
    const PINK: Self = Self(0xFFAEE4, 0xFFD8EF, 0x8D0053);
    const PURPLE: Self = Self(0xD9BAFD, 0xEEDCFE, 0x5629A4);
    const GREY: Self = Self(0xC7C7C7, 0xE3E3E3, 0x474747);

    const RED: Self = Self(0xFFB3AE, 0xFFDADC, 0x8A1A16);
}

/// What a page's card starts with.
#[derive(Clone, Copy)]
pub(super) enum Lead {
    /// Its icon on a coloured circle.
    Circle(Hue),
    /// Its icon alone, as a setting has it.
    Plain,
    Nothing,
}

impl Lead {
    /// What Android's page of the kind of `id` starts with.
    pub(super) fn of(id: &str) -> Self {
        Self::Circle(match id {
            // Pages listed inside Network and internet, and in Lawnchair.
            "wifi" | "mobile" | "tethering" | "datasaver" | "vpn" | "dns" | "airplane"
            | "general" | "homescreen" | "glance" | "dock" | "appdrawer" | "folders"
            | "homesearch" | "homegestures" => return Self::Plain,
            "mobilesecurity" => return Self::Nothing,
            "evolver" | "network" | "hotspot" | "bluetooth" | "monitor" | "themes"
            | "connected" => Hue::SKY,
            "apps" | "lockscreen" | "launcher" => Hue::BLUE,
            "security" | "privacy" | "securityprivacy" | "accounts" | "location" | "wellbeing"
            | "parental" => Hue::CYAN,
            "battery" | "android" => Hue::GREEN,
            "storage" | "misc" => Hue::YELLOW,
            "display" | "style" | "powermenu" | "lights" | "alerts" => Hue::ORANGE,
            "notifications" | "sound" | "statusbar" | "quicksettings" | "modes" => Hue::PINK,
            "safety" => Hue::RED,
            "accessibility" | "gamemode" | "slider" => Hue::PURPLE,
            _ => Hue::GREY,
        })
    }
}

/// The disc Android's accessibility rows have under a white icon.
fn disc(glyph: Icon) -> Option<u32> {
    Some(match glyph {
        Icon::AccessReader => 0x683CB7,
        Icon::AccessSpeak => 0x5161BC,
        Icon::AccessMagnify => 0xF50D60,
        Icon::AccessMenu => 0x3AA757,
        Icon::AccessVoice => 0x185ABC,
        Icon::AccessSwitch => 0x146C2E,
        Icon::AccessText
        | Icon::AccessMotion
        | Icon::AccessTiming
        | Icon::AccessControls
        | Icon::AccessCaption
        | Icon::AccessCaptioning
        | Icon::AccessFlash
        | Icon::AccessHearing
        | Icon::AccessAudio => 0x5F6368,
        _ => return None,
    })
}

/// What a button looks like.
#[derive(Clone, Copy)]
pub(super) enum Fill {
    /// The control fill inside an island: the foreground, faint.
    Control,
    /// The control fill, for an action that destroys something: it reads in
    /// the error colour.
    Danger,
    Accent,
}

/// Places an island as `motion` says. It scrolls under the top group, the
/// gesture zone and the keyboard as it is, never faded.
pub(super) fn place(element: impl IntoElement, motion: Motion) -> Div {
    div()
        .relative()
        .top(px(motion.offset))
        .opacity(motion.opacity)
        .child(element)
}

impl Settings {
    /// Shows the press on `element` and runs `action` on a tap. While a
    /// dialog is up, a tap on the page under it only closes the dialog.
    pub(super) fn tappable(
        &self,
        element: Stateful<Div>,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        self.pressable(element, cx, move |this, window, cx| {
            if this.dialog.is_some() {
                return this.dismiss(window, cx);
            }
            action(this, window, cx)
        })
    }

    /// Shows the press on `element` and runs `action` on a tap: for the
    /// dialog's own controls.
    pub(super) fn pressable(
        &self,
        element: Stateful<Div>,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let pressed = color(self.look.palette.foreground, PRESSED_FILL);
        element
            .cursor_pointer()
            .active(move |s| s.bg(pressed))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                action(this, window, cx)
            }))
            .child(Self::held_area(cx))
    }

    /// Notices the finger on what it covers, for the switch in it.
    fn held_area(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let bounds = bounds.intersect(&window.content_mask().bounds);
                window.on_mouse_event(move |event: &TouchEvent, phase, _, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let Some(this) = this.upgrade() else {
                        return;
                    };
                    let held = this.read(cx).held.filter(|held| held.finger == event.id);
                    match event.phase {
                        // What is in front hears of it first.
                        TouchPhase::Started => {
                            if held.is_none()
                                && this.read(cx).dialog.is_none()
                                && bounds.contains(&event.position)
                            {
                                this.update(cx, |this, cx| {
                                    this.held = Some(Held {
                                        finger: event.id,
                                        bounds,
                                        start: event.position,
                                        since: Instant::now(),
                                    });
                                    cx.notify();
                                });
                            }
                        }
                        TouchPhase::Moved => {
                            if held.is_some_and(|held| held.strayed(event.position)) {
                                this.update(cx, |this, cx| this.let_go(cx));
                            }
                        }
                        TouchPhase::Ended | TouchPhase::Cancelled => {
                            if held.is_some() {
                                this.update(cx, |this, cx| this.let_go(cx));
                            }
                        }
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        self.held = None;
        cx.notify();
    }

    /// A clear icon button in the top group.
    pub(super) fn icon_button(
        &self,
        id: &'static str,
        glyph: Icon,
        live: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let button = div()
            .id(id)
            .flex_none()
            .size(dp(TOUCH))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .child(icon(glyph, dp(ICON), solid(self.look.palette.foreground)));
        if live {
            self.tappable(button, cx, action)
        } else {
            button
        }
    }

    /// Back, on a circle of its own.
    pub(super) fn back_button(&self, layer: Layer, cx: &mut Context<Self>) -> Stateful<Div> {
        self.round_button("back", Icon::Back, layer, cx)
    }

    /// The button at the bar's start, which goes back.
    pub(super) fn round_button(
        &self,
        id: &'static str,
        glyph: Icon,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let circle = div()
            .size(dp(40.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(solid(self.look.palette.control))
            .child(icon(glyph, dp(ICON), solid(self.look.palette.foreground)));
        let button = div()
            .id(id)
            .flex_none()
            .size(dp(TOUCH))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .child(circle);
        self.live(button, layer.live(), cx, |this, window, cx| {
            this.back(&Back, window, cx)
        })
    }

    /// The row inside the top group.
    pub(super) fn top_row(&self) -> Div {
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(dp(12.))
            // The back button's touch reaches past its circle.
            .ml(dp(-4.))
    }

    pub(super) fn title(&self, title: impl Into<SharedString>) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(sp(22.))
            .font_weight(weight(FontWeight::MEDIUM))
            .child(say(title))
    }

    /// A text field inside an island, `lead` before it.
    pub(super) fn field(&self, lead: impl IntoElement, input: &Entity<TextInput>) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .h(dp(TOUCH))
            .flex()
            .items_center()
            .gap(dp(8.))
            .px(dp(11.))
            .rounded(control_radius(&self.look))
            .bg(control_fill(&self.look))
            .text_color(solid(self.look.palette.secondary))
            .child(div().flex_none().child(lead))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(solid(self.look.palette.foreground))
                    .child(input.clone()),
            )
    }

    /// The search bar: a black or white pill with a thin edge, as wide as
    /// the cards.
    pub(super) fn search_pill(&self) -> Div {
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .pl(dp(26.))
            .pr(dp(4.))
            .text_size(sp(20.))
            .rounded_full()
            .bg(solid(self.look.palette.glass))
            .border_1()
            .border_color(solid(self.look.palette.separator))
            .child(icon(
                Icon::Search,
                dp(ICON),
                solid(self.look.palette.secondary),
            ))
    }

    /// The name of the island under it, in accent text.
    pub(super) fn chip_row(&self, label: impl Into<SharedString>) -> Div {
        div()
            .pt(dp(22.))
            .pb(dp(4.))
            .px(dp(8.))
            .text_size(sp(14.))
            .font_weight(weight(FontWeight::MEDIUM))
            .text_color(solid(self.look.accent_text))
            .child(say(label))
    }

    /// The title of a page's first cards: Android has it closer to the bar
    /// than one between cards.
    pub(super) fn first_title(&self, label: impl Into<SharedString>) -> Div {
        self.chip_row(label).mt(-dp(13.3))
    }

    /// The gap between two rows of an island, which makes them cards of
    /// their own.
    pub(super) fn separator(&self) -> Div {
        div()
            .flex_none()
            .h(dp(CARD_GAP))
            .bg(solid(self.look.palette.canvas))
    }

    /// A run of cards, for rows that are [`Self::card`]s.
    pub(super) fn cards(&self) -> Div {
        div().flex().flex_col().gap(dp(CARD_GAP))
    }

    /// `row` as a card of a run, its corners round where the run ends.
    pub(super) fn card(&self, row: Stateful<Div>, (first, last): (bool, bool)) -> Stateful<Div> {
        row.bg(solid(self.look.palette.raised))
            .rounded_t(self.card_corner(first))
            .rounded_b(self.card_corner(last))
    }

    /// A card's corners at an end of its run, or inside it.
    pub(super) fn card_corner(&self, end: bool) -> gpui::Pixels {
        if end {
            px(self.look.group_radius())
        } else {
            dp(CARD_CORNER).min(px(self.look.group_radius()))
        }
    }

    /// A row that cannot be changed now: what it says is faint, on a card as
    /// solid as the others.
    pub(super) fn faint(
        &self,
        id: impl Into<gpui::ElementId>,
        row: impl IntoElement,
        ends: (bool, bool),
    ) -> Stateful<Div> {
        self.card(div().id(id), ends)
            .child(div().opacity(FAINT).child(row))
    }

    /// An icon on a circle of the control fill, `size` dp.
    pub(super) fn tile(&self, glyph: Icon, size: f32) -> Div {
        div()
            .flex_none()
            .size(dp(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(control_fill(&self.look))
            .child(icon(
                glyph,
                dp(size * 0.58),
                solid(self.look.palette.foreground),
            ))
    }

    /// A setting's icon, plain, in the middle of the room a page's circle
    /// takes.
    pub(super) fn plain_icon(&self, glyph: Icon) -> Div {
        div()
            .flex_none()
            .w(dp(CIRCLE))
            .flex()
            .justify_center()
            .child(match disc(glyph) {
                Some(disc) => div()
                    .size(dp(32.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(solid(disc))
                    .child(icon(glyph, dp(18.), solid(0xFFFFFF)))
                    .into_any_element(),
                None => icon(glyph, dp(24.), solid(self.look.palette.secondary)).into_any_element(),
            })
    }

    /// A page's icon on its coloured circle.
    fn circle(&self, glyph: Icon, Hue(dark, light, ink): Hue) -> Div {
        let fill = match self.look.appearance {
            Appearance::Dark => dark,
            Appearance::Light => light,
        };
        div()
            .flex_none()
            .size(dp(CIRCLE))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(solid(fill))
            .child(icon(glyph, dp(ICON), solid(ink)))
    }

    /// A title over the line that says more, in the secondary colour.
    pub(super) fn text_column(
        &self,
        title: impl Into<SharedString>,
        detail: Option<SharedString>,
    ) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(dp(1.))
            .child(
                div()
                    .font_weight(weight(FontWeight::MEDIUM))
                    .child(say(title)),
            )
            .children(detail.map(|detail| {
                div()
                    .text_size(sp(14.))
                    .text_color(solid(self.look.palette.secondary))
                    .child(say(detail))
            }))
    }

    /// A card that leads to a page: its icon, its title and what it holds.
    pub(super) fn nav_row(
        &self,
        id: impl Into<gpui::ElementId>,
        (glyph, lead): (Icon, Lead),
        title: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        ends: (bool, bool),
    ) -> Stateful<Div> {
        let row = div()
            .id(id)
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .px(dp(ROW_PAD))
            .py(dp(ROW_FOOT))
            .min_h(dp(ROW_HEIGHT))
            .children(match lead {
                Lead::Circle(hue) => Some(self.circle(glyph, hue)),
                Lead::Plain => Some(self.plain_icon(glyph)),
                Lead::Nothing => None,
            })
            .child(self.text_column(
                title,
                Some(detail.into()).filter(|said: &SharedString| !said.is_empty()),
            ));
        self.card(row, ends)
    }

    /// What a page says under its rows, after an info mark (FooterPreference).
    pub(super) fn footer(&self, said: impl Into<SharedString>) -> Div {
        div()
            .px(dp(8.))
            .pt(dp(16.))
            .flex()
            .flex_col()
            .gap(dp(12.))
            .text_size(sp(14.))
            .text_color(solid(self.look.palette.secondary))
            .child(self.plain_icon(Icon::Info))
            .child(say(said))
    }

    /// The opaque colour of `fill`; none for a control, which takes the tint
    /// of the island under it.
    fn fill(&self, fill: Fill) -> Option<u32> {
        match fill {
            Fill::Control | Fill::Danger => None,
            Fill::Accent => Some(self.look.accent),
        }
    }

    /// A labelled button inside an island, taking `rest` of a row's width
    /// when it shares one. A button that is not `live` shows faint and does
    /// nothing.
    pub(super) fn button(
        &self,
        id: impl Into<gpui::ElementId>,
        label: impl Into<SharedString>,
        fill: Fill,
        live: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let foreground = self.look.palette.foreground;
        let ink = match (self.fill(fill), fill) {
            (Some(fill), _) if fill == self.look.accent => self.look.on_accent,
            (Some(fill), _) => on(fill),
            (None, Fill::Danger) => self.look.palette.error,
            (None, _) => foreground,
        };
        let button = div()
            .id(id)
            .flex_1()
            .min_w_0()
            .h(dp(TOUCH))
            .px(dp(18.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(control_radius(&self.look))
            .truncate()
            .font_weight(weight(FontWeight::SEMIBOLD))
            .text_color(solid(ink))
            .child(say(label));
        let button = match self.fill(fill) {
            Some(fill) => button.bg(solid(fill)),
            None => button.bg(control_fill(&self.look)),
        };
        if !live {
            return button.opacity(0.5);
        }
        let pressed = match self.fill(fill) {
            Some(fill) => solid(lerp_rgb(fill, foreground, PRESSED_FILL)),
            None => color(foreground, PRESSED_FILL),
        };
        button
            .cursor_pointer()
            .active(move |s| s.bg(pressed))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                action(this, window, cx)
            }))
    }

    /// Buttons side by side, as wide as their row.
    pub(super) fn buttons(&self, buttons: impl IntoIterator<Item = Stateful<Div>>) -> Div {
        div().flex().gap(dp(10.)).children(buttons)
    }

    /// A row of an island: its icon when there is `glyph`, the title and the
    /// line under it. As on Android, a value goes under the title too, and
    /// nothing marks a row that opens something.
    pub(super) fn row(
        &self,
        id: impl Into<gpui::ElementId>,
        glyph: Option<Icon>,
        title: impl Into<SharedString>,
        detail: Option<SharedString>,
        ends: (bool, bool),
    ) -> Stateful<Div> {
        let row = div()
            .id(id)
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .px(dp(ROW_PAD))
            .py(dp(ROW_FOOT))
            .min_h(dp(ROW_HEIGHT))
            .children(glyph.map(|glyph| self.plain_icon(glyph)))
            .child(self.text_column(title, detail));
        self.card(row, ends)
    }

    /// A page's main switch: a pill of its own over the page's cards
    /// (SettingsLib's MainSwitchBar), `said` under its title.
    pub(super) fn main_switch(
        &self,
        id: impl Into<gpui::ElementId>,
        title: impl Into<SharedString>,
        said: Option<SharedString>,
        on: bool,
    ) -> Stateful<Div> {
        let ink = solid(self.look.on_container);
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .min_h(dp(ROW_HEIGHT))
            .pl(dp(33.))
            .pr(dp(20.))
            .py(dp(12.))
            .rounded(dp(ROW_HEIGHT / 2.))
            .bg(solid(self.look.container))
            .text_color(ink)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .font_weight(weight(FontWeight::SEMIBOLD))
                    .child(say(title))
                    .children(said.map(|said| {
                        div()
                            .text_size(sp(14.))
                            .font_weight(weight(FontWeight::MEDIUM))
                            .child(say(said))
                    })),
            )
            .child(self.toggle(on))
    }

    /// What a page's main switch does, in words over it.
    pub(super) fn intro(&self, said: impl Into<SharedString>) -> Div {
        div().px(dp(8.)).pt(dp(8.)).pb(dp(18.)).child(say(said))
    }

    /// A card in two: `text` opens a page, and the switch past the line turns
    /// it on or off without opening it (PrimarySwitchPreference).
    ///
    /// A row of `one_line` is lower, as Android's.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn switch_link(
        &self,
        key: &'static str,
        text: Div,
        one_line: bool,
        on: bool,
        ends: (bool, bool),
        live: bool,
        cx: &mut Context<Self>,
        open: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        flip: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let switch = self.toggle(on);
        self.split_row(key, text, one_line, switch, ends, live, cx, open, flip)
    }

    /// A card in two: `text` does the one thing, and `end`, past the line,
    /// the other.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn split_row(
        &self,
        key: impl Into<SharedString>,
        text: Div,
        one_line: bool,
        end: impl IntoElement,
        (first, last): (bool, bool),
        live: bool,
        cx: &mut Context<Self>,
        open: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let key = key.into();
        // Each half takes the card's corners for its press.
        let corner = |end: bool| {
            let round = px(self.look.group_radius());
            if end {
                round
            } else {
                dp(CARD_CORNER).min(round)
            }
        };
        let (height, foot) = if one_line {
            (LINK_HEIGHT, 0.0)
        } else {
            (ROW_HEIGHT, ROW_FOOT)
        };
        let link = div()
            .id((key.clone(), 1usize))
            .flex_1()
            .min_w_0()
            .min_h(dp(height))
            .flex()
            .items_center()
            .gap(dp(2.))
            .pl(dp(ROW_PAD))
            .py(dp(foot))
            .rounded_tl(corner(first))
            .rounded_bl(corner(last))
            .child(text.flex_1().min_w_0())
            .child(self.chevron());
        let end = div()
            .id((key.clone(), 2usize))
            .flex_none()
            .h_full()
            .min_h(dp(height))
            .flex()
            .items_center()
            .gap(dp(12.))
            .pl(dp(3.))
            .pr(dp(ROW_PAD))
            .rounded_tr(corner(first))
            .rounded_br(corner(last))
            .child(
                div()
                    .w(dp(1.))
                    .h(dp(40.))
                    .bg(solid(self.look.palette.separator)),
            )
            .child(end);
        let row = div()
            .id(key)
            .flex()
            .items_center()
            .child(self.live(link, live, cx, open))
            .child(self.live(end, live, cx, act));
        self.card(row, (first, last))
    }

    /// `rows` as a run of cards. Each row is told whether it is first and
    /// last.
    pub(super) fn rows_island<T>(
        &self,
        items: impl ExactSizeIterator<Item = T>,
        mut row: impl FnMut(T, (bool, bool)) -> Stateful<Div>,
    ) -> Div {
        let count = items.len();
        self.cards().children(
            items
                .enumerate()
                .map(|(ix, item)| row(item, (ix == 0, ix + 1 == count))),
        )
    }

    /// A value at a row's end, in the secondary colour.
    pub(super) fn value(&self, value: impl Into<SharedString>) -> Div {
        div()
            .flex_none()
            .max_w(gpui::relative(0.55))
            .truncate()
            .text_color(solid(self.look.palette.secondary))
            .child(say(value))
    }

    /// The chevron of a row that unfolds, or that opens a page beside a
    /// switch.
    pub(super) fn chevron(&self) -> gpui::Svg {
        icon(Icon::Chevron, dp(28.), solid(self.look.palette.secondary))
    }

    /// An on or off switch, as Material's: a check or a cross on its knob.
    /// It slides by itself when `on` changes.
    pub(super) fn toggle(&self, on: bool) -> Switch {
        Switch::new(on, self.held, &self.look)
    }

    /// A row that unfolds a list under it, `opened` of the way: its title
    /// and what is picked, the chevron turning down.
    pub(super) fn unfolding_row(
        &self,
        id: &'static str,
        title: &'static str,
        picked: impl Into<SharedString>,
        opened: f32,
    ) -> Stateful<Div> {
        self.row(id, None, title, Some(picked.into()), (true, opened <= 0.0))
            .child(self.turned_chevron(opened))
    }

    /// The chevron, `opened` of the way from right to down.
    pub(super) fn turned_chevron(&self, opened: f32) -> gpui::Svg {
        self.chevron()
            .with_transformation(gpui::Transformation::rotate(gpui::radians(
                (90.0 * opened).to_radians(),
            )))
    }

    /// The mark on the picked row of a list.
    pub(super) fn picked_mark(&self) -> gpui::Svg {
        icon(Icon::Check, dp(ICON), solid(self.look.accent))
    }

    /// `element` with its press and `action`, on the shown screen.
    pub(super) fn live(
        &self,
        element: Stateful<Div>,
        live: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        if live {
            self.tappable(element, cx, action)
        } else {
            element
        }
    }
}
