//! A video on its way into its file: braun writes the picture into a pipe,
//! and ffmpeg, a program of its own, puts it into an MP4 with the sound of
//! the microphone. Both carry the clock's times, so they fit.

use std::io;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Room in the pipe for about half a second, while ffmpeg opens the
/// microphone.
const PIPE: libc::c_int = 1 << 20;
/// How long ffmpeg has to end its file, and to go once told to.
const ENDS: Duration = Duration::from_secs(5);

/// The microphone as it is has loud sounds at the most there is and voices far
/// under them. So the rumble goes, voices come up, what is loud comes down to
/// them, and nothing goes past the most.
const LEVEL: &str = "aresample=async=1,highpass=f=90,volume=14dB,\
    acompressor=threshold=-18dB:ratio=4:attack=5:release=150:knee=6:makeup=2,\
    alimiter=limit=0.89:attack=5:release=80:level=disabled:latency=1";

/// The microphone apps get, if there is one. A monitor is what the phone
/// plays, not a microphone.
fn microphone() -> bool {
    Command::new("pactl")
        .arg("get-default-source")
        .output()
        .is_ok_and(|output| {
            let name = String::from_utf8_lossy(&output.stdout);
            let name = name.trim();
            output.status.success() && !name.is_empty() && !name.ends_with(".monitor")
        })
}

fn arguments(sound: bool) -> Vec<&'static str> {
    let mut arguments = vec!["-v", "error", "-nostdin", "-y", "-copyts"];
    if sound {
        // Before the picture: it is heard from the start.
        arguments.extend(["-thread_queue_size", "1024", "-f", "pulse", "-name", "Camera", "-i", "@DEFAULT_SOURCE@"]);
    }
    arguments.extend(["-thread_queue_size", "1024", "-f", "matroska", "-i", "pipe:0"]);
    arguments.extend(["-map", if sound { "1:v:0" } else { "0:v:0" }, "-c:v", "copy"]);
    // The encoder states half the rate it is given: H.264 counts fields.
    arguments.extend(["-bsf:v", "h264_metadata=tick_rate=60"]);
    if sound {
        arguments.extend(["-map", "0:a:0", "-c:a", "aac", "-b:a", "192k", "-af", LEVEL, "-shortest"]);
    }
    arguments.extend(["-avoid_negative_ts", "make_zero", "-metadata", "creation_time=now"]);
    // What is recorded can be played even if the end is never written.
    arguments.extend(["-movflags", "+hybrid_fragmented", "-f", "mp4"]);
    arguments
}

pub struct Film {
    pub path: PathBuf,
    ffmpeg: Child,
}

impl Film {
    /// Starts the file at `path`; the picture goes into what is returned.
    pub fn start(path: PathBuf) -> io::Result<(Self, io::PipeWriter)> {
        let (reader, writer) = io::pipe()?;
        // SAFETY: asks for more room in a pipe this process has open. With
        // less it works too.
        unsafe { libc::fcntl(writer.as_raw_fd(), libc::F_SETPIPE_SZ, PIPE) };
        let ffmpeg = Command::new("ffmpeg")
            .args(arguments(microphone()))
            .arg(&path)
            .stdin(reader)
            .stdout(Stdio::null())
            .spawn()
            .map_err(|error| io::Error::new(error.kind(), format!("ffmpeg: {error}")))?;
        Ok((Self { path, ffmpeg }, writer))
    }

    /// Waits for the file to be whole, the picture having ended. Fails, with
    /// the file gone, if there is nothing to see in it.
    pub fn finish(mut self) -> io::Result<PathBuf> {
        let mut ended = self.wait()?;
        if !ended {
            // SAFETY: a signal to the child, which `wait` has not reaped.
            unsafe { libc::kill(self.ffmpeg.id() as libc::pid_t, libc::SIGINT) };
            ended = self.wait()?;
        }
        if !ended {
            let _ = self.ffmpeg.kill();
            let _ = self.ffmpeg.wait();
        }
        if has_picture(&self.path) {
            return Ok(self.path);
        }
        let _ = std::fs::remove_file(&self.path);
        Err(io::Error::other("nothing was recorded"))
    }

    fn wait(&mut self) -> io::Result<bool> {
        let end = Instant::now() + ENDS;
        while Instant::now() < end {
            if self.ffmpeg.try_wait()?.is_some() {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(false)
    }
}

fn has_picture(path: &Path) -> bool {
    Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-read_intervals", "%+#1"])
        .args(["-show_entries", "packet=size", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .is_ok_and(|output| !output.stdout.trim_ascii().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_without_a_microphone_records_the_picture() {
        let silent = arguments(false);
        assert!(!silent.contains(&"pulse") && !silent.contains(&"-shortest"));
        assert!(silent.windows(2).any(|pair| pair == ["-map", "0:v:0"]));
        assert!(arguments(true).windows(2).any(|pair| pair == ["-map", "1:v:0"]));
    }

    /// The loudness ffmpeg measures of a tone at `volume`, levelled.
    fn levelled(volume: &str) -> f32 {
        let filter = format!("volume={volume},{LEVEL},atrim=start=1,volumedetect");
        let output = Command::new("ffmpeg")
            .args(["-hide_banner", "-nostdin", "-f", "lavfi", "-i", "sine=frequency=500:duration=3", "-af", &filter])
            .args(["-f", "null", "-"])
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        let mean = said.split("max_volume: ").nth(1).expect(&said);
        mean.split_whitespace().next().unwrap().parse().unwrap()
    }

    #[test]
    fn quiet_comes_up_and_loud_stays_under_the_most() {
        if Command::new("ffmpeg").arg("-version").output().is_err() {
            return;
        }
        // The tone is at -18 dB before.
        let (quiet, loud) = (levelled("-20dB"), levelled("18dB"));
        assert!(quiet > -24.0, "{quiet}");
        assert!(loud < -0.5 && loud > quiet, "{loud}");
    }

    #[test]
    fn a_video_with_nothing_in_it_is_not_kept() {
        if Command::new("ffmpeg").arg("-version").output().is_err() {
            return;
        }
        let path = std::env::temp_dir().join(format!("camera-film-{}.mp4", std::process::id()));
        let (reader, writer) = io::pipe().unwrap();
        drop(writer);
        let ffmpeg = Command::new("ffmpeg")
            .args(arguments(false))
            .arg(&path)
            .stdin(reader)
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        assert!(Film { path: path.clone(), ffmpeg }.finish().is_err());
        assert!(!path.exists());
    }
}
