//! Files as the window where apps open and save files: the backend of
//! xdg-desktop-portal's FileChooser, and `org.freedesktop.FileManager1`,
//! which shows files in their folder. Runs as a program of its own, started
//! by the session bus (`larks-files --portal`), so a Files that is open stays
//! as it is.

use std::collections::HashMap;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use futures_lite::future;
use gpui::{App, AsyncApp};
use zbus::object_server::ObjectServer;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::ops;
use crate::picker::{Answer, Ask, Choice, Filter, Rule, What};

pub const NAME: &str = "org.freedesktop.impl.portal.desktop.larks.files";
const PATH: &str = "/org/freedesktop/portal/desktop";
const MANAGER: &str = "org.freedesktop.FileManager1";

/// The app chose, the user left, and the app took its question back.
const CHOSEN: u32 = 0;
const CANCELLED: u32 = 1;
const ENDED: u32 = 2;

type Options = HashMap<String, OwnedValue>;

/// A request on its way to a window.
pub struct Pending {
    pub ask: Ask,
    /// The app's window, to show over: `wayland:` and its handle.
    pub parent: String,
    /// Dropped without an answer when the user leaves.
    pub answer: Sender<Answer>,
    /// The app closes the request.
    pub closed: Receiver<()>,
}

struct Chooser(Sender<Pending>);

struct Request(Sender<()>);

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl Request {
    async fn close(&self) {
        let _ = self.0.try_send(());
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl Chooser {
    #[zbus(out_args("response", "results"))]
    async fn open_file(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        handle: OwnedObjectPath,
        _app_id: String,
        parent_window: String,
        title: String,
        options: Options,
    ) -> (u32, Options) {
        let what = What::Open { folders: is(&options, "directory"), several: is(&options, "multiple") };
        self.choose(server, handle, parent_window, ask(what, title, &options)).await
    }

    #[zbus(out_args("response", "results"))]
    async fn save_file(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        handle: OwnedObjectPath,
        _app_id: String,
        parent_window: String,
        title: String,
        options: Options,
    ) -> (u32, Options) {
        let current = path(&options, "current_file");
        let name = text(&options, "current_name")
            .or_else(|| Some(current.as_ref()?.file_name()?.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let mut ask = ask(What::Save { name }, title, &options);
        ask.folder = ask.folder.or_else(|| Some(current?.parent()?.to_owned()));
        self.choose(server, handle, parent_window, ask).await
    }

    #[zbus(out_args("response", "results"))]
    async fn save_files(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        handle: OwnedObjectPath,
        _app_id: String,
        parent_window: String,
        title: String,
        options: Options,
    ) -> (u32, Options) {
        let names = options.get("files").and_then(|files| Vec::<Vec<u8>>::try_from(files.clone()).ok());
        // A name is not a way into another folder.
        let names = names.into_iter().flatten().filter_map(|name| {
            Some(bytes(name).file_name()?.to_string_lossy().into_owned())
        });
        let what = What::SaveAll { names: names.collect() };
        self.choose(server, handle, parent_window, ask(what, title, &options)).await
    }
}

impl Chooser {
    async fn choose(&self, server: &ObjectServer, handle: OwnedObjectPath, parent: String, ask: Ask) -> (u32, Options) {
        let (close, closed) = async_channel::bounded(1);
        let (answer, answered) = async_channel::bounded(1);
        if let Err(error) = server.at(&handle, Request(close)).await {
            eprintln!("files: taking the request {handle}: {error}");
            return (ENDED, Options::new());
        }
        let writable = !ask.saves();
        let result = if self.0.send(Pending { ask, parent, answer, closed: closed.clone() }).await.is_err() {
            (ENDED, Options::new())
        } else {
            match answered.recv().await {
                Ok(answer) => (CHOSEN, results(answer, writable)),
                Err(_) => (CANCELLED, Options::new()),
            }
        };
        let _ = server.remove::<Request, _>(&handle).await;
        result
    }
}

struct Manager;

#[zbus::interface(name = "org.freedesktop.FileManager1")]
impl Manager {
    async fn show_folders(&self, uris: Vec<String>, startup_id: String) {
        open("", uris, startup_id);
    }

    async fn show_items(&self, uris: Vec<String>, startup_id: String) {
        open("--show", uris, startup_id);
    }

    async fn show_item_properties(&self, uris: Vec<String>, startup_id: String) {
        open("--show", uris, startup_id);
    }
}

/// Has Files show the first of `uris`: it has one window.
fn open(way: &str, uris: Vec<String>, startup_id: String) {
    let Some(uri) = uris.into_iter().find(|uri| uri.starts_with("file://")) else {
        return;
    };
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let mut command = Command::new(program);
    command.args(Some(way).filter(|way| !way.is_empty())).arg(uri).stdin(Stdio::null());
    if !startup_id.is_empty() {
        command.env("XDG_ACTIVATION_TOKEN", startup_id);
    }
    match command.spawn() {
        // Waited for, or it would stay as a zombie.
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(error) => eprintln!("files: starting Files: {error}"),
    }
}

fn is(options: &Options, key: &str) -> bool {
    options.get(key).is_some_and(|value| bool::try_from(value).unwrap_or(false))
}

fn text(options: &Options, key: &str) -> Option<String> {
    let text = String::try_from(options.get(key)?.clone()).ok()?;
    (!text.is_empty()).then_some(text)
}

/// The path in bytes that end in a zero.
fn bytes(mut path: Vec<u8>) -> PathBuf {
    path.truncate(path.iter().position(|byte| *byte == 0).unwrap_or(path.len()));
    std::ffi::OsString::from_vec(path).into()
}

fn path(options: &Options, key: &str) -> Option<PathBuf> {
    let path = bytes(Vec::<u8>::try_from(options.get(key)?.clone()).ok()?);
    path.is_absolute().then_some(path)
}

/// Whether this is an empty desktop folder, where apps made for a desk begin
/// though a phone shows none.
fn bare_desktop(folder: &std::path::Path) -> bool {
    folder == crate::places::home().join("Desktop")
        && std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_none())
}

fn filter((name, rules): (String, Vec<Rule>)) -> Filter {
    Filter { name, rules }
}

fn ask(what: What, title: String, options: &Options) -> Ask {
    type Named = (String, Vec<Rule>);
    let get = |key: &str| options.get(key).cloned();
    let mut filters: Vec<Filter> = get("filters")
        .and_then(|value| Vec::<Named>::try_from(value).ok())
        .unwrap_or_default()
        .into_iter()
        .map(filter)
        .collect();
    let current = get("current_filter").and_then(|value| Named::try_from(value).ok()).map(filter);
    let index = match current {
        Some(current) => Some(filters.iter().position(|each| *each == current).unwrap_or_else(|| {
            filters.push(current);
            filters.len() - 1
        })),
        None => (!filters.is_empty()).then_some(0),
    };
    type Question = (String, String, Vec<(String, String)>, String);
    let choices = get("choices").and_then(|value| Vec::<Question>::try_from(value).ok()).unwrap_or_default();
    let choices = choices.into_iter().map(|(id, label, options, chosen)| {
        let chosen = match options.first() {
            _ if !chosen.is_empty() => chosen,
            Some((first, _)) => first.clone(),
            None => "false".to_owned(),
        };
        Choice { id, label, options, chosen }
    });
    Ask {
        what,
        title,
        // A line under a letter is a key to press, which a phone has not.
        accept: text(options, "accept_label").map(|label| label.replace('_', "")),
        filters,
        filter: index,
        choices: choices.collect(),
        folder: path(options, "current_folder").filter(|folder| folder.is_dir() && !bare_desktop(folder)),
    }
}

fn results(answer: Answer, writable: bool) -> Options {
    let uris: Vec<String> = answer.paths.iter().map(|path| format!("file://{}", ops::encode(path))).collect();
    let mut results = vec![("uris", Value::from(uris)), ("choices", Value::from(answer.choices))];
    if let Some(filter) = answer.filter {
        results.push(("current_filter", Value::from((filter.name, filter.rules))));
    }
    if writable {
        results.push(("writable", Value::from(true)));
    }
    let owned = |(key, value): (&str, Value)| Some((key.to_owned(), value.try_to_owned().ok()?));
    results.into_iter().filter_map(owned).collect()
}

async fn serve(asks: Sender<Pending>) -> zbus::Result<zbus::Connection> {
    let bus = zbus::connection::Builder::session()?
        .serve_at(PATH, Chooser(asks))?
        .serve_at("/org/freedesktop/FileManager1", Manager)?
        .name(NAME)?
        .build()
        .await?;
    // A file manager the user runs keeps it; asking apps get that one.
    if let Err(error) = bus.request_name(MANAGER).await {
        eprintln!("files: {MANAGER}: {error}");
    }
    Ok(bus)
}

/// How long the service waits for the next request; the session bus starts
/// it again when one comes.
const IDLE: Duration = Duration::from_secs(120);

/// Serves requests until none has come for a while.
pub fn main() {
    let (asks, asked) = async_channel::unbounded();
    let bus = match future::block_on(serve(asks)) {
        Ok(bus) => bus,
        Err(error) => {
            eprintln!("files: serving the file window: {error}");
            std::process::exit(1);
        }
    };
    crate::run(move |cx: &mut App| {
        cx.spawn(async move |cx: &mut AsyncApp| {
            let _bus = bus;
            loop {
                let idle = cx.background_executor().timer(IDLE);
                let next = future::or(async { asked.recv().await.ok() }, async {
                    idle.await;
                    None
                });
                match next.await {
                    Some(pending) => crate::show_picker(pending, cx).await,
                    None if cx.update(|cx| cx.windows().is_empty()) => break,
                    None => {}
                }
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned<'a>(value: impl Into<Value<'a>>) -> OwnedValue {
        value.into().try_to_owned().unwrap()
    }

    #[test]
    fn a_request_is_read_whole() {
        let images = ("Images".to_owned(), vec![(1u32, "image/*".to_owned())]);
        let texts = ("Texts".to_owned(), vec![(0u32, "*.txt".to_owned())]);
        let options = Options::from([
            ("accept_label".into(), owned("_Attach")),
            ("current_folder".into(), owned(b"/tmp\0".to_vec())),
            ("filters".into(), owned(vec![images.clone(), texts.clone()])),
            ("current_filter".into(), owned(texts)),
            (
                "choices".into(),
                owned(vec![
                    ("ro".to_owned(), "Read only".to_owned(), Vec::<(String, String)>::new(), String::new()),
                    ("enc".into(), "Encoding".into(), vec![("u8".to_owned(), "UTF-8".to_owned())], String::new()),
                ]),
            ),
        ]);
        let ask = ask(What::Open { folders: false, several: true }, "Attach".into(), &options);
        assert_eq!(ask.accept.as_deref(), Some("Attach"));
        assert_eq!(ask.folder, Some("/tmp".into()));
        assert_eq!((ask.filters.len(), ask.filter), (2, Some(1)));
        let answer = ask.answer(vec!["/tmp/a b".into()]);
        assert_eq!(answer.choices, [("ro".into(), "false".into()), ("enc".into(), "u8".into())]);
        let results = results(answer, true);
        assert_eq!(Vec::<String>::try_from(results["uris"].clone()).unwrap(), ["file:///tmp/a%20b"]);
        let filter = <(String, Vec<Rule>)>::try_from(results["current_filter"].clone()).unwrap();
        assert_eq!(filter.0, "Texts");
    }

    #[test]
    fn an_empty_request_has_no_filter() {
        let ask = ask(What::Save { name: "a".into() }, String::new(), &Options::new());
        assert_eq!((ask.filter, ask.folder, ask.accept), (None, None, None));
    }
}
