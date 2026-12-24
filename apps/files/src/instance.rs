//! Files' own name on the session bus, `org.larks.Files`. The running
//! Files owns it; a second `files` raises its window instead of opening
//! another.

use async_channel::Sender;
use zbus::proxy;

pub const NAME: &str = "org.larks.Files";
pub const PATH: &str = "/org/larks/Files";

/// What another start of Files hands over.
pub struct Opening {
    pub token: String,
    pub path: String,
    /// Shows the path in its folder rather than opening it.
    pub inside: bool,
}

static RAISER: std::sync::OnceLock<Sender<Opening>> = std::sync::OnceLock::new();

/// Takes what `raise` asks for.
pub fn raise_through(opener: Sender<Opening>) {
    let _ = RAISER.set(opener);
}

/// Brings Files to the front, in a new window if there is none.
pub fn raise() {
    if let Some(opener) = RAISER.get() {
        let _ = opener.try_send(Opening { token: String::new(), path: String::new(), inside: false });
    }
}

/// `org.larks.Files1` on Files' bus name; it passes on the
/// activation token to raise the window with.
pub struct Opener(pub Sender<Opening>);

#[zbus::interface(name = "org.larks.Files1")]
impl Opener {
    async fn open(&self, activation_token: String, path: String) {
        // Closed only once the app is quitting.
        let _ = self.0.send(Opening { token: activation_token, path, inside: false }).await;
    }

    async fn show_in_folder(&self, activation_token: String, path: String) {
        let _ = self.0.send(Opening { token: activation_token, path, inside: true }).await;
    }
}

#[proxy(
    interface = "org.larks.Files1",
    default_service = "org.larks.Files",
    default_path = "/org/larks/Files"
)]
pub trait Instance {
    /// Raises the window with `activation_token` (an xdg-activation token;
    /// empty when there is none), at `path` unless it is empty.
    fn open(&self, activation_token: &str, path: &str) -> zbus::Result<()>;

    /// The same, with `path` shown in its folder.
    fn show_in_folder(&self, activation_token: &str, path: &str) -> zbus::Result<()>;
}
