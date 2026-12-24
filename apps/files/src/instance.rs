//! Files' own name on the session bus, `org.larks.Files`. The running
//! Files owns it; a second `files` raises its window instead of opening
//! another.

use async_channel::Sender;
use zbus::proxy;

pub const NAME: &str = "org.larks.Files";
pub const PATH: &str = "/org/larks/Files";

/// `org.larks.Files1` on Files' bus name; it passes on the
/// activation token to raise the window with.
pub struct Opener(pub Sender<(String, String)>);

#[zbus::interface(name = "org.larks.Files1")]
impl Opener {
    async fn open(&self, activation_token: String, path: String) {
        // Closed only once the app is quitting.
        let _ = self.0.send((activation_token, path)).await;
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
}
