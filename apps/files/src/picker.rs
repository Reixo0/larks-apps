//! What an app asks for when it has Files choose files for it: the request of
//! xdg-desktop-portal's FileChooser, and which files it takes.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::entries::Entry;

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Files, or folders, that are there.
    Open { folders: bool, several: bool },
    /// Where a file goes, and its suggested name.
    Save { name: String },
    /// The folder where files of these names go.
    SaveAll { names: Vec<String> },
}

/// Files by a shell pattern (0) or a type (1), as the portal has them.
pub type Rule = (u32, String);

#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub name: String,
    pub rules: Vec<Rule>,
}

/// A question the app adds: a box to tick when it has no options.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub id: String,
    pub label: String,
    pub options: Vec<(String, String)>,
    pub chosen: String,
}

#[derive(Clone, Debug)]
pub struct Ask {
    pub what: What,
    pub title: String,
    /// The button's own words, if the app has any.
    pub accept: Option<String>,
    pub filters: Vec<Filter>,
    /// Which of them holds; none for every file.
    pub filter: Option<usize>,
    pub choices: Vec<Choice>,
    pub folder: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub paths: Vec<PathBuf>,
    pub choices: Vec<(String, String)>,
    pub filter: Option<Filter>,
}

impl Ask {
    /// Whether folders are what is chosen.
    pub fn folders(&self) -> bool {
        matches!(self.what, What::Open { folders: true, .. } | What::SaveAll { .. })
    }

    pub fn several(&self) -> bool {
        matches!(self.what, What::Open { several: true, .. })
    }

    /// Whether something new is made.
    pub fn saves(&self) -> bool {
        matches!(self.what, What::Save { .. } | What::SaveAll { .. })
    }

    /// Whether `entry` is listed: folders are, to get to what is in them.
    pub fn lists(&self, entry: &Entry) -> bool {
        if entry.is_folder() {
            return true;
        }
        let rules = self.filter.and_then(|index| self.filters.get(index));
        !self.folders() && rules.is_none_or(|filter| filter.takes(&entry.name, types()))
    }

    /// Whether `entry` can be the answer.
    pub fn takes(&self, entry: &Entry) -> bool {
        entry.is_folder() == self.folders() && self.lists(entry)
    }

    pub fn answer(&self, paths: Vec<PathBuf>) -> Answer {
        Answer {
            paths,
            choices: self.choices.iter().map(|choice| (choice.id.clone(), choice.chosen.clone())).collect(),
            filter: self.filter.and_then(|index| self.filters.get(index)).cloned(),
        }
    }
}

impl Filter {
    fn takes(&self, name: &str, types: &Types) -> bool {
        self.rules.iter().any(|(kind, rule)| match kind {
            0 => glob(rule, name),
            _ => types.is(name, rule),
        })
    }
}

/// Whether `name` fits a shell pattern: `*`, `?` and `[…]`. Case does not
/// count: apps mean `*.JPG` too when they say `*.jpg`.
pub fn glob(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let name: Vec<char> = name.to_lowercase().chars().collect();
    let (mut at, mut from) = (0, 0);
    // The last star, and what it has taken so far.
    let mut star: Option<(usize, usize)> = None;
    while from < name.len() {
        let next = match pattern.get(at) {
            Some('*') => {
                star = Some((at, from));
                at += 1;
                continue;
            }
            Some('?') => Some(at + 1),
            Some('[') => class(&pattern[at..], name[from]).and_then(|(fits, len)| fits.then_some(at + len)),
            Some(letter) => (*letter == name[from]).then_some(at + 1),
            None => None,
        };
        match (next, star) {
            (Some(next), _) => (at, from) = (next, from + 1),
            (None, Some((star_at, taken))) => {
                star = Some((star_at, taken + 1));
                (at, from) = (star_at + 1, taken + 1);
            }
            (None, None) => return false,
        }
    }
    pattern[at..].iter().all(|letter| *letter == '*')
}

/// Whether `letter` is in the class `pattern` starts with, and its length.
fn class(pattern: &[char], letter: char) -> Option<(bool, usize)> {
    let not = matches!(pattern.get(1), Some('!' | '^'));
    let start = if not { 2 } else { 1 };
    // A bracket right at the start is one of the letters.
    let end = start + 1 + pattern.get(start + 1..)?.iter().position(|each| *each == ']')?;
    let inside = &pattern[start..end];
    let mut fits = false;
    let mut at = 0;
    while at < inside.len() {
        if inside.get(at + 1) == Some(&'-') && at + 2 < inside.len() {
            fits |= (inside[at]..=inside[at + 2]).contains(&letter);
            at += 3;
        } else {
            fits |= inside[at] == letter;
            at += 1;
        }
    }
    Some((fits != not, end + 1))
}

/// The types files have by their names, from the shared MIME database.
#[derive(Default)]
pub struct Types {
    /// By the end of the name after its first dot, and by whole patterns.
    endings: HashMap<String, Vec<String>>,
    patterns: Vec<(String, String)>,
    parents: HashMap<String, Vec<String>>,
    aliases: HashMap<String, String>,
}

fn types() -> &'static Types {
    static TYPES: OnceLock<Types> = OnceLock::new();
    TYPES.get_or_init(|| {
        let read = |name: &str| std::fs::read_to_string(Path::new("/usr/share/mime").join(name)).unwrap_or_default();
        Types::parse(&read("globs2"), &read("subclasses"), &read("aliases"))
    })
}

impl Types {
    fn parse(globs: &str, subclasses: &str, aliases: &str) -> Self {
        let mut types = Self::default();
        for line in globs.lines().filter(|line| !line.starts_with('#')) {
            let mut parts = line.splitn(4, ':').skip(1);
            let (Some(kind), Some(pattern)) = (parts.next(), parts.next()) else {
                continue;
            };
            match pattern.strip_prefix("*.") {
                Some(ending) if !ending.contains(['*', '?', '[']) => {
                    types.endings.entry(ending.to_lowercase()).or_default().push(kind.to_owned())
                }
                _ => types.patterns.push((pattern.to_owned(), kind.to_owned())),
            }
        }
        for (kind, parent) in subclasses.lines().filter_map(|line| line.split_once(' ')) {
            types.parents.entry(kind.to_owned()).or_default().push(parent.to_owned());
        }
        for (alias, kind) in aliases.lines().filter_map(|line| line.split_once(' ')) {
            types.aliases.insert(alias.to_owned(), kind.to_owned());
        }
        types
    }

    /// Whether a file named `name` is of the type `wanted`, which may be a
    /// whole family as `image/*`.
    fn is(&self, name: &str, wanted: &str) -> bool {
        let wanted = wanted.to_lowercase();
        if matches!(wanted.as_str(), "*/*" | "*" | "application/octet-stream") {
            return true;
        }
        let wanted = self.aliases.get(&wanted).cloned().unwrap_or(wanted);
        let lower = name.to_lowercase();
        // The longest ending counts: `a.tar.gz` is not just a `gz`.
        let ending = lower.match_indices('.').find_map(|(at, _)| self.endings.get(&lower[at + 1..]));
        let mut left: Vec<&str> = match ending {
            Some(kinds) => kinds.iter().map(String::as_str).collect(),
            None => {
                let fits = |(pattern, _): &&(String, String)| glob(pattern, name);
                self.patterns.iter().filter(fits).map(|(_, kind)| kind.as_str()).collect()
            }
        };
        let mut seen = HashSet::new();
        while let Some(kind) = left.pop() {
            if !seen.insert(kind) {
                continue;
            }
            let family = wanted.strip_suffix('*').is_some_and(|family| kind.starts_with(family));
            if kind == wanted || family {
                return true;
            }
            left.extend(self.parents.get(kind).into_iter().flatten().map(String::as_str));
        }
        false
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::entries::Kind;

    pub fn entry(name: &str, folder: bool) -> Entry {
        Entry {
            path: Path::new("/x").join(name),
            name: name.into(),
            kind: if folder { Kind::Folder } else { Kind::of(name) },
            size: 0,
            modified: std::time::SystemTime::UNIX_EPOCH,
            hidden: false,
            link: false,
        }
    }

    pub fn ask(what: What) -> Ask {
        Ask { what, title: String::new(), accept: None, filters: Vec::new(), filter: None, choices: Vec::new(), folder: None }
    }

    #[test]
    fn patterns_fit_as_in_a_shell() {
        for (pattern, name, fits) in [
            ("*", "any", true),
            ("*.jpg", "Photo.JPG", true),
            ("*.[jJ][pP][gG]", "a.jpg", true),
            ("*.jpg", "a.jpg.txt", false),
            ("a*b*c", "a-b-b-c", true),
            ("file-??.txt", "file-07.txt", true),
            ("file-??.txt", "file-7.txt", false),
            ("[!a]*", "abc", false),
            ("[a-c]x", "bx", true),
            ("[]x]", "]", true),
            ("[open", "[open", false),
            ("", "", true),
        ] {
            assert_eq!(glob(pattern, name), fits, "{pattern} {name}");
        }
    }

    #[test]
    fn types_go_by_name_family_and_parent() {
        let types = Types::parse(
            "# comment\n50:image/jpeg:*.jpg\n50:application/gzip:*.gz\n50:application/x-compressed-tar:*.tar.gz\n50:text/markdown:*.md\n50:text/x-makefile:makefile\n",
            "text/markdown text/plain\napplication/x-compressed-tar application/gzip\n",
            "image/pjpeg image/jpeg\n",
        );
        assert!(types.is("A.JPG", "image/*"));
        assert!(types.is("a.jpg", "image/pjpeg"));
        assert!(types.is("notes.md", "text/plain"));
        assert!(types.is("a.tar.gz", "application/x-compressed-tar"));
        assert!(types.is("a.tar.gz", "application/gzip"));
        assert!(types.is("Makefile", "text/*"));
        assert!(!types.is("a.jpg", "text/plain"));
        assert!(!types.is("nothing", "image/*"));
        assert!(types.is("nothing", "*/*"));
    }

    #[test]
    fn what_is_listed_and_what_can_be_chosen() {
        let mut files = ask(What::Open { folders: false, several: false });
        files.filters = vec![Filter { name: "Texts".into(), rules: vec![(0, "*.txt".into())] }];
        files.filter = Some(0);
        let (text, picture, folder) = (entry("a.txt", false), entry("a.png", false), entry("b", true));
        assert!(files.lists(&text) && files.takes(&text));
        assert!(!files.lists(&picture));
        assert!(files.lists(&folder) && !files.takes(&folder));
        assert_eq!(files.answer(vec![]).filter.unwrap().name, "Texts");
        files.filter = None;
        assert!(files.takes(&picture));
        let folders = ask(What::Open { folders: true, several: false });
        assert!(folders.takes(&folder) && !folders.lists(&text));
    }
}
