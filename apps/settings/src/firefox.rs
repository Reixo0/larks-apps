//! Firefox's look: made for a phone, or Firefox's own. The phone's Firefox
//! configuration (mobile-config-firefox, with fedora/mobile-config-firefox's
//! patch) looks for this file as Firefox starts.

use std::io;
use std::path::PathBuf;

/// There when Firefox keeps its own look.
fn mark() -> PathBuf {
    let home = std::env::var_os("HOME").map_or_else(|| "/".into(), PathBuf::from);
    home.join(".config/larks/firefox-own-look")
}

pub fn plain() -> bool {
    mark().exists()
}

pub fn set_plain(plain: bool) -> io::Result<()> {
    let mark = mark();
    if !plain {
        return std::fs::remove_file(mark);
    }
    if let Some(folder) = mark.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(mark, "")
}
