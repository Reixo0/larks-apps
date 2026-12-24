//! Taking in the contacts of a vCard file, such as another phone's or a
//! Google account's, without doubling those already here.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use crate::vcard::{self, Lines};
use crate::{Contact, Contacts, Draft, Kind, same_number, store};

/// What a file would change, before it does.
#[derive(Default)]
pub struct Import {
    /// The cards that are new, with their names, by name.
    new: Vec<(String, Lines)>,
    /// Contacts here that the file has more numbers or addresses of.
    more: Vec<(Contact, Draft)>,
    /// How many of the file's are here already, as they are.
    known: usize,
}

/// Whom a card of the file may be: a contact here, or one before it in the
/// file.
struct Person {
    draft: Draft,
    at: At,
}

enum At {
    Here(usize),
    New(usize),
}

impl Import {
    /// Compares a file's `bytes` with the contacts `here`.
    pub fn plan(here: &Contacts, bytes: &[u8]) -> Self {
        let mut import = Self::default();
        let mut people: Vec<Person> = Vec::new();
        let mut uids: HashMap<String, usize> = HashMap::new();
        let mut names: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, contact) in here.all().iter().enumerate() {
            uids.extend(contact.uid.clone().map(|uid| (uid, people.len())));
            names.entry(contact.name.to_lowercase()).or_default().push(people.len());
            people.push(Person { draft: contact.draft.clone(), at: At::Here(index) });
        }
        let mut changed: HashMap<usize, Draft> = HashMap::new();
        for mut card in vcard::cards(&vcard::text(bytes)) {
            let Some(contact) = vcard::read(&card) else {
                continue;
            };
            let name = contact.name.to_lowercase();
            let same = contact
                .uid
                .as_ref()
                .and_then(|uid| uids.get(uid).copied())
                .or_else(|| {
                    let named = names.get(&name)?;
                    named.iter().copied().find(|&at| alike(&people[at].draft, &contact.draft))
                });
            let Some(at) = same else {
                uids.extend(contact.uid.map(|uid| (uid, people.len())));
                names.entry(name).or_default().push(people.len());
                people.push(Person { draft: contact.draft, at: At::New(import.new.len()) });
                import.new.push((contact.name, card));
                continue;
            };
            let person = &mut people[at];
            if !join(&mut person.draft, &contact.draft) {
                import.known += 1;
                continue;
            }
            match person.at {
                At::Here(index) => drop(changed.insert(index, person.draft.clone())),
                At::New(index) => {
                    // Said twice in the file: one contact of both.
                    std::mem::swap(&mut card, &mut import.new[index].1);
                    vcard::edit(&mut card, &person.draft);
                    std::mem::swap(&mut card, &mut import.new[index].1);
                }
            }
        }
        import.more = changed
            .into_iter()
            .map(|(index, draft)| (here.all()[index].clone(), draft))
            .collect();
        import.new.sort_by_cached_key(|(name, _)| name.to_lowercase());
        import.more.sort_by_cached_key(|(contact, _)| contact.name.to_lowercase());
        import
    }

    /// The names of the new contacts, in order.
    pub fn new_names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.new.iter().map(|(name, _)| name.as_str())
    }

    /// The names of the contacts that get more numbers or addresses.
    pub fn more_names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.more.iter().map(|(contact, _)| contact.name.as_str())
    }

    /// How many of the file's contacts are here already.
    pub fn known(&self) -> usize {
        self.known
    }

    /// Whether the file has no contacts at all.
    pub fn is_empty(&self) -> bool {
        self.new.is_empty() && self.more.is_empty() && self.known == 0
    }

    /// Writes it all to `folder`. When a new contact cannot be written, those
    /// before it are taken back.
    pub fn apply(mut self, folder: &Path) -> io::Result<()> {
        let mut added = Vec::new();
        for (_, card) in &mut self.new {
            let written = store::new_uid().and_then(|uid| {
                vcard::identify(card, || uid);
                store::add(folder, card, false)
            });
            match written {
                Ok(path) => added.push(path),
                Err(error) => {
                    for path in added {
                        let _ = std::fs::remove_file(path);
                    }
                    return Err(error);
                }
            }
        }
        // Once for all of them: one by one takes seconds for hundreds.
        if let Ok(folder) = std::fs::File::open(folder) {
            use std::os::fd::AsRawFd;
            // SAFETY: syncfs takes a descriptor, open here.
            unsafe { libc::syncfs(folder.as_raw_fd()) };
        }
        for (contact, draft) in &self.more {
            store::update(contact, draft)?;
        }
        Ok(())
    }
}

/// Whether two of one name are one person: they share a number or an
/// address, or one of them has none to tell them apart by.
fn alike(a: &Draft, b: &Draft) -> bool {
    let none = |draft: &Draft| draft.phones.is_empty() && draft.emails.is_empty();
    none(a)
        || none(b)
        || a.phones.iter().any(|(number, _)| has_number(b, number))
        || a.emails.iter().any(|(address, _)| has_address(b, address))
}

fn has_number(draft: &Draft, number: &str) -> bool {
    draft.phones.iter().any(|(other, _)| same_number(other, number))
}

fn has_address(draft: &Draft, address: &str) -> bool {
    draft.emails.iter().any(|(other, _)| other.eq_ignore_ascii_case(address))
}

/// Adds the numbers and addresses of `more` that `draft` lacks, and the
/// company and note when it has none; whether there were any.
fn join(draft: &mut Draft, more: &Draft) -> bool {
    let missing = |all: &[(String, Kind)], has: &dyn Fn(&str) -> bool| {
        all.iter().filter(|(text, _)| !has(text)).cloned().collect::<Vec<_>>()
    };
    let phones = missing(&more.phones, &|number| has_number(draft, number));
    let emails = missing(&more.emails, &|address| has_address(draft, address));
    let mut added = !phones.is_empty() || !emails.is_empty();
    draft.phones.extend(phones);
    draft.emails.extend(emails);
    for (ours, theirs) in [(&mut draft.company, &more.company), (&mut draft.note, &more.note)] {
        if ours.is_empty() && !theirs.is_empty() {
            *ours = theirs.clone();
            added = true;
        }
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(rest: &str) -> String {
        format!("BEGIN:VCARD\r\nVERSION:3.0\r\n{rest}\r\nEND:VCARD\r\n")
    }

    #[test]
    fn takes_in_a_file_once() {
        let folder = std::env::temp_dir().join(format!("larks-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let file = [
            card("FN:Ana Ruiz\r\nTEL;TYPE=CELL:+34 600 111 222"),
            // The same Ana again, with an address, and another Ana Ruiz.
            card("FN:ana ruiz\r\nTEL:600111222\r\nEMAIL:ana@example.org"),
            card("FN:Ana Ruiz\r\nTEL:600999888"),
            card("TEL:900100100"),
            card("NOTE:no one"),
        ]
        .concat();
        let import = Import::plan(&Contacts::load(&folder), file.as_bytes());
        assert_eq!(import.new_names().collect::<Vec<_>>(), ["900100100", "Ana Ruiz", "Ana Ruiz"]);
        assert_eq!((import.more.len(), import.known()), (0, 0));
        import.apply(&folder).unwrap();
        let here = Contacts::load(&folder);
        assert_eq!(here.all().len(), 3);
        assert!(here.all().iter().all(|contact| contact.uid.is_some()));
        let ana = &here.all()[here.find("600111222").unwrap()];
        assert_eq!(ana.draft.emails, [("ana@example.org".into(), Kind::Other)]);
        // Once more changes nothing.
        let again = Import::plan(&here, file.as_bytes());
        assert_eq!((again.new.len(), again.more.len(), again.known()), (0, 0, 4));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn adds_what_is_missing_and_changes_nothing_else() {
        let folder = std::env::temp_dir().join(format!("larks-import-more-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.vcf"), card("UID:1\r\nFN:Mum\r\nTEL;TYPE=HOME:910 111 222")).unwrap();
        let file = card("UID:1\r\nFN:Carmen\r\nTEL:+34910111222\r\nTEL;TYPE=CELL:600 333 444");
        let import = Import::plan(&Contacts::load(&folder), file.as_bytes());
        assert_eq!(import.more_names().collect::<Vec<_>>(), ["Mum"]);
        import.apply(&folder).unwrap();
        let here = Contacts::load(&folder);
        assert_eq!(here.all().len(), 1);
        assert_eq!(here.all()[0].name, "Mum");
        assert_eq!(
            here.all()[0].draft.phones,
            [("910 111 222".into(), Kind::Home), ("600 333 444".into(), Kind::Mobile)]
        );
        assert!(Import::plan(&here, b"hello").is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
