//! vCard 3.0 (RFC 2426), 4.0 (RFC 6350) and the 2.1 that Android and older
//! phones export. A card is kept as its content lines, so that a change to it
//! (`edit`) leaves what Larks does not know about as it was.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

use crate::{Contact, Draft, Email, Kind, Phone};

/// Cards in the wild pad base64 or leave it unpadded.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// A card's content lines, unfolded, without BEGIN and END.
pub type Lines = Vec<String>;

/// The contacts in a file's text, of the cards that name anyone.
#[cfg(test)]
pub fn parse(text: &str) -> Vec<Contact> {
    cards(text).iter().filter_map(|card| read(card)).collect()
}

/// Every card in a file's text, those of version 2.1 turned into 3.0.
pub fn cards(text: &str) -> Vec<Lines> {
    let mut cards = Vec::new();
    let mut card: Option<Lines> = None;
    for line in unfold(text) {
        let marker = line.split_once(':').filter(|(name, value)| {
            value.trim().eq_ignore_ascii_case("VCARD")
                && (name.eq_ignore_ascii_case("BEGIN") || name.eq_ignore_ascii_case("END"))
        });
        match marker {
            Some((name, _)) if name.eq_ignore_ascii_case("BEGIN") => card = Some(Vec::new()),
            Some(_) => cards.extend(card.take().map(modern)),
            None => {
                if let Some(card) = card.as_mut().filter(|_| !line.trim().is_empty()) {
                    card.push(line);
                }
            }
        }
    }
    cards
}

/// Whom a card is of; none when it names no one and has no way to reach them.
pub fn read(lines: &[String]) -> Option<Contact> {
    let mut card = Card::default();
    for line in lines {
        if let Some(property) = Property::parse(line) {
            card.take(property);
        }
    }
    card.finish()
}

/// A file's text, whichever way it was written: UTF-8, UTF-16 with its mark,
/// else Latin-1.
pub fn text(bytes: &[u8]) -> String {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.chunks_exact(2).map(|two| unit([two[0], two[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => std::str::from_utf8(bytes).map_or_else(|_| latin(bytes), str::to_owned),
    }
}

fn latin(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| char::from(byte)).collect()
}

/// Logical lines: a line break followed by a space or a tab continues the
/// line before it, and so does one after the `=` that ends a line of a
/// quoted-printable value.
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut soft = false;
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        match (raw.strip_prefix([' ', '\t']), lines.last_mut()) {
            (_, Some(line)) if soft => line.push_str(raw),
            (Some(rest), Some(line)) => line.push_str(rest),
            _ => lines.push(raw.to_owned()),
        }
        soft = false;
        if let Some(line) = lines.last_mut()
            && line.ends_with('=')
            && quoted_printable(line)
        {
            line.pop();
            soft = true;
        }
    }
    lines
}

/// Whether a line's value is in quoted-printable.
fn quoted_printable(line: &str) -> bool {
    line.split_once(':').is_some_and(|(head, _)| {
        head.split(';').skip(1).any(|param| {
            let value = param.split_once('=').map_or(param, |(_, value)| value);
            value.eq_ignore_ascii_case("QUOTED-PRINTABLE")
        })
    })
}

/// A card as version 3.0 writes it: 2.1 escapes less, gives parameters
/// without their names, and has its text in quoted-printable.
fn modern(lines: Lines) -> Lines {
    let old = lines.iter().any(|line| {
        Property::parse(line)
            .is_some_and(|property| property.name == "VERSION" && property.value.trim() == "2.1")
    });
    lines
        .into_iter()
        .filter_map(|line| {
            if !old && !quoted_printable(&line) {
                return Some(line);
            }
            let property = Property::parse(&line)?;
            if property.name == "VERSION" {
                return Some("VERSION:3.0".into());
            }
            let has = |names: &[&str]| {
                property
                    .params
                    .iter()
                    .any(|(_, value)| names.iter().any(|name| value.eq_ignore_ascii_case(name)))
            };
            let binary = has(&["BASE64", "B"]);
            let mut head = line[..line.len() - property.value.len() - 1]
                .split(';')
                .next()?
                .to_owned();
            for (key, value) in &property.params {
                let coding = ["QUOTED-PRINTABLE", "BASE64", "B", "8BIT", "7BIT"]
                    .iter()
                    .any(|name| value.eq_ignore_ascii_case(name));
                if key != "CHARSET" && key != "ENCODING" && !coding {
                    head.push_str(&format!(";{key}={value}"));
                }
            }
            if binary {
                head.push_str(";ENCODING=b");
                let value: String = property.value.split_ascii_whitespace().collect();
                return Some(format!("{head}:{value}"));
            }
            let value = if quoted_printable(&line) {
                let bytes = decode_hex(property.value, b'=');
                match property.param("CHARSET").next() {
                    Some(set) if latin_set(set) => latin(&bytes),
                    _ => text(&bytes),
                }
            } else {
                property.value.to_owned()
            };
            let value = value.replace("\r\n", "\n");
            if !old {
                return Some(format!("{head}:{}", value.replace('\n', "\\n")));
            }
            let parts = matches!(property.name.as_str(), "N" | "ADR" | "ORG");
            Some(format!("{head}:{}", escape_old(&value, parts)))
        })
        .collect()
}

fn latin_set(name: &str) -> bool {
    ["ISO-8859-1", "ISO-8859-15", "WINDOWS-1252", "LATIN1"]
        .iter()
        .any(|set| name.eq_ignore_ascii_case(set))
}

/// A 2.1 value with 3.0's escapes. In 2.1 only a semicolon has to be
/// escaped, and only where it would end one of a value's `parts`.
fn escape_old(value: &str, parts: bool) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next_if(|next| "\\;:,".contains(*next)) {
                Some(':') => out.push(':'),
                Some(next) => out.extend(['\\', next]),
                None => out.push_str("\\\\"),
            },
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            ';' if !parts => out.push_str("\\;"),
            c => out.push(c),
        }
    }
    out
}

/// Text as a value's text, or one of its parts.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\\' | ',' | ';' => out.extend(['\\', c]),
            c => out.push(c),
        }
    }
    out
}

/// A file with `cards` in it, long lines folded at 75 bytes.
pub fn write(cards: &[Lines]) -> String {
    let mut out = String::new();
    for card in cards {
        out.push_str("BEGIN:VCARD\r\n");
        for line in card {
            let mut room = 75;
            for c in line.chars() {
                if c.len_utf8() > room {
                    out.push_str("\r\n ");
                    room = 74;
                }
                room -= c.len_utf8();
                out.push(c);
            }
            out.push_str("\r\n");
        }
        out.push_str("END:VCARD\r\n");
    }
    out
}

/// The name of a line's property, upper case.
fn name_of(line: &str) -> String {
    Property::parse(line).map_or_else(String::new, |property| property.name)
}

/// Gives a card its UID when it has none.
pub fn identify(lines: &mut Lines, uid: impl FnOnce() -> String) {
    if !lines.iter().any(|line| {
        Property::parse(line)
            .is_some_and(|property| property.name == "UID" && !property.value.trim().is_empty())
    }) {
        lines.retain(|line| name_of(line) != "UID");
        lines.push(format!("UID:{}", escape(&uid())));
    }
}

/// Puts `draft` into a card, which now says what `read` makes of it. Only
/// what differs is written: the other lines stay, with all they say.
pub fn edit(lines: &mut Lines, draft: &Draft) {
    if !lines.iter().any(|line| name_of(line) == "VERSION") {
        lines.insert(0, "VERSION:3.0".into());
    }
    let mut card = Card::default();
    for line in lines.iter() {
        if let Some(property) = Property::parse(line) {
            card.take(property);
        }
    }
    let before = card.draft();
    // When it was last changed, which is now not so any more.
    if *draft != before {
        lines.retain(|line| name_of(line) != "REV");
    }
    if draft.phones != before.phones {
        set_all(lines, "TEL", &draft.phones, |property| {
            phone(property).map(|phone| (phone.number, phone.kind))
        });
    }
    if draft.emails != before.emails {
        set_all(lines, "EMAIL", &draft.emails, |property| {
            email(property).map(|email| (email.address, email.kind))
        });
    }
    let mut set = |name: &str, value: Option<String>| {
        let at = lines.iter().position(|line| name_of(line) == name);
        match (at, value) {
            (Some(at), Some(value)) => lines[at] = format!("{name}:{value}"),
            (Some(at), None) => drop(lines.remove(at)),
            (None, Some(value)) => lines.push(format!("{name}:{value}")),
            (None, None) => {}
        }
    };
    let some = |text: &str| (!text.is_empty()).then(|| escape(text));
    if draft.company != before.company {
        set("ORG", some(&draft.company));
    }
    if draft.note != before.note {
        set("NOTE", some(&draft.note));
    }
    let named = (&draft.first, &draft.last) != (&before.first, &before.last);
    if named {
        card.name.resize(5, String::new());
        card.name[0] = draft.last.clone();
        card.name[1] = draft.first.clone();
        let parts: Vec<String> = card.name.iter().map(|part| escape(part)).collect();
        set("N", Some(parts.join(";")));
    }
    // FN has to be there, and says who it is when the name does not.
    let unnamed = draft.first.is_empty() && draft.last.is_empty();
    if named || card.full_name.is_empty() || (unnamed && *draft != before) {
        let shown = Some(card.name())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| draft.stand_in());
        set("FN", Some(escape(&shown)));
    }
}

/// Makes `all` the card's `name` lines, keeping the line of each that was
/// there already.
fn set_all(
    lines: &mut Lines,
    name: &str,
    all: &[(String, Kind)],
    of: impl Fn(&Property) -> Option<(String, Kind)>,
) {
    let at = lines
        .iter()
        .position(|line| name_of(line) == name)
        .unwrap_or(lines.len());
    let mut kept = Vec::new();
    lines.retain(|line| {
        let ours = name_of(line) == name;
        if ours {
            kept.push(line.clone());
        }
        !ours
    });
    let new: Vec<String> = all
        .iter()
        .map(|one| {
            let same = |line: &String| {
                Property::parse(line).and_then(|property| of(&property)).as_ref() == Some(one)
            };
            match kept.iter().position(same) {
                Some(at) => kept.remove(at),
                None => format!("{name}{}:{}", type_of(one.1), one.0.replace(['\r', '\n'], " ")),
            }
        })
        .collect();
    let at = at.min(lines.len());
    lines.splice(at..at, new);
}

/// The TYPE that `kind` reads back as it is.
fn type_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Mobile => ";TYPE=CELL",
        Kind::Home => ";TYPE=HOME",
        Kind::Work => ";TYPE=WORK",
        Kind::Main => ";TYPE=MAIN",
        Kind::Fax => ";TYPE=FAX",
        Kind::Pager => ";TYPE=PAGER",
        Kind::Other => "",
    }
}

/// One content line: `group.NAME;PARAM=a,b;PARAM="c":value`.
struct Property<'a> {
    /// Upper case, without its group.
    name: String,
    /// Each parameter value with its upper-case name. A bare value, as in
    /// `TEL;CELL:`, is a TYPE.
    params: Vec<(String, String)>,
    value: &'a str,
}

impl<'a> Property<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let colon = split_unquoted(line, ':').next()?.len();
        let value = line.get(colon + 1..)?;
        let mut head = split_unquoted(&line[..colon], ';');
        let name = head.next()?;
        let name = name.rsplit('.').next().unwrap_or(name).to_ascii_uppercase();
        let mut params = Vec::new();
        for param in head {
            let (key, values) = param.split_once('=').unwrap_or(("TYPE", param));
            // 4.0 quotes lists: TYPE="voice,cell".
            for value in values.trim_matches('"').split(',') {
                params.push((key.to_ascii_uppercase(), value.to_owned()));
            }
        }
        Some(Self {
            name,
            params,
            value,
        })
    }

    fn param(&self, key: &str) -> impl Iterator<Item = &str> {
        self.params
            .iter()
            .filter(move |(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// Splits `text` at each `separator` outside double quotes.
fn split_unquoted(text: &str, separator: char) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    text.split(move |c| {
        if c == '"' {
            quoted = !quoted;
        }
        c == separator && !quoted
    })
}

/// Splits a text value at each unescaped `separator`, keeping the escapes.
fn split_escaped(text: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut escaped) = (0, false);
    for (at, c) in text.char_indices() {
        if c == separator && !escaped {
            parts.push(&text[start..at]);
            start = at + c.len_utf8();
        }
        escaped = c == '\\' && !escaped;
    }
    parts.push(&text[start..]);
    parts
}

/// A text value with `\n`, `\,`, `\;` and `\\` turned back into what they
/// stand for.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(c) => out.push(c),
            None => {}
        }
    }
    out
}

#[derive(Default)]
struct Card {
    uid: Option<String>,
    full_name: String,
    /// N's five parts: family, given, additional, prefixes, suffixes.
    name: Vec<String>,
    phones: Vec<Phone>,
    emails: Vec<Email>,
    company: String,
    note: String,
    photo: Option<Vec<u8>>,
}

/// A TEL's number.
fn phone(property: &Property) -> Option<Phone> {
    // 4.0 writes a tel: URI, maybe with ;ext= after the number.
    let value = property.value.trim();
    let number = value
        .get(..4)
        .filter(|scheme| scheme.eq_ignore_ascii_case("tel:"))
        .map_or(value, |_| &value[4..]);
    let number = number.split(';').next().unwrap_or(number).trim();
    (!number.is_empty()).then(|| Phone {
        number: number.to_owned(),
        kind: kind(property.param("TYPE")),
    })
}

fn email(property: &Property) -> Option<Email> {
    let address = unescape(property.value).trim().to_owned();
    (!address.is_empty()).then(|| Email {
        address,
        kind: kind(property.param("TYPE")),
    })
}

impl Card {
    /// The name its parts make: prefixes, given, additional, family,
    /// suffixes.
    fn name(&self) -> String {
        [3, 1, 2, 0, 4]
            .iter()
            .filter_map(|&i| self.name.get(i).filter(|part| !part.is_empty()))
            .cloned()
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn draft(&self) -> Draft {
        let part = |i: usize| self.name.get(i).cloned().unwrap_or_default();
        let (mut first, last) = (part(1), part(0));
        let mut draft = Draft {
            company: self.company.clone(),
            phones: self.phones.iter().map(|p| (p.number.clone(), p.kind)).collect(),
            emails: self.emails.iter().map(|e| (e.address.clone(), e.kind)).collect(),
            note: self.note.clone(),
            ..Default::default()
        };
        // A card with FN alone: all of it, unless that only stands in for a
        // name.
        if self.name().is_empty() && self.full_name != draft.stand_in() {
            first = self.full_name.clone();
        }
        (draft.first, draft.last) = (first, last);
        draft
    }

    fn take(&mut self, property: Property) {
        match property.name.as_str() {
            "UID" => {
                let uid = unescape(property.value).trim().to_owned();
                self.uid = (!uid.is_empty()).then_some(uid);
            }
            "FN" => self.full_name = unescape(property.value).trim().to_owned(),
            "N" => {
                self.name = split_escaped(property.value, ';')
                    .into_iter()
                    .map(|part| {
                        let values = split_escaped(part, ',').into_iter().map(unescape);
                        values.collect::<Vec<_>>().join(" ").trim().to_owned()
                    })
                    .collect()
            }
            "TEL" => self.phones.extend(phone(&property)),
            "EMAIL" => self.emails.extend(email(&property)),
            "ORG" if self.company.is_empty() => {
                let company = split_escaped(property.value, ';')[0];
                self.company = unescape(company).trim().to_owned();
            }
            "NOTE" if self.note.is_empty() => {
                self.note = unescape(property.value).trim().to_owned();
            }
            "PHOTO" if self.photo.is_none() => self.photo = photo(&property),
            _ => {}
        }
    }

    fn finish(self) -> Option<Contact> {
        let draft = self.draft();
        let name = [self.full_name.clone(), self.name(), draft.stand_in()]
            .into_iter()
            .find(|name| !name.is_empty())?;
        Some(Contact {
            uid: self.uid,
            name,
            phones: self.phones,
            emails: self.emails,
            photo: self.photo,
            draft,
            place: None,
        })
    }
}

/// A number's kind from its TYPE values; voice, text, pref and the like say
/// nothing about it.
fn kind<'a>(types: impl Iterator<Item = &'a str>) -> Kind {
    let types: Vec<String> = types.map(str::to_ascii_lowercase).collect();
    let has = |names: &[&str]| types.iter().any(|t| names.contains(&t.as_str()));
    if has(&["fax"]) {
        Kind::Fax
    } else if has(&["pager"]) {
        Kind::Pager
    } else if has(&["cell", "mobile", "iphone"]) {
        Kind::Mobile
    } else if has(&["work"]) {
        Kind::Work
    } else if has(&["home"]) {
        Kind::Home
    } else if has(&["main"]) {
        Kind::Main
    } else {
        Kind::Other
    }
}

/// A PHOTO's bytes: base64 in the card (3.0's ENCODING=b, 4.0's data: URI),
/// or the file a file: URI names. Web URIs are not fetched.
fn photo(property: &Property) -> Option<Vec<u8>> {
    let value = property.value.trim();
    let encoded = if let Some(data) = value.strip_prefix("data:") {
        Some(data.split_once(',')?.1)
    } else if property
        .param("ENCODING")
        .any(|e| e.eq_ignore_ascii_case("b") || e.eq_ignore_ascii_case("base64"))
    {
        Some(value)
    } else {
        None
    };
    if let Some(encoded) = encoded {
        let encoded: String = encoded.split_ascii_whitespace().collect();
        return BASE64.decode(encoded).ok();
    }
    let path = value.strip_prefix("file://")?;
    let path = path.strip_prefix("localhost").unwrap_or(path);
    std::fs::read(PathBuf::from(OsString::from_vec(decode_hex(path, b'%')))).ok()
}

/// Text with each `XX` after a `mark` decoded: `%` in a URI, `=` in
/// quoted-printable.
fn decode_hex(text: &str, mark: u8) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match (bytes[i], hex) {
            (at, Some(byte)) if at == mark => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_three_card_with_folded_lines_and_escapes() {
        let cards = parse(
            "BEGIN:VCARD\r\n\
             VERSION:3.0\r\n\
             FN:Mario Rossi\\, jr.\r\n\
             N:Rossi;Mario;;;jr.\r\n\
             item1.TEL;TYPE=CELL,VOICE:+39 351\r\n \
             851 3652\r\n\
             TEL;TYPE=HOME;TYPE=VOICE:02 1234 5678\r\n\
             TEL;WORK:02 8765 4321\r\n\
             TEL;TYPE=WORK,FAX:02 0000 0000\r\n\
             NOTE:first\\nsecond\\; third\r\n\
             END:VCARD\r\n",
        );
        assert_eq!(cards.len(), 1);
        let card = &cards[0];
        assert_eq!(card.name, "Mario Rossi, jr.");
        let phones: Vec<(&str, Kind)> = card
            .phones
            .iter()
            .map(|p| (p.number.as_str(), p.kind))
            .collect();
        assert_eq!(
            phones,
            [
                ("+39 351851 3652", Kind::Mobile),
                ("02 1234 5678", Kind::Home),
                ("02 8765 4321", Kind::Work),
                ("02 0000 0000", Kind::Fax),
            ]
        );
        assert_eq!(card.photo, None);
    }

    #[test]
    fn reads_a_four_card_with_tel_uris() {
        let cards = parse(
            "BEGIN:VCARD\n\
             VERSION:4.0\n\
             FN:Ada Lovelace\n\
             TEL;VALUE=uri;PREF=1;TYPE=\"voice,cell\":tel:+44-20-7946-0958\n\
             TEL;VALUE=uri;TYPE=work:tel:+44-20-7946-0000;ext=12\n\
             TEL:tel:4040\n\
             END:VCARD\n",
        );
        let numbers: Vec<(&str, Kind)> = cards[0]
            .phones
            .iter()
            .map(|p| (p.number.as_str(), p.kind))
            .collect();
        assert_eq!(
            numbers,
            [
                ("+44-20-7946-0958", Kind::Mobile),
                ("+44-20-7946-0000", Kind::Work),
                ("4040", Kind::Other),
            ]
        );
    }

    #[test]
    fn names_from_n_when_fn_is_missing_and_skips_empty_cards() {
        let cards = parse(
            "BEGIN:VCARD\nVERSION:3.0\nN:Hopper;Grace;Brewster\\, M.;Dr.;\nEND:VCARD\n\
             BEGIN:VCARD\nVERSION:3.0\nTEL:123\nORG:Acme\\, Inc.;Sales\nEND:VCARD\n\
             BEGIN:VCARD\nVERSION:3.0\nFN:  \nN:;;;;\nEND:VCARD\n",
        );
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].name, "Dr. Grace Brewster, M. Hopper");
        // A company's number has no name but the company's.
        assert_eq!(cards[1].name, "Acme, Inc.");
        assert_eq!(cards[1].draft.first, "");
    }

    #[test]
    fn reads_photos_inline_and_from_files() {
        // "PNG!" in base64, folded the way a writer wraps at 75 characters.
        let cards = parse(
            "BEGIN:VCARD\nVERSION:3.0\nFN:Three\nPHOTO;ENCODING=b;TYPE=PNG:UE5\n HIQ==\nEND:VCARD\n\
             BEGIN:VCARD\nVERSION:4.0\nFN:Four\nPHOTO:data:image/png;base64,UE5HIQ==\nEND:VCARD\n\
             BEGIN:VCARD\nVERSION:4.0\nFN:Web\nPHOTO:https://example.org/a.jpg\nEND:VCARD\n",
        );
        assert_eq!(cards[0].photo.as_deref(), Some(&b"PNG!"[..]));
        assert_eq!(cards[1].photo.as_deref(), Some(&b"PNG!"[..]));
        assert_eq!(cards[2].photo, None);

        let dir = std::env::temp_dir().join(format!("larks-contacts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a photo.jpg");
        std::fs::write(&file, b"JPEG").unwrap();
        let uri = format!("file://{}", dir.display()).replace(' ', "%20") + "/a%20photo.jpg";
        let cards = parse(&format!(
            "BEGIN:VCARD\nVERSION:3.0\nFN:File\nPHOTO;VALUE=uri:{uri}\nEND:VCARD\n"
        ));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(cards[0].photo.as_deref(), Some(&b"JPEG"[..]));
    }

    #[test]
    fn takes_every_card_in_a_file() {
        let text = "BEGIN:VCARD\nFN:A\nEND:VCARD\nBEGIN:vcard\nFN:B\nEND:vcard\n";
        let names: Vec<String> = parse(text).into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["A", "B"]);
    }

    #[test]
    fn reads_the_old_version_androids_export() {
        let found = cards(
            "BEGIN:VCARD\r\nVERSION:2.1\r\n\
             N;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:P=C3=A9rez;Jos=C3=\r\n=A9;;;\r\n\
             FN;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:Jos=C3=A9 P=C3=A9rez\r\n\
             TEL;CELL;PREF:600 111 222\r\n\
             TEL;WORK;FAX:600111333\r\n\
             EMAIL;HOME:jose@example.org\r\n\
             ORG:Bar, Grill;Kitchen\r\n\
             NOTE;ENCODING=QUOTED-PRINTABLE:one=0D=0Atwo; three\r\n\
             PHOTO;ENCODING=BASE64;PNG:UE5\r\n HIQ==\r\n\r\n\
             X-ANDROID-CUSTOM:vnd.android.cursor.item/nickname;Pepe;1\r\n\
             END:VCARD\r\n",
        );
        let card = read(&found[0]).unwrap();
        assert_eq!(card.name, "José Pérez");
        assert_eq!((card.draft.first.as_str(), card.draft.last.as_str()), ("José", "Pérez"));
        assert_eq!(
            card.draft.phones,
            [("600 111 222".into(), Kind::Mobile), ("600111333".into(), Kind::Fax)]
        );
        assert_eq!(card.draft.emails, [("jose@example.org".into(), Kind::Home)]);
        assert_eq!(card.draft.company, "Bar, Grill");
        assert_eq!(card.draft.note, "one\ntwo; three");
        assert_eq!(card.photo.as_deref(), Some(&b"PNG!"[..]));
        // Written and read again, it says the same.
        let again = cards(&write(&found));
        assert_eq!(again, found);
        assert!(again[0].contains(&"VERSION:3.0".to_owned()));
    }

    #[test]
    fn reads_other_encodings() {
        let card = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Zoë\r\nEND:VCARD\r\n";
        let wide: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(card.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        let latin: Vec<u8> = card.chars().map(|c| c as u8).collect();
        let marked = [&[0xEF, 0xBB, 0xBF], card.as_bytes()].concat();
        for bytes in [wide, latin, marked, card.as_bytes().to_vec()] {
            assert_eq!(parse(&text(&bytes))[0].name, "Zoë");
        }
    }

    #[test]
    fn an_edit_leaves_the_rest_of_the_card_as_it_was() {
        let mut card = cards(
            "BEGIN:VCARD\nVERSION:3.0\nUID:7\nN:Hopper;Grace;Brewster;Dr.;\nFN:Dr. Grace Brewster Hopper\n\
             item1.TEL;TYPE=CELL;TYPE=pref:+1 202 555 0100\nitem1.X-ABLabel:Boat\n\
             TEL;TYPE=HOME:+1 202 555 0101\nBDAY:1906-12-09\nREV:2020-01-01T00:00:00Z\nEND:VCARD\n",
        )
        .remove(0);
        let mut draft = read(&card).unwrap().draft;
        let same = card.clone();
        edit(&mut card, &draft);
        assert_eq!(card, same);
        draft.last = "Murray; née Hopper".into();
        draft.phones[1] = ("+1 202 555 0199".into(), Kind::Work);
        draft.note = "Navy\nCOBOL, compilers".into();
        edit(&mut card, &draft);
        assert_eq!(
            card,
            [
                "VERSION:3.0",
                "UID:7",
                "N:Murray\\; née Hopper;Grace;Brewster;Dr.;",
                "FN:Dr. Grace Brewster Murray\\; née Hopper",
                "item1.TEL;TYPE=CELL;TYPE=pref:+1 202 555 0100",
                "TEL;TYPE=WORK:+1 202 555 0199",
                "item1.X-ABLabel:Boat",
                "BDAY:1906-12-09",
                "NOTE:Navy\\nCOBOL\\, compilers",
            ]
        );
        assert_eq!(read(&card).unwrap().draft, draft);
        // Every kind reads back as it was written.
        for kind in Kind::ALL {
            draft.phones = vec![("123".into(), kind)];
            edit(&mut card, &draft);
            assert_eq!(read(&card).unwrap().draft, draft);
        }
        // Without a name it goes by what there is.
        (draft.first, draft.last) = Default::default();
        card.retain(|line| !line.starts_with("N:"));
        edit(&mut card, &draft);
        assert_eq!(read(&card).unwrap().name, "123");
        assert_eq!(read(&card).unwrap().draft, draft);
        draft.company = "Navy".into();
        edit(&mut card, &draft);
        assert_eq!(read(&card).unwrap().name, "Navy");
    }

    #[test]
    fn folds_long_lines_between_characters() {
        let line = format!("NOTE:{}", "né".repeat(90));
        let text = write(&[vec![line.clone()]]);
        assert!(text.split("\r\n").all(|line| line.len() <= 75));
        assert_eq!(cards(&text), [vec![line]]);
    }
}
