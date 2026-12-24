//! The photos and videos on the phone: found in the folders for them, with
//! when they were taken, in albums by folder and in rows by day.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};
use larks_look::words::tr;
use larks_viewer::entries::{Entry, Kind};
use larks_viewer::{places, player};

use crate::dates::{self, Stored};

/// One of them, and when it was taken, by the clock here.
#[derive(Clone, Debug)]
pub struct Shot {
    pub entry: Entry,
    pub taken: DateTime,
}

/// The pictures of a folder.
#[derive(Clone, Debug)]
pub struct Album {
    pub folder: PathBuf,
    pub name: String,
    pub count: usize,
    /// The newest one.
    pub cover: Entry,
}

/// What was found, the newest first, and the folders looked through with
/// when each last changed.
#[derive(Default)]
pub struct Library {
    pub shots: Vec<Shot>,
    pub albums: Vec<Album>,
    pub stamps: Vec<(PathBuf, Option<SystemTime>)>,
}

/// The folders pictures are looked for in: the user's own, and Android's.
pub fn folders() -> Vec<PathBuf> {
    let home = places::home();
    let mut folders: Vec<PathBuf> = places::standard(&home)
        .into_iter()
        .filter(|place| ["Pictures", "Videos", "Downloads"].contains(&place.name))
        .map(|place| place.path)
        .collect();
    for name in ["DCIM", "Movies"] {
        let folder = home.join(name);
        if folder.is_dir() && !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
}

pub fn stamp(folder: &Path) -> Option<SystemTime> {
    std::fs::metadata(folder).and_then(|data| data.modified()).ok()
}

impl Library {
    /// Looks through `folders`. What an app marked with `.nomedia` is not
    /// for galleries, as on Android.
    pub fn read(folders: &[PathBuf]) -> Self {
        let mut stamps: Vec<_> = folders.iter().map(|folder| (folder.clone(), stamp(folder))).collect();
        let mut paths = Vec::new();
        places::walk(folders, false, |path, data| {
            if data.is_dir() {
                stamps.push((path.to_owned(), data.modified().ok()));
            } else if picture(path) {
                paths.push(path.to_owned());
            }
            true
        });
        let mut kept: HashMap<PathBuf, bool> = HashMap::new();
        paths.retain(|path| {
            path.ancestors().skip(1).take_while(|folder| folders.iter().any(|root| folder.starts_with(root))).all(
                |folder| !*kept.entry(folder.to_owned()).or_insert_with(|| folder.join(".nomedia").exists()),
            )
        });
        let shots = arrange(paths.into_iter().filter_map(|path| Entry::read(path).ok()));
        Self { albums: albums(&shots, folders), shots, stamps }
    }
}

fn picture(path: &Path) -> bool {
    matches!(Kind::of(&path.file_name().unwrap_or_default().to_string_lossy()), Kind::Image | Kind::Video)
}

/// `entries` with when they were taken, the newest first.
pub fn arrange(entries: impl Iterator<Item = Entry>) -> Vec<Shot> {
    let zone = TimeZone::system();
    let mut shots: Vec<Shot> = entries
        .map(|entry| Shot { taken: when(&entry, &zone), entry })
        .collect();
    shots.sort_by(|a, b| b.taken.cmp(&a.taken).then_with(|| a.entry.path.cmp(&b.entry.path)));
    shots
}

/// The pictures beside `path` in its folder, and which of them it is.
pub fn beside(path: &Path) -> Option<(Vec<Entry>, usize)> {
    let entry = Entry::read(path.to_owned()).ok()?;
    let folder = path.parent()?;
    let all = larks_viewer::entries::list(folder).unwrap_or_default();
    let list: Vec<Entry> = arrange(all.into_iter().filter(|each| !each.hidden && picture(&each.path)))
        .into_iter()
        .map(|shot| shot.entry)
        .collect();
    let at = list.iter().position(|each| each.path == entry.path);
    Some(at.map_or((vec![entry], 0), |at| (list, at)))
}

fn local(at: SystemTime, zone: &TimeZone) -> DateTime {
    Timestamp::try_from(at).unwrap_or_default().to_zoned(zone.clone()).datetime()
}

/// When `entry` was taken, by the clock here.
fn when(entry: &Entry, zone: &TimeZone) -> DateTime {
    let clock = |at: Timestamp| at.to_zoned(zone.clone()).datetime();
    let stored = dates::stored(entry).map(|stored| match stored {
        Stored::Clock(at) => at,
        Stored::Moment(at) => clock(at),
    });
    taken(&entry.name, entry.kind, stored, local(entry.modified, zone), clock(Timestamp::now()).date())
}

/// What is in a photo goes before what its name says, for that may be about
/// a copy of it. A video's name goes first if it has the time too: the one
/// inside is when it ended, and some cameras get its zone wrong. Else it is
/// when the file last changed. None is from after `today`.
fn taken(name: &str, kind: Kind, stored: Option<DateTime>, changed: DateTime, today: Date) -> DateTime {
    let latest = today.tomorrow().unwrap_or(today);
    let stored = stored.filter(|at| at.date() <= latest);
    // A name can hold any number: one later than the file is not a date.
    let named = dated(name).filter(|(date, _)| *date <= changed.date());
    match (stored, named) {
        (_, Some((date, Some(time)))) if kind == Kind::Video || stored.is_none() => date.to_datetime(time),
        (Some(stored), _) => stored,
        (None, Some((date, _))) if date != changed.date() => date.at(12, 0, 0, 0),
        _ => changed,
    }
}

/// The day in a name, `20261224` or `2026-12-24`, and the time after it.
fn dated(name: &str) -> Option<(Date, Option<Time>)> {
    let bytes = name.as_bytes();
    (0..bytes.len()).filter(|at| bytes[*at].is_ascii_digit() && (*at == 0 || !bytes[at - 1].is_ascii_digit())).find_map(
        |start| {
            let mut at = start;
            // `count` digits of a number, one sign before them let pass.
            let mut number = |count: usize| {
                let from = if at > start && bytes.get(at).is_some_and(|sign| b"-_. :T".contains(sign)) { at + 1 } else { at };
                let digits = name.get(from..from + count).filter(|digits| digits.bytes().all(|digit| digit.is_ascii_digit()))?;
                at = from + count;
                digits.parse::<i16>().ok()
            };
            let date = Date::new(number(4)?, number(2)? as i8, number(2)? as i8).ok()?;
            if !(1980..=2200).contains(&date.year()) {
                return None;
            }
            let mut time = || Time::new(number(2)? as i8, number(2)? as i8, number(2)? as i8, 0).ok();
            Some((date, time()))
        },
    )
}

/// The folders `shots` are in: the camera's first, then by their newest.
fn albums(shots: &[Shot], roots: &[PathBuf]) -> Vec<Album> {
    let mut at: HashMap<&Path, usize> = HashMap::new();
    let mut albums: Vec<Album> = Vec::new();
    for shot in shots {
        let Some(folder) = shot.entry.path.parent() else {
            continue;
        };
        let index = *at.entry(folder).or_insert_with(|| {
            let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let known = known(&name).filter(|_| roots.iter().any(|root| root == folder));
            let name = known.map_or(name, str::to_owned);
            albums.push(Album { folder: folder.to_owned(), name, count: 0, cover: shot.entry.clone() });
            albums.len() - 1
        });
        albums[index].count += 1;
    }
    albums.sort_by_key(|album| album.name != "Camera");
    albums
}

/// The name of a folder every home has, in the user's language.
fn known(name: &str) -> Option<&'static str> {
    ["Pictures", "Videos", "Downloads", "Movies", "DCIM"].into_iter().find(|known| *known == name).map(tr)
}

/// A row of a page: a day, or some of the page's shots.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Day(Date),
    Shots(Range<usize>),
}

pub fn rows(shots: &[Shot], columns: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut from = 0;
    for day in shots.chunk_by(|a, b| a.taken.date() == b.taken.date()) {
        rows.push(Row::Day(day[0].taken.date()));
        let to = from + day.len();
        rows.extend((from..to).step_by(columns).map(|start| Row::Shots(start..(start + columns).min(to))));
        from = to;
    }
    rows
}

/// `day` as a heading.
pub fn day(day: Date, today: Date) -> String {
    if day == today {
        return tr("Today").to_owned();
    }
    if Some(day) == today.yesterday().ok() {
        return tr("Yesterday").to_owned();
    }
    day.strftime(if day.year() == today.year() { "%a, %-d %b" } else { "%a, %-d %b %Y" }).to_string()
}

/// What there is to know about `entry`, by what it is about.
pub fn facts(entry: &Entry) -> Vec<(&'static str, String)> {
    let mut facts = vec![("Taken", when(entry, &TimeZone::system()).strftime("%-d %B %Y, %H:%M").to_string())];
    let size = if entry.kind == Kind::Video {
        let info = player::probe(&entry.path);
        if let Some(info) = &info {
            facts.push(("Length", player::time(info.length)));
        }
        info.and_then(|info| info.video).map(|video| (video.width, video.height))
    } else {
        image::ImageReader::open(&entry.path)
            .ok()
            .and_then(|reader| reader.with_guessed_format().ok()?.into_dimensions().ok())
    };
    if let Some((width, height)) = size {
        facts.push(("Resolution", format!("{width} × {height}")));
    }
    facts.push(("Size", larks_viewer::entries::size(entry.size)));
    facts.push(("Location", entry.path.parent().unwrap_or(&entry.path).display().to_string()));
    facts
}

/// Now, as the bin notes it.
pub fn now() -> String {
    Zoned::now().strftime("%Y-%m-%dT%H:%M:%S").to_string()
}

pub fn today() -> Date {
    Zoned::now().date()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::{date, time};
    use larks_viewer::trial::Place;

    #[test]
    fn names_say_when() {
        let day = date(2026, 12, 24);
        for (name, at) in [
            ("IMG_20261224_123456.jpg", Some(time(12, 34, 56, 0))),
            ("PXL_20261224_123456789.MP.jpg", Some(time(12, 34, 56, 0))),
            ("Screenshot_2026-12-24-12-34-56-01.png", Some(time(12, 34, 56, 0))),
            ("2026-12-24 12.34.56.jpg", Some(time(12, 34, 56, 0))),
            ("VID-20261224-WA0001.mp4", None),
            ("3 20261224.jpg", None),
        ] {
            assert_eq!(dated(name), Some((day, at)), "{name}");
        }
        for name in ["1703412345678.jpg", "20261324_1.jpg", "photo.jpg", "12345.png", "ñ2.jpg"] {
            assert_eq!(dated(name), None, "{name}");
        }
    }

    #[test]
    fn a_copy_keeps_its_day_and_one_from_the_future_does_not() {
        let changed = date(2026, 12, 24).at(9, 0, 0, 0);
        let photo = |name, stored| taken(name, Kind::Image, stored, changed, changed.date());
        let named = date(2025, 1, 2).at(3, 4, 5, 0);
        assert_eq!(photo("IMG_20250102_030405.jpg", None), named);
        assert_eq!(photo("IMG_20270102_030405.jpg", None), changed);
        assert_eq!(photo("IMG-20250102-WA1.jpg", None), date(2025, 1, 2).at(12, 0, 0, 0));
        assert_eq!(photo("IMG-20261224-WA1.jpg", None), changed);
        assert_eq!(photo("holiday.jpg", None), changed);
        // What is in it goes first, unless that is still to come.
        let stored = date(2020, 5, 6).at(7, 8, 9, 0);
        for name in ["holiday.jpg", "IMG_20250102_030405.jpg", "IMG-20250102-WA1.jpg"] {
            assert_eq!(photo(name, Some(stored)), stored);
        }
        assert_eq!(photo("holiday.jpg", Some(date(2030, 1, 1).at(0, 0, 0, 0))), changed);
        // In a video the time in the name does.
        let video = |name| taken(name, Kind::Video, Some(stored), changed, changed.date());
        assert_eq!(video("VID_20250102_030405.mp4"), named);
        assert_eq!(video("VID-20250102-WA1.mp4"), stored);
    }

    #[test]
    fn a_library_has_albums_and_rows() {
        let place = Place::new("gallery");
        for name in ["Camera/IMG_20240102_030405.jpg", "Camera/IMG_20240102_040405.jpg", "Camera/IMG_20240101_030405.jpg"] {
            place.file(name, "x");
        }
        place.file("IMG_20240201_030405.png", "x");
        place.file("notes.txt", "x");
        place.file("Stickers/.nomedia", "");
        place.file("Stickers/in/a.png", "x");
        place.file(".thumbnails/a.png", "x");
        let library = Library::read(&[place.0.clone()]);
        let names: Vec<_> = library.shots.iter().map(|shot| &shot.entry.name[4..15]).collect();
        assert_eq!(names, ["20240201_03", "20240102_04", "20240102_03", "20240101_03"]);
        let albums: Vec<_> = library.albums.iter().map(|album| (album.name == "Camera", album.count)).collect();
        assert_eq!(albums, [(true, 3), (false, 1)]);
        assert_eq!(library.stamps.len(), 4);
        let days = [date(2024, 2, 1), date(2024, 1, 2), date(2024, 1, 1)];
        assert_eq!(
            rows(&library.shots, 1),
            [
                Row::Day(days[0]),
                Row::Shots(0..1),
                Row::Day(days[1]),
                Row::Shots(1..2),
                Row::Shots(2..3),
                Row::Day(days[2]),
                Row::Shots(3..4)
            ]
        );
        assert_eq!(rows(&library.shots, 4).len(), 6);
        let (list, at) = beside(&place.0.join("Camera/IMG_20240102_030405.jpg")).unwrap();
        assert_eq!((list.len(), at), (3, 1));
    }

    #[test]
    fn days_are_said_as_people_do() {
        let today = date(2026, 1, 1);
        assert_eq!(day(today, today), "Today");
        assert_eq!(day(date(2025, 12, 31), today), "Yesterday");
        assert_eq!(day(date(2025, 12, 24), today), "Wed, 24 Dec 2025");
        assert_eq!(day(date(2026, 3, 5), today), "Thu, 5 Mar");
    }
}
