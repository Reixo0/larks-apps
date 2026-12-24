//! Gallery: the phone's photos and videos by the day they were taken, and
//! by album. `larks_viewer` shows them one by one.

mod dates;
mod gallery;
mod instance;
mod library;

use std::path::PathBuf;

use async_channel::Sender;
use futures_lite::future;
use gpui::{
    App, AsyncApp, Bounds, Focusable, KeyBinding, QuitMode, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowOptions, prelude::*, px, size,
};
use gpui_platform::application;
use larks_viewer::ops;

use crate::gallery::{Back, Gallery};
use crate::instance::Opening;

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
    larks_viewer::own(larks_viewer::Owner { id: instance::NAME, name: "Gallery", raise: || {} });
    let path = asked();
    let (opener, opens): (Sender<Opening>, _) = async_channel::unbounded();
    // The bus name is held for as long as this connection lives.
    let bus = match future::block_on(instance::claim(opener)) {
        Ok(bus) => Some(bus),
        Err(zbus::Error::NameTaken) => return instance::forward(path),
        Err(error) => {
            eprintln!("gallery: session bus: {error}");
            None
        }
    };
    let app = application().with_quit_mode(QuitMode::LastWindowClosed);
    app.with_assets(larks_look_gpui::Assets).run(move |cx: &mut App| {
        // Larks's Back gesture arrives as KEY_BACK, which GPUI names `back`.
        cx.bind_keys([KeyBinding::new("back", Back, None), KeyBinding::new("escape", Back, None)]);
        cx.spawn(async move |cx| {
            let _bus = bus;
            let mut window = show(path, cx).await;
            while let Ok(Opening { token, path }) = opens.recv().await {
                let path = (!path.is_empty()).then(|| PathBuf::from(path));
                let shown = window.is_some_and(|window| {
                    window
                        .update(cx, |gallery, window, cx| {
                            if token.is_empty() {
                                window.activate_window();
                            } else {
                                window.activate_window_with_token(token);
                            }
                            if let Some(path) = path.clone() {
                                gallery.show(path, false, cx);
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

/// Opens the window, with the picture at `path` if one is given.
async fn show(path: Option<PathBuf>, cx: &mut AsyncApp) -> Option<WindowHandle<Gallery>> {
    let opening = cx.update(|cx| {
        let bounds = Bounds::centered(None, size(px(540.), px(1100.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_background: WindowBackgroundAppearance::Transparent,
                titlebar: Some(TitlebarOptions { title: Some("Gallery".into()), ..Default::default() }),
                app_id: Some(instance::NAME.into()),
                ..Default::default()
            },
            |window, cx| {
                window.draw_behind_navigation_bar();
                cx.new(|cx| Gallery::new(window, cx))
            },
        )
    });
    let window = match opening.await {
        Ok(window) => window,
        Err(error) => {
            eprintln!("gallery: opening the window failed: {error}");
            cx.update(|cx| cx.quit());
            return None;
        }
    };
    let _ = window.update(cx, |gallery, window, cx| {
        // Default text and rem spacing follow the dp layout too.
        window.set_rem_size(larks_look_gpui::dp(16.));
        window.focus(&gallery.focus_handle(cx), cx);
        if let Some(path) = path {
            gallery.show(path, true, cx);
        }
        cx.activate(true);
    });
    Some(window)
}
