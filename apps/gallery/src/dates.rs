//! The date a camera wrote into a photo (EXIF) or a video (its header).
//!
//! Files come from anywhere: every length read from one is checked, and one
//! that makes no sense has no date.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use jiff::Timestamp;
use jiff::civil::DateTime;
use larks_viewer::entries::Entry;

/// The most of a file's EXIF that is read: the format allows no more in a
/// JPEG. And how far into a HEIF it is looked for.
const EXIF: u64 = 64 << 10;
const HEIF: u64 = 1 << 20;
/// Parts of a file looked at before giving up.
const PARTS: usize = 4096;
/// From 1904, which videos count from, to 1970, in seconds.
const EPOCH: i64 = 2_082_844_800;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stored {
    /// What the clock said where a photo was taken.
    Clock(DateTime),
    /// The moment a video was made.
    Moment(Timestamp),
}

/// What was read, for as long as a file does not change.
static READ: Mutex<Option<HashMap<PathBuf, (SystemTime, Option<Stored>)>>> = Mutex::new(None);

pub fn stored(entry: &Entry) -> Option<Stored> {
    let known = || READ.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((modified, stored)) = known().get_or_insert_default().get(&entry.path)
        && *modified == entry.modified
    {
        return *stored;
    }
    let stored = read(&entry.path);
    known().get_or_insert_default().insert(entry.path.clone(), (entry.modified, stored));
    stored
}

fn read(path: &Path) -> Option<Stored> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let mut head = [0; 12];
    file.read_exact(&mut head).ok()?;
    file.rewind().ok()?;
    let exif = match &head {
        [0xff, 0xd8, ..] => jpeg(&mut file),
        [0x89, b'P', b'N', b'G', ..] => png(&mut file),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => webp(&mut file),
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => some(&mut file, EXIF),
        [_, _, _, _, b'f', b't', b'y', b'p', brand @ ..] => match brand {
            b"heic" | b"heix" | b"hevc" | b"heim" | b"heis" | b"mif1" | b"msf1" | b"avif" | b"avis" => heif(&mut file),
            _ => return video(&mut file).map(Stored::Moment),
        },
        // Older QuickTime files begin with any of these.
        [_, _, _, _, b'm', b'o', b'o', b'v', ..]
        | [_, _, _, _, b'm', b'd', b'a', b't', ..]
        | [_, _, _, _, b'w', b'i', b'd', b'e', ..] => return video(&mut file).map(Stored::Moment),
        _ => None,
    }?;
    taken(exif.strip_prefix(b"Exif\0\0").unwrap_or(&exif)).map(Stored::Clock)
}

/// The next `length` bytes, or as many as there are.
fn some(file: &mut impl Read, length: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(length).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn bytes<const N: usize>(file: &mut impl Read) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn skip(file: &mut (impl Read + Seek), length: u64) -> Option<()> {
    file.seek(SeekFrom::Current(length.try_into().ok()?)).ok().map(drop)
}

fn jpeg(file: &mut (impl Read + Seek)) -> Option<Vec<u8>> {
    skip(file, 2)?;
    for _ in 0..PARTS {
        let [mark, kind] = bytes(file)?;
        if mark != 0xff {
            return None;
        }
        match kind {
            // Filled up with these.
            0xff => {
                file.seek(SeekFrom::Current(-1)).ok()?;
                continue;
            }
            // The picture itself: nothing comes after it.
            0xda | 0xd9 => return None,
            _ => {}
        }
        let length = u64::from(u16::from_be_bytes(bytes(file)?)).checked_sub(2)?;
        if kind == 0xe1 {
            let part = some(file, length)?;
            if part.starts_with(b"Exif\0\0") {
                return Some(part);
            }
        } else {
            skip(file, length)?;
        }
    }
    None
}

fn png(file: &mut (impl Read + Seek)) -> Option<Vec<u8>> {
    skip(file, 8)?;
    for _ in 0..PARTS {
        let length = u64::from(u32::from_be_bytes(bytes(file)?));
        match &bytes::<4>(file)? {
            b"eXIf" => return some(file, length.min(EXIF)),
            b"IEND" => return None,
            _ => skip(file, length + 4)?,
        }
    }
    None
}

fn webp(file: &mut (impl Read + Seek)) -> Option<Vec<u8>> {
    skip(file, 12)?;
    for _ in 0..PARTS {
        let kind: [u8; 4] = bytes(file)?;
        let length = u64::from(u32::from_le_bytes(bytes(file)?));
        if &kind == b"EXIF" {
            return some(file, length.min(EXIF));
        }
        skip(file, length + length % 2)?;
    }
    None
}

/// Where it is stands in tables of tables; it is easier found by how it
/// begins, near the start as cameras write it.
fn heif(file: &mut impl Read) -> Option<Vec<u8>> {
    let mut start = some(file, HEIF)?;
    let at = start
        .windows(10)
        .position(|part| part.starts_with(b"Exif\0\0") && matches!(&part[6..], b"II*\0" | b"MM\0*"))?;
    Some(start.split_off(at))
}

/// When the camera says the photo in these tables was taken.
fn taken(tiff: &[u8]) -> Option<DateTime> {
    let big = match tiff.get(..4)? {
        b"MM\0*" => true,
        b"II*\0" => false,
        _ => return None,
    };
    let short = |at: usize| {
        let two = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if big { u16::from_be_bytes(two) } else { u16::from_le_bytes(two) })
    };
    let long = |at: usize| {
        let four = tiff.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some((if big { u32::from_be_bytes(four) } else { u32::from_le_bytes(four) }) as usize)
    };
    // What the table at `table` has for `tag`: a place in the file.
    let find = |table: usize, tag: u16| {
        let entries = usize::from(short(table)?);
        (0..entries).map(|index| table + 2 + index * 12).find(|at| short(*at) == Some(tag)).and_then(|at| long(at + 8))
    };
    let table = find(long(4)?, 0x8769)?;
    // When it was taken, or for a scan when that was made.
    [0x9003, 0x9004].into_iter().find_map(|tag| {
        let at = find(table, tag)?;
        written(std::str::from_utf8(tiff.get(at..at.checked_add(19)?)?).ok()?)
    })
}

/// `2026:12:24 17:03:12`, as EXIF has it.
fn written(text: &str) -> Option<DateTime> {
    DateTime::strptime("%Y:%m:%d %H:%M:%S", text).ok().filter(|at| at.year() >= 1900)
}

/// When the video was made, from its header.
fn video(file: &mut (impl Read + Seek)) -> Option<Timestamp> {
    let mut inside = false;
    for _ in 0..PARTS {
        let short = u64::from(u32::from_be_bytes(bytes(file)?));
        let kind: [u8; 4] = bytes(file)?;
        let (length, head) = if short == 1 { (u64::from_be_bytes(bytes(file)?), 16) } else { (short, 8) };
        match &kind {
            b"moov" if !inside => inside = true,
            b"mvhd" if inside => {
                let [version, ..] = bytes::<4>(file)?;
                let since = if version == 1 {
                    i64::try_from(u64::from_be_bytes(bytes(file)?)).ok()?
                } else {
                    i64::from(u32::from_be_bytes(bytes(file)?))
                };
                // Those who did not know wrote 0, of 1904 or of 1970.
                return since.checked_sub(EPOCH).filter(|at| *at > 0).and_then(|at| Timestamp::from_second(at).ok());
            }
            // One without a length goes on to the end.
            _ => skip(file, length.checked_sub(head)?)?,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use std::io::Cursor;

    /// The tables of a photo taken at `text`.
    fn tiff(big: bool, text: &str) -> Vec<u8> {
        let short = |value: u16| if big { value.to_be_bytes() } else { value.to_le_bytes() };
        let long = |value: u32| if big { value.to_be_bytes() } else { value.to_le_bytes() };
        let mut out = if big { b"MM\0*".to_vec() } else { b"II*\0".to_vec() };
        out.extend(long(8));
        for (tag, kind, count, value) in [(0x8769, 4, 1, 26), (0x9003, 2, 20, 44)] {
            out.extend(short(1));
            out.extend(short(tag));
            out.extend(short(kind));
            out.extend(long(count));
            out.extend(long(value));
            out.extend(long(0));
        }
        out.extend(text.as_bytes());
        out.push(0);
        out
    }

    fn exif() -> Vec<u8> {
        [&b"Exif\0\0"[..], &tiff(true, "2024:02:03 04:05:06")].concat()
    }

    #[test]
    fn a_photo_says_when_it_was_taken() {
        let at = date(2024, 2, 3).at(4, 5, 6, 0);
        for big in [true, false] {
            assert_eq!(taken(&tiff(big, "2024:02:03 04:05:06")), Some(at));
            assert_eq!(taken(&tiff(big, "0000:00:00 00:00:00")), None);
            assert_eq!(taken(&tiff(big, "    :  :     :  :  ")), None);
            // Cut short anywhere, it is read without a fault.
            let whole = tiff(big, "2024:02:03 04:05:06");
            assert!((0..whole.len() - 1).all(|end| taken(&whole[..end]).is_none()));
        }
    }

    #[test]
    fn it_is_found_in_each_format() {
        let exif = exif();
        let length = exif.len() as u32;
        let jpeg_file = [
            &[0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xff, 0xe1][..],
            &(length as u16 + 2).to_be_bytes(),
            &exif,
            &[0xff, 0xda],
        ]
        .concat();
        assert_eq!(jpeg(&mut Cursor::new(jpeg_file)), Some(exif.clone()));
        assert_eq!(jpeg(&mut Cursor::new([0xff, 0xd8, 0xff, 0xe1, 0, 0])), None);
        let png_file = [
            &b"\x89PNG\r\n\x1a\n"[..],
            &[0, 0, 0, 2],
            b"IHDR",
            &[0; 6],
            &(length - 6).to_be_bytes(),
            b"eXIf",
            &exif[6..],
        ]
        .concat();
        assert_eq!(png(&mut Cursor::new(png_file)).as_deref(), Some(&exif[6..]));
        let webp_file =
            [&b"RIFF\0\0\0\0WEBPVP8 "[..], &3_u32.to_le_bytes(), &[0; 4], b"EXIF", &length.to_le_bytes(), &exif].concat();
        assert_eq!(webp(&mut Cursor::new(webp_file)), Some(exif.clone()));
        let heif_file = [&b"\0\0\0\x18ftypheic infe Exif\0 \0\0\0\x06"[..], &exif].concat();
        assert_eq!(heif(&mut Cursor::new(heif_file)), Some(exif));
    }

    #[test]
    fn a_video_says_when_it_was_made() {
        let at = 1_706_933_106_i64;
        let header = |version: u8, since: &[u8]| {
            let mvhd = [&[0, 0, 0, 32][..], b"mvhd", &[version, 0, 0, 0], since, &[0; 12]].concat();
            [&b"\0\0\0\x10ftypisom\0\0\0\0\0\0\0\x01mdat\0\0\0\0\0\0\0\x12\0\0\0\0\0\x40moov"[..], &mvhd].concat()
        };
        let made = |file: Vec<u8>| video(&mut Cursor::new(file)).map(Timestamp::as_second);
        assert_eq!(made(header(0, &((at + EPOCH) as u32).to_be_bytes())), Some(at));
        assert_eq!(made(header(1, &((at + EPOCH) as u64).to_be_bytes())), Some(at));
        assert_eq!(made(header(0, &[0; 4])), None);
        assert_eq!(made(header(0, &(EPOCH as u32).to_be_bytes())), None);
        assert_eq!(made(b"\0\0\0\0mdat".to_vec()), None);
    }
}
