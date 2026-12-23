//! What each app takes on the storage. A Linux app is its package, its
//! Flatpak, its Steam folders or its one file; Android says its apps' sizes
//! itself while it runs.

use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::about::{self, HomeUse};
use crate::apps::{self, App};
use crate::larksdroid;

const FLATPAKS: &str = "/var/lib/flatpak/app";

#[derive(Clone, Debug)]
pub struct AppSize {
    pub app: App,
    /// The app itself.
    pub code: u64,
    /// What it keeps, without its cache.
    pub data: u64,
    pub cache: u64,
    /// How much of it is not in the home folder.
    pub outside: u64,
}

impl AppSize {
    pub fn all(&self) -> u64 {
        self.code + self.data + self.cache
    }

    pub fn game(&self) -> bool {
        // Steam lists itself as a game; on Android it is an app.
        self.app.game && self.app.id != STEAM
    }
}

const STEAM: &str = "steam.desktop";

/// Bytes in the home folder, and every app's size, the largest first.
pub fn read() -> (HomeUse, Vec<AppSize>) {
    let apps = apps::read();
    let programs: HashSet<PathBuf> = apps.iter().filter_map(|app| app.program.clone()).collect();
    let home = about::home_used(&programs);
    let mut sizes = linux(&apps, &home);
    sizes.extend(android(&apps));
    sizes.sort_by_key(|size| std::cmp::Reverse(size.all()));
    (home, sizes)
}

fn android(apps: &[App]) -> Vec<AppSize> {
    let mut sizes = Vec::new();
    for app in apps {
        let Some(android) = &app.android else {
            continue;
        };
        match larksdroid::details(&android.package) {
            Ok(details) => sizes.push(AppSize {
                app: app.clone(),
                code: details.app_bytes,
                data: details.data_bytes,
                cache: details.cache_bytes,
                outside: details.app_bytes + details.data_bytes + details.cache_bytes,
            }),
            // Android does not run: it would say so for each.
            Err(_) if sizes.is_empty() => break,
            Err(_) => {}
        }
    }
    sizes
}

fn linux(apps: &[App], home: &HomeUse) -> Vec<AppSize> {
    let mine = |name: &str| home.apps.get(name).copied().unwrap_or(0);
    let mut sizes = Vec::new();
    let mut packaged: Vec<(&App, String, u64)> = Vec::new();
    let games = steam_games();
    for app in apps.iter().filter(|app| app.android.is_none() && app.steam.is_none()) {
        let mut add = |code: u64, data: u64, outside: u64| {
            sizes.push(AppSize { app: app.clone(), code, data, cache: 0, outside });
        };
        let flatpak = app.id.trim_end_matches(".desktop");
        let program = app.program.as_ref().map(|path| mine(&path.to_string_lossy()));
        if app.id == STEAM {
            // With what games run on: Proton and the runtimes.
            let tools = home
                .apps
                .iter()
                .filter(|(name, _)| {
                    name.strip_prefix("steam/")
                        .is_some_and(|folder| !games.iter().any(|game| game.folder == folder))
                })
                .map(|(_, bytes)| bytes)
                .sum::<u64>();
            add(mine("steam") + tools, 0, 0);
        } else if Path::new(FLATPAKS).join(flatpak).is_dir() {
            let code = folder_bytes(&Path::new(FLATPAKS).join(flatpak));
            add(code, mine(&format!("flatpak/{flatpak}")), code);
        } else if let Some(bytes) = program.filter(|bytes| *bytes > 0) {
            add(bytes, 0, 0);
        } else if let Some((package, bytes)) = package(&app.entry) {
            packaged.push((app, package, bytes));
        }
    }
    // Apps that come in one package share its size.
    let mut sharing: HashMap<&str, u64> = HashMap::new();
    for (_, package, _) in &packaged {
        *sharing.entry(package).or_default() += 1;
    }
    for (app, package, bytes) in &packaged {
        let code = bytes / sharing[package.as_str()];
        sizes.push(AppSize {
            app: (*app).clone(),
            code,
            data: 0,
            cache: 0,
            outside: code,
        });
    }
    for game in games {
        let listed = apps.iter().find(|app| app.steam.as_deref() == Some(&game.id));
        sizes.push(AppSize {
            code: mine(&format!("steam/{}", game.folder)),
            data: mine(&format!("steam-data/{}", game.id)),
            cache: 0,
            outside: 0,
            app: App {
                game: true,
                ..listed.cloned().unwrap_or_else(|| App {
                    id: format!("steam-{}", game.id),
                    name: game.name,
                    icon: None,
                    binary: None,
                    entry: PathBuf::new(),
                    program: None,
                    steam: Some(game.id),
                    game: true,
                    android: None,
                })
            },
        });
    }
    sizes.retain(|size| size.all() > 0);
    sizes
}

/// The package a desktop entry is from, and its bytes.
fn package(entry: &Path) -> Option<(String, u64)> {
    let said = Command::new("rpm")
        .args(["-qf", "--qf", "%{NAME}\t%{SIZE}\n"])
        .arg(entry)
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let text = String::from_utf8(said.stdout).ok()?;
    let (name, bytes) = text.lines().next()?.split_once('\t')?;
    Some((name.to_owned(), bytes.parse().ok()?))
}

struct Game {
    id: String,
    name: String,
    /// Its folder in `steamapps/common`.
    folder: String,
}

/// The games Steam has installed, without the tools they run on.
fn steam_games() -> Vec<Game> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    std::fs::read_dir(home.join(".local/share/Steam/steamapps"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|end| end == "acf"))
        .filter_map(|path| game(&std::fs::read_to_string(path).ok()?))
        .collect()
}

/// The game an `appmanifest` tells of; none for one of Steam's tools.
fn game(manifest: &str) -> Option<Game> {
    let field = |name: &str| {
        manifest.lines().find_map(|line| {
            let mut parts = line.trim().split('"').skip(1).step_by(2);
            (parts.next() == Some(name)).then(|| parts.next().map(str::to_owned))?
        })
    };
    let name = field("name")?;
    let tool = ["Proton", "Steam Linux Runtime", "Steamworks Common"]
        .iter()
        .any(|tool| name.starts_with(tool));
    (!tool).then_some(())?;
    Some(Game {
        id: field("appid")?,
        folder: field("installdir")?,
        name,
    })
}

/// Bytes the files in `folder` take, as `du` counts them.
fn folder_bytes(folder: &Path) -> u64 {
    let mut bytes = 0;
    let mut folders = vec![folder.to_owned()];
    // A Flatpak's files are often one file under two names.
    let mut seen = HashSet::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.nlink() < 2 || meta.is_dir() || seen.insert(meta.ino()) {
                bytes += meta.blocks() * 512;
            }
            if meta.is_dir() {
                folders.push(entry.path());
            }
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::game;

    #[test]
    fn a_manifest_names_its_game() {
        let manifest = "\"AppState\"\n{\n\t\"appid\"\t\t\"504230\"\n\t\"name\"\t\t\"Celeste\"\n\t\"installdir\"\t\t\"Celeste\"\n}";
        let found = game(manifest).unwrap();
        assert_eq!((found.id.as_str(), found.folder.as_str()), ("504230", "Celeste"));
        assert!(game(&manifest.replace("\"Celeste\"", "\"Proton 9.0\"")).is_none());
    }
}
