//! What changes files: copying, moving, renaming, the bin and deleting. None
//! of it ever writes over a file that is there: what arrives beside one of
//! the same name gets a number.

use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

/// How far a job is, for who watches it, and whether to stop.
#[derive(Default)]
pub struct Progress {
    pub total: AtomicU64,
    pub done: AtomicU64,
    pub stop: AtomicBool,
}

impl Progress {
    /// Between 0 and 1.
    pub fn part(&self) -> f32 {
        let total = self.total.load(Relaxed);
        if total == 0 {
            return 0.0;
        }
        (self.done.load(Relaxed) as f64 / total as f64).min(1.0) as f32
    }

    pub fn check(&self) -> io::Result<()> {
        if self.stop.load(Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
        }
        Ok(())
    }
}

pub fn cancelled(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::Interrupted
}

fn other(text: &str) -> io::Error {
    io::Error::other(text.to_owned())
}

/// Whether something is at `path`, a broken link too.
pub fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// `name` with `number` before its extension: `a (1).txt`, `a (1).tar.gz`.
fn numbered(name: &str, number: u32, folder: bool) -> String {
    let dot = if folder {
        None
    } else {
        let tar = name.to_lowercase().rfind(".tar.").filter(|at| *at > 0);
        tar.or_else(|| name.rfind('.').filter(|at| *at > 0))
    };
    match dot {
        Some(at) => format!("{} ({number}){}", &name[..at], &name[at..]),
        None => format!("{name} ({number})"),
    }
}

/// Where `name` can go in `folder` with nothing in its way.
pub fn free_name(folder: &Path, name: &str, is_folder: bool) -> PathBuf {
    let plain = folder.join(name);
    if !exists(&plain) {
        return plain;
    }
    (1..)
        .map(|number| folder.join(numbered(name, number, is_folder)))
        .find(|path| !exists(path))
        .expect("some number is free")
}

/// Where each of `names` can go in `folder`, clear of the others too.
pub fn free_names(folder: &Path, names: &[String]) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for name in names {
        let path = std::iter::once(name.clone())
            .chain((1..).map(|number| numbered(name, number, false)))
            .map(|name| folder.join(name))
            .find(|path| !exists(path) && !paths.contains(path))
            .expect("some number is free");
        paths.push(path);
    }
    paths
}

fn c_path(path: &Path) -> io::Result<CString> {
    CString::new(path.as_os_str().as_bytes()).map_err(|_| other("Bad name"))
}

/// Renames `from` to `to`, which must not be there; the kernel checks, so
/// nothing that appears meanwhile is written over.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let (a, b) = (c_path(from)?, c_path(to)?);
    // SAFETY: both are strings that end in a zero and outlive the call.
    let result = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    // A file system without the flag: look first.
    if error.raw_os_error() == Some(libc::EINVAL) && !exists(to) {
        return fs::rename(from, to);
    }
    Err(error)
}

/// The bytes in `path` and all under it; links count for nothing.
pub fn weigh(path: &Path) -> u64 {
    let Ok(data) = fs::symlink_metadata(path) else {
        return 0;
    };
    if data.is_dir() {
        fs::read_dir(path)
            .map(|entries| entries.flatten().map(|entry| weigh(&entry.path())).sum())
            .unwrap_or(0)
    } else if data.is_file() {
        data.len()
    } else {
        0
    }
}

/// Whether `folder` is `path` or inside it, links followed.
fn inside(folder: &Path, path: &Path) -> bool {
    match (folder.canonicalize(), path.canonicalize()) {
        (Ok(folder), Ok(path)) => folder.starts_with(path),
        _ => folder.starts_with(path),
    }
}

fn is_real_folder(path: &Path) -> io::Result<bool> {
    Ok(fs::symlink_metadata(path)?.is_dir())
}

/// Copies `from` to `to`, which must not be there. What was begun is removed
/// if it does not finish.
fn copy_tree(from: &Path, to: &Path, progress: &Progress) -> io::Result<()> {
    progress.check()?;
    let data = fs::symlink_metadata(from)?;
    let kind = data.file_type();
    if kind.is_symlink() {
        return symlink(fs::read_link(from)?, to);
    }
    if kind.is_dir() {
        fs::create_dir(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()), progress)?;
        }
        fs::set_permissions(to, data.permissions())?;
        if let Ok(modified) = data.modified() {
            let _ = File::open(to).and_then(|folder| folder.set_modified(modified));
        }
        return Ok(());
    }
    if !kind.is_file() {
        return Err(other("This isn't a file that can be copied"));
    }
    let mut source = File::open(from)?;
    let mut target = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(data.permissions().mode() & 0o777)
        .open(to)?;
    let mut buffer = vec![0; 1 << 20];
    loop {
        progress.check()?;
        let read = match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.raw_os_error() == Some(libc::EINTR) => continue,
            Err(error) => return Err(error),
        };
        target.write_all(&buffer[..read])?;
        progress.done.fetch_add(read as u64, Relaxed);
    }
    if let Ok(modified) = data.modified() {
        let _ = target.set_modified(modified);
    }
    Ok(())
}

/// Removes what `copy_tree` began at `to`.
fn undo(to: &Path) {
    let _ = match is_real_folder(to) {
        Ok(true) => fs::remove_dir_all(to),
        Ok(false) => fs::remove_file(to),
        Err(_) => Ok(()),
    };
}

fn copy_one(from: &Path, folder: &Path, progress: &Progress) -> io::Result<PathBuf> {
    let name = from.file_name().ok_or_else(|| other("Bad name"))?;
    let is_folder = is_real_folder(from)?;
    if is_folder && inside(folder, from) {
        return Err(other("A folder can't go inside itself"));
    }
    let to = free_name(folder, &name.to_string_lossy(), is_folder);
    // Another program's file at `to` fails the copy before it is ours to undo.
    let ours = !exists(&to);
    copy_tree(from, &to, progress).inspect_err(|error| {
        if ours && error.kind() != io::ErrorKind::AlreadyExists {
            undo(&to);
        }
    })?;
    Ok(to)
}

/// Copies `paths` into `folder`; where they went.
pub fn copy(paths: &[PathBuf], folder: &Path, progress: &Progress) -> io::Result<Vec<PathBuf>> {
    progress
        .total
        .store(paths.iter().map(|path| weigh(path)).sum(), Relaxed);
    paths
        .iter()
        .map(|path| copy_one(path, folder, progress))
        .collect()
}

/// Moves `paths` into `folder`; where they went. One already there stays.
/// Between two file systems the original goes only once all of it is copied.
pub fn relocate(paths: &[PathBuf], folder: &Path, progress: &Progress) -> io::Result<Vec<PathBuf>> {
    let mut moved = Vec::new();
    for path in paths {
        progress.check()?;
        let name = path.file_name().ok_or_else(|| other("Bad name"))?;
        if path.parent() == Some(folder) {
            moved.push(path.clone());
            continue;
        }
        let is_folder = is_real_folder(path)?;
        if is_folder && inside(folder, path) {
            return Err(other("A folder can't go inside itself"));
        }
        let to = free_name(folder, &name.to_string_lossy(), is_folder);
        match rename(path, &to) {
            Ok(()) => moved.push(to),
            Err(error) if error.raw_os_error() == Some(libc::EXDEV) => {
                progress.total.fetch_add(weigh(path), Relaxed);
                let copied = copy_one(path, folder, progress)?;
                File::open(&copied)?.sync_all()?;
                erase(std::slice::from_ref(path))?;
                moved.push(copied);
            }
            Err(error) => return Err(error),
        }
    }
    Ok(moved)
}

/// Deletes `paths` for good. A link goes, not what it leads to.
pub fn erase(paths: &[PathBuf]) -> io::Result<()> {
    for path in paths {
        if is_real_folder(path)? {
            fs::remove_dir_all(path)?;
        } else {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// The bin of freedesktop.org's trash specification, which Dolphin and other
/// file managers share.
pub struct Bin {
    pub root: PathBuf,
}

/// Something in the bin.
#[derive(Clone, Debug, PartialEq)]
pub struct Binned {
    /// Where it is now, in the bin's `files`.
    pub path: PathBuf,
    /// Where it was.
    pub origin: PathBuf,
    /// When it was deleted, as the note says: 2026-12-24T12:00:00.
    pub deleted: String,
}

impl Bin {
    pub fn home() -> Self {
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| crate::places::home().join(".local/share"));
        Self {
            root: data.join("Trash"),
        }
    }

    pub fn files(&self) -> PathBuf {
        self.root.join("files")
    }

    fn note(&self, name: &str) -> PathBuf {
        self.root.join("info").join(format!("{name}.trashinfo"))
    }

    fn prepare(&self) -> io::Result<()> {
        for folder in [self.files(), self.root.join("info")] {
            fs::create_dir_all(&folder)?;
        }
        fs::set_permissions(&self.root, fs::Permissions::from_mode(0o700))
    }

    /// Whether `path` can go to the bin by a rename; else it is only deleted.
    pub fn takes(&self, path: &Path) -> bool {
        let device = |path: &Path| fs::symlink_metadata(path).map(|data| data.dev()).ok();
        let bin = self.root.ancestors().find_map(device);
        bin.is_some() && device(path) == bin && !inside(&self.root, path) && !path.starts_with(&self.root)
    }

    /// Puts `path` in the bin; what is there now.
    pub fn put(&self, path: &Path, now: &str) -> io::Result<Binned> {
        if !self.takes(path) {
            return Err(other("This can't go to the bin"));
        }
        self.prepare()?;
        let origin = match path.is_absolute() {
            true => path.to_owned(),
            false => std::env::current_dir()?.join(path),
        };
        let name = path
            .file_name()
            .ok_or_else(|| other("Bad name"))?
            .to_string_lossy()
            .into_owned();
        let is_folder = is_real_folder(path)?;
        // The note comes first and claims the name.
        let (name, note) = (0..)
            .map(|number| match number {
                0 => name.clone(),
                _ => numbered(&name, number, is_folder),
            })
            .filter(|name| !exists(&self.files().join(name)))
            .find_map(|name| {
                let note = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(self.note(&name));
                match note {
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => None,
                    note => Some(note.map(|note| (name, note))),
                }
            })
            .expect("some number is free")?;
        let to = self.files().join(&name);
        let written = (|| {
            let mut note = note;
            write!(
                note,
                "[Trash Info]\nPath={}\nDeletionDate={now}\n",
                encode(&origin)
            )?;
            rename(path, &to)
        })();
        if let Err(error) = written {
            let _ = fs::remove_file(self.note(&name));
            return Err(error);
        }
        Ok(Binned {
            path: to,
            origin,
            deleted: now.to_owned(),
        })
    }

    /// What is in the bin, the last deleted first.
    pub fn list(&self) -> Vec<Binned> {
        let mut all: Vec<Binned> = fs::read_dir(self.files())
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let note = fs::read_to_string(self.note(&name)).unwrap_or_default();
                let field = |key: &str| {
                    note.lines()
                        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
                        .unwrap_or_default()
                };
                Binned {
                    path: entry.path(),
                    origin: decode(field("Path")),
                    deleted: field("DeletionDate").to_owned(),
                }
            })
            .collect();
        all.sort_by(|a, b| b.deleted.cmp(&a.deleted).then_with(|| a.path.cmp(&b.path)));
        all
    }

    /// Puts `binned` back where it was, its folder made again if need be;
    /// where it is now.
    pub fn restore(&self, binned: &Binned) -> io::Result<PathBuf> {
        let folder = binned
            .origin
            .parent()
            .filter(|_| binned.origin.is_absolute())
            .ok_or_else(|| other("Where this was isn't known"))?;
        let name = binned.origin.file_name().ok_or_else(|| other("Bad name"))?;
        fs::create_dir_all(folder)?;
        let to = free_name(folder, &name.to_string_lossy(), is_real_folder(&binned.path)?);
        rename(&binned.path, &to)?;
        self.forget(&binned.path);
        Ok(to)
    }

    /// Deletes `path`, something in the bin, for good.
    pub fn erase(&self, path: &Path) -> io::Result<()> {
        if path.parent() != Some(self.files().as_path()) {
            return Err(other("This isn't in the bin"));
        }
        erase(&[path.to_owned()])?;
        self.forget(path);
        Ok(())
    }

    fn forget(&self, path: &Path) {
        if let Some(name) = path.file_name() {
            let _ = fs::remove_file(self.note(&name.to_string_lossy()));
        }
    }
}

/// A path as the bin's notes and file URIs have it.
pub fn encode(path: &Path) -> String {
    let mut out = String::new();
    for byte in path.as_os_str().as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub fn decode(text: &str) -> PathBuf {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    PathBuf::from(std::ffi::OsStr::from_bytes(&out))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A folder of the test's own, gone when it ends.
    pub struct Place(pub PathBuf);

    impl Place {
        pub fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("larks-files-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        pub fn file(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }

        pub fn read(&self, name: &str) -> String {
            fs::read_to_string(self.0.join(name)).unwrap()
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn numbers_go_before_the_extension() {
        assert_eq!(numbered("a.txt", 1, false), "a (1).txt");
        assert_eq!(numbered("a.tar.gz", 2, false), "a (2).tar.gz");
        assert_eq!(numbered(".hidden", 1, false), ".hidden (1)");
        assert_eq!(numbered("v1.2", 1, true), "v1.2 (1)");
    }

    #[test]
    fn a_copy_never_writes_over() {
        let place = Place::new("copy");
        let from = place.file("a.txt", "new");
        place.file("to/a.txt", "old");
        let to = copy(&[from], &place.0.join("to"), &Progress::default()).unwrap();
        assert_eq!(to, [place.0.join("to/a (1).txt")]);
        assert_eq!(place.read("to/a.txt"), "old");
        assert_eq!(place.read("to/a (1).txt"), "new");
        assert_eq!(place.read("a.txt"), "new");
    }

    #[test]
    fn a_folder_copies_whole_with_its_links_and_times() {
        let place = Place::new("tree");
        let file = place.file("from/deep/a.txt", "a");
        symlink("deep/a.txt", place.0.join("from/link")).unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
        fs::create_dir(place.0.join("to")).unwrap();
        let progress = Progress::default();
        copy(&[place.0.join("from")], &place.0.join("to"), &progress).unwrap();
        assert_eq!(place.read("to/from/deep/a.txt"), "a");
        assert_eq!(
            fs::read_link(place.0.join("to/from/link")).unwrap(),
            Path::new("deep/a.txt")
        );
        let data = fs::metadata(place.0.join("to/from/deep/a.txt")).unwrap();
        assert_eq!(data.modified().unwrap(), old);
        assert_eq!(progress.part(), 1.0);
    }

    #[test]
    fn a_folder_does_not_go_inside_itself() {
        let place = Place::new("self");
        place.file("a/b/c.txt", "c");
        let (a, b) = (place.0.join("a"), place.0.join("a/b"));
        assert!(copy(&[a.clone()], &b, &Progress::default()).is_err());
        assert!(relocate(&[a.clone()], &b, &Progress::default()).is_err());
        assert!(relocate(&[a], &place.0.join("a"), &Progress::default()).is_err());
        assert_eq!(place.read("a/b/c.txt"), "c");
        assert_eq!(fs::read_dir(b).unwrap().count(), 1);
    }

    #[test]
    fn a_stopped_copy_leaves_nothing_behind() {
        let place = Place::new("stop");
        let from = place.file("a.txt", "a");
        fs::create_dir(place.0.join("to")).unwrap();
        let progress = Progress::default();
        progress.stop.store(true, Relaxed);
        let error = copy(&[from], &place.0.join("to"), &progress).unwrap_err();
        assert!(cancelled(&error));
        assert_eq!(fs::read_dir(place.0.join("to")).unwrap().count(), 0);
        assert_eq!(place.read("a.txt"), "a");
    }

    #[test]
    fn a_failed_copy_is_taken_back() {
        let place = Place::new("fail");
        place.file("from/a.txt", "a");
        // Nothing but a file, a folder or a link can be copied.
        let pipe = c_path(&place.0.join("from/pipe")).unwrap();
        // SAFETY: the string ends in a zero and outlives the call.
        assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
        fs::create_dir(place.0.join("to")).unwrap();
        assert!(copy(&[place.0.join("from")], &place.0.join("to"), &Progress::default()).is_err());
        assert!(!exists(&place.0.join("to/from")));
        assert_eq!(place.read("from/a.txt"), "a");
    }

    #[test]
    fn moving_keeps_both_and_stays_put_at_home() {
        let place = Place::new("move");
        let from = place.file("a.txt", "new");
        place.file("to/a.txt", "old");
        assert_eq!(
            relocate(&[from.clone()], &place.0, &Progress::default()).unwrap(),
            [from.clone()]
        );
        relocate(&[from.clone()], &place.0.join("to"), &Progress::default()).unwrap();
        assert!(!exists(&from));
        assert_eq!(place.read("to/a.txt"), "old");
        assert_eq!(place.read("to/a (1).txt"), "new");
    }

    #[test]
    fn renaming_never_writes_over() {
        let place = Place::new("rename");
        let (a, b) = (place.file("a", "a"), place.file("b", "b"));
        assert_eq!(rename(&a, &b).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!((place.read("a"), place.read("b")), ("a".into(), "b".into()));
    }

    #[test]
    fn deleting_a_link_keeps_what_it_leads_to() {
        let place = Place::new("link");
        place.file("real/a.txt", "a");
        let link = place.0.join("link");
        symlink(place.0.join("real"), &link).unwrap();
        erase(&[link.clone()]).unwrap();
        assert!(!exists(&link));
        assert_eq!(place.read("real/a.txt"), "a");
    }

    #[test]
    fn the_bin_gives_back_what_it_took() {
        let place = Place::new("bin");
        let bin = Bin { root: place.0.join("Trash") };
        let path = place.file("dir/año 1%.txt", "first");
        bin.put(&path, "2026-12-24T10:00:00").unwrap();
        place.file("dir/año 1%.txt", "second");
        bin.put(&path, "2026-12-24T11:00:00").unwrap();
        fs::remove_dir(place.0.join("dir")).unwrap();
        let all = bin.list();
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|each| each.origin == path));
        // The last one deleted is first.
        bin.restore(&all[0]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        // And the other does not take its place.
        assert_eq!(bin.restore(&all[1]).unwrap(), place.0.join("dir/año 1% (1).txt"));
        assert!(bin.list().is_empty());
        assert_eq!(fs::read_dir(place.0.join("Trash/info")).unwrap().count(), 0);
    }

    #[test]
    fn the_bin_refuses_itself_and_its_own() {
        let place = Place::new("binself");
        let bin = Bin { root: place.0.join("Trash") };
        let path = place.file("a", "a");
        let binned = bin.put(&path, "2026-12-24T10:00:00").unwrap();
        assert!(!bin.takes(&binned.path));
        assert!(!bin.takes(&place.0));
        assert!(bin.erase(&place.file("b", "b")).is_err());
        bin.erase(&binned.path).unwrap();
        assert!(bin.list().is_empty());
        assert_eq!(place.read("b"), "b");
    }

    #[test]
    fn names_that_are_taken_or_alike_get_numbers() {
        let place = Place::new("free-names");
        place.file("a.txt", "");
        let names = ["a.txt", "b.txt", "b.txt"].map(str::to_owned);
        let paths = free_names(&place.0, &names);
        let names: Vec<_> = paths.iter().map(|path| path.file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(names, ["a (1).txt", "b.txt", "b (1).txt"]);
    }
}
