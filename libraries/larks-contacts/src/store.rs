//! Changing the folder: a card added, changed or removed. Files are written
//! beside the old one and moved over it, so a reader never sees half of one,
//! and what a card says that Larks does not know about stays in it.

use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::vcard::{self, Lines};
use crate::{Contact, Draft};

/// Where a contact's card is: its file, and which of the file's cards.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub path: PathBuf,
    pub index: usize,
}

/// Adds a contact to `folder`, and returns its UID.
pub fn create(folder: &Path, draft: &Draft) -> io::Result<String> {
    let uid = new_uid()?;
    let mut card = vec!["VERSION:3.0".to_owned()];
    vcard::edit(&mut card, draft);
    vcard::identify(&mut card, || uid.clone());
    add(folder, &card, true)?;
    Ok(uid)
}

/// Changes `contact`'s card to say `draft`, and returns its UID, a new one
/// when it had none.
pub fn update(contact: &Contact, draft: &Draft) -> io::Result<String> {
    let place = contact.place.as_ref().ok_or(io::ErrorKind::NotFound)?;
    let mut cards = open(&place.path)?;
    let card = cards
        .get_mut(place.index)
        .filter(|card| is(card, contact))
        .ok_or_else(moved)?;
    vcard::edit(card, draft);
    let uid = match &contact.uid {
        Some(uid) => uid.clone(),
        None => {
            let uid = new_uid()?;
            vcard::identify(card, || uid.clone());
            uid
        }
    };
    replace(&place.path, &vcard::write(&cards), true)?;
    Ok(uid)
}

/// Removes `contact` from `folder`: its card, and with it the same one in
/// other collections, which would show in its place.
pub fn remove(folder: &Path, contact: &Contact) -> io::Result<()> {
    let place = contact.place.as_ref().ok_or(io::ErrorKind::NotFound)?;
    let mut found = false;
    for path in crate::cards(folder) {
        if contact.uid.is_none() && path != place.path {
            continue;
        }
        let Ok(cards) = open(&path) else {
            continue;
        };
        let count = cards.len();
        let left: Vec<Lines> = cards
            .into_iter()
            .enumerate()
            .filter(|(index, card)| {
                let here = path == place.path && *index == place.index;
                !((contact.uid.is_some() || here) && is(card, contact))
            })
            .map(|(_, card)| card)
            .collect();
        if left.len() == count {
            continue;
        }
        found = true;
        if left.is_empty() {
            std::fs::remove_file(&path)?;
        } else {
            replace(&path, &vcard::write(&left), true)?;
        }
    }
    if found { Ok(()) } else { Err(moved()) }
}

/// Writes `card` to a file of its own in `folder`; `lasting` waits until it
/// is on the disk.
pub(crate) fn add(folder: &Path, card: &Lines, lasting: bool) -> io::Result<PathBuf> {
    // Whom someone knows is no one else's business on the phone.
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    // Named apart from the UID, which another program chose.
    let path = folder.join(format!("{}.vcf", new_uid()?));
    replace(&path, &vcard::write(std::slice::from_ref(card)), lasting)?;
    Ok(path)
}

pub(crate) fn new_uid() -> io::Result<String> {
    Ok(std::fs::read_to_string("/proc/sys/kernel/random/uuid")?.trim().to_owned())
}

fn open(path: &Path) -> io::Result<Vec<Lines>> {
    Ok(vcard::cards(&vcard::text(&std::fs::read(path)?)))
}

/// Whether `card` is still `contact`'s: the file may have changed since it
/// was read.
fn is(card: &Lines, contact: &Contact) -> bool {
    vcard::read(card).is_some_and(|now| match &contact.uid {
        Some(_) => now.uid == contact.uid,
        None => now.uid.is_none() && now.name == contact.name,
    })
}

fn moved() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "the card changed meanwhile")
}

fn replace(path: &Path, text: &str, lasting: bool) -> io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let beside = path.with_file_name(format!(".{name}.new"));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&beside)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            if lasting { file.sync_all() } else { Ok(()) }
        })
        .and_then(|()| std::fs::rename(&beside, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Contacts, Kind};

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("larks-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn adds_changes_and_removes_a_contact() {
        let folder = folder("one");
        let mut draft = Draft {
            first: "Ada".into(),
            phones: vec![("600 111 222".into(), Kind::Mobile)],
            ..Default::default()
        };
        let uid = create(&folder, &draft).unwrap();
        let read = Contacts::load(&folder);
        assert_eq!((read.all()[0].uid.as_ref(), &read.all()[0].draft), (Some(&uid), &draft));
        draft.last = "Lovelace".into();
        assert_eq!(update(&read.all()[0], &draft).unwrap(), uid);
        let read = Contacts::load(&folder);
        assert_eq!(read.all()[0].name, "Ada Lovelace");
        remove(&folder, &read.all()[0]).unwrap();
        // Gone, and nothing left behind.
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        assert!(remove(&folder, &read.all()[0]).is_err());
        assert!(update(&read.all()[0], &draft).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn leaves_the_other_cards_of_a_file() {
        let folder = folder("many");
        std::fs::create_dir_all(folder.join("work")).unwrap();
        let card = |rest: &str| format!("BEGIN:VCARD\nVERSION:3.0\n{rest}\nEND:VCARD\n");
        let path = folder.join("all.vcf");
        std::fs::write(&path, card("FN:A") + &card("FN:B") + &card("UID:c\nFN:C\nX-KEEP:1")).unwrap();
        std::fs::write(folder.join("work/c.vcf"), card("UID:c\nFN:C")).unwrap();
        let read = Contacts::load(&folder);
        let names = |read: &Contacts| read.all().iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&read), ["A", "B", "C"]);
        let draft = Draft { first: "Bea".into(), ..Default::default() };
        let uid = update(&read.all()[1], &draft).unwrap();
        // Read before that change: not the card of A or C is touched.
        remove(&folder, &read.all()[0]).unwrap();
        assert!(update(&read.all()[2], &draft).is_err());
        let read = Contacts::load(&folder);
        assert_eq!(names(&read), ["Bea", "C"]);
        assert_eq!(read.all()[0].uid.as_ref(), Some(&uid));
        assert!(std::fs::read_to_string(&path).unwrap().contains("X-KEEP:1"));
        // The same contact in another collection goes with it.
        remove(&folder, &read.all()[1]).unwrap();
        assert_eq!(names(&Contacts::load(&folder)), ["Bea"]);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
