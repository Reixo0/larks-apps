//! The phone's sounds: each kind's own volume, through Larks, where media
//! plays, and the screens a ringtone or notification sound is picked on.

use std::path::Path;
use std::process::Child;
use std::rc::Rc;
use std::time::Duration;

use gpui::{AppContext, Context, Div, ParentElement, SharedString, Task};
use larks_look::sounds::{self, Kind, Sound};
use larks_look::words::{fill, tr};
use larks_look_gpui::say;
use serde_json::{Value, json};

use super::{Dialog, Layer, Screen, Settings};
use crate::larks::{self, Refusal, Role, Speaker};

/// The volumes, and the sound pickers.
#[derive(Default)]
pub(super) struct Sounds {
    /// Each kind's level, None until Larks answers.
    pub(super) levels: Option<Vec<(Role, f32)>>,
    /// The levels asked for and not sent yet, by kind.
    wanted: Vec<(Role, u8)>,
    sending: bool,
    /// Reading the levels again every second, while the Sound page shows.
    reading: Option<Task<()>>,
    pub(super) speakers: Vec<Speaker>,
    /// The sounds on the picker shown.
    listing: Vec<Sound>,
    listing_read: Option<Task<()>>,
    playing: Option<Player>,
}

/// A sound played to hear it; it stops when dropped.
struct Player(Child);

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Settings {
    /// A kind's level. With the ringer off, ring and notifications are at 0,
    /// as on Android.
    pub(super) fn role_level(&self, role: Role) -> f32 {
        if role.rings() && self.ringer_off() {
            return 0.0;
        }
        self.sounds
            .levels
            .iter()
            .flatten()
            .find(|(each, _)| *each == role)
            .map_or(0.0, |&(_, level)| level)
    }

    /// Whether a kind's level can be changed now: notifications wait for the
    /// ringer, which moving the ring volume up turns on.
    pub(super) fn role_live(&self, role: Role) -> bool {
        self.sounds.levels.is_some() && !(role == Role::Notification && self.ringer_off())
    }

    pub(super) fn ringer_off(&self) -> bool {
        self.kept("sound.ringerMode")
            .and_then(Value::as_str)
            .is_some_and(|mode| mode != "normal")
    }

    /// Moves a kind's volume; Larks follows, one request at a time, ending on
    /// the last level asked. The ring volume at 0 when the finger lets go
    /// leaves the ringer vibrating, and moved up turns it on again.
    pub(super) fn set_role_level(
        &mut self,
        role: Role,
        level: f32,
        done: bool,
        cx: &mut Context<Self>,
    ) {
        if role == Role::Ringtone {
            let mode = if level > 0.0 { "normal" } else { "vibrate" };
            if self.ringer_off() != (level <= 0.0) && (level > 0.0 || done) {
                self.change(
                    "Ringer mode",
                    move |document| larks::put(document, "sound.ringerMode", json!(mode)),
                    cx,
                );
            }
            // The ringer mode is what silences it: its level stays for when
            // it rings again.
            if level <= 0.0 && done {
                cx.notify();
                return;
            }
        }
        for (each, kept) in self.sounds.levels.iter_mut().flatten() {
            if *each == role {
                *kept = level;
            }
        }
        cx.notify();
        if role == Role::Ringtone && level <= 0.0 {
            return;
        }
        let percent = (level * 100.0).round() as u8;
        self.sounds.wanted.retain(|(each, _)| *each != role);
        self.sounds.wanted.push((role, percent));
        if self.sounds.sending {
            return;
        }
        self.sounds.sending = true;
        let link = self.larks.link.clone();
        cx.spawn(async move |this, cx| {
            loop {
                let next = this
                    .update(cx, |view, _| {
                        let next = view.sounds.wanted.pop();
                        view.sounds.sending = next.is_some();
                        next
                    })
                    .ok()
                    .flatten();
                let Some((role, percent)) = next else {
                    return;
                };
                if let Err(Refusal(said)) = link.set_role_level(role, percent).await {
                    eprintln!("settings: setting the {} volume: {said}", role.word());
                }
            }
        })
        .detach();
    }

    /// The shade and the volume keys change the volumes too, so the Sound
    /// page reads them again every second.
    pub(super) fn follow_volumes(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.screen, Screen::Sounds(_)) {
            self.sounds.playing = None;
        }
        if !self.screen.is_page("sound") {
            self.sounds.reading = None;
            return;
        }
        if self.sounds.reading.is_some() {
            return;
        }
        self.sounds.reading = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok(link) = this.update(cx, |view, _| view.larks.link.clone()) else {
                    return;
                };
                let levels = link.role_levels().await.ok();
                let speakers = link.speakers().await.unwrap_or_default();
                let taken = this.update(cx, |view, cx| {
                    view.sounds.speakers = speakers;
                    // The finger's level stands until it lets go.
                    let held = view.sliding.is_some_and(|key| key.starts_with("sound."));
                    if !held && !view.sounds.sending {
                        view.sounds.levels = levels;
                    }
                    cx.notify();
                });
                if taken.is_err() {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        }));
    }

    /// Where media plays, as its row says.
    pub(super) fn speaker_shown(&self) -> SharedString {
        self.sounds
            .speakers
            .iter()
            .find(|speaker| speaker.active)
            .map(|speaker| speaker.name.clone().into())
            .unwrap_or_default()
    }

    pub(super) fn choose_speaker(&mut self, cx: &mut Context<Self>) {
        let speakers: Vec<Speaker> = self
            .sounds
            .speakers
            .iter()
            .filter(|speaker| speaker.available || speaker.active)
            .cloned()
            .collect();
        if speakers.is_empty() {
            return self.note("Larks does not answer", cx);
        }
        self.show(
            Dialog::Pick {
                title: "Audio will play on".into(),
                options: speakers.iter().map(|each| each.name.clone().into()).collect(),
                picked: speakers
                    .iter()
                    .position(|each| each.active)
                    .unwrap_or(speakers.len()),
                pick: Rc::new(move |this, option, _, cx| {
                    let picked = speakers[option].id.clone();
                    for each in &mut this.sounds.speakers {
                        each.active = each.id == picked;
                    }
                    cx.notify();
                    let link = this.larks.link.clone();
                    cx.spawn(async move |this, cx| {
                        if let Err(Refusal(said)) = link.play_to(&picked).await {
                            let _ = this.update(cx, |view, cx| {
                                view.note(
                                    fill(
                                        "Could not change {what}: {why}",
                                        &[
                                            ("what", &say("Audio will play on").to_lowercase()),
                                            ("why", &say(said.as_str())),
                                        ],
                                    ),
                                    cx,
                                )
                            });
                        }
                    })
                    .detach();
                }),
            },
            cx,
        );
    }

    /// The sound picked for `kind`, as its row says.
    pub(super) fn sound_shown(&self, kind: Kind) -> SharedString {
        match self.kept(kind.setting()).and_then(Value::as_str) {
            None => tr("Default").to_owned().into(),
            Some(sounds::NONE) => tr("None").to_owned().into(),
            Some(file) => sounds::name(Path::new(file)).into(),
        }
    }

    /// Lists the sounds to pick `kind` from.
    pub(super) fn read_sounds(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.sounds.listing.clear();
        self.sounds.listing_read = Some(cx.spawn(async move |this, cx| {
            let listing = cx.background_spawn(async move { kind.list() }).await;
            let _ = this.update(cx, |view, cx| {
                view.sounds.listing = listing;
                cx.notify();
            });
        }));
    }

    /// The sounds to pick from: a tap picks one and plays it, a tap on the
    /// one picked plays it again.
    pub(super) fn sounds_screen(
        &self,
        kind: Kind,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let picked = self.kept(kind.setting()).and_then(Value::as_str);
        let fixed = [
            (tr("Default").to_owned(), None),
            (tr("None").to_owned(), Some(sounds::NONE.to_owned())),
        ];
        let listed = self.sounds.listing.iter().map(|sound| {
            let file = sound.file.to_string_lossy().into_owned();
            (sound.name.clone(), Some(file))
        });
        let list = |rows: Vec<(String, Option<String>)>, cx: &mut Context<Self>| {
            self.rows_island(rows.into_iter(), |(name, value), ends| {
                let id = SharedString::from(value.clone().unwrap_or_default());
                let row = self
                    .row(id, None, name, None, ends)
                    .child(self.radio(picked == value.as_deref()));
                self.live(row, layer.live(), cx, move |this, _, cx| {
                    this.pick_sound(kind, value.clone(), cx)
                })
            })
        };
        let mut parts = vec![list(fixed.into(), cx)];
        let listed: Vec<_> = listed.collect();
        if !listed.is_empty() {
            parts.push(list(listed, cx));
        }
        parts
    }

    fn pick_sound(&mut self, kind: Kind, value: Option<String>, cx: &mut Context<Self>) {
        self.sounds.playing = kind
            .file(value.as_deref())
            .and_then(|file| match kind.preview(&file) {
                Ok(player) => Some(Player(player)),
                Err(error) => {
                    eprintln!("settings: playing a sound: {error}");
                    None
                }
            });
        if self.kept(kind.setting()).and_then(Value::as_str) == value.as_deref() {
            return;
        }
        self.change(
            match kind {
                Kind::Ringtone => "Phone ringtone",
                Kind::Notification => "Default notification sound",
            },
            // Null stands for Larks's own.
            move |document| larks::put(document, kind.setting(), json!(value)),
            cx,
        );
    }
}
