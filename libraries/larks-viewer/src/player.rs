//! Plays a video or a song. FFmpeg reads the file in programs of its own, one
//! for the pictures and one for the sound; the sound goes to ALSA, which is
//! PipeWire here, and says what time it is for the pictures.
//!
//! A `Run` plays from one moment on. Going elsewhere in the file is another
//! run; a pause holds this one, so it goes on at once.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use async_channel::Sender;
use gpui::RenderImage;
use image::{Frame, RgbaImage};
use serde_json::Value;

use crate::sound::Sound;

/// Samples a second, of two channels of two bytes each.
pub const RATE: u32 = 48_000;
/// An FFmpeg that has the hardware's decoders; the system's has none.
pub const HARDWARE: &str = "/usr/libexec/larks/ffmpeg-hw";
/// How often it is tried: it fails at the start of about every second video
/// that is small (640x360), and never of those from 1080p on.
pub const TRIES: usize = 5;
const SAMPLE: usize = 4;
/// Sound written at a time, in samples: 20 ms.
const CHUNK: usize = RATE as usize / 50;
/// The most pictures a second that are shown.
const FASTEST: f64 = 60.0;

/// What a file holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    /// Seconds; 0 if it doesn't say.
    pub length: f64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub video: Option<Video>,
    pub sound: bool,
}

/// The pictures as they are seen, turned upright.
#[derive(Clone, Debug, PartialEq)]
pub struct Video {
    pub width: u32,
    pub height: u32,
    pub rate: f64,
    pub codec: String,
}

pub fn probe(path: &Path) -> Option<Info> {
    let output = Command::new("ffprobe")
        .args(["-v", "error", "-show_streams", "-show_format", "-of", "json"])
        .arg(file(path))
        .stdin(Stdio::null())
        .output()
        .ok()?;
    read_info(&serde_json::from_slice(&output.stdout).ok()?)
}

/// A name FFmpeg takes for a file, whatever is in it.
fn file(path: &Path) -> std::ffi::OsString {
    let mut name = std::ffi::OsString::from("file:");
    name.push(path);
    name
}

fn read_info(said: &Value) -> Option<Info> {
    let streams = said["streams"].as_array()?;
    let of = |kind: &str| {
        streams
            .iter()
            // A song's cover is a stream of one picture.
            .find(|stream| stream["codec_type"] == kind && stream["disposition"]["attached_pic"] != 1)
    };
    let number = |value: &Value| value.as_str().and_then(|text| text.parse::<f64>().ok());
    let sound = of("audio");
    let video = of("video").and_then(|stream| {
        let side = |name: &str| u32::try_from(stream[name].as_u64()?).ok().filter(|side| *side > 0);
        let (mut width, mut height) = (side("width")?, side("height")?);
        if let Some(shape) = ratio(&stream["sample_aspect_ratio"], ':') {
            width = (f64::from(width) * shape).round().clamp(1., 16384.) as u32;
        }
        let turned = stream["side_data_list"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|data| data["rotation"].as_f64())
            .unwrap_or(0.0);
        if (turned / 90.0).round() as i64 % 2 != 0 {
            std::mem::swap(&mut width, &mut height);
        }
        let rate = ratio(&stream["avg_frame_rate"], '/')
            .or_else(|| ratio(&stream["r_frame_rate"], '/'))
            .unwrap_or(30.0);
        Some(Video {
            width,
            height,
            rate: rate.clamp(1.0, FASTEST),
            codec: stream["codec_name"].as_str().unwrap_or_default().to_owned(),
        })
    });
    if sound.is_none() && video.is_none() {
        return None;
    }
    // Ogg keeps its tags with the stream, the others with the file.
    let tag = |name: &str| {
        [Some(&said["format"]["tags"]), sound.map(|stream| &stream["tags"])]
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .flatten()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .and_then(|(_, value)| value.as_str())
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
    };
    Some(Info {
        length: number(&said["format"]["duration"]).filter(|length| length.is_finite()).unwrap_or(0.0).max(0.0),
        title: tag("title"),
        artist: tag("artist").or_else(|| tag("album_artist")),
        album: tag("album"),
        video,
        sound: sound.is_some(),
    })
}

/// "30000/1001" or "4:3"; none for one that says nothing.
fn ratio(value: &Value, sign: char) -> Option<f64> {
    let (over, under) = value.as_str()?.split_once(sign)?;
    let (over, under) = (over.parse::<f64>().ok()?, under.parse::<f64>().ok()?);
    (over > 0.0 && under > 0.0).then(|| over / under)
}

/// How large to have the pictures: as they fit in a window of `window`
/// pixels, never larger than they are, and even.
pub fn fitting(video: &Video, window: (u32, u32)) -> (u32, u32) {
    let (width, height) = (f64::from(video.width), f64::from(video.height));
    let scale = (f64::from(window.0) / width).min(f64::from(window.1) / height).min(1.0);
    let even = |side: f64| ((side * scale / 2.0).round() as u32 * 2).max(2);
    (even(width), even(height))
}

pub enum Event {
    Picture(Arc<RenderImage>),
    /// There is a video, but not one that can be shown.
    Blind,
    /// Everything was played.
    Ended,
    /// There was nothing in it to play.
    Failed,
}

/// The time in the file, which goes on by itself from when it was last told.
#[derive(Clone, Copy)]
struct Clock {
    at: f64,
    told: Instant,
    /// It stands: held, or the sound has not begun.
    still: bool,
}

impl Clock {
    fn now(&self, now: Instant) -> f64 {
        if self.still { self.at } else { self.at + now.saturating_duration_since(self.told).as_secs_f64() }
    }

    fn tell(&mut self, at: f64, still: bool) {
        *self = Self { at, told: Instant::now(), still };
    }
}

struct State {
    clock: Clock,
    held: bool,
    /// Whether the sound tells the time; else it goes by itself.
    led: bool,
    /// Parts still playing: the pictures, the sound.
    parts: usize,
    /// Whether any of them had something to play.
    some: bool,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    stop: AtomicBool,
    readers: Mutex<Vec<Child>>,
    events: Sender<Event>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|broken| broken.into_inner())
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Starts FFmpeg with `arguments` and gives what it writes. None once
    /// the run was stopped, so that no reader outlives it.
    /// Has FFmpeg read `path`, by `decoder` if one is named.
    fn reader(
        &self,
        path: &Path,
        from: f64,
        decoder: Option<&str>,
        arguments: &[String],
    ) -> Option<std::process::ChildStdout> {
        let mut command = Command::new(if decoder.is_some() { HARDWARE } else { "ffmpeg" });
        command.args(["-v", "error", "-nostdin"]);
        if from > 0.0 {
            command.args(["-ss", &format!("{from:.3}")]);
        }
        if let Some(decoder) = decoder {
            command.args(["-c:v", decoder]);
        }
        command.arg("-i").arg(file(path)).args(arguments).arg("-");
        command.stdin(Stdio::null()).stdout(Stdio::piped());
        // SAFETY: prctl is safe to call between fork and exec.
        unsafe {
            // It does not outlive the app, however that ends.
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
        let mut readers = self.readers.lock().unwrap_or_else(|broken| broken.into_inner());
        if self.stopped() {
            return None;
        }
        let mut child = command
            .spawn()
            .inspect_err(|error| eprintln!("larks-viewer: ffmpeg: {error}"))
            .ok()?;
        let out = child.stdout.take();
        readers.push(child);
        out
    }

    /// The sound is over: what is left goes on without it.
    fn lead_ends(&self) {
        let mut state = self.state();
        state.led = false;
        if state.clock.still && !state.held {
            let at = state.clock.at;
            state.clock.tell(at, false);
        }
        drop(state);
        self.changed.notify_all();
    }

    /// One part has nothing more to play.
    fn finish(&self, some: bool) {
        let mut state = self.state();
        state.parts -= 1;
        state.some |= some;
        let (last, some) = (state.parts == 0, state.some);
        drop(state);
        if last && !self.stopped() {
            let _ = self.events.send_blocking(if some { Event::Ended } else { Event::Failed });
        }
    }
}

pub struct Run {
    shared: Arc<Shared>,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // Taken so that whoever waits is either before its look at `stop`,
        // or woken.
        drop(self.shared.state());
        self.shared.changed.notify_all();
        let shared = self.shared.clone();
        // The window does not wait for them to end.
        std::thread::spawn(move || {
            let mut readers = shared.readers.lock().unwrap_or_else(|broken| broken.into_inner());
            for reader in readers.iter_mut() {
                let _ = reader.kill();
            }
            for mut reader in readers.drain(..) {
                let _ = reader.wait();
            }
        });
    }
}

impl Run {
    /// Plays `path` from second `from`, its pictures `size` large. Held, it
    /// shows the picture there and waits.
    pub fn start(
        path: PathBuf,
        info: &Info,
        size: Option<(u32, u32)>,
        from: f64,
        held: bool,
        events: Sender<Event>,
    ) -> Self {
        let video = info.video.clone().zip(size);
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                clock: Clock { at: from, told: Instant::now(), still: true },
                held,
                led: info.sound,
                parts: usize::from(video.is_some()) + usize::from(info.sound),
                some: false,
            }),
            changed: Condvar::new(),
            stop: AtomicBool::new(false),
            readers: Mutex::default(),
            events,
        });
        if let Some((video, size)) = video {
            let (shared, path) = (shared.clone(), path.clone());
            std::thread::spawn(move || {
                // The processor takes what the hardware can't.
                let hardware = hardware(&video.codec);
                let some = hardware.is_some()
                    && (0..TRIES)
                        .any(|_| !shared.stopped() && pictures(&shared, &path, &video, size, from, hardware))
                    || !shared.stopped() && pictures(&shared, &path, &video, size, from, None);
                if !some && !shared.stopped() {
                    let _ = shared.events.send_blocking(Event::Blind);
                }
                shared.finish(some);
            });
        }
        if info.sound {
            let shared = shared.clone();
            std::thread::spawn(move || {
                let some = sounds(&shared, &path, from);
                shared.lead_ends();
                shared.finish(some);
            });
        }
        Self { shared }
    }

    /// The second in the file that plays now.
    pub fn at(&self) -> f64 {
        self.shared.state().clock.now(Instant::now())
    }

    pub fn hold(&self, held: bool) {
        let mut state = self.shared.state();
        if state.held != held {
            state.held = held;
            let at = state.clock.now(Instant::now());
            // The sound says when it goes on; without any, it does now.
            let waits = held || state.clock.still;
            state.clock.tell(at, waits);
            drop(state);
            self.shared.changed.notify_all();
        }
    }
}

/// The phone's own decoder for `codec`, which takes far less power, if what
/// uses it is installed.
fn hardware(codec: &str) -> Option<&'static str> {
    match codec {
        _ if !Path::new(HARDWARE).exists() => None,
        "h264" => Some("h264_v4l2m2m"),
        "hevc" => Some("hevc_v4l2m2m"),
        _ => None,
    }
}

/// Shows the pictures as their time comes. True if there were any.
fn pictures(shared: &Shared, path: &Path, video: &Video, size: (u32, u32), from: f64, decoder: Option<&str>) -> bool {
    let (width, height) = size;
    let arguments = [
        "-map", "0:V:0", "-vf", &format!("scale={width}:{height}:flags=bilinear"), "-r", &format!("{:.4}", video.rate),
        "-pix_fmt", "bgra", "-f", "rawvideo",
    ]
    .map(str::to_owned);
    let Some(mut out) = shared.reader(path, from, decoder, &arguments) else {
        return false;
    };
    widen(&out);
    let bytes = width as usize * height as usize * 4;
    let mut index = 0_u64;
    let mut shown = Instant::now();
    loop {
        let mut frame = vec![0_u8; bytes];
        if out.read_exact(&mut frame).is_err() {
            return index > 0;
        }
        let at = from + index as f64 / video.rate;
        index += 1;
        {
            let mut state = shared.state();
            // The first is shown at once, whatever plays.
            if index == 1 && !state.led && !state.held {
                state.clock.tell(from, false);
            }
            while index > 1 {
                if shared.stopped() {
                    return true;
                }
                let ahead = at - state.clock.now(Instant::now());
                let wait = if state.held || state.clock.still {
                    Duration::from_secs(3600)
                } else if ahead > 0.001 {
                    Duration::from_secs_f64(ahead.min(3600.0))
                } else {
                    break;
                };
                state = shared.changed.wait_timeout(state, wait).unwrap_or_else(|broken| broken.into_inner()).0;
                if !state.led && !state.held && state.clock.still {
                    let now = state.clock.at;
                    state.clock.tell(now, false);
                }
            }
            // Too late: the next one is due already. Some are shown even if
            // all of them are late.
            let late = state.clock.now(Instant::now()) - at > 2.0 / video.rate;
            if index > 1 && late && shown.elapsed() < Duration::from_millis(120) {
                continue;
            }
        }
        shown = Instant::now();
        let Some(image) = RgbaImage::from_raw(width, height, frame) else {
            return false;
        };
        // One waits at most: a window that is not drawn holds none up.
        let image = Arc::new(RenderImage::new([Frame::new(image)]));
        if shared.stopped() || shared.events.send_blocking(Event::Picture(image)).is_err() {
            return true;
        }
    }
}

/// Waits until what is written was heard. PipeWire goes on telling of some
/// samples after the last one, so no longer than those there now take.
fn outlast(mut waiting: impl FnMut() -> u64, stopped: impl Fn() -> bool) {
    let rest = Duration::from_secs_f64(waiting() as f64 / f64::from(RATE));
    let since = Instant::now();
    while since.elapsed() < rest && waiting() > 0 && !stopped() {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Plays the sound and tells the time by it. True if there was any.
fn sounds(shared: &Shared, path: &Path, from: f64) -> bool {
    let rate = RATE.to_string();
    let arguments =
        ["-map", "0:a:0", "-ac", "2", "-ar", &rate, "-c:a", "pcm_s16le", "-f", "s16le"].map(str::to_owned);
    let Some(mut out) = shared.reader(path, from, None, &arguments) else {
        return false;
    };
    let mut sound = match Sound::open(RATE) {
        Ok(sound) => Some(sound),
        Err(error) => {
            // Without a way out the time still goes on, by the clock.
            eprintln!("larks-viewer: sound: {error}");
            None
        }
    };
    let mut written = 0_u64;
    let mut chunk = vec![0_u8; CHUNK * SAMPLE];
    let second = |samples: u64| from + samples as f64 / f64::from(RATE);
    loop {
        {
            let mut state = shared.state();
            if state.held {
                // What was written is heard to its end, a tenth of a second.
                state.clock.tell(second(written), true);
            }
            while state.held && !shared.stopped() {
                state = shared.changed.wait(state).unwrap_or_else(|broken| broken.into_inner());
            }
        }
        if shared.stopped() {
            return true;
        }
        let read = fill(&mut out, &mut chunk);
        let samples = read / SAMPLE;
        if samples == 0 {
            break;
        }
        let heard = match &mut sound {
            Some(sound) => sound.write(&chunk[..samples * SAMPLE]).map(|()| sound.waiting()),
            None => {
                std::thread::sleep(Duration::from_secs_f64(samples as f64 / f64::from(RATE)));
                Ok(0)
            }
        };
        let waiting = heard.unwrap_or_else(|error| {
            eprintln!("larks-viewer: sound: {error}");
            sound = None;
            0
        });
        written += samples as u64;
        let mut state = shared.state();
        if !state.held {
            let first = state.clock.still;
            state.clock.tell(second(written.saturating_sub(waiting)).max(from), false);
            drop(state);
            if first {
                shared.changed.notify_all();
            }
        }
    }
    // The rest of it is heard before this is over.
    if let Some(sound) = &mut sound {
        outlast(|| sound.waiting(), || shared.stopped());
    }
    written > 0
}

/// Reads until `buffer` is full or there is no more.
fn fill(from: &mut impl Read, buffer: &mut [u8]) -> usize {
    let mut read = 0;
    while read < buffer.len() {
        match from.read(&mut buffer[read..]) {
            Ok(0) => break,
            Ok(more) => read += more,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    read
}

/// Lets more of a picture wait in the pipe, so it takes fewer turns.
fn widen(out: &std::process::ChildStdout) {
    use std::os::fd::AsRawFd;
    // SAFETY: a valid descriptor; it stays as it was where this is refused.
    unsafe { libc::fcntl(out.as_raw_fd(), libc::F_SETPIPE_SZ, 1 << 20) };
}

/// "4:05", "1:02:03".
pub fn time(seconds: f64) -> String {
    let whole = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_that_never_runs_dry_still_ends() {
        let since = Instant::now();
        outlast(|| u64::from(RATE) / 10, || false);
        assert!((0.1..1.0).contains(&since.elapsed().as_secs_f64()));
    }

    #[test]
    fn a_video_is_told_from_a_cover_and_turned_upright() {
        let said = serde_json::json!({
            "streams": [
                {"codec_type": "video", "codec_name": "mjpeg", "width": 500, "height": 500,
                 "disposition": {"attached_pic": 1}},
                {"codec_type": "audio", "tags": {"TITLE": "Song", "artist": " "}},
            ],
            "format": {"duration": "61.5", "tags": {"album": "Album"}},
        });
        let info = read_info(&said).unwrap();
        assert!(info.sound && info.video.is_none());
        assert_eq!((info.length, info.title.as_deref(), info.artist), (61.5, Some("Song"), None));
        assert_eq!(info.album.as_deref(), Some("Album"));

        let said = serde_json::json!({
            "streams": [{"codec_type": "video", "codec_name": "h264", "width": 1920, "height": 1080,
                "avg_frame_rate": "30000/1001", "side_data_list": [{"rotation": -90}]}],
            "format": {},
        });
        let video = read_info(&said).unwrap().video.unwrap();
        assert_eq!((video.width, video.height), (1080, 1920));
        assert!((video.rate - 29.97).abs() < 0.01);
        assert_eq!(read_info(&serde_json::json!({"streams": []})), None);
    }

    #[test]
    fn pictures_fit_the_window_and_are_even() {
        let video = |width, height| Video { width, height, rate: 30., codec: String::new() };
        assert_eq!(fitting(&video(1920, 1080), (1216, 2688)), (1216, 684));
        assert_eq!(fitting(&video(321, 241), (1216, 2688)), (322, 242));
        assert_eq!(fitting(&video(1, 1000), (100, 100)), (2, 100));
    }

    #[test]
    fn times_read_as_on_a_clock() {
        assert_eq!([time(0.), time(65.9), time(3723.), time(-1.)], ["0:00", "1:05", "1:02:03", "0:00"]);
    }

    fn clip(name: &str, arguments: &[&str]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("larks-files-{}-{name}", std::process::id()));
        let made = Command::new("ffmpeg").args(["-v", "error", "-y"]).args(arguments).arg(&path).status();
        assert!(made.is_ok_and(|status| status.success()));
        path
    }

    /// The pictures of `run` until it ends, and when they came.
    fn watch(events: &async_channel::Receiver<Event>) -> (Vec<Instant>, bool) {
        let mut came = Vec::new();
        loop {
            match events.recv_blocking().unwrap() {
                Event::Picture(_) => came.push(Instant::now()),
                Event::Blind => {}
                Event::Ended => return (came, true),
                Event::Failed => return (came, false),
            }
        }
    }

    #[test]
    fn a_silent_video_plays_in_its_time_and_can_be_held() {
        let path = clip("silent.mkv", &["-f", "lavfi", "-i", "testsrc=s=64x36:r=20:d=2", "-c:v", "ffv1"]);
        let info = probe(&path).unwrap();
        assert!((info.length - 2.0).abs() < 0.1 && !info.sound);
        let (sender, events) = async_channel::bounded(1);
        let start = |from, held| Run::start(path.clone(), &info, Some((64, 36)), from, held, sender.clone());

        let run = start(1.0, false);
        let (came, whole) = watch(&events);
        let took = came.last().unwrap().duration_since(came[0]).as_secs_f64();
        assert!(whole && came.len() >= 15, "{} pictures", came.len());
        assert!((took - 0.95).abs() < 0.2, "took {took}");
        assert!(run.at() >= 1.9);
        drop(run);

        // Held, only the first shows, and the time stands until it goes on.
        let run = start(1.5, true);
        assert!(matches!(events.recv_blocking(), Ok(Event::Picture(_))));
        std::thread::sleep(Duration::from_millis(300));
        assert!(events.is_empty());
        assert_eq!(run.at(), 1.5);
        run.hold(false);
        assert!(watch(&events).1);
        drop(run);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_file_with_nothing_to_play_fails() {
        let path = std::env::temp_dir().join(format!("larks-files-{}-broken.mp4", std::process::id()));
        std::fs::write(&path, b"not a video").unwrap();
        assert_eq!(probe(&path), None);
        let info = Info {
            length: 1., title: None, artist: None, album: None, sound: false,
            video: Some(Video { width: 64, height: 36, rate: 30., codec: "hevc".into() }),
        };
        let (sender, events) = async_channel::bounded(1);
        let _run = Run::start(path.clone(), &info, Some((64, 36)), 0., false, sender);
        assert!(!watch(&events).1);
        std::fs::remove_file(path).unwrap();
    }
}
