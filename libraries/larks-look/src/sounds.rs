//! The phone's sounds: the ringtones and notification sounds to pick from,
//! what Settings keeps picked, and the ring's vibration. Settings, Calls and
//! its ringer share them; larksd plays the notifications' and reads the same
//! keys of the `sound` section.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use serde_json::Value;

/// Where the apps' package puts Larks's sounds.
const FOLDER: &str = "/usr/share/larks/sounds";
const THEME: &str = "/usr/share/sounds/freedesktop/stereo";

/// What a setting holds when its sound is picked to be none.
pub const NONE: &str = "none";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ringtone,
    Notification,
}

impl Kind {
    /// The setting's path in Larks's document.
    pub fn setting(self) -> &'static str {
        match self {
            Self::Ringtone => "sound.ringtone",
            Self::Notification => "sound.notification",
        }
    }

    /// Larks's own, while none is picked.
    pub fn default_file(self) -> PathBuf {
        Path::new(THEME).join(match self {
            Self::Ringtone => "phone-incoming-call.oga",
            Self::Notification => "message-new-instant.oga",
        })
    }

    /// PipeWire's role, which gives it its volume.
    fn role(self) -> &'static str {
        match self {
            Self::Ringtone => "Ringtone",
            Self::Notification => "Notification",
        }
    }

    /// Larks's folder of them, then the user's own.
    fn folders(self) -> Vec<PathBuf> {
        let (shipped, own) = match self {
            Self::Ringtone => ("ringtones", "Ringtones"),
            Self::Notification => ("notifications", "Notifications"),
        };
        let mut folders = vec![Path::new(FOLDER).join(shipped)];
        folders.extend(std::env::var_os("HOME").map(|home| Path::new(&home).join(own)));
        folders
    }

    /// The sounds to pick from, by name.
    pub fn list(self) -> Vec<Sound> {
        let mut sounds: Vec<Sound> = self
            .folders()
            .iter()
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flatten()
            .filter_map(|entry| Sound::of(entry.ok()?.path()))
            .collect();
        sounds.sort_by_key(|sound| sound.name.to_lowercase());
        sounds
    }

    /// Plays `file` once, at this kind's volume.
    pub fn play(self, file: &Path) -> std::io::Result<Child> {
        self.player(file).spawn()
    }

    /// Like [`Kind::play`], but the sound ends with the thread that asked for
    /// it, however the app closes: for hearing a sound before picking it.
    pub fn preview(self, file: &Path) -> std::io::Result<Child> {
        let mut player = self.player(file);
        // SAFETY: prctl is safe to call between fork and exec.
        unsafe {
            player.pre_exec(|| {
                match libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM as libc::c_ulong) {
                    0 => Ok(()),
                    _ => Err(std::io::Error::last_os_error()),
                }
            });
        }
        player.spawn()
    }

    fn player(self, file: &Path) -> Command {
        let mut player = Command::new("pw-play");
        player
            .arg(format!("--media-role={}", self.role()))
            .arg(file);
        player
    }

    /// The file to play for what the setting holds: None when it is none. A
    /// picked file that is gone gives way to Larks's own.
    pub fn file(self, picked: Option<&str>) -> Option<PathBuf> {
        match picked {
            Some(NONE) => None,
            Some(file) if Path::new(file).is_file() => Some(file.into()),
            _ => Some(self.default_file()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sound {
    pub name: String,
    pub file: PathBuf,
}

impl Sound {
    /// `file` as a sound, when its name says it is one PipeWire plays.
    fn of(file: PathBuf) -> Option<Self> {
        let extension = file.extension()?.to_str()?.to_ascii_lowercase();
        ["ogg", "oga", "opus", "wav", "flac", "mp3"]
            .contains(&extension.as_str())
            .then(|| Self {
                name: name(&file),
                file,
            })
    }
}

/// What a sound file is called: `Ring_Synth_04.ogg` "Ring Synth 04",
/// `FreeFlight.ogg` "Free Flight", `pixiedust.ogg` "Pixiedust".
pub fn name(file: &Path) -> String {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let mut name = String::with_capacity(stem.len() + 4);
    // AOSP names a few after constellations in capitals: BOOTES.
    let shouted = stem.len() > 3 && stem.chars().all(char::is_uppercase);
    let mut before = ' ';
    for letter in stem.chars() {
        if letter == '_' {
            name.push(' ');
        } else {
            if letter.is_uppercase() && before.is_lowercase() {
                name.push(' ');
            }
            if name.is_empty() {
                name.extend(letter.to_uppercase());
            } else if shouted {
                name.extend(letter.to_lowercase());
            } else {
                name.push(letter);
            }
        }
        before = letter;
    }
    name
}

/// Plays the dial pad's tone for `key`, unless "Dial pad tones" is off or,
/// as on Android, the ringer is.
pub fn play_key(key: char) -> Option<std::io::Result<Child>> {
    let settings = settings();
    if !settings.on("dialTones", true) || settings.word("ringerMode").unwrap_or("normal") != "normal"
    {
        return None;
    }
    let name = match key {
        '0'..='9' => key.to_string(),
        '*' => "star".into(),
        '#' => "hash".into(),
        _ => return None,
    };
    let file = Path::new(FOLDER).join("keys").join(name + ".wav");
    file.is_file()
        .then(|| Kind::Notification.play(&file))
}

/// The `sound` section of Larks's settings as it is now.
pub fn settings() -> Settings {
    Settings(crate::settings()["sound"].take())
}

pub struct Settings(Value);

impl Settings {
    pub fn on(&self, key: &str, unset: bool) -> bool {
        self.0[key].as_bool().unwrap_or(unset)
    }

    pub fn word(&self, key: &str) -> Option<&str> {
        self.0[key].as_str()
    }

    /// What a call coming in plays and how it vibrates.
    pub fn ring(&self) -> Ring {
        // Android's ringer mode, set in Larks's volume dialog too: silent
        // neither rings nor vibrates, vibrate only vibrates.
        let mode = self.word("ringerMode").unwrap_or("normal");
        let vibrates =
            mode != "silent" && self.on("vibration", true) && self.on("ringVibration", true);
        Ring {
            sound: (!matches!(mode, "silent" | "vibrate"))
                .then(|| Kind::Ringtone.file(self.word("ringtone")))
                .flatten(),
            beat: vibrates.then(|| self.beat()).unwrap_or_default(),
        }
    }

    /// EvolutionX's ringtone vibration patterns (Telecomm's Ringer): the
    /// milliseconds on, off, on, and so on, until it starts over.
    fn beat(&self) -> Vec<u32> {
        match self.word("ringPattern") {
            Some("dzzz-da") => vec![500, 200, 70, 720],
            Some("mm-mm-mm") => vec![300, 400, 300, 400, 300, 1400],
            Some("da-da-dzzz") => vec![70, 80, 70, 180, 600, 1050],
            Some("da-dzzz-da") => vec![80, 200, 600, 150, 60, 1050],
            Some("custom") => {
                // On its page, three lengths from 0 to 1000; 0 leaves one out.
                let beat: Vec<u32> = [("ringCustom1", 0), ("ringCustom2", 800), ("ringCustom3", 800)]
                    .into_iter()
                    .map(|(key, unset)| self.0[key].as_f64().unwrap_or(f64::from(unset)))
                    .filter(|&length| length >= 1.0)
                    .flat_map(|length| [length.min(1000.0) as u32, 400])
                    .collect();
                beat
            }
            _ => vec![1000, 1000],
        }
    }
}

/// What a call coming in does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    pub sound: Option<PathBuf>,
    /// Milliseconds on, off, on…, starting over; empty for no vibration.
    pub beat: Vec<u32>,
}

impl Ring {
    /// `beat` over and over in hapticd's steps, as often as one request
    /// takes (64 steps, 30 seconds), and how long they last.
    pub fn steps(&self) -> (Vec<(u32, f64)>, u32) {
        let length: u32 = self.beat.iter().sum();
        if length == 0 {
            return (Vec::new(), 0);
        }
        let times = (30_000 / length).min(64 / self.beat.len() as u32).max(1);
        let once = self
            .beat
            .iter()
            .enumerate()
            .map(|(ix, &ms)| (ms, if ix % 2 == 0 { 1.0 } else { 0.0 }));
        let steps = (0..times).flat_map(|_| once.clone()).collect();
        (steps, length * times)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_read_as_words() {
        for (file, said) in [
            ("Ring_Synth_04.ogg", "Ring Synth 04"),
            ("FreeFlight.ogg", "Free Flight"),
            ("Andromeda.ogg", "Andromeda"),
            ("BOOTES.ogg", "Bootes"),
            ("F1_MissedCall.ogg", "F1 Missed Call"),
            ("pixiedust.ogg", "Pixiedust"),
        ] {
            assert_eq!(name(Path::new(file)), said);
        }
        assert_eq!(Sound::of("notes.txt".into()), None);
    }

    #[test]
    fn the_ringer_mode_and_the_switches_decide() {
        let ring = |sound| Settings(sound).ring();
        let plain = ring(json!({}));
        assert_eq!(plain.sound, Some(Kind::Ringtone.default_file()));
        assert_eq!(plain.beat, [1000, 1000]);
        let vibrate = ring(json!({"ringerMode": "vibrate"}));
        assert!(vibrate.sound.is_none() && !vibrate.beat.is_empty());
        let silent = ring(json!({"ringerMode": "silent"}));
        assert!(silent.sound.is_none() && silent.beat.is_empty());
        for off in ["vibration", "ringVibration"] {
            let ring = ring(json!({off: false}));
            assert!(ring.sound.is_some() && ring.beat.is_empty(), "{off}");
        }
        assert_eq!(ring(json!({"ringtone": "none"})).sound, None);
        assert_eq!(
            ring(json!({"ringtone": "/gone.ogg"})).sound,
            Some(Kind::Ringtone.default_file())
        );
    }

    #[test]
    fn every_pattern_fits_hapticd() {
        for word in [
            "dzzz-dzzz",
            "dzzz-da",
            "mm-mm-mm",
            "da-da-dzzz",
            "da-dzzz-da",
            "custom",
        ] {
            let ring = Settings(json!({"ringPattern": word})).ring();
            let (steps, length) = ring.steps();
            assert!(!steps.is_empty() && steps.len() <= 64, "{word}");
            assert!(length <= 30_000 && length >= 10_000, "{word} {length}");
            assert_eq!(steps.iter().map(|step| step.0).sum::<u32>(), length);
            assert!(steps.iter().all(|step| step.0 > 0));
        }
        let still = json!({"ringPattern": "custom", "ringCustom2": 0, "ringCustom3": 0});
        assert!(Settings(still).ring().steps().0.is_empty());
    }
}
