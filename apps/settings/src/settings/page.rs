//! A page: its sections as islands of setting rows, a chip over each titled
//! one, and the controls the rows hold: toggles, sliders and segmented
//! choices. A setting the phone cannot change yet shows faint and still.

use std::rc::Rc;

use larks_look::mobile::TOUCH;
use larks_look::nested_radius;
use larks_look_gpui::{Icon, control_fill, control_radius, dp, icon, say, solid, sp, weight};
use gpui::{
    Context, DispatchPhase, Div, FontWeight, HitboxBehavior, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, SharedString, Stateful, TouchDragEvent, TouchPhase,
    canvas, div, prelude::*, px, relative,
};

use super::bound::Standing;
use super::parts::{ROW_FOOT, ROW_GAP, ROW_HEIGHT, ROW_PAD, RUN_GAP};
use super::{Layer, OnPick, Settings};
use crate::larks::Role;
use crate::catalog::{self, Item, Kind, Section, SliderLook, Source};

/// A setting that cannot be changed is drawn at this opacity.
pub(super) const FAINT: f32 = 0.42;

/// What a slider does with each new level, and whether the finger has let
/// go.
pub(super) type OnSlide = Rc<dyn Fn(&mut Settings, f32, bool, &mut Context<Settings>)>;

/// The slider's grip, and the clear space beside it.
const GRIP: f32 = 4.0;
const GRIP_HEIGHT: f32 = 44.0;
const GRIP_GAP: f32 = 6.0;
const TRACK: f32 = 16.0;
/// The dots on the track, at its end or at each step.
const DOT: f32 = 4.0;
/// From a row's padding to the track, in dp.
const TRACK_INSET: f32 = 14.0;

impl Settings {
    /// The page's parts, top to bottom: each section's title, then its
    /// cards.
    pub(super) fn page(
        &self,
        sections: &'static [Section],
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        self.sections(sections, true, layer, cx)
    }

    /// The `sections` of a page, `leading` it or under parts of its own.
    pub(super) fn sections(
        &self,
        sections: &'static [Section],
        leading: bool,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let mut parts = Vec::new();
        for section in sections {
            // Every row waits for another's option: no title over nothing.
            if section.pending.is_none() && !section.items.iter().any(|item| self.shows(item)) {
                continue;
            }
            let run = self.section(section, layer, cx);
            match section.title {
                Some(title) => {
                    let first = leading && parts.is_empty();
                    parts.push(if first { self.first_title(title) } else { self.chip_row(title) });
                    parts.push(run);
                }
                // The page's own gap makes up the rest.
                None if !parts.is_empty() => {
                    parts.push(div().pt(dp(RUN_GAP) - px(larks_look::INSET)).child(run));
                }
                None => parts.push(run),
            }
        }
        parts
    }

    fn section(&self, section: &'static Section, layer: Layer, cx: &mut Context<Self>) -> Div {
        if let Some(said) = section.pending {
            let key = section.items.first().map_or("pending", |item| item.key);
            return self.cards().child(
                self.frame(key, (true, true)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(ROW_GAP))
                        .child(self.plain_icon(Icon::Info))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(solid(self.look.palette.secondary))
                                .child(say(said)),
                        ),
                ),
            );
        }
        let mut items: Vec<&'static Item> = section
            .items
            .iter()
            .filter(|item| self.shows(item))
            .collect();
        let main = catalog::main_switch(section).filter(|_| !items.is_empty());
        if main.is_some() {
            items.remove(0);
        }
        let count = items.len();
        let cards = self.cards().children(
            items
                .into_iter()
                .enumerate()
                .map(|(ix, item)| self.setting(item, ix == 0, ix + 1 == count, layer, cx)),
        );
        let run = match main {
            Some(item) => {
                let live = layer.live() && item.source.changes();
                // EvolutionX says what its pages do on the pill, Android over it.
                let on_pill = !item.key.ends_with(".use");
                let said = item.detail.map(SharedString::from);
                let (said, intro) = if on_pill { (said, None) } else { (None, said) };
                let switch = self.main_switch(item.key, item.title, said, self.on(item));
                let switch = self.live(switch, live, cx, move |this, _, cx| this.flip(item, cx));
                let switch = self.highlighted(item.key, switch, None, layer);
                div()
                    .children(intro.map(|said| self.intro(said)))
                    .child(switch)
                    .when(count > 0, |run| run.child(cards.pt(dp(RUN_GAP))))
            }
            None => cards,
        };
        run.relative().children(
            layer
                .live()
                .then(|| self.highlight_fill(section))
                .flatten(),
        )
    }

    /// A setting row's card.
    fn frame(&self, key: &'static str, ends: (bool, bool)) -> Stateful<Div> {
        let row = div()
            .id(key)
            .flex()
            .flex_col()
            .justify_center()
            .min_h(dp(ROW_HEIGHT))
            .px(dp(ROW_PAD))
            .py(dp(ROW_FOOT));
        self.card(row, ends)
    }

    /// A setting row's line: its icon, title and detail.
    pub(super) fn line(
        &self,
        glyph: Option<Icon>,
        title: SharedString,
        detail: Option<SharedString>,
    ) -> Div {
        div()
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .children(glyph.map(|glyph| self.plain_icon(glyph)))
            .child(self.text_column(title, detail))
    }

    /// A row with a level from 0 to 1: its percent beside the title, a
    /// slider under it. `slide` takes each new level, and whether the
    /// finger has let go.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn level_row(
        &self,
        key: &'static str,
        glyph: Option<Icon>,
        title: &'static str,
        detail: Option<SharedString>,
        level: f32,
        live: bool,
        ends: (bool, bool),
        cx: &mut Context<Self>,
        slide: OnSlide,
    ) -> Stateful<Div> {
        let value = crate::catalog::meant(key, level);
        let shown = match crate::catalog::whole_steps(key) {
            Some((low, high, step, unit)) => {
                let number = ((low + level * (high - low)) / step).round() * step;
                // Degrees go straight after the number, as Android writes them.
                if unit == "\u{b0}" {
                    format!("{number}{unit}")
                } else {
                    format!("{number} {unit}")
                }
            }
            None => format!("{}%", (value * 100.0).round()),
        };
        self.slider_row(
            key,
            glyph,
            title,
            detail,
            shown.into(),
            level,
            live,
            ends,
            cx,
            slide,
        )
    }

    /// A row with a slider from 0 to 1 under its title, `shown` saying what
    /// the level means, where the row's page has it on Android.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn slider_row(
        &self,
        key: &'static str,
        glyph: Option<Icon>,
        title: &'static str,
        detail: Option<SharedString>,
        shown: SharedString,
        level: f32,
        live: bool,
        ends: (bool, bool),
        cx: &mut Context<Self>,
        slide: OnSlide,
    ) -> Stateful<Div> {
        let look = catalog::slider_look(key);
        let live = live && self.dialog.is_none();
        let row = self.frame(key, ends).gap(dp(4.));
        let track = self.slider(key, look, level, live, cx, slide.clone());
        match look {
            SliderLook::Plain => row
                .child(self.line(glyph, title.into(), detail))
                .child(div().px(dp(TRACK_INSET)).child(track))
                .children((key == "display.dim.intensity").then(|| {
                    div()
                        .flex()
                        .justify_between()
                        .text_size(sp(14.))
                        .text_color(solid(self.look.palette.secondary))
                        .child(say("Dimmer"))
                        .child(say("Brighter"))
                })),
            SliderLook::Sizes => {
                let step = catalog::level_step(key);
                let to = |next: f32| next.clamp(0.0, 1.0);
                let (less, more) = (to(level - step), to(level + step));
                row.child(self.line(glyph, title.into(), detail)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(TRACK_INSET))
                        .child(self.nudge(key, Icon::Remove, live, less, cx, slide.clone()))
                        .child(track.flex_1().min_w_0())
                        .child(self.nudge(key, Icon::Add, live, more, cx, slide)),
                )
            }
            SliderLook::Side => row
                .child(self.line(glyph, title.into(), detail).child(self.value(shown)))
                .child(div().px(dp(TRACK_INSET)).child(track)),
            SliderLook::Volume => row.child(self.line(None, title.into(), detail)).child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(TRACK_INSET))
                    .pl(dp(TRACK_INSET))
                    .pr(dp(12.))
                    .child(track.flex_1().min_w_0())
                    .children(glyph.map(|glyph| {
                        icon(glyph, dp(24.), solid(self.look.palette.secondary))
                    })),
            ),
            SliderLook::Steps => {
                let step = catalog::level_step(key);
                let start = catalog::start_level(key).unwrap_or(level);
                let to = |next: f32| next.clamp(0.0, 1.0);
                let (less, more) = (to(level - step), to(level + step));
                let changed = (start - level).abs() > step / 2.0;
                let line = self.line(glyph, title.into(), detail.or(Some(shown.clone())));
                row.child(line)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(dp(TRACK_INSET))
                            .child(self.nudge(key, Icon::Remove, live, less, cx, slide.clone()))
                            .child(track.flex_1().min_w_0())
                            .child(self.nudge(key, Icon::Add, live, more, cx, slide.clone())),
                    )
                    // Evolver's have a way back; Android's own page has not.
                    .children((!key.starts_with("lockdisplay.")).then(|| {
                        div().flex().justify_end().child(
                            self.nudge(key, Icon::Reset, live && changed, start, cx, slide)
                                .when(!changed, |reset| reset.opacity(FAINT)),
                        )
                    }))
            }
        }
    }

    /// A small button by a slider, which moves it to `level`: a step less or
    /// more on a grey circle, or back to where it starts.
    fn nudge(
        &self,
        key: &'static str,
        glyph: Icon,
        live: bool,
        level: f32,
        cx: &mut Context<Self>,
        slide: OnSlide,
    ) -> Stateful<Div> {
        let ink = solid(self.look.palette.foreground);
        let reset = glyph == Icon::Reset;
        let bare = catalog::slider_look(key) == SliderLook::Sizes;
        let face = div()
            .size(dp(if bare { 24. } else { 20. }))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(!reset && !bare, |face| face.bg(control_fill(&self.look)))
            .child(icon(
                glyph,
                dp(if bare {
                    24.
                } else if reset {
                    18.
                } else {
                    16.
                }),
                ink,
            ));
        // The touch reaches past the circle.
        let button = div()
            .id((key, glyph as usize + 8))
            .flex_none()
            .w(dp(28.))
            .h(dp(if reset { 28. } else { TOUCH }))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .child(face);
        self.live(button, live, cx, move |this, _, cx| slide(this, level, true, cx))
    }

    /// A row with a few short options side by side under its title. `pick`
    /// takes the option tapped.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn options_row(
        &self,
        key: &'static str,
        title: &'static str,
        detail: Option<SharedString>,
        options: &'static [&'static str],
        picked: usize,
        live: bool,
        ends: (bool, bool),
        cx: &mut Context<Self>,
        pick: OnPick,
    ) -> Stateful<Div> {
        self.options_row_masked(key, title, detail, options, picked, 0, live, ends, cx, pick)
    }

    /// Like `options_row`, dimming and disabling any option whose bit is set
    /// in `disabled_mask`.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn options_row_masked(
        &self,
        key: &'static str,
        title: &'static str,
        detail: Option<SharedString>,
        options: &'static [&'static str],
        picked: usize,
        disabled_mask: u32,
        live: bool,
        ends: (bool, bool),
        cx: &mut Context<Self>,
        pick: OnPick,
    ) -> Stateful<Div> {
        self.frame(key, ends)
            .flex()
            .flex_col()
            .gap(dp(10.))
            .child(self.line(None, title.into(), detail))
            .child(self.segmented(options, picked, disabled_mask, live, cx, pick))
    }

    /// One setting's row, faint while it cannot be changed.
    pub(super) fn setting(
        &self,
        item: &'static Item,
        first: bool,
        last: bool,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let changes = self.row_standing(item) == Standing::Shown
            && match item.source {
                Source::Volume(role) => self.role_live(role),
                source => source.changes(),
            };
        let row = self.setting_row(item, (first, last), layer.live() && changes, cx);
        let row = if changes {
            row
        } else {
            self.faint((item.key, 0usize), row, (first, last))
        };
        self.highlighted(item.key, row, Some((first, last)), layer)
    }

    fn setting_row(
        &self,
        item: &'static Item,
        (first, last): (bool, bool),
        live: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let detail = self.detail(item);
        let row = self
            .frame(item.key, (first, last));
        let glyph = match item.source {
            // The ringer does not ring.
            Source::Volume(Role::Ringtone | Role::Notification) if self.ringer_off() => {
                Some(Icon::Vibrate)
            }
            _ => item.icon,
        };
        let line =
            |title: SharedString, detail: Option<SharedString>| self.line(glyph, title, detail);
        match item.kind {
            Kind::Toggle(on) if item.key.starts_with("display.rotation.r") => {
                row.child(line(item.title.into(), detail).child(self.check(on)))
            }
            Kind::Toggle(_) if catalog::is_radio(item.key) => {
                self.radio_row(item, (first, last), live, cx)
            }
            Kind::Toggle(_) => {
                let row =
                    row.child(line(item.title.into(), detail).child(self.toggle(self.on(item))));
                self.live(row, live, cx, move |this, _, cx| this.flip(item, cx))
            }
            Kind::Slider(_) => self
                .level_row(
                    item.key,
                    glyph,
                    item.title,
                    detail,
                    self.level(item),
                    live,
                    (first, last),
                    cx,
                    Rc::new(move |this, level, done, cx| this.slide(item, level, done, cx)),
                ),
            Kind::Segmented(..) | Kind::Choice(..) if let Some(options) = catalog::counts(item) => {
                let last_option = options.len() - 1;
                let picked = self.count_picked(item);
                self.slider_row(
                    item.key,
                    glyph,
                    item.title,
                    detail,
                    picked.map_or("Not set", |picked| options[picked]).into(),
                    picked.unwrap_or(0) as f32 / last_option as f32,
                    live,
                    (first, last),
                    cx,
                    Rc::new(move |this, level, done, cx| {
                        let option = (level.clamp(0.0, 1.0) * last_option as f32).round() as usize;
                        this.slide_count(item, option, done, cx)
                    }),
                )
            }
            // As Android's ListPreference: the option under the title, and
            // all of them in a dialog.
            Kind::Segmented(..) | Kind::Choice(..) => {
                let row = row.child(line(item.title.into(), Some(self.shown(item))));
                self.live(row, live, cx, move |this, _, cx| this.choose(item, cx))
            }
            Kind::Opens => {
                let shown = Some(self.shown(item)).filter(|shown| !shown.is_empty());
                let one_line = shown.is_none();
                let text = line(item.title.into(), shown);
                if item.key == "tethering.wifi" {
                    return self.hotspot_link(item.key, text, (first, last), live, cx);
                }
                if let Some(main) = catalog::linked_switch(item) {
                    return self
                        .switch_link(
                            item.key,
                            text,
                            one_line,
                            self.on(main),
                            (first, last),
                            live,
                            cx,
                            move |this, window, cx| this.act(item, window, cx),
                            move |this, _, cx| this.flip(main, cx),
                        );
                }
                self.live(row.child(text), live, cx, move |this, window, cx| {
                    this.act(item, window, cx)
                })
            }
            Kind::Color(_) => self.color_row(item, row, live, cx),
            Kind::Info(value) => row.child(line(item.title.into(), Some(value.into()))),
        }
    }

    /// A slider across the row: a faint track, the accent up to the level,
    /// and the knob. A touch on it claims the drag, so the page does not
    /// scroll under the finger.
    pub(super) fn slider(
        &self,
        key: &'static str,
        look: SliderLook,
        level: f32,
        live: bool,
        cx: &mut Context<Self>,
        slide: OnSlide,
    ) -> Div {
        // Material's: the grip stands clear of the track on both sides, and
        // thins while it is held. The corners by it are nearly square.
        let grip = if self.sliding == Some(key) { 2. } else { GRIP };
        let top = dp((TOUCH - TRACK) / 2.);
        let (outer, inner) = (dp(TRACK / 2.), dp(2.));
        let accent = solid(self.look.accent);
        // Android's volumes have no dots; a slider with few steps has one at
        // each, any other one at its end.
        let steps = match look {
            SliderLook::Volume => 0,
            SliderLook::Side | SliderLook::Sizes => {
                (1.0 / catalog::level_step(key)).round() as usize
            }
            SliderLook::Plain | SliderLook::Steps => 1,
        };
        let steps = if steps > 20 { 1 } else { steps };
        let dots = (0..=steps)
            .filter(|_| steps > 0)
            .map(|step| step as f32 / steps as f32)
            // Not at the grip, nor at the start of one with a dot only at
            // its end.
            .filter(|at| (at - level).abs() > 0.03 && (steps > 1 || *at > 0.0))
            .map(|at| {
                div()
                    .absolute()
                    .left(relative(at))
                    .ml(dp(TRACK / 2. * (1. - 2. * at) - DOT / 2.))
                    .top(dp((TOUCH - DOT) / 2.))
                    .size(dp(DOT))
                    .rounded_full()
                    .bg(if at < level {
                        solid(self.look.on_accent)
                    } else {
                        accent
                    })
            });
        let travel = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(dp(GRIP / 2.))
            .right(dp(GRIP / 2.))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(top)
                    .h(dp(TRACK))
                    .w(relative(level))
                    .pr(dp(GRIP / 2. + GRIP_GAP))
                    .child(
                        div()
                            .size_full()
                            .rounded_l(outer)
                            .rounded_r(inner)
                            .bg(accent),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(level))
                    .right_0()
                    .top(top)
                    .h(dp(TRACK))
                    .pl(dp(GRIP / 2. + GRIP_GAP))
                    .child(
                        div()
                            .size_full()
                            .rounded_l(inner)
                            .rounded_r(outer)
                            .bg(solid(self.look.palette.track)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(level))
                    .ml(-dp(grip / 2.))
                    .top(dp((TOUCH - GRIP_HEIGHT) / 2.))
                    .w(dp(grip))
                    .h(dp(GRIP_HEIGHT))
                    .rounded_full()
                    .bg(accent),
            )
            .children(dots);
        let slider = div().relative().h(dp(TOUCH)).child(travel);
        if !live {
            return slider;
        }
        slider.child(Self::sliding_area(key, cx, slide))
    }

    /// What makes the track it lies over a slider: a touch or drag on it
    /// moves the level.
    pub(super) fn sliding_area(
        key: &'static str,
        cx: &mut Context<Self>,
        slide: OnSlide,
    ) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, _| {
                    let pad = dp(GRIP / 2.);
                    let level_at =
                        move |x: Pixels| (x - bounds.left() - pad) / (bounds.size.width - pad * 2.);
                    let touch_view = view.clone();
                    let touch_hitbox = hitbox.clone();
                    let (touch_slide, down_slide, move_slide) =
                        (slide.clone(), slide.clone(), slide.clone());
                    window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let started = event.phase == TouchPhase::Started;
                        if started && !touch_hitbox.is_hovered(window) {
                            return;
                        }
                        let done = matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled);
                        let taken = touch_view.update(cx, |this, cx| {
                            if started {
                                this.sliding = Some(key);
                            } else if this.sliding != Some(key) {
                                return false;
                            }
                            if done {
                                this.sliding = None;
                            }
                            touch_slide(this, level_at(event.position.x), done, cx);
                            true
                        });
                        if started && taken.unwrap_or(false) {
                            // Claims the touch: the page does not scroll.
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    });
                    let down_view = view.clone();
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                        if phase.bubble()
                            && event.button == MouseButton::Left
                            && hitbox.is_hovered(window)
                        {
                            let _ = down_view.update(cx, |this, cx| {
                                this.sliding = Some(key);
                                down_slide(this, level_at(event.position.x), false, cx);
                            });
                        }
                    });
                    let move_view = view.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase.bubble() && event.pressed_button == Some(MouseButton::Left) {
                            let _ = move_view.update(cx, |this, cx| {
                                if this.sliding == Some(key) {
                                    move_slide(this, level_at(event.position.x), false, cx);
                                }
                            });
                        }
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                        if phase.bubble() && event.button == MouseButton::Left {
                            let _ = view.update(cx, |this, cx| {
                                if this.sliding == Some(key) {
                                    this.sliding = None;
                                    slide(this, level_at(event.position.x), true, cx);
                                }
                            });
                        }
                    });
                },
            )
            .absolute()
            .inset_0()
    }

    /// The options side by side, the picked one in the accent.
    fn segmented(
        &self,
        options: &'static [&'static str],
        picked: usize,
        disabled_mask: u32,
        live: bool,
        cx: &mut Context<Self>,
        pick: OnPick,
    ) -> Div {
        let radius = px(nested_radius(control_radius(&self.look).as_f32(), 3.0));
        let segments = options.iter().enumerate().map(|(ix, option)| {
            let disabled = ix < 32 && (disabled_mask & (1u32 << ix)) != 0;
            let segment = div()
                .id(ix)
                .flex_1()
                .min_w_0()
                .h(dp(36.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius)
                .truncate()
                .font_weight(weight(FontWeight::SEMIBOLD))
                .child(say(*option));
            if disabled {
                let dim = segment.opacity(FAINT);
                if live {
                    let pick = pick.clone();
                    self.tappable(dim, cx, move |this, window, cx| {
                        pick(this, ix, window, cx)
                    })
                } else {
                    dim
                }
            } else if ix == picked {
                segment
                    .bg(solid(self.look.accent))
                    .text_color(solid(self.look.on_accent))
            } else if live {
                let pick = pick.clone();
                self.tappable(segment, cx, move |this, window, cx| {
                    pick(this, ix, window, cx)
                })
            } else {
                segment
            }
        });
        div()
            .flex()
            .p(dp(3.))
            .gap(dp(3.))
            .rounded(control_radius(&self.look))
            .bg(control_fill(&self.look))
            .children(segments)
    }
}
