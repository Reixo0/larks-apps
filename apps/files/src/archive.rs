//! Archives, through the system's `zip`, `unzip` and `tar`. An archive is
//! always taken out into a folder of its own, so it never writes over a file.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::ops::{Progress, free_name};

/// The name of `archive` without its ending, or None if this is not one of
/// the kinds that can be taken out.
pub fn stem(name: &str) -> Option<&str> {
    let lower = name.to_lowercase();
    [
        ".zip", ".tar", ".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.zst", ".tar.bz2",
    ]
    .iter()
    .filter(|ending| lower.ends_with(*ending) && lower.len() > ending.len())
    .max_by_key(|ending| ending.len())
    .and_then(|ending| name.get(..name.len() - ending.len()))
}

fn is_zip(archive: &Path) -> bool {
    archive
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
}

/// The names in `archive`, folders ending in `/`.
pub fn contents(archive: &Path) -> io::Result<Vec<String>> {
    let output = if is_zip(archive) {
        Command::new("unzip").arg("-Z1").arg(archive).stdin(Stdio::null()).output()?
    } else {
        Command::new("tar").arg("-tf").arg(archive).stdin(Stdio::null()).output()?
    };
    // unzip calls an empty archive a warning.
    if !output.status.success() && output.status.code() != Some(1) {
        return Err(io::Error::other("This archive can't be read"));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_owned)
        .collect())
}

/// Waits for `child`, ending it when the job is stopped.
fn finish(mut child: Child, progress: &Progress) -> io::Result<()> {
    let errors = child.stderr.take();
    // Read beside the wait: a full pipe would hold the program up.
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(errors) = errors {
            let _ = errors.take(64 << 10).read_to_string(&mut text);
        }
        text
    });
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if let Err(stopped) = progress.check() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(stopped);
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    if status.success() {
        return Ok(());
    }
    let text = reader.join().unwrap_or_default();
    eprintln!("files: archive: {}", text.trim());
    Err(io::Error::other(
        if text.contains("password") || text.contains("encrypted") {
            "This archive has a password, which Files can't open yet"
        } else {
            "The archive could not be finished"
        },
    ))
}

fn run(command: &mut Command, progress: &Progress) -> io::Result<()> {
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    finish(child, progress)
}

/// Takes `archive` out into a new folder beside it, or in `folder`; the new
/// folder. One that fails leaves nothing.
pub fn extract(archive: &Path, folder: &Path, progress: &Progress) -> io::Result<PathBuf> {
    let name = archive.file_name().unwrap_or_default().to_string_lossy();
    let stem = stem(&name).ok_or_else(|| io::Error::other("Files can't open this kind of archive yet"))?;
    let to = free_name(folder, stem, true);
    fs::create_dir(&to)?;
    let done = if is_zip(archive) {
        // An empty password in place of a question no one would see.
        run(
            Command::new("unzip").args(["-q", "-n", "-P", ""]).arg(archive).arg("-d").arg(&to),
            progress,
        )
    } else {
        run(
            Command::new("tar").arg("-xf").arg(archive).arg("-C").arg(&to).arg("--no-same-owner"),
            progress,
        )
    };
    if let Err(error) = done {
        let _ = fs::remove_dir_all(&to);
        return Err(error);
    }
    Ok(to)
}

/// Packs `paths`, all in one folder, into a new `name`.zip in it.
pub fn compress(paths: &[PathBuf], name: &str, progress: &Progress) -> io::Result<PathBuf> {
    let folder = paths
        .first()
        .and_then(|path| path.parent())
        .ok_or_else(|| io::Error::other("Nothing to compress"))?;
    let to = free_name(folder, &format!("{name}.zip"), false);
    let mut command = Command::new("zip");
    command.current_dir(folder).args(["-q", "-r", "-y"]).arg(&to);
    // Not a search pattern, nor an option.
    command.arg("-nw").arg("--");
    for path in paths {
        if path.parent() != Some(folder) {
            return Err(io::Error::other("These are not in one folder"));
        }
        command.arg(Path::new(".").join(path.file_name().unwrap_or(OsStr::new(""))));
    }
    run(&mut command, progress).inspect_err(|_| {
        let _ = fs::remove_file(&to);
    })?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::exists;
    use larks_viewer::trial::Place;

    #[test]
    fn endings_come_off_whole() {
        assert_eq!(stem("a.tar.gz"), Some("a"));
        assert_eq!(stem("A.B.ZIP"), Some("A.B"));
        assert_eq!(stem("a.rar"), None);
        assert_eq!(stem(".zip"), None);
    }

    #[test]
    fn a_zip_comes_back_the_same() {
        let place = Place::new("zip");
        let odd = place.file("-odd [1]*.txt", "odd");
        place.file("folder/año.txt", "year");
        let paths = [odd, place.0.join("folder")];
        let zip = compress(&paths, "both", &Progress::default()).unwrap();
        assert_eq!(zip, place.0.join("both.zip"));
        assert_eq!(contents(&zip).unwrap().len(), 3);
        let out = extract(&zip, &place.0, &Progress::default()).unwrap();
        assert_eq!(out, place.0.join("both"));
        assert_eq!(place.read("both/-odd [1]*.txt"), "odd");
        assert_eq!(place.read("both/folder/año.txt"), "year");
        // A second time goes beside the first.
        assert_eq!(extract(&zip, &place.0, &Progress::default()).unwrap(), place.0.join("both (1)"));
    }

    #[test]
    fn a_broken_archive_leaves_nothing() {
        let place = Place::new("badzip");
        for name in ["a.zip", "b.tar.gz"] {
            let bad = place.file(name, "not an archive");
            assert!(extract(&bad, &place.0, &Progress::default()).is_err());
            assert!(!exists(&place.0.join(&name[..1])));
        }
    }

    #[test]
    fn an_archive_cannot_reach_out_of_its_folder() {
        let place = Place::new("escape");
        place.file("in/x", "x");
        let made = Command::new("tar")
            .current_dir(place.0.join("in"))
            .args(["-cf", "../evil.tar", "--transform", "s,x,../../escaped,", "x"])
            .status()
            .unwrap();
        assert!(made.success());
        let _ = extract(&place.0.join("evil.tar"), &place.0.join("in"), &Progress::default());
        assert!(!exists(&place.0.join("escaped")));
        assert!(!exists(&place.0.parent().unwrap().join("escaped")));
    }
}
