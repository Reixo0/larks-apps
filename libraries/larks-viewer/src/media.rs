//! What plays: one video or song at a time, for the whole program, so a song
//! goes on without a window. The windows show it and Larks's shade does too.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, AppContext, Context, Entity, Global, RenderImage, Task};

use crate::entries::{Entry, Kind};
use crate::mpris::{self, Command, Song};
use crate::pictures;
use crate::player::{self, Event, Info, Run};

/// A held song is let go this long after its last window closed.
const HELD: Duration = Duration::from_secs(300);
/// Going back this far into a song starts it again, before that the one
/// before it plays, as on Android.
pub(crate) const AGAIN: f64 = 3.0;
const TICK: Duration = Duration::from_millis(250);

struct Playing(Entity<Playback>);

impl Global for Playing {}

/// What plays, or would.
pub fn playback(cx: &mut App) -> Entity<Playback> {
    if let Some(playing) = cx.try_global::<Playing>() {
        return playing.0.clone();
    }
    let playback = cx.new(|_| Playback::default());
    cx.set_global(Playing(playback.clone()));
    playback
}

/// Whether a song keeps the program there without a window.
pub fn goes_on(cx: &mut App) -> bool {
    cx.try_global::<Playing>().is_some_and(|playing| playing.0.read(cx).goes_on(Instant::now()))
}

#[derive(Default)]
pub struct Playback {
    list: Vec<Entry>,
    index: usize,
    /// Another for each file played.
    serial: u64,
    /// None until it is read; then none if there is nothing in it.
    pub info: Option<Option<Info>>,
    run: Option<Run>,
    /// Where it stands while there is no run.
    at: f64,
    held: bool,
    since: Option<Instant>,
    over: bool,
    /// The window for the pictures, px.
    window: Option<(u32, u32)>,
    pub picture: Option<Arc<RenderImage>>,
    pub cover: Option<(PathBuf, Arc<RenderImage>)>,
    pub failed: bool,
    /// Its pictures can't be shown.
    pub blind: bool,
    events: Option<Task<()>>,
    reading: Option<Task<()>>,
    ticks: Option<Task<()>>,
    shade: Option<(async_channel::Sender<Option<Song>>, Task<()>)>,
}

impl Playback {
    pub fn entry(&self) -> Option<&Entry> {
        self.list.get(self.index)
    }

    fn is(&self, kind: Kind) -> bool {
        self.entry().is_some_and(|entry| entry.kind == kind)
    }

    pub fn song(&self) -> Option<&Entry> {
        self.entry().filter(|entry| entry.kind == Kind::Audio)
    }

    fn goes_on(&self, now: Instant) -> bool {
        self.song().is_some() && !self.failed && !(self.held && self.since.is_some_and(|since| now - since > HELD))
    }

    /// Plays the one at `index` of `list`.
    pub fn play(&mut self, list: Vec<Entry>, index: usize, cx: &mut Context<Self>) {
        self.list = list;
        self.index = index;
        self.held = false;
        self.open(cx);
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        self.halt(cx);
        self.serial += 1;
        self.at = 0.0;
        let Some(entry) = self.entry().cloned() else {
            return;
        };
        self.reading = Some(cx.spawn(async move |this, cx| {
            let read = entry.clone();
            let (info, cover) = cx
                .background_spawn(async move {
                    let info = player::probe(&read.path);
                    let song = read.kind == Kind::Audio && info.is_some();
                    (info, song.then(|| pictures::cover(&read)).flatten())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.failed = info.is_none();
                this.info = Some(info);
                this.cover = cover;
                this.start(cx);
                this.tell(false, cx);
            });
        }));
        cx.notify();
    }

    /// Lets go of what plays, and of what was read of it.
    fn halt(&mut self, cx: &mut Context<Self>) {
        self.run = None;
        self.events = None;
        self.reading = None;
        self.info = None;
        self.over = false;
        self.failed = false;
        self.blind = false;
        let cover = self.cover.take().map(|(_, cover)| cover);
        for image in self.picture.take().into_iter().chain(cover) {
            cx.drop_image(image, None);
        }
    }

    /// Plays from where it stands, if it can.
    fn start(&mut self, cx: &mut Context<Self>) {
        self.run = None;
        let (Some(Some(info)), Some(entry)) = (&self.info, self.entry()) else {
            return;
        };
        let size = match (&info.video, self.window) {
            (Some(video), Some(window)) if entry.kind == Kind::Video => Some(player::fitting(video, window)),
            // Its window comes with its first drawing.
            (Some(_), None) if entry.kind == Kind::Video => return,
            _ => None,
        };
        let (sender, events) = async_channel::bounded(1);
        self.run = Some(Run::start(entry.path.clone(), info, size, self.at, self.held, sender));
        self.over = false;
        self.events = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this.update(cx, |this, cx| this.came(event, cx)).is_err() {
                    return;
                }
            }
        }));
        // The time that shows goes on.
        self.ticks = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let on = this.update(cx, |this, cx| {
                    if !this.held {
                        cx.notify();
                    }
                    this.run.is_some()
                });
                if !on.unwrap_or(false) {
                    return;
                }
            }
        }));
        cx.notify();
    }

    fn came(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Picture(image) => {
                if let Some(old) = self.picture.replace(image) {
                    cx.drop_image(old, None);
                }
            }
            Event::Blind => self.blind = true,
            Event::Failed => {
                self.run = None;
                self.failed = true;
                self.held = true;
                self.tell(false, cx);
            }
            Event::Ended => {
                if self.is(Kind::Audio) && self.has_next() {
                    self.step(1, cx);
                    return;
                }
                self.at = self.length();
                self.run = None;
                self.over = true;
                self.hold(true, cx);
            }
        }
        cx.notify();
    }

    pub fn length(&self) -> f64 {
        self.info.iter().flatten().next().map_or(0.0, |info| info.length)
    }

    /// The second it is at.
    pub fn at(&self) -> f64 {
        let at = self.run.as_ref().map_or(self.at, Run::at);
        if self.length() > 0.0 { at.min(self.length()) } else { at }
    }

    pub fn held(&self) -> bool {
        self.held
    }

    pub fn has_next(&self) -> bool {
        self.index + 1 < self.list.len()
    }

    pub fn hold(&mut self, held: bool, cx: &mut Context<Self>) {
        if self.entry().is_none() || (!held && self.failed) {
            return;
        }
        if self.held != held {
            self.since = Some(Instant::now());
        }
        self.held = held;
        if !held && self.over {
            self.at = 0.0;
        }
        match &self.run {
            Some(run) => run.hold(held),
            None if !held => self.start(cx),
            None => {}
        }
        self.tell(false, cx);
        cx.notify();
    }

    /// Goes to second `at`.
    pub fn go(&mut self, at: f64, cx: &mut Context<Self>) {
        if self.failed || self.info.is_none() {
            return;
        }
        // The very end holds nothing to play.
        let last = if self.length() > 0.0 { (self.length() - 0.1).max(0.0) } else { f64::MAX };
        self.at = at.clamp(0.0, last);
        self.start(cx);
        self.tell(true, cx);
    }

    pub fn step(&mut self, step: isize, cx: &mut Context<Self>) {
        if step < 0 && (self.at() > AGAIN || self.index == 0) {
            return self.go(0.0, cx);
        }
        if let Some(next) = self.index.checked_add_signed(step).filter(|next| *next < self.list.len()) {
            self.index = next;
            self.held = false;
            self.open(cx);
        }
    }

    /// Has the pictures fit a window of `window` px.
    pub fn fit(&mut self, window: (u32, u32), cx: &mut Context<Self>) {
        if self.window != Some(window) {
            let old = self.window.replace(window);
            if self.is(Kind::Video) && !self.over && self.refits(old, window) {
                self.at = self.at();
                self.start(cx);
            }
        }
    }

    /// Whether the pictures made for `old` are too small or far too large in
    /// `new`. The status bar's coming and going is not worth a break.
    fn refits(&self, old: Option<(u32, u32)>, new: (u32, u32)) -> bool {
        let Some(video) = self.info.iter().flatten().find_map(|info| info.video.as_ref()) else {
            return false;
        };
        old.is_none_or(|old| {
            let part = player::fitting(video, new).0 as f32 / player::fitting(video, old).0 as f32;
            !(0.9..1.1).contains(&part)
        })
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.halt(cx);
        self.list.clear();
        self.window = None;
        self.tell(false, cx);
        cx.notify();
    }

    fn command(&mut self, command: Command, cx: &mut Context<Self>) {
        // Meant for a song that was closed meanwhile.
        if self.song().is_none() {
            return;
        }
        match command {
            Command::Play => self.hold(false, cx),
            Command::Pause => self.hold(true, cx),
            Command::Toggle => self.hold(!self.held, cx),
            Command::Stop => self.close(cx),
            Command::Next => self.step(1, cx),
            Command::Previous => self.step(-1, cx),
            Command::Skip(seconds) => self.go(self.at() + seconds, cx),
            Command::Go(at) => self.go(at, cx),
        }
    }

    /// The words for what plays: its title, or its name without the ending.
    pub fn title(&self) -> String {
        let titled = self.info.iter().flatten().find_map(|info| info.title.clone());
        titled.unwrap_or_else(|| {
            let name = self.entry().map_or("", |entry| &entry.name);
            name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_owned()
        })
    }

    pub fn artist(&self) -> Option<String> {
        self.info.iter().flatten().find_map(|info| info.artist.clone())
    }

    fn told(&self, moved: bool) -> Option<Song> {
        self.song().filter(|_| !self.failed)?;
        Some(Song {
            serial: self.serial,
            title: self.title(),
            artist: self.artist(),
            album: self.info.iter().flatten().find_map(|info| info.album.clone()),
            cover: self.cover.as_ref().map(|(path, _)| path.clone()),
            length: self.length(),
            held: self.held,
            at: self.at(),
            told: Instant::now(),
            next: self.has_next(),
            moved,
        })
    }

    /// Tells Larks's shade.
    fn tell(&mut self, moved: bool, cx: &mut Context<Self>) {
        let song = self.told(moved);
        if song.is_none() && self.shade.is_none() {
            return;
        }
        let (songs, _) = self.shade.get_or_insert_with(|| {
            let (songs, told) = async_channel::unbounded();
            let (asked, commands) = async_channel::unbounded();
            cx.background_spawn(mpris::serve(told, asked)).detach();
            let follow = cx.spawn(async move |this, cx| {
                while let Ok(command) = commands.recv().await {
                    if this.update(cx, |this: &mut Self, cx| this.command(command, cx)).is_err() {
                        return;
                    }
                }
            });
            (songs, follow)
        });
        let _ = songs.try_send(song);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, kind: Kind) -> Entry {
        Entry {
            path: PathBuf::from("/nowhere").join(name),
            name: name.into(),
            kind,
            size: 1,
            modified: std::time::SystemTime::UNIX_EPOCH,
            hidden: false,
            link: false,
        }
    }

    #[test]
    fn only_a_song_goes_on_alone_and_a_held_one_not_for_long() {
        let now = Instant::now();
        let mut playback = Playback { list: vec![entry("a.mp4", Kind::Video)], ..Default::default() };
        assert!(!playback.goes_on(now));
        playback.list = vec![entry("My song.mp3", Kind::Audio), entry("b.mp3", Kind::Audio)];
        assert!(playback.goes_on(now) && playback.has_next());
        assert_eq!(playback.title(), "My song");
        playback.held = true;
        playback.since = Some(now);
        assert!(playback.goes_on(now) && !playback.goes_on(now + 2 * HELD));
        assert!(playback.told(false).is_some_and(|song| song.held && song.next));
        playback.failed = true;
        assert!(playback.told(false).is_none());
    }
}
