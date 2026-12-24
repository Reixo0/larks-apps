//! Work on files that takes a while. Each job has a thread of its own and
//! goes on when the window closes; a long one shows its progress in a
//! notification. The program stays until the last is done.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use async_channel::Receiver;
use larks_look::words::{fill, tr};
use zbus::zvariant::Value;

use crate::ops::{self, Bin, Binned, Progress};
use crate::{archive, open};

#[derive(Clone, Debug)]
pub enum Work {
    Copy(Vec<PathBuf>, PathBuf),
    Move(Vec<PathBuf>, PathBuf),
    Bin(Vec<PathBuf>),
    Erase(Vec<PathBuf>),
    Restore(Vec<Binned>),
    EraseBinned(Vec<PathBuf>),
    Extract(PathBuf, PathBuf),
    Compress(Vec<PathBuf>, String),
    Install(PathBuf),
}

/// What a finished job did, in words, and what can be shown of it.
#[derive(Clone, Debug, Default)]
pub struct Done {
    pub said: String,
    /// What it made, to show it in its folder.
    pub made: Vec<PathBuf>,
    /// What it put in the bin, to take that back.
    pub binned: Vec<Binned>,
}

pub struct Job {
    pub label: &'static str,
    pub progress: Arc<Progress>,
    pub done: Receiver<io::Result<Done>>,
    pub since: Instant,
    /// Whether how far it is is known.
    pub counted: bool,
}

static RUNNING: AtomicUsize = AtomicUsize::new(0);

pub fn running() -> bool {
    RUNNING.load(Ordering::SeqCst) > 0
}

/// `one` for a single item, else `many` with the count in it.
pub fn count(number: usize, one: &'static str, many: &'static str) -> String {
    if number == 1 {
        tr(one).to_owned()
    } else {
        fill(many, &[("count", &number.to_string())])
    }
}

fn now() -> String {
    jiff::Zoned::now().strftime("%Y-%m-%dT%H:%M:%S").to_string()
}

impl Work {
    fn label(&self) -> &'static str {
        match self {
            Self::Copy(..) => "Copying",
            Self::Move(..) => "Moving",
            Self::Bin(_) => "Moving to the bin",
            Self::Erase(_) | Self::EraseBinned(_) => "Deleting",
            Self::Restore(_) => "Restoring",
            Self::Extract(..) => "Extracting",
            Self::Compress(..) => "Compressing",
            Self::Install(_) => "Installing",
        }
    }

    fn run(self, progress: &Progress) -> io::Result<Done> {
        let bin = Bin::home();
        Ok(match self {
            Self::Copy(paths, folder) => {
                let made = ops::copy(&paths, &folder, progress)?;
                Done {
                    said: count(made.len(), "1 item copied", "{count} items copied"),
                    made,
                    ..Done::default()
                }
            }
            Self::Move(paths, folder) => {
                let made = ops::relocate(&paths, &folder, progress)?;
                Done {
                    said: count(made.len(), "1 item moved", "{count} items moved"),
                    made,
                    ..Done::default()
                }
            }
            Self::Bin(paths) => {
                let binned = paths
                    .iter()
                    .map(|path| bin.put(path, &now()))
                    .collect::<io::Result<Vec<_>>>()?;
                Done {
                    said: count(binned.len(), "1 item moved to the bin", "{count} items moved to the bin"),
                    binned,
                    ..Done::default()
                }
            }
            Self::Erase(paths) => {
                ops::erase(&paths)?;
                Done {
                    said: count(paths.len(), "1 item deleted", "{count} items deleted"),
                    ..Done::default()
                }
            }
            Self::EraseBinned(paths) => {
                for path in &paths {
                    progress.check()?;
                    bin.erase(path)?;
                }
                Done {
                    said: count(paths.len(), "1 item deleted", "{count} items deleted"),
                    ..Done::default()
                }
            }
            Self::Restore(binned) => {
                let made = binned
                    .iter()
                    .map(|each| bin.restore(each))
                    .collect::<io::Result<Vec<_>>>()?;
                Done {
                    said: count(made.len(), "1 item restored", "{count} items restored"),
                    made,
                    ..Done::default()
                }
            }
            Self::Extract(path, folder) => {
                let made = archive::extract(&path, &folder, progress)?;
                Done {
                    said: tr("Extracted").to_owned(),
                    made: vec![made],
                    ..Done::default()
                }
            }
            Self::Compress(paths, name) => {
                let made = archive::compress(&paths, &name, progress)?;
                Done {
                    said: tr("Compressed").to_owned(),
                    made: vec![made],
                    ..Done::default()
                }
            }
            Self::Install(path) => {
                open::install(&path)
                    .map_err(|_| io::Error::other("Android did not install this app"))?;
                Done {
                    said: tr("App installed").to_owned(),
                    ..Done::default()
                }
            }
        })
    }
}

pub fn start(work: Work) -> Job {
    let progress = Arc::new(Progress::default());
    let (tell, done) = async_channel::bounded(1);
    let label = work.label();
    let counted = matches!(work, Work::Copy(..) | Work::Move(..));
    RUNNING.fetch_add(1, Ordering::SeqCst);
    let (over, wait) = std::sync::mpsc::channel::<()>();
    let watched = progress.clone();
    let notifier = std::thread::spawn(move || notify(label, counted, &watched, &wait));
    let own = progress.clone();
    std::thread::spawn(move || {
        // However it ends, the program is not kept waiting for it.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work.run(&own)))
            .unwrap_or_else(|_| Err(io::Error::other("Something went wrong")));
        if let Err(error) = &result {
            eprintln!("files: {label}: {error}");
        }
        drop(over);
        let _ = notifier.join();
        let _ = tell.send_blocking(result);
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    });
    Job {
        label,
        progress,
        done,
        since: Instant::now(),
        counted,
    }
}

/// Shows how far a job is once it has taken a while, until it is over.
fn notify(label: &str, counted: bool, progress: &Progress, over: &std::sync::mpsc::Receiver<()>) {
    use std::sync::mpsc::RecvTimeoutError::Timeout;
    const NAME: &str = "org.freedesktop.Notifications";
    if over.recv_timeout(Duration::from_secs(3)) != Err(Timeout) {
        return;
    }
    let Ok(bus) = zbus::blocking::Connection::session() else {
        return;
    };
    let call = |method: &str, body: &dyn Fn(&zbus::blocking::Proxy) -> zbus::Result<u32>| {
        zbus::blocking::Proxy::new(&bus, NAME, "/org/freedesktop/Notifications", NAME)
            .and_then(|proxy| body(&proxy))
            .inspect_err(|error| eprintln!("files: {method}: {error}"))
            .ok()
    };
    let title = larks_look::words::translate(label).unwrap_or(label).to_owned();
    let (mut id, mut shown) = (0u32, None);
    loop {
        let part = (progress.part() * 100.0) as i32;
        if shown != Some(part) {
            shown = Some(part);
            let mut hints: std::collections::HashMap<&str, Value> = Default::default();
            hints.insert("desktop-entry", "org.larks.Files".into());
            hints.insert("urgency", 0u8.into());
            let mut text = String::new();
            if counted {
                hints.insert("value", part.into());
                text = format!("{part}%");
            }
            let sent = call("Notify", &|proxy| {
                let no_actions: &[&str] = &[];
                proxy.call(
                    "Notify",
                    &("Files", id, "org.larks.Files", title.as_str(), text.as_str(), no_actions, &hints, 0i32),
                )
            });
            match sent {
                Some(sent) => id = sent,
                None => return,
            }
        }
        if over.recv_timeout(Duration::from_millis(700)) != Err(Timeout) {
            break;
        }
    }
    call("CloseNotification", &|proxy| {
        proxy.call::<_, _, ()>("CloseNotification", &(id,)).map(|()| 0)
    });
}
