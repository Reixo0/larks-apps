//! Short vibrations of the phone's motor, through hapticd.

use std::sync::OnceLock;

use zbus::blocking::Connection;

/// Steps of duration in ms and strength, 0 to 1; larksd's own for these.
pub type Steps = &'static [(u32, f64)];
pub const KEY: Steps = &[(20, 1.0)];
pub const SUCCESS: Steps = &[(20, 1.0), (114, 0.0), (20, 1.0)];
pub const FAILURE: Steps = &[(20, 1.0), (114, 0.0), (20, 1.0), (114, 0.0), (20, 1.0)];

/// Plays `steps`, if there is a motor. Blocks until hapticd took them.
pub fn play(steps: Steps) {
    static BUS: OnceLock<Option<Connection>> = OnceLock::new();
    if let Some(bus) = BUS.get_or_init(|| Connection::system().ok()) {
        let _ = bus.call_method(
            Some("org.hapticd"),
            "/org/hapticd/Haptics",
            Some("org.hapticd.Haptics1"),
            "PlayPattern",
            &("", steps),
        );
    }
}
