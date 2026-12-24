//! Files: the phone's files, as a phone shows them.

mod archive;
mod files;
mod instance;
mod jobs;
mod pdf;
mod picker;
mod portal;
mod prefs;

use std::path::PathBuf;
use std::time::Duration;

use futures_lite::future;
use gpui::{
    App, AsyncApp, Bounds, Focusable, KeyBinding, QuitMode, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowOptions, prelude::*, px, size,
};
use gpui_platform::application;
use larks_look_gpui::input;
use larks_viewer::{entries, media, moves, open, ops, pictures, places};
use zbus::fdo::RequestNameFlags;

use crate::files::{Back, Files};
use crate::instance::{InstanceProxy, Opener, Opening};
use crate::portal::Pending;

/// The window an app chooses files in: not Files' own, which Larks brings
/// to the front by its name.
const PICKER: &str = "org.larks.FilePicker";

/// A path given on the command line, or a file URI, and whether to show it
/// in its folder.
fn asked() -> (Option<PathBuf>, bool) {
    let mut given = std::env::args_os().skip(1).peekable();
    let inside = given.next_if(|first| first == "--show").is_some();
    (given.next().and_then(path_of), inside)
}

fn path_of(given: std::ffi::OsString) -> Option<PathBuf> {
    let path = match given.to_str().and_then(|text| text.strip_prefix("file://")) {
        Some(uri) => ops::decode(uri),
        None => PathBuf::from(given),
    };
    std::path::absolute(path).ok()
}

fn main() {
    if std::env::args_os().nth(1).is_some_and(|first| first == "--portal") {
        return portal::main();
    }
    larks_viewer::own(larks_viewer::Owner { id: instance::NAME, name: "Files", raise: instance::raise });
    let (path, inside) = asked();
    let (opener, opens) = async_channel::unbounded();
    instance::raise_through(opener.clone());
    // The bus name is held for as long as this connection lives.
    let bus = match future::block_on(claim(opener)) {
        Ok(bus) => Some(bus),
        Err(zbus::Error::NameTaken) => return forward(path, inside),
        Err(error) => {
            eprintln!("files: session bus: {error}");
            None
        }
    };
    run(move |cx: &mut App| {
        // Work on files goes on without a window.
        cx.on_window_closed(|cx, _| {
            if !cx.windows().is_empty() {
                return;
            }
            cx.spawn(async move |cx| {
                while jobs::running() || cx.update(media::goes_on) {
                    cx.background_executor().timer(Duration::from_millis(300)).await;
                }
                cx.update(|cx| {
                    if cx.windows().is_empty() {
                        cx.quit();
                    }
                });
            })
            .detach();
        })
        .detach();
        cx.spawn(async move |cx| {
            let _bus = bus;
            let mut window = show(path, inside, cx).await;
            while let Ok(Opening { token, path, inside }) = opens.recv().await {
                let path = (!path.is_empty()).then(|| PathBuf::from(path));
                let shown = window.is_some_and(|window| {
                    window
                        .update(cx, |files, window, cx| {
                            if token.is_empty() {
                                window.activate_window();
                            } else {
                                window.activate_window_with_token(token);
                            }
                            match path.clone() {
                                Some(path) if inside => files.show_in_folder(path, window, cx),
                                Some(path) => files.show(path, window, cx),
                                None => {}
                            }
                        })
                        .is_ok()
                });
                if !shown {
                    window = show(path, inside, cx).await;
                }
            }
        })
        .detach();
    });
}

/// Runs `start` in the app's surroundings.
fn run(start: impl FnOnce(&mut App) + 'static) {
    // Not with the last window: a copy, or the answer to an app, may not be
    // through yet. What is started here says when it is.
    let app = application().with_quit_mode(QuitMode::Explicit);
    app.with_assets(larks_look_gpui::Assets).run(move |cx: &mut App| {
        input::bind_keys(cx);
        // Larks's Back gesture arrives as KEY_BACK, which GPUI names `back`.
        cx.bind_keys([KeyBinding::new("back", Back, None), KeyBinding::new("escape", Back, None)]);
        start(cx);
    });
}

/// Opens a window for an app to choose files in, over the app's own.
async fn show_picker(pending: Pending, cx: &mut AsyncApp) {
    let Pending { ask, parent, answer, closed } = pending;
    let title = ask.title.clone();
    let opening = cx.update(|cx| {
        let bounds = Bounds::centered(None, size(px(540.), px(1100.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_background: WindowBackgroundAppearance::Transparent,
                titlebar: Some(TitlebarOptions { title: Some(title.into()), ..Default::default() }),
                app_id: Some(PICKER.into()),
                ..Default::default()
            },
            move |window, cx| {
                window.draw_behind_navigation_bar();
                if let Some(handle) = parent.strip_prefix("wayland:").filter(|handle| !handle.is_empty()) {
                    window.show_over_foreign(handle);
                }
                cx.new(|cx| {
                    let mut files = Files::new(window, cx);
                    files.pick(ask, answer, window, cx);
                    files
                })
            },
        )
    });
    let window = match opening.await {
        Ok(window) => window,
        // The answer is dropped with it, which the app gets as a no.
        Err(error) => return eprintln!("files: opening the file window failed: {error}"),
    };
    let _ = window.update(cx, |files, window, cx| {
        window.set_rem_size(larks_look_gpui::dp(16.));
        window.focus(&files.focus_handle(cx), cx);
        cx.activate(true);
    });
    cx.spawn(async move |cx| {
        if closed.recv().await.is_ok() {
            let _ = window.update(cx, |files, window, cx| files.leave(window, cx));
        }
    })
    .detach();
}

/// Opens the window, at `path` if one is given.
async fn show(path: Option<PathBuf>, inside: bool, cx: &mut AsyncApp) -> Option<WindowHandle<Files>> {
    let opening = cx.update(|cx| {
        let bounds = Bounds::centered(None, size(px(540.), px(1100.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_background: WindowBackgroundAppearance::Transparent,
                titlebar: Some(TitlebarOptions {
                    title: Some("Files".into()),
                    ..Default::default()
                }),
                app_id: Some(instance::NAME.into()),
                ..Default::default()
            },
            |window, cx| {
                window.draw_behind_navigation_bar();
                cx.new(|cx| Files::new(window, cx))
            },
        )
    });
    let window = match opening.await {
        Ok(window) => window,
        Err(error) => {
            eprintln!("files: opening the window failed: {error}");
            cx.update(|cx| cx.quit());
            return None;
        }
    };
    let _ = window.update(cx, |files, window, cx| {
        // Default text and rem spacing follow the dp layout too.
        window.set_rem_size(larks_look_gpui::dp(16.));
        window.focus(&files.focus_handle(cx), cx);
        match path {
            Some(path) if inside => files.show_in_folder(path, window, cx),
            Some(path) => files.show(path, window, cx),
            None => {}
        }
        cx.activate(true);
    });
    Some(window)
}

/// Serves `Opener` and takes Files' bus name, or fails with NameTaken while
/// another Files runs.
async fn claim(opener: async_channel::Sender<Opening>) -> zbus::Result<zbus::Connection> {
    let bus = zbus::connection::Builder::session()?
        .serve_at(instance::PATH, Opener(opener))?
        .build()
        .await?;
    // Not queued behind the running Files: refused at once.
    bus.request_name_with_flags(instance::NAME, RequestNameFlags::DoNotQueue.into())
        .await?;
    Ok(bus)
}

/// Hands this start's activation token and path to the running Files.
fn forward(path: Option<PathBuf>, inside: bool) {
    let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
    let path = path.map_or(String::new(), |path| path.to_string_lossy().into_owned());
    let opened = future::block_on(async {
        let bus = zbus::Connection::session().await?;
        let running = InstanceProxy::new(&bus).await?;
        if inside {
            running.show_in_folder(&token, &path).await
        } else {
            running.open(&token, &path).await
        }
    });
    if let Err(error) = opened {
        eprintln!("files: opening in the running Files: {error}");
    }
}
