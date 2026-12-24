//! What opens a file: the apps that say they can, by their desktop entries.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::places::home;

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub name: String,
    pub entry: PathBuf,
}

/// The type of `path`, from its name and contents.
fn type_of(path: &Path) -> Option<String> {
    let output = Command::new("gio")
        .args(["info", "-a", "standard::content-type"])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| line.trim().strip_prefix("standard::content-type:"))
        .map(|kind| kind.trim().to_owned())
}

/// The name of the app of a desktop entry that opens files of type `kind`.
fn opens(entry: &str, kind: &str) -> Option<String> {
    let group = entry.split("\n[").find(|group| {
        group.trim_start_matches('[').starts_with("Desktop Entry]")
    })?;
    let value = |key: &str| {
        group
            .lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
    };
    let whole = kind.split('/').next()?;
    let known = value("MimeType")?.split(';').any(|each| {
        each == kind || each.strip_suffix("/*").is_some_and(|each| each == whole)
    });
    let hidden = value("Hidden") == Some("true") || value("NoDisplay") == Some("true");
    // Without a place for the file, the app would open without it.
    let takes = value("Exec").is_some_and(|exec| ["%f", "%F", "%u", "%U"].iter().any(|f| exec.contains(f)));
    (known && takes && !hidden).then(|| value("Name").unwrap_or("App").to_owned())
}

/// The apps that open `path`, by name.
pub fn apps(path: &Path) -> Vec<App> {
    let Some(kind) = type_of(path) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    // The user's own entries take the place of the system's.
    for folder in [
        home().join(".local/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ] {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|extension| extension != "desktop")
                || !seen.insert(entry.file_name())
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            if let Some(name) = opens(&text, &kind) {
                apps.push(App { name, entry: path });
            }
        }
    }
    apps.retain(|app| !app.entry.ends_with(format!("{}.desktop", crate::owner().id)));
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

/// Opens `path` in `app`, which outlives this program.
pub fn launch(app: &App, path: &Path) -> io::Result<()> {
    // Its output is not kept: the app holds on to it for as long as it runs.
    let started = Command::new("gio")
        .arg("launch")
        .arg(&app.entry)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if started.success() {
        Ok(())
    } else {
        Err(io::Error::other("The app did not start"))
    }
}

/// Android's share sheet with a picture in a folder shared with it.
pub fn share_picture(path: &Path) -> io::Result<()> {
    run(Command::new("larksdroidctl").arg("share").arg("--image").arg(path))
}

/// Installs an Android app, or updates it.
pub fn install(path: &Path) -> io::Result<()> {
    run(Command::new("larksdroidctl").arg("install").arg(path))
}

fn run(command: &mut Command) -> io::Result<()> {
    let output = command.stdin(Stdio::null()).output()?;
    if output.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    eprintln!("larks-viewer: {command:?}: {text}");
    Err(io::Error::other(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_chosen_by_what_they_say() {
        let entry = "[Desktop Entry]\nName=Viewer\nExec=viewer %f\nMimeType=image/png;video/*;\n\n[Desktop Action new]\nName=New\n";
        assert_eq!(opens(entry, "image/png").as_deref(), Some("Viewer"));
        assert_eq!(opens(entry, "video/mp4").as_deref(), Some("Viewer"));
        assert_eq!(opens(entry, "image/jpeg"), None);
        let no_file = entry.replace(" %f", "");
        assert_eq!(opens(&no_file, "image/png"), None);
        let hidden = entry.replace("Exec", "NoDisplay=true\nExec");
        assert_eq!(opens(&hidden, "image/png"), None);
    }
}
