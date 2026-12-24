//! Files: the phone's files, as a phone shows them.

mod archive;
mod entries;
mod files;
mod instance;
mod jobs;
mod moves;
mod open;
mod ops;
mod pictures;
mod places;
mod prefs;

use std::path::PathBuf;
use std::time::Duration;

use futures_lite::future;
use gpui::{
    App, AsyncApp, Bounds, Focusable, KeyBinding, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowOptions, prelude::*, px, size,
};
use gpui_platform::application;
use larks_look_gpui::input;
use zbus::fdo::RequestNameFlags;

use crate::files::{Back, Files};
use crate::instance::{InstanceProxy, Opener};

/// A path given on the command line, or a file URI.
fn asked() -> Option<PathBuf> {
    let given = std::env::args_os().nth(1)?;
    let path = match given.to_str().and_then(|text| text.strip_prefix("file://")) {
        Some(uri) => ops::decode(uri),
        None => PathBuf::from(given),
    };
    std::path::absolute(path).ok()
}

fn main() {
    let path = asked();
    let (opener, opens) = async_channel::unbounded();
    // The bus name is held for as long as this connection lives.
    let bus = match future::block_on(claim(opener)) {
        Ok(bus) => Some(bus),
        Err(zbus::Error::NameTaken) => return forward(path),
        Err(error) => {
            eprintln!("files: session bus: {error}");
            None
        }
    };
    application()
        .with_assets(larks_look_gpui::Assets)
        .run(move |cx: &mut App| {
            input::bind_keys(cx);
            // Larks's Back gesture arrives as KEY_BACK, which GPUI names `back`.
            cx.bind_keys([
                KeyBinding::new("back", Back, None),
                KeyBinding::new("escape", Back, None),
            ]);
            // Work on files goes on without a window.
            cx.on_window_closed(|cx, _| {
                if !cx.windows().is_empty() {
                    return;
                }
                cx.spawn(async move |cx| {
                    while jobs::running() {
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
                let mut window = show(path, cx).await;
                while let Ok((token, path)) = opens.recv().await {
                    let path = (!path.is_empty()).then(|| PathBuf::from(path));
                    let shown = window.is_some_and(|window| {
                        window
                            .update(cx, |files, window, cx| {
                                if token.is_empty() {
                                    window.activate_window();
                                } else {
                                    window.activate_window_with_token(token);
                                }
                                if let Some(path) = path.clone() {
                                    files.show(path, window, cx);
                                }
                            })
                            .is_ok()
                    });
                    if !shown {
                        window = show(path, cx).await;
                    }
                }
            })
            .detach();
        });
}

/// Opens the window, at `path` if one is given.
async fn show(path: Option<PathBuf>, cx: &mut AsyncApp) -> Option<WindowHandle<Files>> {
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
        if let Some(path) = path {
            files.show(path, window, cx);
        }
        cx.activate(true);
    });
    Some(window)
}

/// Serves `Opener` and takes Files' bus name, or fails with NameTaken while
/// another Files runs.
async fn claim(opener: async_channel::Sender<(String, String)>) -> zbus::Result<zbus::Connection> {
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
fn forward(path: Option<PathBuf>) {
    let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
    let path = path.map_or(String::new(), |path| path.to_string_lossy().into_owned());
    let opened = future::block_on(async {
        let bus = zbus::Connection::session().await?;
        InstanceProxy::new(&bus).await?.open(&token, &path).await
    });
    if let Err(error) = opened {
        eprintln!("files: opening in the running Files: {error}");
    }
}
