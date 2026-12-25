//! Which apps are games, for the menu over games: `~/.config/larks/games.json`,
//! where Larks keeps each game's settings too. An app its entry files under
//! games is one until the owner says otherwise; Android's entries do not say.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::apps::App;

fn file() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/nonexistent".into());
    Path::new(&home).join(".config/larks/games.json")
}

/// The id Larks knows `app`'s window by; none for Steam, which is no game.
pub fn id(app: &App) -> Option<String> {
    if let Some(android) = &app.android {
        return Some(android.package.clone());
    }
    if let Some(steam) = app.steam.as_ref().filter(|number| !number.is_empty()) {
        return Some(format!("steam_app_{steam}"));
    }
    let id = app.id.strip_suffix(".desktop").unwrap_or(&app.id);
    (!id.eq_ignore_ascii_case("steam")).then(|| id.to_owned())
}

/// What the owner chose, by id.
#[derive(Default)]
pub struct Games(Map<String, Value>);

impl Games {
    pub fn read() -> Self {
        Self(chosen(&document(&file())))
    }

    pub fn has(&self, app: &App) -> bool {
        id(app).is_some_and(|id| {
            self.0
                .get(&id)
                .and_then(Value::as_bool)
                .unwrap_or(app.game || app.steam.is_some())
        })
    }

    pub fn set(&mut self, id: &str, game: bool) -> io::Result<()> {
        self.set_in(&file(), id, game)
    }

    fn set_in(&mut self, file: &Path, id: &str, game: bool) -> io::Result<()> {
        // Larks may have written a game's settings since.
        let mut document = document(file);
        let mut games = chosen(&document);
        games.insert(id.to_owned(), Value::Bool(game));
        document.insert("games".to_owned(), Value::Object(games.clone()));
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let aside = file.with_extension("json.new");
        std::fs::write(&aside, format!("{:#}", Value::Object(document)))?;
        std::fs::rename(aside, file)?;
        self.0 = games;
        Ok(())
    }
}

fn document(file: &Path) -> Map<String, Value> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| match value {
            Value::Object(document) => Some(document),
            _ => None,
        })
        .unwrap_or_default()
}

fn chosen(document: &Map<String, Value>) -> Map<String, Value> {
    document
        .get("games")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::apps::Android;

    fn app(id: &str, game: bool) -> App {
        App {
            id: id.into(),
            name: id.into(),
            binary: None,
            entry: PathBuf::new(),
            program: None,
            steam: None,
            game,
            icon: None,
            android: None,
        }
    }

    #[test]
    fn ids_are_those_of_the_windows() {
        assert_eq!(id(&app("dolphin-emu.desktop", true)).as_deref(), Some("dolphin-emu"));
        assert_eq!(id(&app("steam.desktop", true)), None);
        let mut steam = app("Deadlock.desktop", true);
        steam.steam = Some("1422450".into());
        assert_eq!(id(&steam).as_deref(), Some("steam_app_1422450"));
        let mut android = app("larksdroid-0-brawl.desktop", false);
        android.android = Some(Android {
            package: "com.example.brawl".into(),
            component: None,
        });
        assert_eq!(id(&android).as_deref(), Some("com.example.brawl"));
    }

    #[test]
    fn a_choice_wins_and_keeps_what_larks_wrote() {
        let folder = std::env::temp_dir().join(format!("larks-games-{}", std::process::id()));
        let file = folder.join("games.json");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(&file, r#"{"profiles":{"a":{"keepAwake":true}},"games":{"b":true}}"#).unwrap();
        let mut games = Games::default();
        assert!(games.has(&app("a.desktop", true)));
        games.set_in(&file, "a", false).unwrap();
        assert!(!games.has(&app("a.desktop", true)));
        assert!(games.has(&app("b.desktop", false)));
        assert_eq!(
            Value::Object(document(&file)),
            json!({"profiles": {"a": {"keepAwake": true}}, "games": {"a": false, "b": true}})
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
}
