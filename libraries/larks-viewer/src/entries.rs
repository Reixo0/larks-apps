//! What is in a folder: its entries, what kind each is, and how they are
//! ordered, filtered and described.

use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What a file is, by its name; what it opens with and looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Folder,
    Image,
    Video,
    Audio,
    Document,
    Text,
    Archive,
    App,
    Other,
}

impl Kind {
    pub fn of(name: &str) -> Self {
        let name = name.to_lowercase();
        let Some((stem, extension)) = name.rsplit_once('.') else {
            return Self::Other;
        };
        // A dot file's name is not an extension.
        if stem.is_empty() {
            return Self::Other;
        }
        match extension {
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "svg" | "heic" | "heif" | "avif"
            | "tif" | "tiff" | "dng" => Self::Image,
            "mp4" | "mkv" | "webm" | "mov" | "avi" | "3gp" | "m4v" | "mpg" | "mpeg" => Self::Video,
            "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" | "aac" | "oga" | "wma" | "mid" => {
                Self::Audio
            }
            "pdf" | "doc" | "docx" | "odt" | "xls" | "xlsx" | "ods" | "ppt" | "pptx" | "odp"
            | "epub" | "rtf" => Self::Document,
            "txt" | "md" | "log" | "json" | "xml" | "csv" | "ini" | "conf" | "toml" | "yaml"
            | "yml" | "sh" | "py" | "rs" | "c" | "h" | "js" | "html" | "css" | "srt" | "vcf"
            | "ics" => Self::Text,
            "zip" | "tar" | "gz" | "tgz" | "xz" | "txz" | "zst" | "bz2" | "7z" | "rar" => {
                Self::Archive
            }
            "apk" | "xapk" | "apks" | "rpm" | "flatpak" | "appimage" => Self::App,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub kind: Kind,
    /// Bytes of a file; entries in a folder.
    pub size: u64,
    pub modified: SystemTime,
    pub hidden: bool,
    pub link: bool,
}

impl Entry {
    /// The entry at `path`. A link counts as what it leads to; one that leads
    /// nowhere is a file of no kind.
    pub fn read(path: PathBuf) -> io::Result<Self> {
        let own = fs::symlink_metadata(&path)?;
        let link = own.file_type().is_symlink();
        let data = if link { fs::metadata(&path).unwrap_or(own) } else { own };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let folder = data.is_dir();
        Ok(Self {
            kind: if folder { Kind::Folder } else { Kind::of(&name) },
            size: if folder {
                fs::read_dir(&path).map_or(0, |entries| entries.count() as u64)
            } else {
                data.len()
            },
            modified: data.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            hidden: name.starts_with('.'),
            name,
            link,
            path,
        })
    }

    pub fn is_folder(&self) -> bool {
        self.kind == Kind::Folder
    }
}

/// Everything in `folder`, in no order. What goes away meanwhile is left out.
pub fn list(folder: &Path) -> io::Result<Vec<Entry>> {
    Ok(fs::read_dir(folder)?
        .flatten()
        .filter_map(|entry| Entry::read(entry.path()).ok())
        .collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Name,
    Date,
    Size,
    Type,
}

/// The order entries are in: folders first, then by `sort`, ties by name.
pub fn arrange(entries: &mut [Entry], sort: Sort, reversed: bool) {
    entries.sort_by(|a, b| {
        b.is_folder().cmp(&a.is_folder()).then_with(|| {
            let order = match sort {
                Sort::Name => Ordering::Equal,
                Sort::Date => a.modified.cmp(&b.modified),
                Sort::Size => a.size.cmp(&b.size),
                Sort::Type => extension(&a.name).cmp(&extension(&b.name)),
            }
            .then_with(|| natural(&a.name, &b.name));
            if reversed { order.reverse() } else { order }
        })
    });
}

fn extension(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => extension.to_lowercase(),
        _ => String::new(),
    }
}

/// Compares names as people do: without regard to case, numbers by value.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (left, right) = (a.to_lowercase(), b.to_lowercase());
    let (mut left, mut right) = (left.as_str(), right.as_str());
    loop {
        let (Some(l), Some(r)) = (left.chars().next(), right.chars().next()) else {
            return left.len().cmp(&right.len()).then_with(|| a.cmp(b));
        };
        if l.is_ascii_digit() && r.is_ascii_digit() {
            let (x, rest_x) = number(left);
            let (y, rest_y) = number(right);
            let order = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            if order.is_ne() {
                return order;
            }
            (left, right) = (rest_x, rest_y);
        } else if l != r {
            return l.cmp(&r);
        } else {
            (left, right) = (&left[l.len_utf8()..], &right[r.len_utf8()..]);
        }
    }
}

/// The digits `text` starts with, without leading zeros, and what follows.
fn number(text: &str) -> (&str, &str) {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    (text[..end].trim_start_matches('0'), &text[end..])
}

/// `bytes` as Android writes sizes: in thousands, a decimal under a hundred.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 999.5 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 || value >= 99.95 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Whether `name` can be given to a file: a reason it cannot, or None.
pub fn bad_name(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() {
        Some("Enter a name")
    } else if name == "." || name == ".." {
        Some("That name is reserved")
    } else if name.contains('/') || name.contains('\0') {
        Some("A name can't contain /")
    } else if name.len() > 255 {
        Some("That name is too long")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, kind: Kind, size: u64) -> Entry {
        Entry {
            path: PathBuf::from("/x").join(name),
            name: name.into(),
            kind,
            size,
            modified: SystemTime::UNIX_EPOCH,
            hidden: name.starts_with('.'),
            link: false,
        }
    }

    #[test]
    fn names_sort_as_people_read_them() {
        let mut names = vec!["b10", "B2", "a", "b2", "b02x", "á"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["a", "B2", "b2", "b02x", "b10", "á"]);
    }

    #[test]
    fn folders_stay_first_either_way() {
        let mut all = vec![
            entry("z.txt", Kind::Text, 5),
            entry("a.txt", Kind::Text, 9),
            entry("m", Kind::Folder, 1),
        ];
        arrange(&mut all, Sort::Size, true);
        let names: Vec<_> = all.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["m", "a.txt", "z.txt"]);
    }

    #[test]
    fn kinds_come_from_names() {
        assert_eq!(Kind::of("a.JPG"), Kind::Image);
        assert_eq!(Kind::of("a.tar.gz"), Kind::Archive);
        assert_eq!(Kind::of(".png"), Kind::Other);
        assert_eq!(Kind::of("README"), Kind::Other);
    }

    #[test]
    fn sizes_read_as_android_s() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(999), "999 B");
        assert_eq!(size(1_000), "1.0 kB");
        assert_eq!(size(30_000_000), "30.0 MB");
        assert_eq!(size(999_999), "1.0 MB");
        assert_eq!(size(286_000_000_000), "286 GB");
    }

    #[test]
    fn names_that_cannot_be() {
        for name in ["", "  ", ".", "..", "a/b"] {
            assert!(bad_name(name).is_some(), "{name}");
        }
        assert!(bad_name(&"é".repeat(128)).is_some());
        assert_eq!(bad_name(".hidden file"), None);
    }
}
