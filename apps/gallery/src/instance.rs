//! Gallery's own name on the session bus, `org.larks.Gallery`. The running
//! Gallery owns it; a second one has it show the picture instead.

use std::path::PathBuf;

use async_channel::Sender;
use futures_lite::future;
use zbus::fdo::RequestNameFlags;
use zbus::proxy;

pub const NAME: &str = "org.larks.Gallery";
const PATH: &str = "/org/larks/Gallery";

/// What another start of Gallery hands over.
pub struct Opening {
    pub token: String,
    pub path: String,
}

/// `org.larks.Gallery1` on Gallery's bus name; it passes on the activation
/// token to raise the window with.
struct Opener(Sender<Opening>);

#[zbus::interface(name = "org.larks.Gallery1")]
impl Opener {
    async fn open(&self, activation_token: String, path: String) {
        // Closed only once the app is quitting.
        let _ = self.0.send(Opening { token: activation_token, path }).await;
    }
}

#[proxy(
    interface = "org.larks.Gallery1",
    default_service = "org.larks.Gallery",
    default_path = "/org/larks/Gallery"
)]
trait Instance {
    /// Raises the window with `activation_token` (an xdg-activation token;
    /// empty when there is none), with the picture at `path` unless it is
    /// empty.
    fn open(&self, activation_token: &str, path: &str) -> zbus::Result<()>;
}

/// Serves `Opener` and takes the name, or fails with NameTaken while another
/// Gallery runs.
pub async fn claim(opener: Sender<Opening>) -> zbus::Result<zbus::Connection> {
    let bus = zbus::connection::Builder::session()?.serve_at(PATH, Opener(opener))?.build().await?;
    // Not queued behind the running one: refused at once.
    bus.request_name_with_flags(NAME, RequestNameFlags::DoNotQueue.into()).await?;
    Ok(bus)
}

/// Hands this start's activation token and path to the running Gallery.
pub fn forward(path: Option<PathBuf>) {
    let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
    let path = path.map_or(String::new(), |path| path.to_string_lossy().into_owned());
    let opened = future::block_on(async {
        let bus = zbus::Connection::session().await?;
        InstanceProxy::new(&bus).await?.open(&token, &path).await
    });
    if let Err(error) = opened {
        eprintln!("gallery: opening in the running Gallery: {error}");
    }
}
