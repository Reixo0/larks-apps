//! Android's full pages for the lock PIN (ConfirmLockPassword and
//! ChooseLockPassword): one question at a time over the number keyboard. The
//! PIN set now, a new one and the same again; for a first PIN also the
//! account password, which Larks's helper wants. What is typed stays in its
//! field until the page closes, which empties them all.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    AppContext, Context, Div, Entity, Focusable, FontWeight, Pixels, SharedString, Size, Stateful,
    Window, div, prelude::*, px,
};
use larks_look::mobile::{self, GESTURE_INSET};
use larks_look::words::fill;
use larks_look::{Tween, decelerate};
use larks_look_gpui::input::TextInput;
use larks_look_gpui::{Icon, color, dp, icon, say, solid, sp, weight};

use super::bound::PinRequest;
use super::dialogs::fade;
use super::verify::upright;
use super::{Dialog, Settings};
use crate::fingerprint::Session;
use crate::haptics;
use crate::lock::{self, Checked};

/// How long a refusal stays (ConfirmLockPassword's ERROR_MESSAGE_TIMEOUT).
const ERROR: Duration = Duration::from_secs(3);
/// How far a page comes in from the right, dp.
const COMES_FROM: f32 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PinGoal {
    /// The fingerprints, which the PIN opens.
    Fingers,
    Change,
    /// A first PIN; `fingers` when the fingerprints open after it.
    Set {
        fingers: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PinStep {
    Current,
    New,
    Again,
    Password,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PinSaid {
    Nothing,
    Wrong(&'static str),
    /// The PIN typed again was another.
    Differs,
    /// Too many wrong PINs: none is taken until then.
    Wait(Instant),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PinPage {
    /// Answers for a page that is gone are dropped by it.
    id: u64,
    pub(super) goal: PinGoal,
    pub(super) step: PinStep,
    said: PinSaid,
}

impl PinGoal {
    fn first(self) -> PinStep {
        match self {
            PinGoal::Fingers | PinGoal::Change => PinStep::Current,
            PinGoal::Set { .. } => PinStep::New,
        }
    }

    /// What is asked once `step` is answered; None when that was the last.
    fn after(self, step: PinStep) -> Option<PinStep> {
        match (self, step) {
            (PinGoal::Fingers, _) => None,
            (_, PinStep::Current) => Some(PinStep::New),
            (_, PinStep::New) => Some(PinStep::Again),
            (PinGoal::Set { .. }, PinStep::Again) => Some(PinStep::Password),
            _ => None,
        }
    }
}

impl Settings {
    pub(super) fn ask_pin_page(
        &mut self,
        goal: PinGoal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        static ASKED: AtomicU64 = AtomicU64::new(0);
        self.clear_secrets(cx);
        self.closing = None;
        let page = PinPage {
            id: ASKED.fetch_add(1, Ordering::Relaxed),
            goal,
            step: goal.first(),
            said: PinSaid::Nothing,
        };
        self.show_pin_step(page, window, cx);
    }

    fn show_pin_step(&mut self, page: PinPage, window: &mut Window, cx: &mut Context<Self>) {
        self.lock.later = None;
        let field = self.pin_field(page.step).focus_handle(cx);
        self.show(Dialog::PinPage(page), cx);
        window.focus(&field, cx);
    }

    fn pin_field(&self, step: PinStep) -> &Entity<TextInput> {
        match step {
            PinStep::Current => &self.current_pin,
            PinStep::New => &self.new_pin,
            PinStep::Again => &self.pin_again,
            PinStep::Password => &self.account_password,
        }
    }

    fn pin_page(&self) -> Option<PinPage> {
        match self.dialog {
            Some((Dialog::PinPage(page), _)) => Some(page),
            _ => None,
        }
    }

    fn asking_page(&self, id: u64) -> Option<PinPage> {
        self.pin_page().filter(|page| page.id == id)
    }

    /// Whether what `page` asks for is typed.
    fn pin_ready(&self, page: PinPage, cx: &Context<Self>) -> bool {
        let typed = self.pin_field(page.step).read(cx).text();
        let waits = matches!(page.said, PinSaid::Wait(until) if until > Instant::now());
        !self.lock.busy
            && !waits
            && match page.step {
                PinStep::Current => !typed.is_empty(),
                PinStep::New | PinStep::Again => lock::valid_pin(typed),
                PinStep::Password => !typed.is_empty(),
            }
    }

    /// Next, Confirm or the keyboard's Enter.
    pub(super) fn submit_pin_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = self.pin_page().filter(|page| self.pin_ready(*page, cx)) else {
            return;
        };
        let text = |field: &Entity<TextInput>| field.read(cx).text().to_owned();
        let (current, new, again, password) = (
            text(&self.current_pin),
            text(&self.new_pin),
            text(&self.pin_again),
            text(&self.account_password),
        );
        match page.step {
            PinStep::Current => return self.check_current(page, current, window, cx),
            PinStep::Again if new != again => {
                let page = PinPage {
                    said: PinSaid::Differs,
                    ..page
                };
                self.pin_again.update(cx, |field, cx| field.clear(cx));
                return self.show_pin_step(page, window, cx);
            }
            _ => {}
        }
        if let Some(step) = page.goal.after(page.step) {
            if step == PinStep::Again {
                self.pin_again.update(cx, |field, cx| field.clear(cx));
            }
            let page = PinPage {
                step,
                said: PinSaid::Nothing,
                ..page
            };
            return self.show_pin_step(page, window, cx);
        }
        let request = match page.goal {
            PinGoal::Set { fingers } => PinRequest::Set {
                password,
                pin: new,
                fingers,
            },
            _ => PinRequest::Change { current, pin: new },
        };
        self.send_pin(request, window, cx);
    }

    /// The PIN set now: opens the fingerprints, or goes on to a new one.
    fn check_current(
        &mut self,
        page: PinPage,
        pin: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.lock.busy = true;
        cx.notify();
        if page.goal == PinGoal::Fingers {
            cx.spawn_in(window, async move |this, cx| {
                let opened = cx
                    .background_spawn(async move { Session::open(&pin) })
                    .await;
                let _ = this.update_in(cx, |view, window, cx| {
                    view.lock.busy = false;
                    // Not for one who left meanwhile: the session closes.
                    if view.asking_page(page.id).is_some() {
                        view.session_opened(opened, window, cx);
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let checked = cx
                .background_spawn(async move { lock::check_pin(&pin) })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.lock.busy = false;
                cx.notify();
                let Some(page) = view.asking_page(page.id) else {
                    return;
                };
                match checked {
                    Checked::Right => {
                        let page = PinPage {
                            step: PinStep::New,
                            said: PinSaid::Nothing,
                            ..page
                        };
                        view.show_pin_step(page, window, cx);
                    }
                    Checked::Wrong => view.pin_refused(None, window, cx),
                    Checked::Wait(seconds) => view.pin_refused(Some(seconds), window, cx),
                    Checked::Failed => {
                        view.dismiss(window, cx);
                        view.note("The PIN cannot be checked now", cx);
                    }
                }
            });
        })
        .detach();
    }

    /// The PIN set now was wrong, or none is taken for `seconds`. Asks for
    /// it if it was typed elsewhere.
    pub(super) fn pin_refused(
        &mut self,
        seconds: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pin_page().is_none() {
            self.ask_pin_page(PinGoal::Fingers, window, cx);
        }
        let said = match seconds {
            Some(seconds) => PinSaid::Wait(Instant::now() + Duration::from_secs(seconds.into())),
            None => PinSaid::Wrong("Wrong PIN"),
        };
        self.ask_step_again(PinStep::Current, said, window, cx);
    }

    /// Empties `step`'s field and asks for it again, saying why.
    pub(super) fn ask_step_again(
        &mut self,
        step: PinStep,
        said: PinSaid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = self.pin_page() else {
            return;
        };
        let field = self.pin_field(step).clone();
        field.update(cx, |field, cx| field.clear(cx));
        self.show_pin_step(PinPage { step, said, ..page }, window, cx);
        self.buzz(haptics::FAILURE, cx);
        self.unsay_page(page.id, cx);
    }

    /// Takes back what was said after a while, or counts a wait down.
    fn unsay_page(&mut self, id: u64, cx: &mut Context<Self>) {
        let waits = move |view: &Self| {
            matches!(view.asking_page(id), Some(PinPage { said: PinSaid::Wait(until), .. })
                if until > Instant::now())
        };
        let first = if waits(self) {
            Duration::from_secs(1)
        } else {
            ERROR
        };
        self.lock.later = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(first).await;
            while this
                .update(cx, |view, cx| {
                    cx.notify();
                    waits(view)
                })
                .unwrap_or(false)
            {
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
            let _ = this.update(cx, |view, cx| {
                if let Some((Dialog::PinPage(page), _)) = &mut view.dialog
                    && page.id == id
                {
                    page.said = PinSaid::Nothing;
                    cx.notify();
                }
            });
        }));
    }

    /// The page over everything else, coming in or leaving.
    pub(super) fn pin_page_layer(
        &self,
        size: Size<Pixels>,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let page = |each: &Option<(Dialog, Tween)>| match each {
            Some((Dialog::PinPage(page), tween)) => Some((*page, *tween)),
            _ => None,
        };
        let moved = |tween: Tween, comes: bool, page: PinPage| {
            let millis = fade(&Dialog::PinPage(page), comes);
            decelerate(tween.segment(0, millis).progress(now))
        };
        let (page, there, live) = if let Some((page, tween)) = page(&self.dialog) {
            (page, moved(tween, true, page), true)
        } else {
            let (page, tween) = page(&self.closing)?;
            (page, 1.0 - moved(tween, false, page), false)
        };
        let room = f32::max(self.keyboard.height(now), GESTURE_INSET);
        let away = dp(COMES_FROM * (1.0 - there));
        Some(
            self.setup_page("pin-page")
                .left(away)
                .right(-away)
                .opacity(there)
                .pb(px(room))
                .child(self.pin_page_body(page, live, !upright(size), cx)),
        )
    }

    fn pin_page_body(&self, page: PinPage, live: bool, wide: bool, cx: &mut Context<Self>) -> Div {
        let field = self.pin_field(page.step);
        let typed = !field.read(cx).text().is_empty();
        let (title, said) = page_words(page, typed);
        let confirms = matches!(page.step, PinStep::Current | PinStep::Password);
        let handle = field.focus_handle(cx);
        let line = div()
            .when(confirms, |line| line.w(dp(208.)))
            .when(!confirms, |line| line.w_full())
            .h(dp(if confirms { 52. } else { 43. }))
            .flex()
            .items_center()
            .border_b(dp(2.))
            .border_color(solid(self.look.accent_text))
            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                window.focus(&handle, cx)
            })
            .child(field.clone());
        let wrong = div()
            .min_h(dp(24.))
            .pt(dp(8.))
            .text_center()
            .text_size(sp(14.))
            .text_color(solid(self.look.palette.error))
            .child(page_error(page.said));
        let content = div()
            .flex_1()
            .min_h_0()
            .px(dp(24.))
            .flex()
            .flex_col()
            .items_center()
            .when(confirms || wide, |content| content.justify_center())
            .when(!confirms && !wide, |content| content.pt(dp(75.)))
            .child(line)
            .child(wrong);
        // The two PINs' pages have buttons; the others go on with Enter.
        let foot = (!confirms).then(|| {
            let ready = live && self.pin_ready(page, cx);
            let clear = (page.step == PinStep::New || typed).then(|| {
                self.setup_button("pin-clear", "Clear", false, live, cx, |this, _, cx| {
                    if let Some(page) = this.pin_page() {
                        let field = this.pin_field(page.step).clone();
                        field.update(cx, |field, cx| field.clear(cx));
                    }
                })
            });
            let label = if page.step == PinStep::New {
                "Next"
            } else {
                "Confirm"
            };
            let next = self.setup_button("pin-next", label, true, ready, cx, |this, window, cx| {
                this.submit_pin_page(window, cx)
            });
            self.setup_foot(clear, Some(next))
        });
        let said = said.map(|said| {
            div()
                .flex_none()
                .px(dp(24.))
                .pt(dp(if confirms { 6. } else { 18. }))
                .text_size(sp(14.))
                .child(say(said))
        });
        let head = div()
            .flex_none()
            .when(wide, |head| head.w_1_2())
            .child(self.setup_header(title, None, false, wide))
            .children(said);
        let rest = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(content)
            .children(foot);
        div()
            .size_full()
            .flex()
            .when(!wide, |body| body.flex_col())
            .child(head)
            .child(rest)
    }

    /// An opaque page over everything, as Android's setup pages.
    pub(super) fn setup_page(&self, id: &'static str) -> Stateful<Div> {
        div()
            .id(id)
            .occlude()
            .absolute()
            .top_0()
            .bottom_0()
            .bg(solid(self.look.palette.canvas))
    }

    /// A lock, the title and what stands under it, from the left; nearer the
    /// top of a `wide` window.
    pub(super) fn setup_header(
        &self,
        title: impl Into<SharedString>,
        said: Option<SharedString>,
        wrong: bool,
        wide: bool,
    ) -> Div {
        let ink = if wrong {
            self.look.palette.error
        } else {
            self.look.palette.foreground
        };
        div()
            .flex_none()
            .px(dp(24.))
            // From the top of the screen; the window starts under its bar.
            .pt(if wide {
                dp(24.)
            } else {
                dp(109.) - px(mobile::STATUS_STRIP)
            })
            .child(icon(
                Icon::LockOutline,
                dp(32.),
                solid(self.look.accent_text),
            ))
            .child(div().pt(dp(16.)).text_size(sp(24.)).child(say(title)))
            .children(said.map(|said| {
                div()
                    .pt(dp(6.))
                    .text_size(sp(14.))
                    .text_color(solid(ink))
                    .child(say(said))
            }))
    }

    /// The buttons at the foot of a page, one at each side.
    pub(super) fn setup_foot(
        &self,
        left: Option<Stateful<Div>>,
        right: Option<Stateful<Div>>,
    ) -> Div {
        div()
            .flex_none()
            .h(dp(72.))
            .px(dp(24.))
            .flex()
            .items_center()
            .justify_between()
            .child(div().children(left))
            .child(div().children(right))
    }

    /// One of them: filled for what goes on, else only its word.
    pub(super) fn setup_button(
        &self,
        id: &'static str,
        label: &'static str,
        filled: bool,
        live: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let (fill, ink) = match (filled, live) {
            (true, true) => (
                Some(solid(self.look.accent_text)),
                solid(self.look.palette.canvas),
            ),
            (true, false) => (
                Some(color(self.look.palette.foreground, 0.12)),
                color(self.look.palette.foreground, 0.38),
            ),
            (false, _) => (None, solid(self.look.accent_text)),
        };
        let button = div()
            .id(id)
            .h(dp(36.))
            .flex()
            .items_center()
            .rounded(dp(2.))
            .text_size(sp(14.))
            .font_weight(weight(FontWeight::MEDIUM))
            .text_color(ink)
            .when_some(fill, |button, fill| button.px(dp(20.)).bg(fill))
            .child(say(label).to_uppercase());
        if live {
            self.pressable(button, cx, action)
        } else {
            button
        }
    }
}

/// The title of `page`, and what stands under it. That two PINs differ is
/// said until something is `typed`.
fn page_words(page: PinPage, typed: bool) -> (&'static str, Option<SharedString>) {
    match page.step {
        PinStep::Current => (
            "Enter your device PIN",
            Some("Your PIN verifies it's you".into()),
        ),
        PinStep::New => (
            if page.goal == (PinGoal::Set { fingers: true }) {
                "To use fingerprint, set PIN"
            } else {
                "Set a PIN"
            },
            Some(
                "PIN must be at least 4 digits, but a 6-digit PIN is recommended for added security"
                    .into(),
            ),
        ),
        PinStep::Again if page.said == PinSaid::Differs && !typed => ("PINs don't match", None),
        PinStep::Again => ("Re-enter your PIN", None),
        PinStep::Password => (
            "Enter your account password",
            Some("Larks needs it to set your first PIN".into()),
        ),
    }
}

fn page_error(said: PinSaid) -> SharedString {
    match said {
        PinSaid::Nothing | PinSaid::Differs => "".into(),
        PinSaid::Wrong(why) => say(why),
        PinSaid::Wait(until) => {
            let left = until.saturating_duration_since(Instant::now());
            let count = left.as_millis().div_ceil(1000).max(1).to_string();
            fill(
                "Too many incorrect attempts. Try again in {count} seconds.",
                &[("count", &count)],
            )
            .into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(goal: PinGoal) -> Vec<PinStep> {
        std::iter::successors(Some(goal.first()), |step| goal.after(*step)).collect()
    }

    #[test]
    fn each_goal_asks_for_what_it_needs() {
        use PinStep::*;
        assert_eq!(steps(PinGoal::Fingers), [Current]);
        assert_eq!(steps(PinGoal::Change), [Current, New, Again]);
        let set = PinGoal::Set { fingers: false };
        assert_eq!(steps(set), [New, Again, Password]);
    }

    #[test]
    fn a_wait_counts_whole_seconds_down() {
        let said = page_error(PinSaid::Wait(Instant::now() + Duration::from_millis(1500)));
        assert!(said.contains('2'), "{said}");
        assert_eq!(page_error(PinSaid::Differs), SharedString::from(""));
    }
}
