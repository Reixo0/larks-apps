//! How the user likes folders shown, kept in ~/.config/larks-files: a line
//! for each choice.

use std::fs;
use std::path::PathBuf;

use crate::entries::Sort;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefs {
    pub grid: bool,
    pub hidden: bool,
    pub sort: Sort,
    pub reversed: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            grid: false,
            hidden: false,
            sort: Sort::Name,
            reversed: false,
        }
    }
}

const SORTS: [(Sort, &str); 4] = [
    (Sort::Name, "name"),
    (Sort::Date, "date"),
    (Sort::Size, "size"),
    (Sort::Type, "type"),
];

impl Prefs {
    fn path() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| crate::places::home().join(".config"))
            .join("larks-files")
    }

    pub fn load() -> Self {
        fs::read_to_string(Self::path()).map_or_else(|_| Self::default(), |text| Self::parse(&text))
    }

    fn parse(text: &str) -> Self {
        let mut prefs = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match key {
                "grid" => prefs.grid = value == "true",
                "hidden" => prefs.hidden = value == "true",
                "reversed" => prefs.reversed = value == "true",
                "sort" => {
                    if let Some((sort, _)) = SORTS.iter().find(|(_, name)| *name == value) {
                        prefs.sort = *sort;
                    }
                }
                _ => {}
            }
        }
        prefs
    }

    fn text(&self) -> String {
        let sort = SORTS.iter().find(|(sort, _)| *sort == self.sort).map_or("name", |s| s.1);
        format!(
            "grid={}\nhidden={}\nsort={sort}\nreversed={}\n",
            self.grid, self.hidden, self.reversed
        )
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(folder) = path.parent() {
            let _ = fs::create_dir_all(folder);
        }
        if let Err(error) = fs::write(&path, self.text()) {
            eprintln!("files: keeping the view: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_read_as_written() {
        let prefs = Prefs { grid: true, hidden: true, sort: Sort::Size, reversed: true };
        assert_eq!(Prefs::parse(&prefs.text()), prefs);
        assert_eq!(Prefs::parse("sort=odd\nnonsense"), Prefs::default());
    }
}
