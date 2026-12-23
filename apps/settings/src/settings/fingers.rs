//! The fingerprint screen: what fingerprints are for, then the ones on the
//! reader by the names people gave them, a tap renaming one and its bin
//! removing it, a row that tells whether a finger is known, and a button to
//! add another. While one is added a page of its own covers the screen: what to do at the top
//! and a ring around the sensor that fills with each touch.
//!
//! Adding and removing go through Larks's fingerprint session, which the
//! PIN opened; once it ends, the next change asks for the PIN again.

use larks_look::words::fill;
use std::rc::Rc;

use std::time::{Duration, Instant};

use gpui::{
    AppContext, Context, Div, Focusable, FontWeight, Hsla, Pixels, SharedString, Stateful, Task,
    Window, div, prelude::*, px,
};
use larks_look::Tween;
use larks_look::mobile;
use larks_look::{decelerate, lerp, lerp_rgb};
use larks_look_gpui::{Icon, color, dp, icon, island, say, solid, sp, weight};

use super::verify::upright;
use super::verify_mark::{self, Inks, Shown};
use super::{AddStage, Adding, Dialog, Layer, Settings};
use crate::catalog::{FINGERPRINT_APPS, FINGERPRINT_SCREEN_OFF, FINGERPRINT_UNLOCK};
use crate::fingerprint::{self, Event, Progress, SLOTS, Scan, Session};
use crate::haptics;

/// The ring around the sensor, dp across, and how long it takes to fill on.
const RING: f32 = 262.0;
const FILL: u64 = 400;
/// How long the full ring stays before the page that says it is done.
const FILLED: Duration = Duration::from_millis(900);
/// How long the check says what a finger came to, before the next.
const SAID: Duration = Duration::from_millis(1500);

/// Which finger is on the reader, asked for its own sake.
pub(super) struct Check {
    said: SharedString,
    /// The mark's last change.
    mark: (Shown, Shown, Tween),
    sensor: Option<fingerprint::Sensor>,
    /// Reads fingers while this lives.
    _scan: Task<()>,
}

impl Check {
    pub(super) fn animating(&self, now: Instant) -> bool {
        self.mark.2.running(now)
    }
}

/// How much of the ring is full. It closes only once the finger is added:
/// a reader may take a touch more than it said.
fn ring_part(done: u32, of: u32, known: Option<u32>) -> f32 {
    let of = known.unwrap_or(of).max(done + 1);
    done as f32 / of as f32
}

fn free_slot(enrolled: &[String]) -> Option<&'static str> {
    SLOTS
        .iter()
        .find(|slot| !enrolled.iter().any(|each| each == *slot))
        .copied()
}

/// "Fingerprint" and the first number none of `names` has.
fn free_name(names: &[String]) -> String {
    (1..)
        .map(|number: usize| {
            fill("Fingerprint {number}", &[("number", &number.to_string())]).to_string()
        })
        .find(|name| !names.contains(name))
        .unwrap_or_default()
}

/// What to do with `part` of the touches in, by the thresholds of
/// config_udfps_enroll_stage_thresholds.
fn touch_words(part: f32) -> (&'static str, Option<&'static str>) {
    match part {
        ..=0.0 => (
            "Touch & hold the fingerprint sensor",
            Some("Keep your fingerprint flat on the sensor until you feel a vibration"),
        ),
        ..0.5 => ("Lift, then touch again", None),
        ..0.75 => ("Place the tip of your finger on the sensor", None),
        ..0.875 => ("Place the left edge of your finger", None),
        _ => ("Place the right edge of your finger", None),
    }
}

impl Settings {
    pub(super) fn fingers_screen(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let mut parts = vec![
            self.first_title("Use fingerprint to"),
            island(&self.look)
                .child(self.setting(&FINGERPRINT_UNLOCK, true, false, layer, cx))
                .child(self.separator())
                .child(self.setting(&FINGERPRINT_APPS, false, true, layer, cx)),
            self.chip_row("Fingerprints"),
        ];
        let Some(enrolled) = &self.fingers.enrolled else {
            let said = if self.fingers.read {
                "No fingerprint reader"
            } else {
                "Reading the reader…"
            };
            parts.push(island(&self.look).child(self.row(
                "none",
                Some(Icon::Info),
                said,
                None,
                (true, true),
            )));
            return parts;
        };
        let live = layer.live() && self.fingers.removing.is_none();
        let fingers = enrolled
            .iter()
            .enumerate()
            .map(|(ix, finger)| self.finger_row(finger, (ix == 0, false), live, cx));
        let fingers: Vec<_> = fingers.collect();
        let ends = (enrolled.is_empty(), true);
        let check = self.row(
            "check",
            Some(Icon::Checklist),
            "Check enrolled fingerprints",
            None,
            ends,
        );
        let check = if enrolled.is_empty() {
            self.faint("check-faint", check, ends)
        } else {
            self.live(check, live, cx, |this, window, cx| {
                this.begin_check(window, cx)
            })
        };
        parts.push(self.cards().children(fingers).child(check));
        if free_slot(enrolled).is_some() {
            parts.push(div().pt(dp(12.4)).flex().child(self.add_button(live, cx)));
        }
        parts.push(self.chip_row("When using Fingerprint Unlock"));
        parts.push(island(&self.look).child(self.setting(
            &FINGERPRINT_SCREEN_OFF,
            true,
            true,
            layer,
            cx,
        )));
        parts.push(self.footer(
            "Use your fingerprint to unlock your phone or verify that it's you, like when you sign in to apps or approve a purchase",
        ));
        parts
    }

    /// A tap renames `finger`; the bin past the line removes it.
    fn finger_row(
        &self,
        finger: &str,
        ends: (bool, bool),
        live: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let removing = self.fingers.removing.as_deref() == Some(finger);
        let name = self.finger_name(finger);
        let text = div()
            .flex()
            .items_center()
            .gap(dp(super::parts::ROW_GAP))
            .child(self.plain_icon(Icon::Finger))
            .child(self.text_column(name, removing.then(|| "Removing…".into())));
        let bin = div().w(dp(52.)).flex().justify_center().child(icon(
            Icon::StorageBin,
            dp(24.),
            solid(self.look.palette.secondary),
        ));
        let (named, removed) = (finger.to_owned(), finger.to_owned());
        self.split_row(
            SharedString::from(finger.to_owned()),
            text,
            true,
            bin,
            ends,
            live,
            cx,
            move |this, window, cx| this.ask_finger(named.clone(), window, cx),
            move |this, _, cx| this.ask_remove_finger(removed.clone(), cx),
        )
    }

    fn add_button(&self, live: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let fill = lerp_rgb(self.look.palette.canvas, self.look.container, 0.6);
        let ink = solid(self.look.on_container);
        let button = div()
            .id("add")
            .h(dp(56.))
            .px(dp(24.))
            .flex()
            .items_center()
            .gap(dp(8.))
            .rounded_full()
            .bg(solid(fill))
            .text_color(ink)
            .font_weight(weight(FontWeight::MEDIUM))
            .child(icon(Icon::New, dp(24.), ink))
            .child(say("Add"));
        self.live(button, live, cx, |this, window, cx| {
            this.begin_finger(window, cx)
        })
    }

    /// Reads fingers and tells of each whether it is known, until left.
    fn begin_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (events, scans) = async_channel::unbounded();
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                // fprintd stops at a match; the next finger is read anew.
                let reader = cx.background_spawn(fingerprint::scan(events.clone()));
                loop {
                    let Ok(scan) = scans.recv().await else {
                        return;
                    };
                    if this
                        .update_in(cx, |view, window, cx| view.checked_finger(scan, window, cx))
                        .is_err()
                    {
                        return;
                    }
                    if scan == Scan::Match {
                        break;
                    }
                }
                drop(reader);
                cx.background_executor().timer(SAID).await;
                if this.update(cx, |view, cx| view.ask_check(cx)).is_err() {
                    return;
                }
            }
        });
        self.fingers.check = Some(Check {
            said: "Touch the fingerprint sensor".into(),
            mark: (Shown::Finger, Shown::Finger, self.look.tween(0)),
            sensor: fingerprint::sensor().filter(|_| upright(window.viewport_size())),
            _scan: task,
        });
        cx.notify();
    }

    fn ask_check(&mut self, cx: &mut Context<Self>) {
        self.say_check("Touch the fingerprint sensor".into(), Shown::Finger, cx);
    }

    fn say_check(&mut self, said: SharedString, shown: Shown, cx: &mut Context<Self>) {
        let change = self.look.tween(verify_mark::CHANGE);
        if let Some(check) = &mut self.fingers.check {
            check.said = said;
            if check.mark.1 != shown {
                check.mark = (check.mark.1, shown, change);
            }
            cx.notify();
        }
    }

    fn checked_finger(&mut self, scan: Scan, _: &mut Window, cx: &mut Context<Self>) {
        match scan {
            Scan::Match => {
                // fprintd does not say which of several it was.
                let said = match self.fingers.enrolled.as_deref() {
                    Some([only]) => {
                        fill("{name} recognized", &[("name", &self.finger_name(only))]).into()
                    }
                    _ => "Fingerprint recognized".into(),
                };
                self.say_check(said, Shown::Matched, cx);
                self.buzz(haptics::SUCCESS, cx);
            }
            Scan::NoMatch => {
                self.say_check("Fingerprint not recognized".into(), Shown::Refused, cx);
                self.buzz(haptics::FAILURE, cx);
            }
            Scan::Again => {
                self.say_check("Touch the sensor again".into(), Shown::Refused, cx);
                self.buzz(haptics::FAILURE, cx);
            }
            Scan::Locked => self.stop_check(cx),
            Scan::Unavailable => {
                self.stop_check(cx);
                self.note("The reader cannot be used now", cx);
            }
        }
    }

    /// Lets the reader go.
    pub(super) fn stop_check(&mut self, cx: &mut Context<Self>) {
        if self.fingers.check.take().is_some() {
            cx.notify();
        }
    }

    /// The sensor and what the last finger on it came to, over the dimmed
    /// page (UdfpsCheckEnrolledView). A tap beside it closes it.
    pub(super) fn check_layer(
        &self,
        size: gpui::Size<Pixels>,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let check = self.fingers.check.as_ref()?;
        let window = (f32::from(size.width), f32::from(size.height));
        let sensor = check.sensor.filter(|_| upright(size));
        let (top, side) = sensor.map_or((window.1 * 0.4, mobile::dp(82.)), |at| {
            let [_, top, width, _] = at.place(window);
            (top, width)
        });
        let (from, to, tween) = check.mark;
        let accent = self.look.accent_text;
        let inks = Inks {
            disc: solid(accent),
            lines: solid(self.look.palette.canvas),
            refused: solid(self.look.palette.error),
            matched: solid(accent),
        };
        let millis = tween.progress(now) * verify_mark::CHANGE as f32;
        let layer = div()
            .id("check-layer")
            .absolute()
            .left_0()
            .top_0()
            .size_full()
            .occlude()
            .bg(color(0, 0.85))
            .child(
                div()
                    .absolute()
                    .left(px((window.0 - side) / 2.0))
                    .top(px(top))
                    .child(verify_mark::mark(px(side), (from, to), millis, inks)),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .w_full()
                    .top(px(top - mobile::dp(72.)))
                    .px(dp(24.))
                    .text_center()
                    .text_size(sp(18.))
                    .text_color(solid(0xFFFFFF))
                    .child(say(check.said.clone())),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.stop_check(cx)
            }));
        Some(layer)
    }

    /// What a fingerprint is called: the name given to it, or its place on
    /// the list.
    pub(super) fn finger_name(&self, finger: &str) -> String {
        if let Some(name) = self.fingers.names.get(finger) {
            return name.clone();
        }
        let place = self
            .fingers
            .enrolled
            .as_ref()
            .and_then(|enrolled| enrolled.iter().position(|each| each == finger))
            .map_or(1, |ix| ix + 1);
        fill("Fingerprint {number}", &[("number", &place.to_string())])
    }

    /// The pages that add a finger (AOSP's FingerprintEnrollFindSensor,
    /// -Enrolling and -Finish), over everything.
    pub(super) fn adding_page(
        &self,
        size: gpui::Size<Pixels>,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let adding = self.fingers.adding.as_ref()?;
        let window = (f32::from(size.width), f32::from(size.height));
        let wide = !upright(size);
        let part = match adding.progress {
            Progress::Touches { done, of } => ring_part(done, of, adding.touches),
            _ => 0.0,
        };
        let (title, said) = match adding.stage {
            AddStage::Guide => (
                "How to set up your fingerprint",
                Some(
                    "The fingerprint sensor is on your screen. You'll capture your fingerprint on the next screen.",
                ),
            ),
            // The sensor's place is known only for the phone upright.
            AddStage::Touching if wide => ("Turn the phone upright", None),
            AddStage::Touching => touch_words(part),
            AddStage::Filled => ("Fingerprint added", None),
            AddStage::Added => (
                "Fingerprint added",
                Some("Now you can use your fingerprint to unlock your phone or verify it's you"),
            ),
        };
        let wrong = adding
            .again
            .filter(|_| adding.stage == AddStage::Touching && !wide);
        let said = wrong.or(said).map(SharedString::from);
        let accent = solid(self.look.accent_text);
        let track = solid(lerp_rgb(
            self.look.palette.canvas,
            self.look.palette.foreground,
            0.3,
        ));
        let inks = |disc: Hsla, lines: Hsla| Inks {
            disc,
            lines,
            refused: lines,
            matched: lines,
        };
        let finger = (Shown::Finger, Shown::Finger);
        let clear = gpui::transparent_black();
        let across = window.0 * if wide { 0.75 } else { 0.5 };
        let centred = |top: f32, side: f32| {
            div()
                .absolute()
                .left(px(across - side / 2.0))
                .top(px(top - side / 2.0))
                .size(px(side))
        };
        // Beside the words where the window is wide, else under them.
        let middle = if wide {
            window.1 * 0.42
        } else {
            window.1 - mobile::dp(388.)
        };
        let picture = match adding.stage {
            AddStage::Guide => vec![
                centred(middle, mobile::dp(196.)).child(verify_mark::ring(
                    dp(196.),
                    dp(9.),
                    0.25,
                    (track, accent),
                )),
                centred(middle, mobile::dp(62.)).child(verify_mark::mark(
                    dp(62.),
                    finger,
                    0.0,
                    inks(track, accent),
                )),
            ],
            AddStage::Touching | AddStage::Filled if wide => Vec::new(),
            AddStage::Touching | AddStage::Filled => {
                let (centre, disc) =
                    adding
                        .sensor
                        .map_or((window.1 * 0.75, mobile::dp(82.)), |at| {
                            let [_, top, width, height] = at.place(window);
                            (top + height / 2.0, width)
                        });
                let (from, tween) = adding.moved;
                let filled = adding.stage == AddStage::Filled;
                let part = if filled { 1.0 } else { part };
                let passed = tween.progress(now);
                let shown = lerp(from, part, decelerate(passed));
                // The finger turns into a tick as the ring closes.
                let (mark, millis) = if filled {
                    let change = (Shown::Finger, Shown::Matched);
                    (change, passed * verify_mark::CHANGE as f32)
                } else {
                    (finger, 0.0)
                };
                vec![
                    centred(centre, mobile::dp(RING)).child(verify_mark::ring(
                        dp(RING),
                        dp(12.),
                        shown,
                        (track, accent),
                    )),
                    centred(centre, disc).child(verify_mark::mark(
                        px(disc),
                        mark,
                        millis,
                        inks(track, accent),
                    )),
                ]
            }
            AddStage::Added => vec![
                centred(middle, mobile::dp(220.)).child(verify_mark::ring(
                    dp(220.),
                    dp(10.),
                    1.0,
                    (accent, accent),
                )),
                centred(middle, mobile::dp(250.)).child(verify_mark::mark(
                    dp(250.),
                    finger,
                    0.0,
                    inks(clear, accent),
                )),
                centred(middle + mobile::dp(76.), mobile::dp(56.))
                    .ml(dp(76.))
                    .rounded_full()
                    .border(dp(5.))
                    .border_color(accent)
                    .bg(solid(self.look.palette.canvas))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(Icon::Check, dp(50.), accent)),
            ],
        };
        let later = |cx: &mut Context<Self>| {
            self.setup_button(
                "add-later",
                "Do it later",
                false,
                true,
                cx,
                |this, _, cx| this.leave_adding(cx),
            )
        };
        let foot = match adding.stage {
            AddStage::Guide => {
                let start =
                    self.setup_button("add-start", "Start", true, true, cx, |this, _, cx| {
                        this.start_touches(cx)
                    });
                self.setup_foot(Some(later(cx)), Some(start))
            }
            AddStage::Touching => self.setup_foot(Some(later(cx)), None),
            AddStage::Filled => self.setup_foot(None, None),
            AddStage::Added => {
                let another = self
                    .fingers
                    .enrolled
                    .as_ref()
                    .is_some_and(|enrolled| free_slot(enrolled).is_some());
                let another = another.then(|| {
                    self.setup_button(
                        "add-another",
                        "Add another",
                        false,
                        true,
                        cx,
                        |this, window, cx| {
                            this.fingers.adding = None;
                            this.begin_finger(window, cx)
                        },
                    )
                });
                let done = self.setup_button("add-done", "Done", true, true, cx, |this, _, cx| {
                    this.leave_adding(cx)
                });
                self.setup_foot(another, Some(done))
            }
        };
        Some(
            self.setup_page("adding")
                .left_0()
                .right_0()
                .pb(dp(24.))
                .flex()
                .flex_col()
                .justify_between()
                .children(picture)
                .child(
                    div()
                        .when(wide, |head| head.w_1_2())
                        .child(self.setup_header(title, said, wrong.is_some(), wide)),
                )
                .child(foot),
        )
    }

    /// Stops adding, or closes the page that says it is done.
    pub(super) fn leave_adding(&mut self, cx: &mut Context<Self>) {
        let adding = self.fingers.adding.take();
        if adding.is_some_and(|adding| adding.stage == AddStage::Touching)
            && let Some((session, _)) = self.fingers.session.as_mut()
        {
            session.cancel();
        }
        cx.notify();
    }

    /// Reads the fingers on the reader.
    pub(super) fn read_fingers(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let enrolled = cx.background_spawn(fingerprint::enrolled()).await;
            let names = cx.background_spawn(async { fingerprint::names() }).await;
            let _ = this.update(cx, |view, cx| {
                view.fingers.enrolled = enrolled;
                view.fingers.names = names;
                view.fingers.read = true;
                cx.notify();
            });
        })
        .detach();
    }

    /// Follows the session the PIN opened, which found `enrolled`.
    pub(super) fn follow_session(
        &mut self,
        session: Session,
        enrolled: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        let events = session.events.clone();
        let task = cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this
                    .update(cx, |view, cx| view.session_said(event, cx))
                    .is_err()
                {
                    return;
                }
            }
        });
        self.fingers.session = Some((session, task));
        self.fingers.enrolled = Some(enrolled);
        self.fingers.read = true;
        cx.notify();
    }

    fn session_said(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Fingers(enrolled) => {
                if let Some(finger) = self.fingers.removing.take()
                    && !enrolled.contains(&finger)
                {
                    self.note(
                        fill("{name} removed", &[("name", &self.finger_name(&finger))]),
                        cx,
                    );
                    self.fingers.names.remove(&finger);
                    self.keep_names(cx);
                }
                self.fingers.enrolled = Some(enrolled);
            }
            Event::Progress(step) => self.took(step, cx),
            Event::Refused(why) => self.note(why, cx),
            Event::Ended => {
                self.fingers.session = None;
                self.fingers.removing = None;
                let touching = |adding: &mut Adding| {
                    matches!(adding.stage, AddStage::Guide | AddStage::Touching)
                };
                if self.fingers.adding.take_if(touching).is_some() {
                    self.note("Enter the PIN again to add it", cx);
                }
            }
        }
        cx.notify();
    }

    /// The open session, or, without one, the PIN asked for again.
    fn session(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<&mut Session> {
        if self.fingers.session.is_none() {
            self.open_fingers(window, cx);
        }
        self.fingers.session.as_mut().map(|(session, _)| session)
    }

    /// Asks for `finger`'s new name, with the choice to remove it.
    fn ask_finger(&mut self, finger: String, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.finger_name(&finger);
        self.finger_field
            .update(cx, |input, cx| input.set_text(name, cx));
        self.show(Dialog::Finger { finger }, cx);
        window.focus(&self.finger_field.focus_handle(cx), cx);
    }

    /// What the name dialog answers.
    pub(super) fn name_finger(&mut self, finger: String, name: String, cx: &mut Context<Self>) {
        let name: String = name.trim().chars().take(fingerprint::NAME_LENGTH).collect();
        if name.is_empty() {
            return;
        }
        self.fingers.names.insert(finger, name);
        self.keep_names(cx);
        cx.notify();
    }

    /// Adds a finger in the first free slot, called after the first number
    /// no other has; how it goes is shown before the first one.
    fn begin_finger(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.session(window, cx).is_none() {
            return;
        }
        let enrolled = self.fingers.enrolled.clone().unwrap_or_default();
        let Some(finger) = free_slot(&enrolled) else {
            return;
        };
        let names: Vec<String> = enrolled.iter().map(|each| self.finger_name(each)).collect();
        self.fingers.adding = Some(Adding {
            finger,
            name: free_name(&names),
            stage: AddStage::Guide,
            moved: (0.0, self.look.tween(0)),
            sensor: fingerprint::sensor(),
            touches: fingerprint::touches(),
            progress: Progress::Touches { done: 0, of: 0 },
            again: None,
        });
        if !enrolled.is_empty() {
            self.start_touches(cx);
        }
        cx.notify();
    }

    fn keep_names(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = fingerprint::save_names(&self.fingers.names) {
            self.note(
                fill(
                    "Could not keep the names: {why}",
                    &[("why", &error.to_string())],
                ),
                cx,
            );
        }
    }

    /// Lets the reader take touches, the page following each, until the
    /// finger is added, fails or is left.
    fn start_touches(&mut self, cx: &mut Context<Self>) {
        let Some(adding) = self.fingers.adding.as_mut() else {
            return;
        };
        let said = match self.fingers.session.as_mut() {
            None => "Enter the PIN again to add it",
            Some((session, _)) => {
                if session.add(adding.finger) {
                    adding.stage = AddStage::Touching;
                    return cx.notify();
                }
                "Fingerprints cannot change now"
            }
        };
        self.fingers.adding = None;
        self.note(said, cx);
    }

    fn took(&mut self, step: Progress, cx: &mut Context<Self>) {
        let (moved, closed) = (self.look.tween(FILL), self.look.tween(verify_mark::CHANGE));
        let Some(adding) = self.fingers.adding.as_mut() else {
            return;
        };
        let (before, part) = match adding.progress {
            Progress::Touches { done, of } => (done, ring_part(done, of, adding.touches)),
            _ => (0, 0.0),
        };
        match step {
            Progress::Touches { done, .. } => {
                adding.moved = (part, moved);
                adding.progress = step;
                adding.again = None;
                if done > before {
                    self.buzz(haptics::KEY, cx);
                }
            }
            Progress::Again(said) => adding.again = Some(said),
            Progress::Added => {
                let (finger, name) = (adding.finger.to_owned(), adding.name.clone());
                adding.moved = (part, closed);
                adding.again = None;
                adding.stage = AddStage::Filled;
                self.fingers.names.insert(finger, name);
                self.keep_names(cx);
                self.buzz(haptics::SUCCESS, cx);
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(FILLED).await;
                    let _ = this.update(cx, |view, cx| {
                        if let Some(adding) = &mut view.fingers.adding
                            && adding.stage == AddStage::Filled
                        {
                            adding.stage = AddStage::Added;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            Progress::Failed(why) => {
                self.fingers.adding = None;
                self.note(why, cx);
            }
        }
        cx.notify();
    }

    fn ask_remove_finger(&mut self, finger: String, cx: &mut Context<Self>) {
        let name = self.finger_name(&finger);
        let last = self.fingers.enrolled.as_ref().map(Vec::len) == Some(1);
        let mut consequence = fill(
            "This deletes the fingerprint model associated with '{name}' that is stored on your phone",
            &[("name", &name)],
        )
        .to_string();
        if last {
            consequence.push_str("\n\n");
            consequence.push_str(&say(
                "You won't be able to use your fingerprint to unlock your phone or verify it's you in apps.",
            ));
        }
        self.show(
            Dialog::Confirm {
                title: fill("Delete '{name}'", &[("name", &name)]).into(),
                consequence: consequence.into(),
                action: "Delete",
                confirm: Rc::new(move |this, window, cx| {
                    this.remove_finger(finger.clone(), window, cx)
                }),
            },
            cx,
        );
    }

    fn remove_finger(&mut self, finger: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session(window, cx) else {
            return;
        };
        if !session.remove(&finger) {
            self.note("Fingerprints cannot change now", cx);
            return;
        }
        self.fingers.removing = Some(finger);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_finger_takes_the_first_free_number() {
        assert_eq!(free_name(&[]), "Fingerprint 1");
        let names = ["Fingerprint 1".to_owned(), "Fingerprint 3".to_owned()];
        assert_eq!(free_name(&names), "Fingerprint 2");
        assert_eq!(free_slot(&[]), Some(SLOTS[0]));
        let all: Vec<String> = SLOTS.iter().map(|slot| slot.to_string()).collect();
        assert_eq!(free_slot(&all), None);
    }

    #[test]
    fn the_ring_closes_only_once_the_finger_is_added() {
        // fprintd says 21, this phone takes 15.
        assert_eq!(ring_part(0, 21, Some(15)), 0.0);
        assert!((ring_part(14, 21, Some(15)) - 14.0 / 15.0).abs() < 1e-6);
        assert!(ring_part(18, 21, Some(15)) < 1.0);
        assert!((ring_part(7, 21, None) - 1.0 / 3.0).abs() < 1e-6);
        assert_eq!(ring_part(0, 0, None), 0.0);
    }

    #[test]
    fn what_to_do_follows_the_touches() {
        assert!(touch_words(0.0).1.is_some());
        assert_eq!(touch_words(0.3).0, "Lift, then touch again");
        assert!(touch_words(0.6).0.contains("tip"));
        assert!(touch_words(0.8).0.contains("left"));
        assert!(touch_words(1.0).0.contains("right"));
    }
}
