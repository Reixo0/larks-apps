//! Android's sheet that asks who is there (SystemUI's BiometricPrompt): a
//! finger on the sensor when one is enrolled, else the lock PIN on the
//! sheet's own keys. It holds the PIN only while it is typed.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use gpui::{
    AppContext, Context, DispatchPhase, Div, FontWeight, Image, ImageFormat, KeyDownEvent,
    MouseButton, Pixels, SharedString, Size, Stateful, Task, TouchEvent, TouchId, TouchPhase,
    Window, canvas, div, img, prelude::*, px,
};
use larks_look::mobile::{self, GESTURE_INSET};
use larks_look::words::fill;
use larks_look::{Appearance, Tween, decelerate, lerp};
use larks_look_gpui::{Icon, dp, icon, say, solid, sp, weight};

use super::dialogs::fade;
use super::digits;
use super::verify_mark::{self, Inks, Shown};
use super::{Behind, Dialog, Settings};
use crate::catalog::FINGERPRINT_APPS;
use crate::fingerprint::{self, Scan};
use crate::haptics::{self, Steps};
use crate::lock::{self, Checked};

/// Settings' own icon, over the title.
static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let bytes = include_bytes!("../logo.png").to_vec();
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes))
});

/// The sheet's sizes, dp, measured on Android 17: its corners, the keys and
/// the gaps between them, which shrink together, and the mark without a
/// sensor to sit on.
const CORNER: f32 = 28.0;
const KEY: f32 = 84.0;
const KEY_ACROSS: f32 = 14.0;
const KEY_DOWN: f32 = 8.0;
const MARK: f32 = 82.0;
/// The panel's widest, dp, at the side of a wide window.
const WIDEST: f32 = 661.0;
/// The refusal, the dots and the gaps over the keys, dp.
const OVER_KEYS: f32 = 16.0 + 30.0 + 16.0 + 14.0 * LINE;
/// What the keys and what is over them take of an upright window's height.
const KEYS_SHARE: f32 = 0.4407;
/// Around the sheet's content, dp.
const FINGER_TOP: f32 = 24.0;
const FINGER_GAP: f32 = 48.0;
const PIN_TOP: f32 = 48.0;
const PIN_BOTTOM: f32 = 96.0;
/// How far the sheet slides, dp (biometric_dialog_animation_translation_offset).
const SLIDE: f32 = 350.0;
/// From the finger to the PIN, ms: one goes, the sheet grows, the other comes.
const GO: u64 = 130;
const GROW: u64 = 270;
const COME: u64 = 130;
/// A key's answer to a press and to letting go, ms (PinBouncer).
const PRESS: u64 = 100;
const RELEASE: u64 = 420;
/// The click GPUI makes of a finger's touch follows the touch at once.
const CLICK_AFTER: Duration = Duration::from_millis(50);

const VERIFIES: &str = "Your PIN verifies it's you";
const LONGEST: usize = 16;
/// Android's line of text, times its size.
const LINE: f32 = 1.17;
/// How long a refusal stays (biometric_dialog's 3 s), and one on the sensor.
const ERROR: Duration = Duration::from_secs(3);
const REFUSAL: Duration = Duration::from_secs(2);
/// How long the tick shows before what is behind opens.
const MATCHED: Duration = Duration::from_millis(500);
/// Android's lockout: this many refused fingers, for this long.
const FINGERS: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Touch {
    Waiting,
    Refused,
    Again,
    Matched,
}

impl Touch {
    fn shown(self) -> Shown {
        match self {
            Touch::Waiting => Shown::Finger,
            Touch::Refused | Touch::Again => Shown::Refused,
            Touch::Matched => Shown::Matched,
        }
    }
}

/// How far a key is pressed. A short tap still presses it whole.
#[derive(Clone, Copy)]
struct Press {
    down: Tween,
    up: Option<Tween>,
    /// The finger on it; None for the mouse.
    finger: Option<TouchId>,
}

impl Press {
    fn at(&self, now: Instant) -> f32 {
        let left = self.up.map_or(0.0, |up| decelerate(up.progress(now)));
        self.down.progress(now) * (1.0 - left)
    }

    fn moving(&self, now: Instant) -> bool {
        self.down.running(now) || self.up.is_some_and(|up| up.running(now))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Finger(Touch),
    Pin,
}

/// What stands over the PIN's dots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    Nothing,
    Wrong,
    /// Too many wrong PINs: none is taken until then.
    Wait(Instant),
    /// Too many fingers.
    TooMany,
}

pub(super) struct Verify {
    /// Answers for a question that is gone are dropped by it.
    id: u64,
    behind: Behind,
    step: Step,
    /// When the finger made way for the PIN, if it did.
    stepped: Option<Tween>,
    /// The mark's last change.
    mark: (Shown, Shown, Tween),
    keys: Vec<(&'static str, Press)>,
    /// When a finger last left the sheet.
    lifted: Option<Instant>,
    pin: String,
    said: Said,
    checking: bool,
    /// Reads fingers while this lives.
    scan: Option<Task<()>>,
    /// Takes back what was said, or opens what is behind.
    later: Option<Task<()>>,
}

impl Verify {
    fn pressed(&self, id: &str, now: Instant) -> f32 {
        self.keys
            .iter()
            .find(|(key, _)| *key == id)
            .map_or(0.0, |(_, press)| press.at(now))
    }

    /// Whether `finger` holds the key `id`; None is the mouse.
    fn holds(&self, id: &str, finger: Option<TouchId>) -> bool {
        self.keys
            .iter()
            .any(|(key, press)| *key == id && press.finger == finger && press.up.is_none())
    }

    /// Whether what looks like the mouse is a finger that just lifted.
    fn just_lifted(&self, now: Instant) -> bool {
        self.lifted
            .is_some_and(|at| now.saturating_duration_since(at) < CLICK_AFTER)
    }

    pub(super) fn animating(&self, now: Instant) -> bool {
        self.stepped
            .is_some_and(|tween| tween.segment(0, GO + GROW + COME).running(now))
            || self.mark.2.running(now)
            || self.keys.iter().any(|(_, press)| press.moving(now))
    }

    fn touched(&mut self, touch: Touch, tween: Tween) {
        let (before, after) = (self.mark.1, touch.shown());
        self.step = Step::Finger(touch);
        if before != after {
            self.mark = (before, after, tween);
        }
    }
}

/// Counts a refused finger. After the fifth in a row none is taken for a
/// while, and the count starts over.
fn count_refused((count, until): (u32, Option<Instant>), now: Instant) -> (u32, Option<Instant>) {
    if count + 1 >= FINGERS {
        (0, Some(now + LOCKOUT))
    } else {
        (count + 1, until)
    }
}

/// Whether a finger is asked for first.
fn finger_first(enrolled: bool, upright: bool, until: Option<Instant>, now: Instant) -> bool {
    enrolled && upright && until.is_none_or(|until| now >= until)
}

/// How much of their full size the keys have, with `room` dp for them and
/// what is over them.
fn key_scale(room: f32) -> f32 {
    ((room - OVER_KEYS) / (4.0 * KEY + 3.0 * KEY_DOWN)).clamp(0.4, 1.0)
}

/// The header's height, dp: the logo, the name and the title, and a line
/// under it on the PIN's sheet.
fn header_height(said: bool) -> f32 {
    let line = if said { 16.0 + 14.0 * LINE } else { 0.0 };
    32.0 + 8.0 + 14.0 * LINE + 16.0 + 24.0 * LINE + line
}

/// The PIN sheet's height, dp, in an upright window `height` dp tall.
fn pin_height(height: f32) -> f32 {
    let keys = (4.0 * KEY + 3.0 * KEY_DOWN) * key_scale(height * KEYS_SHARE);
    PIN_TOP + header_height(true) + 16.0 + OVER_KEYS + keys + PIN_BOTTOM
}

/// How strongly the finger's part shows `millis` after the PIN was chosen,
/// how far the sheet has grown, and how strongly the PIN's part shows.
fn stepping(stepped: Tween, now: Instant) -> (f32, f32, f32) {
    (
        1.0 - stepped.segment(0, GO).progress(now),
        decelerate(stepped.segment(GO, GROW).progress(now)),
        stepped.segment(GO + GROW, COME).progress(now),
    )
}

/// The screen's height, dp: the window starts under the status bar.
fn screen(height: f32) -> f32 {
    (height + mobile::STATUS_STRIP) / mobile::DP
}

pub(super) fn upright(size: Size<Pixels>) -> bool {
    size.height > size.width
}

impl Settings {
    /// Asks who is there before what is `behind` it.
    pub(super) fn ask_verify(
        &mut self,
        behind: Behind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let enrolled = cx.background_spawn(fingerprint::enrolled()).await;
            let enrolled = enrolled.is_some_and(|fingers| !fingers.is_empty());
            let _ = this.update_in(cx, |view, window, cx| {
                if view.dialog.is_some() {
                    return;
                }
                let upright = upright(window.viewport_size());
                let until = view.refused.1;
                let allowed = view.on(&FINGERPRINT_APPS);
                let finger = allowed && finger_first(enrolled, upright, until, Instant::now());
                view.show_verify(behind, finger, window, cx);
            });
        })
        .detach();
    }

    fn show_verify(
        &mut self,
        behind: Behind,
        finger: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        static ASKED: AtomicU64 = AtomicU64::new(0);
        let id = ASKED.fetch_add(1, Ordering::Relaxed);
        self.verify = Some(Verify {
            id,
            behind,
            step: if finger {
                Step::Finger(Touch::Waiting)
            } else {
                Step::Pin
            },
            stepped: None,
            mark: (Shown::Finger, Shown::Finger, self.look.tween(0)),
            keys: Vec::new(),
            lifted: None,
            pin: String::new(),
            said: Said::Nothing,
            checking: false,
            scan: finger.then(|| Self::scan(id, window, cx)),
            later: None,
        });
        self.closing = None;
        self.show(Dialog::Verify, cx);
        // The keys are the sheet's: no field, no keyboard.
        window.focus(&self.focus_handle, cx);
    }

    fn scan(id: u64, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        let (events, scans) = async_channel::unbounded();
        let reader = cx.background_spawn(fingerprint::scan(events));
        cx.spawn_in(window, async move |this, cx| {
            // Let go with this task.
            let _reader = reader;
            while let Ok(scan) = scans.recv().await {
                let told =
                    this.update_in(cx, |view, window, cx| view.scanned(id, scan, window, cx));
                if told.is_err() {
                    return;
                }
            }
        })
    }

    /// The question shown now, if it is still the one numbered `id`.
    fn asking(&mut self, id: u64) -> Option<&mut Verify> {
        if !matches!(self.dialog, Some((Dialog::Verify, _))) {
            return None;
        }
        self.verify.as_mut().filter(|verify| verify.id == id)
    }

    /// Lets the reader go and forgets the PIN; the sheet may still slide out.
    pub(super) fn stop_verify(&mut self) {
        if let Some(verify) = &mut self.verify {
            verify.scan = None;
            verify.later = None;
            verify.pin.clear();
        }
    }

    /// Runs `then` on the question numbered `id` after a while.
    fn verify_later(
        &mut self,
        id: u64,
        wait: Duration,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let task = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |view, window, cx| {
                if view.asking(id).is_some() {
                    then(view, window, cx);
                    cx.notify();
                }
            });
        });
        if let Some(verify) = self.asking(id) {
            verify.later = Some(task);
        }
    }

    /// Goes from the finger to the PIN.
    fn use_pin(&mut self, said: Said, cx: &mut Context<Self>) {
        let stepped = self.look.tween(0);
        if let Some(verify) = &mut self.verify {
            verify.scan = None;
            verify.later = None;
            verify.step = Step::Pin;
            verify.stepped = Some(stepped);
            verify.said = said;
        }
        cx.notify();
    }

    /// The sensor's place is known only in an upright window.
    pub(super) fn keep_verify_upright(&mut self, size: Size<Pixels>) {
        if let Some(verify) = &mut self.verify
            && matches!(verify.step, Step::Finger(_))
            && !upright(size)
        {
            verify.scan = None;
            verify.later = None;
            verify.step = Step::Pin;
        }
    }

    fn scanned(&mut self, id: u64, scan: Scan, window: &mut Window, cx: &mut Context<Self>) {
        let change = self.look.tween(verify_mark::CHANGE);
        let Some(verify) = self.asking(id) else {
            return;
        };
        if !matches!(verify.step, Step::Finger(_)) {
            return;
        }
        match scan {
            Scan::Match => {
                verify.touched(Touch::Matched, change);
                self.refused = (0, None);
                self.buzz(haptics::SUCCESS, cx);
                self.verify_later(id, MATCHED, Self::verified, window, cx);
            }
            Scan::NoMatch | Scan::Again => {
                let touch = if scan == Scan::NoMatch {
                    Touch::Refused
                } else {
                    Touch::Again
                };
                verify.touched(touch, change);
                self.buzz(haptics::FAILURE, cx);
                if scan == Scan::NoMatch {
                    self.refused = count_refused(self.refused, Instant::now());
                    if self.refused.1.is_some_and(|until| until > Instant::now()) {
                        self.use_pin(Said::TooMany, cx);
                        return self.unsay_later(id, window, cx);
                    }
                }
                let back = |view: &mut Self, _: &mut Window, _: &mut Context<Self>| {
                    let change = view.look.tween(verify_mark::CHANGE);
                    if let Some(verify) = &mut view.verify
                        && matches!(verify.step, Step::Finger(_))
                    {
                        verify.touched(Touch::Waiting, change);
                    }
                };
                self.verify_later(id, REFUSAL, back, window, cx);
            }
            Scan::Unavailable => self.use_pin(Said::Nothing, cx),
            Scan::Locked => self.dismiss(window, cx),
        }
        cx.notify();
    }

    fn unsay_later(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let unsay = |view: &mut Self, _: &mut Window, _: &mut Context<Self>| {
            if let Some(verify) = &mut view.verify {
                verify.said = Said::Nothing;
            }
        };
        self.verify_later(id, ERROR, unsay, window, cx);
    }

    /// Counts the seconds down until PINs are taken again.
    fn wait_down(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let tick = |view: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let Some(verify) = &mut view.verify else {
                return;
            };
            let id = verify.id;
            match verify.said {
                Said::Wait(until) if until > Instant::now() => view.wait_down(id, window, cx),
                _ => verify.said = Said::Nothing,
            }
        };
        self.verify_later(id, Duration::from_secs(1), tick, window, cx);
    }

    /// It is them: closes the sheet and opens what is behind.
    fn verified(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let behind = self.verify.as_ref().map(|verify| verify.behind.clone());
        self.dismiss(window, cx);
        match behind {
            Some(Behind::Share(id)) => self.share_network(id, window, cx),
            None => {}
        }
    }

    /// The PIN was wrong, or none is taken for `seconds`.
    fn sheet_refused(&mut self, seconds: Option<u32>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(verify) = &mut self.verify else {
            return;
        };
        let id = verify.id;
        verify.checking = false;
        verify.pin.clear();
        match seconds {
            Some(seconds) => {
                verify.said = Said::Wait(Instant::now() + Duration::from_secs(seconds.into()));
                self.wait_down(id, window, cx);
            }
            None => {
                verify.said = Said::Wrong;
                self.unsay_later(id, window, cx);
            }
        }
        self.buzz(haptics::FAILURE, cx);
        cx.notify();
    }

    /// Checks the PIN typed. The lock's own limit on wrong ones holds here.
    pub(super) fn submit_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(verify) = &mut self.verify else {
            return;
        };
        let waits = matches!(verify.said, Said::Wait(until) if until > Instant::now());
        if verify.step != Step::Pin || verify.checking || verify.pin.is_empty() || waits {
            return;
        }
        verify.checking = true;
        let (id, pin) = (verify.id, verify.pin.clone());
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let checked = cx
                .background_spawn(async move { lock::check_pin(&pin) })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                let Some(verify) = view.asking(id) else {
                    return;
                };
                verify.checking = false;
                match checked {
                    Checked::Right => {
                        view.refused = (0, None);
                        view.verified(window, cx);
                    }
                    Checked::Wrong => view.sheet_refused(None, window, cx),
                    Checked::Wait(seconds) => view.sheet_refused(Some(seconds), window, cx),
                    Checked::Failed => {
                        view.dismiss(window, cx);
                        view.note("The PIN cannot be checked now", cx);
                    }
                }
            });
        })
        .detach();
    }

    /// A digit, or none to take the last one back.
    fn type_pin(&mut self, digit: Option<char>, cx: &mut Context<Self>) {
        let Some(verify) = &mut self.verify else {
            return;
        };
        if verify.step != Step::Pin || verify.checking {
            return;
        }
        match digit {
            Some(digit) if verify.pin.len() < LONGEST => verify.pin.push(digit),
            Some(_) => return,
            None if verify.pin.pop().is_none() => return,
            None => {}
        }
        self.buzz(haptics::KEY, cx);
        cx.notify();
    }

    /// A real keyboard types the PIN too.
    pub(super) fn verify_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.dialog, Some((Dialog::Verify, _))) {
            return;
        }
        match event.keystroke.key.as_str() {
            "backspace" => self.type_pin(None, cx),
            "enter" => self.submit_pin(window, cx),
            key => {
                let mut typed = key.chars();
                match (typed.next(), typed.next()) {
                    (Some(digit), None) if digit.is_ascii_digit() => self.type_pin(Some(digit), cx),
                    _ => return,
                }
            }
        }
        cx.stop_propagation();
    }

    pub(super) fn buzz(&self, steps: Steps, cx: &mut Context<Self>) {
        let on = |path| self.kept(path).and_then(serde_json::Value::as_bool) != Some(false);
        if on("sound.vibration") && on("sound.touchVibration") {
            cx.background_spawn(async move { haptics::play(steps) })
                .detach();
        }
    }

    /// The sheet, over the dimmed page, sliding in or out; at the side of a
    /// wide window.
    pub(super) fn verify_sheet(
        &self,
        size: Size<Pixels>,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let verify = self.verify.as_ref()?;
        let verifies = |each: &Option<(Dialog, Tween)>| {
            each.as_ref()
                .filter(|(dialog, _)| matches!(dialog, Dialog::Verify))
                .map(|(_, tween)| *tween)
        };
        let there = if let Some(shown) = verifies(&self.dialog) {
            decelerate(shown.segment(0, fade(&Dialog::Verify, true)).progress(now))
        } else {
            let left = verifies(&self.closing)?;
            1.0 - decelerate(left.segment(0, fade(&Dialog::Verify, false)).progress(now))
        };
        let window = (f32::from(size.width), f32::from(size.height));
        let tall = upright(size);
        let part = |part: Div, there: f32| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .opacity(there)
                .child(part)
        };
        let sheet = div()
            .id("verify")
            .occlude()
            .relative()
            .bg(solid(self.look.sheet))
            .line_height(gpui::relative(LINE))
            .on_click(|_, _, cx| cx.stop_propagation());
        let place = div()
            .id("verify-place")
            .absolute()
            .left_0()
            .right_0()
            .top(dp(SLIDE * (1.0 - there)))
            .bottom(-dp(SLIDE * (1.0 - there)))
            .opacity(there)
            .flex();
        if !tall {
            return Some(
                place.justify_end().child(
                    sheet
                        .h_full()
                        .w(px(window.0.min(mobile::dp(WIDEST))))
                        .rounded_l(dp(CORNER))
                        .child(self.pin_step_wide(verify, window.1, cx)),
                ),
            );
        }
        let sheet = sheet.w_full().rounded_t(dp(CORNER));
        let sheet = match (verify.step, verify.stepped) {
            (Step::Finger(touch), _) => {
                let step = self.finger_step(verify, touch, window, now, cx);
                sheet.child(step).child(self.verify_close(24., 24., cx))
            }
            (Step::Pin, Some(stepped)) if stepped.segment(0, GO + GROW + COME).running(now) => {
                let (goes, grown, comes) = stepping(stepped, now);
                let from = self.finger_height(window);
                let to = mobile::dp(pin_height(screen(window.1)));
                let within = if goes > 0.0 {
                    part(
                        self.finger_step(verify, Touch::Waiting, window, now, cx),
                        goes,
                    )
                } else {
                    part(self.pin_step(verify, window.1, now, cx), comes)
                };
                let close = self.verify_close(lerp(24., 37., grown), lerp(24., 20., grown), cx);
                sheet
                    .h(px(lerp(from, to, grown)))
                    .overflow_hidden()
                    .child(within)
                    .child(close)
            }
            (Step::Pin, _) => sheet
                .child(self.pin_step(verify, window.1, now, cx))
                .child(self.verify_close(37., 20., cx)),
        };
        Some(place.flex_col().justify_end().child(sheet))
    }

    /// The round X, `top` and `right` dp from the sheet's corner.
    fn verify_close(&self, top: f32, right: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let close = div()
            .id("verify-close")
            .absolute()
            .top(dp(top))
            .right(dp(right))
            .size(dp(40.))
            .rounded_full()
            .bg(solid(self.look.key))
            .flex()
            .items_center()
            .justify_center()
            .child(icon(
                Icon::Close,
                dp(24.),
                solid(self.look.palette.secondary),
            ));
        self.pressable(close, cx, |this, window, cx| this.dismiss(window, cx))
    }

    /// Settings' icon and name, the title, and what stands under it; from
    /// the left with the name beside the icon where the window is `wide`.
    fn verify_header(&self, said: Option<&'static str>, wide: bool) -> Div {
        let name = div()
            .text_size(sp(14.))
            .font_weight(weight(FontWeight::MEDIUM))
            .text_color(solid(self.look.palette.secondary))
            .child(say("Settings"));
        let logo = img(LOGO.clone()).size(dp(32.));
        let top = div().flex().items_center();
        let top = if wide {
            top.gap(dp(16.))
        } else {
            top.flex_col().gap(dp(8.))
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .when(!wide, |header| header.items_center().text_center())
            .child(top.child(logo).child(name))
            .child(
                div()
                    .pt(dp(16.))
                    .text_size(sp(24.))
                    .child(say("Verify it's you")),
            )
            .children(said.map(|said| {
                div()
                    .pt(dp(if wide { 8. } else { 16. }))
                    .text_size(sp(14.))
                    .child(say(said))
            }))
    }

    /// The mark's middle and side: on the sensor, as wide as it.
    fn mark_place(window: (f32, f32)) -> (f32, f32) {
        fingerprint::sensor().map_or((window.1 * 0.75, mobile::dp(MARK)), |sensor| {
            let [_, top, width, height] = sensor.place(window);
            (top + height / 2.0, width)
        })
    }

    /// The finger sheet's height, which puts the mark on the sensor.
    fn finger_height(&self, window: (f32, f32)) -> f32 {
        let (centre, side) = Self::mark_place(window);
        window.1 - centre + side / 2.0 + mobile::dp(FINGER_TOP + header_height(false) + FINGER_GAP)
    }

    fn finger_step(
        &self,
        verify: &Verify,
        touch: Touch,
        window: (f32, f32),
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Div {
        let (centre, side) = Self::mark_place(window);
        let palette = &self.look.palette;
        let (said, ink) = match touch {
            Touch::Waiting => ("Touch the fingerprint sensor", palette.foreground),
            Touch::Refused => ("Not recognized", palette.error),
            Touch::Again => ("Press firmly on the sensor", palette.error),
            Touch::Matched => ("", palette.foreground),
        };
        let inks = Inks {
            disc: solid(self.look.accent_text),
            lines: solid(self.look.sheet),
            refused: solid(palette.error),
            // SettingsLib's green 200 in the dark, its green 600 in the light.
            matched: solid(match self.look.appearance {
                Appearance::Dark => 0xa5d8b3,
                Appearance::Light => 0x1e8e3e,
            }),
        };
        let (from, to, tween) = verify.mark;
        let millis = tween.progress(now) * verify_mark::CHANGE as f32;
        let pin = div()
            .id("use-pin")
            .absolute()
            .left(dp(24.))
            .bottom(dp(32.))
            .h(dp(48.))
            .px(dp(19.))
            .flex()
            .items_center()
            .rounded_full()
            .text_size(sp(14.))
            .font_weight(weight(FontWeight::MEDIUM))
            .text_color(solid(self.look.accent_text))
            .child(say("Use PIN"));
        let pin = self.pressable(pin, cx, |this, _, cx| this.use_pin(Said::Nothing, cx));
        div()
            .child(
                div()
                    .px(dp(24.))
                    .pt(dp(FINGER_TOP))
                    .pb(dp(FINGER_GAP))
                    .child(self.verify_header(None, false)),
            )
            .child(
                div()
                    .relative()
                    .h(px(window.1 - centre + side / 2.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(verify_mark::mark(px(side), (from, to), millis, inks))
                    .child(
                        div()
                            .pt(dp(24.))
                            .text_size(sp(14.))
                            .text_color(solid(ink))
                            .child(say(said)),
                    )
                    .children((touch != Touch::Matched).then_some(pin)),
            )
    }

    fn pin_step(&self, verify: &Verify, height: f32, now: Instant, cx: &mut Context<Self>) -> Div {
        let scale = key_scale(screen(height) * KEYS_SHARE);
        div()
            .px(dp(24.))
            .pt(dp(PIN_TOP))
            .pb(dp(PIN_BOTTOM))
            .flex()
            .flex_col()
            .items_center()
            .gap(dp(16.))
            .child(self.verify_header(Some(VERIFIES), false))
            .child(self.pin_pad(verify, scale, now, cx))
    }

    /// Sideways, the keys stand beside the title.
    fn pin_step_wide(&self, verify: &Verify, height: f32, cx: &mut Context<Self>) -> Div {
        let scale = key_scale((height - GESTURE_INSET) / mobile::DP - 48.0);
        div()
            .size_full()
            .p(dp(24.))
            .pb(px(GESTURE_INSET) + dp(24.))
            .flex()
            .gap(dp(24.))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .child(self.verify_header(Some(VERIFIES), true))
                    .child(self.verify_close(0., 0., cx)),
            )
            .child(div().flex_1().flex().justify_center().child(self.pin_pad(
                verify,
                scale,
                Instant::now(),
                cx,
            )))
    }

    fn pin_said(said: Said) -> SharedString {
        match said {
            Said::Nothing => "".into(),
            Said::Wrong => say("Wrong PIN"),
            Said::TooMany => say("Too many attempts. Use screen lock instead."),
            Said::Wait(until) => {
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

    fn pin_pad(&self, verify: &Verify, scale: f32, now: Instant, cx: &mut Context<Self>) -> Div {
        let dots = (0..verify.pin.len()).map(|_| {
            div()
                .size(dp(16.))
                .rounded_full()
                .bg(solid(self.look.accent_text))
        });
        let row = || div().flex().gap(dp(KEY_ACROSS * scale));
        let digit = |name: &'static str, cx: &mut Context<Self>| {
            let pressed = verify.pressed(name, now);
            let ink = larks_look::lerp_rgb(
                self.look.palette.foreground,
                self.look.on_container,
                pressed,
            );
            let number = name.parse().unwrap_or(0);
            let face = digits::digit(number, dp(32. * scale), pressed, solid(ink));
            self.pin_key(verify, name, scale, self.look.key, now, cx)
                .child(face)
        };
        let ink = solid(self.look.on_container);
        let mark = dp(40. * scale);
        let delete = self
            .pin_key(verify, "pin-delete", scale, self.look.container, now, cx)
            .child(icon(Icon::PinDelete, mark, ink));
        let enter = self
            .pin_key(verify, "pin-enter", scale, self.look.container, now, cx)
            .child(icon(Icon::PinEnter, mark, ink));
        let mut keys = div().flex().flex_col().gap(dp(KEY_DOWN * scale));
        for three in [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"]] {
            keys = keys.child(row().children(three.map(|each| digit(each, cx))));
        }
        let zero = digit("0", cx);
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .min_h(dp(14. * LINE))
                    .mb(dp(16.))
                    .text_center()
                    .text_size(sp(14.))
                    .text_color(solid(self.look.palette.error))
                    .child(Self::pin_said(verify.said)),
            )
            .child(
                div()
                    .h(dp(30.))
                    .mb(dp(16.))
                    .flex()
                    .items_center()
                    // Sixteen digits still fit over the keys.
                    .gap(dp(if verify.pin.len() > 10 { 6. } else { 16. }))
                    .children(dots),
            )
            .child(keys.child(row().child(delete).child(zero).child(enter)))
    }

    /// A round key, squarer and brighter while pressed. Fingers press it by
    /// their raw touches: GPUI tells of a tap only once it is over.
    fn pin_key(
        &self,
        verify: &Verify,
        id: &'static str,
        scale: f32,
        fill: u32,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let live = !verify.checking;
        let pressed = verify.pressed(id, now);
        let side = KEY * scale;
        let this = cx.entity().downgrade();
        let touches = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                window.on_mouse_event(move |event: &TouchEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        let inside = bounds.contains(&event.position);
                        let _ = this.update(cx, |view, cx| {
                            view.key_touched(id, inside, event, window, cx)
                        });
                    }
                });
            },
        )
        .absolute()
        .size_full();
        let up = move |this: &mut Self,
                       _: &gpui::MouseUpEvent,
                       _: &mut Window,
                       cx: &mut Context<Self>| { this.key_up(id, None, cx) };
        div()
            .id(id)
            .relative()
            .size(dp(side))
            .rounded(dp(side * lerp(0.5, 0.25, pressed)))
            .bg(solid(larks_look::lerp_rgb(
                fill,
                self.look.container,
                pressed,
            )))
            .flex()
            .items_center()
            .justify_center()
            .when(!live, |key| key.opacity(0.38))
            .when(live, |key| key.cursor_pointer())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    let now = Instant::now();
                    if this.verify.as_ref().is_some_and(|it| !it.just_lifted(now)) {
                        this.key_down(id, None, cx)
                    }
                }),
            )
            .on_mouse_up_out(MouseButton::Left, cx.listener(up))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                let now = Instant::now();
                this.key_up(id, None, cx);
                if this.verify.as_ref().is_some_and(|it| !it.just_lifted(now)) {
                    this.press_key(id, window, cx)
                }
            }))
            .child(touches)
    }

    /// What a finger does to the key `id`, `inside` it or not: the key holds
    /// while the finger is on it and counts when it lifts there. Each finger
    /// has its own key, so that typing with two thumbs loses none.
    fn key_touched(
        &mut self,
        id: &'static str,
        inside: bool,
        event: &TouchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.dialog, Some((Dialog::Verify, _))) {
            return;
        }
        let Some(verify) = &mut self.verify else {
            return;
        };
        let finger = Some(event.id);
        let held = verify.holds(id, finger);
        let over = matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled);
        if over {
            verify.lifted = Some(Instant::now());
        }
        if event.phase == TouchPhase::Started && inside {
            self.key_down(id, finger, cx);
        } else if held && (over || !inside) {
            self.key_up(id, finger, cx);
            if inside && event.phase == TouchPhase::Ended {
                self.press_key(id, window, cx);
            }
        }
    }

    fn press_key(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            "pin-delete" => self.type_pin(None, cx),
            "pin-enter" => {
                self.buzz(haptics::KEY, cx);
                self.submit_pin(window, cx)
            }
            digit => self.type_pin(digit.chars().next(), cx),
        }
    }

    fn key_down(&mut self, id: &'static str, finger: Option<TouchId>, cx: &mut Context<Self>) {
        let down = self.look.tween(PRESS);
        if let Some(verify) = &mut self.verify
            && verify.step == Step::Pin
            && !verify.checking
        {
            verify.keys.retain(|(key, _)| *key != id);
            let up = None;
            verify.keys.push((id, Press { down, up, finger }));
            cx.notify();
        }
    }

    fn key_up(&mut self, id: &'static str, finger: Option<TouchId>, cx: &mut Context<Self>) {
        let now = Instant::now();
        let up = self.look.tween(0);
        let held = self.verify.iter_mut().flat_map(|verify| &mut verify.keys);
        for (_, press) in
            held.filter(|(key, press)| *key == id && press.finger == finger && press.up.is_none())
        {
            let rest = (1.0 - press.down.progress(now)) * PRESS as f32;
            press.up = Some(up.segment(rest as u64, RELEASE));
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_refused_fingers_lock_the_reader_out() {
        let now = Instant::now();
        let mut refused = (0, None);
        for _ in 0..4 {
            refused = count_refused(refused, now);
            assert_eq!(refused.1, None);
        }
        refused = count_refused(refused, now);
        assert_eq!(refused, (0, Some(now + LOCKOUT)));
    }

    #[test]
    fn a_finger_is_asked_for_only_where_one_can_be_read() {
        let now = Instant::now();
        assert!(finger_first(true, true, None, now));
        assert!(!finger_first(false, true, None, now));
        assert!(!finger_first(true, false, None, now));
        assert!(!finger_first(true, true, Some(now + LOCKOUT), now));
        assert!(finger_first(true, true, Some(now), now));
    }

    #[test]
    fn keys_shrink_to_fit() {
        assert_eq!(key_scale(600.0), 1.0);
        assert_eq!(key_scale(0.0), 0.4);
        // As measured on Android: 223 px keys in a sheet 2047 px tall, on a
        // screen 2688 px tall with 2.925 px to a dp.
        let height = 2688.0 / 2.925;
        let key = KEY * key_scale(height * KEYS_SHARE) * 2.925;
        assert!((key - 223.0).abs() < 3.0, "{key}");
        let sheet = pin_height(height) * 2.925;
        assert!((sheet - 2047.0).abs() < 30.0, "{sheet}");
    }

    #[test]
    fn a_short_tap_presses_a_key_whole() {
        let look = larks_look::Look::load();
        let start = Instant::now();
        let press = Press {
            down: look.tween(PRESS),
            up: Some(look.tween(0).segment(PRESS, RELEASE)),
            finger: None,
        };
        let at = |millis| press.at(start + Duration::from_millis(millis));
        // Whatever the animation speed is set to here, it ends let go.
        assert!(at(20_000) < 0.001);
        assert!(at(0) < 0.5);
    }
}
