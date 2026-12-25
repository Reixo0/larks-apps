//! How the phone is held, from steinerd, LarksPhone's sensor service. The
//! screen stays upright, as a camera's does; what is on it turns instead.

use futures_lite::StreamExt;
use gpui::{AsyncApp, WeakEntity};
use zbus::proxy;

use crate::camera::Camera;

#[proxy(
    interface = "org.steinerd.Sensors1",
    default_service = "org.steinerd",
    default_path = "/org/steinerd"
)]
trait Sensors1 {
    fn claim(&self, sensor: &str) -> zbus::Result<()>;
    fn release(&self, sensor: &str) -> zbus::Result<()>;
    /// The edge that points up.
    #[zbus(property)]
    fn orientation(&self) -> zbus::Result<String>;
}

/// How many degrees clockwise from upright the phone is held with `edge` up;
/// none when that is not known, and it stays as it was.
pub fn turn(edge: &str) -> Option<u32> {
    match edge {
        "normal" => Some(0),
        "left-up" => Some(90),
        "bottom-up" => Some(180),
        "right-up" => Some(270),
        _ => None,
    }
}

/// Tells the camera how the phone is held, while `shown` last said the window
/// is seen: the sensor rests otherwise. Without the sensor everything stays
/// upright.
pub async fn follow(this: WeakEntity<Camera>, shown: async_channel::Receiver<bool>, cx: &mut AsyncApp) {
    let connected = async {
        let bus = zbus::Connection::system().await?;
        Sensors1Proxy::new(&bus).await
    };
    let sensors = match connected.await {
        Ok(sensors) => sensors,
        Err(error) => return eprintln!("camera: reaching steinerd: {error}"),
    };
    let mut changes = sensors.receive_orientation_changed().await;
    enum Next {
        Shown(bool),
        Edge(String),
    }
    loop {
        let seen = async { shown.recv().await.ok().map(Next::Shown) };
        let edge = async {
            loop {
                match changes.next().await {
                    Some(change) => {
                        if let Ok(edge) = change.get().await {
                            return Some(Next::Edge(edge));
                        }
                    }
                    // The bus is gone: only the window is left to follow.
                    None => std::future::pending::<()>().await,
                }
            }
        };
        let edge = match futures_lite::future::or(seen, edge).await {
            None => return,
            Some(Next::Shown(true)) => {
                if let Err(error) = sensors.claim("orientation").await {
                    eprintln!("camera: following the orientation: {error}");
                }
                sensors.orientation().await.unwrap_or_default()
            }
            Some(Next::Shown(false)) => {
                let _ = sensors.release("orientation").await;
                continue;
            }
            Some(Next::Edge(edge)) => edge,
        };
        let Some(turn) = turn(&edge) else { continue };
        if this.update(cx, |camera, cx| camera.held(turn, cx)).is_err() {
            return;
        }
    }
}
