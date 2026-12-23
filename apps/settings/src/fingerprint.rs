//! The fingers fprintd knows for this user on its default reader: listing
//! them, adding one and removing one.
//!
//! Listing asks fprintd. Adding and removing go through Larks's fingerprint
//! session, `larksd --fingerprint-settings`, which sudo starts as root for
//! this one command without a password: the lock PIN opens it, since
//! fingerprints never unlock without one, and the session keeps the PIN for
//! readers that want it proven again for each finger added. The PIN goes
//! on the session's input, never in its arguments, environment or logs.
//! While the phone is locked Larks holds the reader to unlock it, and it
//! is busy here.
//!
//! An optical reader under the screen lights itself for each touch, but
//! nothing marks it while the phone is unlocked: Settings rings it, where
//! Larks's `/etc/larks/fingerprint.json` places it on the panel.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Lines, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use futures_lite::StreamExt;
use serde_json::{Value, json};
use zbus::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

const NAME: &str = "net.reactivated.Fprint";
const DEVICE: &str = "net.reactivated.Fprint.Device";

/// fprintd's slots for fingers, taken in this order as fingerprints are
/// added. fprintd knows only these ten; the names people give fingerprints
/// are Settings' own, kept by slot in `names()`.
pub const SLOTS: [&str; 10] = [
    "right-thumb",
    "right-index-finger",
    "right-middle-finger",
    "right-ring-finger",
    "right-little-finger",
    "left-thumb",
    "left-index-finger",
    "left-middle-finger",
    "left-ring-finger",
    "left-little-finger",
];

/// The longest name a fingerprint takes, in characters.
pub const NAME_LENGTH: usize = 40;

fn names_file() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .map(|state| state.join("larks/settings/fingerprints.json"))
}

/// The names given to fingerprints, by fprintd's slot.
pub fn names() -> HashMap<String, String> {
    names_file()
        .and_then(|file| std::fs::read(file).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Keeps `names`, written beside the file and renamed over it.
pub fn save_names(names: &HashMap<String, String>) -> std::io::Result<()> {
    let file = names_file().ok_or(std::io::ErrorKind::NotFound)?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let temporary = file.with_extension("tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(names)?)?;
    std::fs::rename(&temporary, &file)
}

/// Where an optical sensor is on the panel, all as parts of the panel's
/// width: how far its left edge is from the left, its top edge from the
/// bottom, and its width and height. A window need not start at the panel's
/// top, but it ends at its bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sensor {
    left: f32,
    up: f32,
    width: f32,
    height: f32,
}

impl Sensor {
    /// Left, top, width and height in an upright window of this size.
    pub fn place(self, window: (f32, f32)) -> [f32; 4] {
        [
            self.left * window.0,
            window.1 - self.up * window.0,
            self.width * window.0,
            self.height * window.0,
        ]
    }
}

fn reader() -> Option<Value> {
    serde_json::from_slice(&std::fs::read("/etc/larks/fingerprint.json").ok()?).ok()
}

/// None for a reader not under the screen.
pub fn sensor() -> Option<Sensor> {
    sensor_in(&reader()?)
}

/// How many touches this phone's reader takes for a finger. fprintd names the
/// most any reader of the driver takes, and larksd passes that on.
pub fn touches() -> Option<u32> {
    let touches = reader()?["enroll_touches"].as_u64()?;
    u32::try_from(touches).ok().filter(|&touches| touches > 0)
}

fn sensor_in(place: &Value) -> Option<Sensor> {
    let number = |key: &str| place[key].as_f64().map(|value| value as f32);
    let (panel_width, panel_height) = (number("panel_width")?, number("panel_height")?);
    (panel_width > 0.0 && panel_height > 0.0).then_some(Sensor {
        left: number("x")? / panel_width,
        up: (panel_height - number("y")?) / panel_width,
        width: number("width")? / panel_width,
        height: number("height")? / panel_width,
    })
}

/// What a finger on the reader came to, while someone is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scan {
    Match,
    /// Another finger than the ones enrolled.
    NoMatch,
    /// Not read well enough to tell.
    Again,
    /// The phone was locked: the lock screen needs the reader.
    Locked,
    /// The reader cannot be used.
    Unavailable,
}

/// What fprintd's `VerifyStatus` means; as larksd's lock screen reads it,
/// anything unknown is no match.
fn scan_status(status: &str, done: bool) -> Scan {
    match (status, done) {
        ("verify-match", true) => Scan::Match,
        ("verify-no-match", true) => Scan::NoMatch,
        (
            "verify-retry-scan"
            | "verify-swipe-too-short"
            | "verify-finger-not-centered"
            | "verify-remove-and-retry"
            | "verify-too-fast",
            false,
        ) => Scan::Again,
        _ => Scan::Unavailable,
    }
}

/// The reader, claimed: let go when this is dropped, however that comes.
struct Claimed(Connection, OwnedObjectPath);

impl Drop for Claimed {
    fn drop(&mut self) {
        let (bus, device) = (self.0.clone(), self.1.clone());
        // fprintd answers only once its driver has cleaned up.
        std::thread::spawn(move || {
            futures_lite::future::block_on(async {
                for method in ["VerifyStop", "Release"] {
                    let _ = bus
                        .call_method(Some(NAME), &device, Some(DEVICE), method, &())
                        .await;
                }
            })
        });
    }
}

/// A scan that failed after listening this long was the finger's fault, as
/// one lifted early; the reader works.
const LISTENED: Duration = Duration::from_millis(500);
/// This many failures at once in a row, and it does not.
const DEAD: u32 = 3;

/// Reads fingers until one matches or the reader cannot go on, telling
/// `scans` of each. Dropping the future lets the reader go.
pub async fn scan(scans: async_channel::Sender<Scan>) {
    let last = match read_fingers(&scans).await {
        Ok(last) => last,
        Err(error) => {
            log::warn!("the fingerprint reader cannot be used: {error}");
            Scan::Unavailable
        }
    };
    let _ = scans.send(last).await;
}

async fn read_fingers(scans: &async_channel::Sender<Scan>) -> zbus::Result<Scan> {
    let bus = Connection::system().await?;
    let path = device(&bus).await?;
    let reader = zbus::Proxy::new(&bus, NAME, path.clone(), DEVICE).await?;
    let locks = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .path_namespace("/org/freedesktop/login1/session")?
        .build();
    let mut locks = zbus::MessageStream::for_match_rule(locks, &bus, None).await?;
    // Before the first scan starts, to miss no answer.
    let mut answers = reader.receive_signal("VerifyStatus").await?;
    reader.call::<_, _, ()>("Claim", &("",)).await?;
    let _claimed = Claimed(bus.clone(), path);
    let mut failed = 0;
    loop {
        let started = Instant::now();
        reader.call::<_, _, ()>("VerifyStart", &("any",)).await?;
        loop {
            enum Said {
                Answer(Option<zbus::Message>),
                Session(Option<zbus::Result<zbus::Message>>),
            }
            let said =
                futures_lite::future::or(async { Said::Answer(answers.next().await) }, async {
                    Said::Session(locks.next().await)
                })
                .await;
            let answer = match said {
                Said::Session(Some(Ok(change))) if locked(&change) => return Ok(Scan::Locked),
                Said::Session(Some(_)) => continue,
                Said::Answer(None) | Said::Session(None) => return Ok(Scan::Unavailable),
                Said::Answer(Some(answer)) => answer,
            };
            let (status, done): (String, bool) = answer.body().deserialize()?;
            match scan_status(&status, done) {
                Scan::Match => return Ok(Scan::Match),
                Scan::Again => {
                    let _ = scans.send(Scan::Again).await;
                    continue;
                }
                Scan::NoMatch => {
                    failed = 0;
                    let _ = scans.send(Scan::NoMatch).await;
                }
                _ if started.elapsed() >= LISTENED => {
                    failed = 0;
                    let _ = scans.send(Scan::Again).await;
                }
                _ => {
                    failed += 1;
                    if failed >= DEAD {
                        return Ok(Scan::Unavailable);
                    }
                }
            }
            break;
        }
        reader.call::<_, _, ()>("VerifyStop", &()).await?;
    }
}

/// Whether logind says with `change` that a session was locked.
fn locked(change: &zbus::Message) -> bool {
    type Changed = (String, HashMap<String, OwnedValue>, Vec<String>);
    let Ok((_, values, _)) = change.body().deserialize::<Changed>() else {
        return false;
    };
    values
        .get("LockedHint")
        .is_some_and(|hint| bool::try_from(hint).unwrap_or(false))
}

/// How adding a finger goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    /// The reader takes up to `of` touches; `done` are in. Readers may
    /// count a touch as more than one, and finish early.
    Touches {
        done: u32,
        of: u32,
    },
    /// The last touch did not count, and why.
    Again(&'static str),
    Added,
    Failed(String),
}

async fn device(bus: &Connection) -> zbus::Result<OwnedObjectPath> {
    bus.call_method(
        Some(NAME),
        "/net/reactivated/Fprint/Manager",
        Some("net.reactivated.Fprint.Manager"),
        "GetDefaultDevice",
        &(),
    )
    .await?
    .body()
    .deserialize()
}

/// The fingers on the reader, in fprintd's names; None without a reader or
/// fprintd.
pub async fn enrolled() -> Option<Vec<String>> {
    let bus = Connection::system().await.ok()?;
    let device = device(&bus).await.ok()?;
    let listed = bus
        .call_method(
            Some(NAME),
            &device,
            Some(DEVICE),
            "ListEnrolledFingers",
            &(""),
        )
        .await;
    match listed {
        Ok(reply) => reply.body().deserialize::<Vec<String>>().ok(),
        Err(error) if fprint_error(&error) == Some("NoEnrolledPrints") => Some(Vec::new()),
        Err(error) => {
            eprintln!("settings: asking fprintd for fingers: {error}");
            None
        }
    }
}

/// The name of fprintd's error, after its prefix.
fn fprint_error(error: &zbus::Error) -> Option<&str> {
    match error {
        zbus::Error::MethodError(name, _, _) => {
            name.as_str().strip_prefix("net.reactivated.Fprint.Error.")
        }
        _ => None,
    }
}

/// What Larks's fingerprint session says once it is open.
#[derive(Debug, PartialEq)]
pub enum Event {
    /// The fingers on the reader, after each change.
    Fingers(Vec<String>),
    /// How adding the finger goes.
    Progress(Progress),
    /// A finger the reader would not remove, and why.
    Refused(String),
    /// The session ended; the PIN opens another.
    Ended,
}

/// What came of opening the session.
pub enum Opened {
    /// Open, with the fingers on the reader.
    Open(Session, Vec<String>),
    WrongPin,
    /// Too many wrong PINs: the PIN is taken again after these seconds.
    Wait(u32),
    /// No lock PIN is set.
    NoPin,
    /// The session did not start, or said nothing it should.
    Failed,
}

/// Larks's fingerprint session, open while this lives.
pub struct Session {
    input: ChildStdin,
    /// What the session says, until it ends.
    pub events: async_channel::Receiver<Event>,
}

impl Session {
    /// Starts the session and gives it `pin`. Blocks until it answers.
    pub fn open(pin: &str) -> Opened {
        if pin.is_empty() || pin.contains(['\n', '\r', '\0']) {
            return Opened::WrongPin;
        }
        // The compositor that started Settings names itself, and sudo's
        // rule allows only Larks's own binary.
        let binary = std::env::var_os("LARKS_COMPOSITOR_BINARY")
            .filter(|binary| !binary.is_empty())
            .unwrap_or_else(|| "larksd".into());
        let Ok(mut child) = Command::new("sudo")
            .args(["-n", "--"])
            .arg(binary)
            .arg("--fingerprint-settings")
            .env("LC_ALL", "C")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| eprintln!("settings: starting the fingerprint session: {error}"))
        else {
            return Opened::Failed;
        };
        let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Opened::Failed;
        };
        let mut lines = BufReader::new(output).lines();
        let opened = loop {
            let Some(said) = lines
                .next()
                .and_then(Result::ok)
                .and_then(|line| serde_json::from_str::<Value>(&line).ok())
            else {
                break Opened::Failed;
            };
            match said["event"].as_str() {
                Some("pin") => {
                    if writeln!(input, "{pin}").is_err() {
                        break Opened::Failed;
                    }
                }
                Some("ready") => {
                    let (sender, events) = async_channel::unbounded();
                    std::thread::spawn(move || follow(child, lines, sender));
                    return Opened::Open(Session { input, events }, fingers(&said));
                }
                Some("wrong-pin") => break Opened::WrongPin,
                Some("rate-limited") => {
                    let ms = said["retry_ms"].as_u64().unwrap_or(0);
                    break Opened::Wait(ms.div_ceil(1000).max(1) as u32);
                }
                Some("pin-not-configured") => break Opened::NoPin,
                _ => break Opened::Failed,
            }
        };
        drop(input);
        let _ = child.wait();
        opened
    }

    /// Adds `finger`; `events` follow it. False when the session is gone.
    pub fn add(&mut self, finger: &str) -> bool {
        self.send(json!({"command": "enroll", "finger": finger}))
    }

    /// Removes `finger`; the fingers follow on `events`.
    pub fn remove(&mut self, finger: &str) -> bool {
        self.send(json!({"command": "delete", "finger": finger}))
    }

    /// Stops adding a finger.
    pub fn cancel(&mut self) {
        self.send(json!({"command": "cancel"}));
    }

    fn send(&mut self, command: Value) -> bool {
        writeln!(self.input, "{command}").is_ok()
    }
}

fn fingers(said: &Value) -> Vec<String> {
    said["fingers"]
        .as_array()
        .map(|fingers| {
            fingers
                .iter()
                .filter_map(Value::as_str)
                .filter(|finger| SLOTS.contains(finger))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Reads the open session until it ends, then lets it go.
fn follow(
    mut child: Child,
    lines: Lines<BufReader<ChildStdout>>,
    events: async_channel::Sender<Event>,
) {
    for line in lines.map_while(Result::ok) {
        let Ok(said) = serde_json::from_str::<Value>(&line) else {
            break;
        };
        if let Some(event) = event(&said)
            && events.send_blocking(event).is_err()
        {
            break;
        }
    }
    let _ = events.send_blocking(Event::Ended);
    let _ = child.wait();
}

/// What a line from the session means here, if anything.
fn event(said: &Value) -> Option<Event> {
    let failed = |why: &str| Some(Event::Progress(Progress::Failed(why.to_owned())));
    match said["event"].as_str()? {
        "ready" => Some(Event::Fingers(fingers(said))),
        "expired" => Some(Event::Ended),
        "enrollment" => {
            let count = |key: &str| said[key].as_u64().unwrap_or(0) as u32;
            let touches = Progress::Touches {
                done: count("completed"),
                of: count("total"),
            };
            let step = match said["status"].as_str()? {
                "started" | "enroll-stage-passed" => touches,
                "enroll-completed" => Progress::Added,
                "enroll-retry-scan" => Progress::Again("Touch the sensor again"),
                "enroll-swipe-too-short" | "enroll-finger-not-centered" => {
                    Progress::Again("Put your finger in the middle of the sensor")
                }
                "enroll-remove-and-retry" => Progress::Again("Lift your finger, then touch again"),
                "enroll-duplicate" => return failed("This fingerprint is already added"),
                "enroll-data-full" => {
                    return failed("The reader has no room for another fingerprint");
                }
                "enroll-disconnected" => return failed("The reader went away"),
                // Some readers say no more than this, for a finger already
                // added or a full reader too.
                "enroll-failed" | "enroll-unknown-error" => {
                    return failed(
                        "The reader could not add this fingerprint. Try again, or another finger",
                    );
                }
                _ => return None,
            };
            Some(Event::Progress(step))
        }
        "error" => match said["code"].as_str()? {
            "delete-failed" => Some(Event::Refused("The reader would not remove it".to_owned())),
            "already-enrolled" => failed("This fingerprint is already added"),
            "wrong-pin" | "rate-limited" | "pin-authorization-failed" | "pin-not-configured" => {
                failed("The reader did not take the PIN")
            }
            _ => failed("The reader could not add this fingerprint. Try again, or another finger"),
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_lines_mean_events() {
        let event = |line: Value| event(&line);
        assert_eq!(
            event(json!({"event": "ready", "fingers": ["right-thumb", "nose"]})),
            Some(Event::Fingers(vec!["right-thumb".to_owned()]))
        );
        assert_eq!(
            event(
                json!({"event": "enrollment", "status": "enroll-stage-passed", "completed": 2, "total": 10})
            ),
            Some(Event::Progress(Progress::Touches { done: 2, of: 10 }))
        );
        assert_eq!(
            event(
                json!({"event": "enrollment", "status": "enroll-completed", "completed": 10, "total": 10})
            ),
            Some(Event::Progress(Progress::Added))
        );
        assert_eq!(
            event(json!({"event": "enrollment", "status": "cancelled"})),
            None
        );
        assert!(matches!(
            event(json!({"event": "error", "code": "enrollment-failed"})),
            Some(Event::Progress(Progress::Failed(_)))
        ));
        assert!(matches!(
            event(json!({"event": "error", "code": "delete-failed"})),
            Some(Event::Refused(_))
        ));
        assert_eq!(event(json!({"event": "expired"})), Some(Event::Ended));
    }

    #[test]
    fn only_a_finished_match_matches() {
        assert_eq!(scan_status("verify-match", true), Scan::Match);
        assert_eq!(scan_status("verify-match", false), Scan::Unavailable);
        assert_eq!(scan_status("verify-no-match", true), Scan::NoMatch);
        assert_eq!(scan_status("verify-too-fast", false), Scan::Again);
        assert_eq!(scan_status("verify-retry-scan", true), Scan::Unavailable);
        assert_eq!(scan_status("verify-unknown-error", true), Scan::Unavailable);
    }

    #[test]
    fn the_sensor_stays_put_in_a_window_under_the_status_bar() {
        let place = json!({"x": 488, "y": 1904, "width": 240, "height": 240,
            "panel_width": 1216, "panel_height": 2688});
        let sensor = sensor_in(&place).unwrap();
        let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
        assert!(near(
            sensor.place((1216., 2688.)),
            [488., 1904., 240., 240.]
        ));
        assert!(near(
            sensor.place((1216., 2600.)),
            [488., 1816., 240., 240.]
        ));
        assert!(near(sensor.place((608., 1344.)), [244., 952., 120., 120.]));
    }

    /// Lists the fingers on a phone: `cargo test -- --ignored --nocapture
    /// lists_fingers`, as the session's user.
    #[test]
    #[ignore]
    fn lists_fingers() {
        println!("{:?}", futures_lite::future::block_on(enrolled()));
    }
}
