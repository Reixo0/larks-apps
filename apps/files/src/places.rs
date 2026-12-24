//! The places on Files' home page: the user's folders, the storage and the
//! files last changed.

use std::collections::BinaryHeap;
use std::cmp::Reverse;
use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::entries::{Entry, Kind};

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// A folder every home has: its name, where it is, and whether Android apps
/// see it too (LarksDroid's shared storage).
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: &'static str,
    pub path: PathBuf,
    pub shared: bool,
}

/// The standard folders that are there, from `user-dirs.dirs` and else their
/// English names.
pub fn standard(home: &Path) -> Vec<Place> {
    let config = fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
    let of = |key: &str, name: &str| {
        config
            .lines()
            .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
            .map(|value| value.trim_matches('"'))
            .map(|value| match value.strip_prefix("$HOME") {
                Some(rest) => home.join(rest.trim_start_matches('/')),
                None => PathBuf::from(value),
            })
            // A folder switched off is set to the home folder itself.
            .filter(|path| path.is_dir() && path != home)
            .unwrap_or_else(|| home.join(name))
    };
    [
        ("Downloads", "XDG_DOWNLOAD_DIR", "Downloads", true),
        ("Pictures", "XDG_PICTURES_DIR", "Pictures", true),
        ("Videos", "XDG_VIDEOS_DIR", "Videos", true),
        ("Music", "XDG_MUSIC_DIR", "Music", true),
        ("Documents", "XDG_DOCUMENTS_DIR", "Documents", true),
    ]
    .into_iter()
    .map(|(name, key, folder, shared)| Place {
        name,
        path: of(key, folder),
        shared,
    })
    .filter(|place| place.path.is_dir())
    .collect()
}

/// The bytes used and in all on the file system `path` is on.
pub fn space(path: &Path) -> Option<(u64, u64)> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs is plain numbers, for which zeros are fine, and the
    // string ends in a zero.
    let data = unsafe {
        let mut data: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut data) == 0).then_some(data)?
    };
    let block = data.f_frsize as u64;
    let total = data.f_blocks as u64 * block;
    Some((total.saturating_sub(data.f_bavail as u64 * block), total))
}

/// How deep and how many entries a look through folders goes at most, so a
/// huge tree cannot hold it up.
const DEEPEST: usize = 6;
const MOST: usize = 60_000;

/// Runs `each` on every file and folder under `folders` that is not hidden,
/// until it says to stop. Links are not followed.
pub fn walk(folders: &[PathBuf], hidden: bool, mut each: impl FnMut(&Path, &fs::Metadata) -> bool) {
    let mut left: Vec<(PathBuf, usize)> = folders.iter().rev().map(|f| (f.clone(), 0)).collect();
    let mut seen = 0;
    while let Some((folder, depth)) = left.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MOST {
                return;
            }
            if !hidden && entry.file_name().as_bytes().first() == Some(&b'.') {
                continue;
            }
            let Ok(data) = entry.metadata() else {
                continue;
            };
            let path = entry.path();
            if !each(&path, &data) {
                return;
            }
            if data.is_dir() && depth < DEEPEST {
                left.push((path, depth + 1));
            }
        }
    }
}

/// The `most` files under `folders` changed last, the newest first, of
/// `kind` if one is given.
pub fn recent(folders: &[PathBuf], kind: Option<Kind>, most: usize) -> Vec<Entry> {
    let mut newest: BinaryHeap<Reverse<(SystemTime, PathBuf)>> = BinaryHeap::new();
    walk(folders, false, |path, data| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let of = Kind::of(&name);
        let wanted = kind.is_none_or(|kind| kind == of || (kind == Kind::Document && of == Kind::Text));
        if data.is_file() && wanted {
            let modified = data.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            newest.push(Reverse((modified, path.to_owned())));
            if newest.len() > most {
                newest.pop();
            }
        }
        true
    });
    newest
        .into_sorted_vec()
        .into_iter()
        .filter_map(|Reverse((_, path))| Entry::read(path).ok())
        .collect()
}

/// What under `folder` has `words` in its name, at most `most`.
pub fn search(folder: &Path, words: &str, hidden: bool, most: usize) -> Vec<Entry> {
    let words = words.to_lowercase();
    let mut found = Vec::new();
    walk(&[folder.to_owned()], hidden, |path, _| {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        if words.split_whitespace().all(|word| name.contains(word)) {
            found.extend(Entry::read(path.to_owned()));
        }
        found.len() < most
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::Place as Folder;

    #[test]
    fn standard_folders_follow_the_config() {
        let place = Folder::new("dirs");
        place.file(".config/user-dirs.dirs", "XDG_DOWNLOAD_DIR=\"$HOME/Descargas\"\nXDG_MUSIC_DIR=\"$HOME/\"\n");
        place.file("Descargas/a", "a");
        place.file("Music/a", "a");
        let all = standard(&place.0);
        let paths: Vec<_> = all.iter().map(|p| (p.name, p.path.clone())).collect();
        assert_eq!(
            paths,
            [
                ("Downloads", place.0.join("Descargas")),
                ("Music", place.0.join("Music"))
            ]
        );
    }

    #[test]
    fn recent_files_are_the_newest_and_not_hidden() {
        let place = Folder::new("recent");
        for (index, name) in ["a.txt", "b.jpg", "sub/c.txt", ".secret/d.txt"].iter().enumerate() {
            let path = place.file(name, "x");
            let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000 * (index as u64 + 1));
            fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
        }
        let names = |all: Vec<Entry>| all.into_iter().map(|e| e.name).collect::<Vec<_>>();
        let folders = [place.0.clone()];
        assert_eq!(names(recent(&folders, None, 2)), ["c.txt", "b.jpg"]);
        assert_eq!(names(recent(&folders, Some(Kind::Image), 9)), ["b.jpg"]);
        assert_eq!(names(recent(&folders, Some(Kind::Document), 9)), ["c.txt", "a.txt"]);
    }

    #[test]
    fn search_takes_every_word_in_any_order() {
        let place = Folder::new("search");
        place.file("one/Holiday photo.jpg", "x");
        place.file("one/photo.jpg", "x");
        place.file(".hidden/holiday photo", "x");
        assert_eq!(search(&place.0, "PHOTO holi", false, 9).len(), 1);
        assert_eq!(search(&place.0, "photo", true, 9).len(), 3);
        assert_eq!(search(&place.0, "photo", true, 1).len(), 1);
    }
}
