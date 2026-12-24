//! The song that plays, told to Larks (its shade, lock screen and headset
//! buttons) as MPRIS has it. The name is on the bus only while there is one.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use async_channel::{Receiver, Sender};
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, Value};

use crate::owner;

const PATH: &str = "/org/mpris/MediaPlayer2";
const MICRO: f64 = 1e6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Play,
    Pause,
    Toggle,
    Stop,
    Next,
    Previous,
    /// So many seconds on, or back.
    Skip(f64),
    Go(f64),
}

/// What is said of the song.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    /// Another for each song played.
    pub serial: u64,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover: Option<PathBuf>,
    pub length: f64,
    pub held: bool,
    /// The second it was at, and when.
    pub at: f64,
    pub told: Instant,
    pub next: bool,
    /// It was moved to another second.
    pub moved: bool,
}

impl Song {
    fn position(&self) -> i64 {
        let on = if self.held { 0.0 } else { self.told.elapsed().as_secs_f64() };
        let at = self.at + on;
        ((if self.length > 0.0 { at.min(self.length) } else { at }) * MICRO) as i64
    }

    fn track(&self) -> ObjectPath<'static> {
        ObjectPath::try_from(format!("/org/larks/Files/song/{}", self.serial)).expect("a valid path")
    }

    fn metadata(&self) -> HashMap<&'static str, Value<'static>> {
        let mut said = HashMap::from([
            ("mpris:trackid", Value::from(self.track())),
            ("xesam:title", Value::from(self.title.clone())),
        ]);
        if self.length > 0.0 {
            said.insert("mpris:length", Value::from((self.length * MICRO) as i64));
        }
        if let Some(artist) = &self.artist {
            said.insert("xesam:artist", Value::from(vec![artist.clone()]));
        }
        if let Some(album) = &self.album {
            said.insert("xesam:album", Value::from(album.clone()));
        }
        if let Some(cover) = &self.cover {
            said.insert("mpris:artUrl", Value::from(format!("file://{}", crate::ops::encode(cover))));
        }
        said
    }
}

#[derive(Clone)]
struct Told(Arc<Mutex<Option<Song>>>);

impl Told {
    fn song(&self) -> MutexGuard<'_, Option<Song>> {
        self.0.lock().unwrap_or_else(|broken| broken.into_inner())
    }
}

struct Root;

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        (owner().raise)();
    }
    fn quit(&self) {}
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> &str {
        owner().name
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        owner().id
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct Player {
    told: Told,
    commands: Sender<Command>,
}

impl Player {
    fn ask(&self, command: Command) {
        let _ = self.commands.try_send(command);
    }
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        self.ask(Command::Next);
    }
    fn previous(&self) {
        self.ask(Command::Previous);
    }
    fn play(&self) {
        self.ask(Command::Play);
    }
    fn pause(&self) {
        self.ask(Command::Pause);
    }
    fn play_pause(&self) {
        self.ask(Command::Toggle);
    }
    fn stop(&self) {
        self.ask(Command::Stop);
    }
    fn seek(&self, offset: i64) {
        self.ask(Command::Skip(offset as f64 / MICRO));
    }
    fn set_position(&self, track: ObjectPath<'_>, position: i64) {
        // One meant for a song that is over is not for this one.
        let ours = self.told.song().as_ref().is_some_and(|song| song.track() == track);
        if ours && position >= 0 {
            self.ask(Command::Go(position as f64 / MICRO));
        }
    }
    fn open_uri(&self, _uri: &str) {}

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        match &*self.told.song() {
            None => "Stopped",
            Some(song) if song.held => "Paused",
            Some(_) => "Playing",
        }
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<&'static str, Value<'static>> {
        self.told.song().as_ref().map(Song::metadata).unwrap_or_default()
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.told.song().as_ref().map_or(0, Song::position)
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.told.song().as_ref().is_some_and(|song| song.next)
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.told.song().as_ref().is_some_and(|song| song.length > 0.0)
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

/// Tells what comes on `songs`, and passes on what is asked of the player.
pub async fn serve(songs: Receiver<Option<Song>>, commands: Sender<Command>) {
    if let Err(error) = tell(songs, commands).await {
        eprintln!("larks-viewer: media controls: {error}");
    }
}

async fn tell(songs: Receiver<Option<Song>>, commands: Sender<Command>) -> zbus::Result<()> {
    let name = format!("org.mpris.MediaPlayer2.Larks{}", owner().name);
    let told = Told(Arc::default());
    let bus = zbus::connection::Builder::session()?
        .serve_at(PATH, Root)?
        .serve_at(PATH, Player { told: told.clone(), commands })?
        .build()
        .await?;
    let player = bus.object_server().interface::<_, Player>(PATH).await?;
    let mut named = false;
    while let Ok(mut song) = songs.recv().await {
        // Only the last of several counts.
        while let Ok(newer) = songs.try_recv() {
            song = newer;
        }
        let old = std::mem::replace(&mut *told.song(), song.clone());
        let Some(song) = song else {
            if named {
                player.get().await.playback_status_changed(player.signal_emitter()).await?;
                bus.release_name(name.as_str()).await?;
                named = false;
            }
            continue;
        };
        if !named {
            bus.request_name(name.as_str()).await?;
            named = true;
            continue;
        }
        let emitter = player.signal_emitter();
        let now = player.get().await;
        let old = old.as_ref();
        if old.is_none_or(|old| old.metadata() != song.metadata()) {
            now.metadata_changed(emitter).await?;
            now.can_seek_changed(emitter).await?;
        }
        if old.is_none_or(|old| old.next != song.next) {
            now.can_go_next_changed(emitter).await?;
        }
        if old.is_none_or(|old| old.held != song.held) {
            now.playback_status_changed(emitter).await?;
        }
        if song.moved {
            Player::seeked(emitter, song.position()).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_song_stands_and_none_goes_past_its_end() {
        let mut song = Song {
            serial: 3,
            title: "Song".into(),
            artist: None,
            album: None,
            cover: Some("/a b.png".into()),
            length: 10.0,
            held: true,
            at: 4.0,
            told: Instant::now() - std::time::Duration::from_secs(60),
            next: false,
            moved: false,
        };
        assert_eq!(song.position(), 4_000_000);
        assert_eq!(song.metadata()["mpris:artUrl"], Value::from("file:///a%20b.png"));
        assert!(!song.metadata().contains_key("xesam:artist"));
        song.held = false;
        assert_eq!(song.position(), 10_000_000);
    }
}
