//! What the apps that show files share: Files and Gallery. The files
//! themselves, their thumbnails, what plays, and the viewer, which shows
//! photos, videos and songs over the whole window.

pub mod entries;
pub mod media;
pub mod moves;
mod mpris;
pub mod open;
pub mod ops;
pub mod pictures;
pub mod places;
pub mod player;
mod sound;
mod song;
mod strip;
mod taps;
pub mod thumbs;
#[doc(hidden)]
pub mod trial;
mod viewer;

use std::sync::OnceLock;
use std::time::Instant;

use gpui::{Div, Hsla, Stateful, div, prelude::*};
use larks_look::{Appearance, Look, Tween, mobile};
use larks_look_gpui::{Icon, dp, icon, solid};

use crate::entries::Kind;
pub use crate::song::cover;
pub use crate::viewer::{Event, Faces, Tools, Viewer};

/// The app this runs in, as others are told of it.
pub struct Owner {
    /// Its desktop entry, without the ending.
    pub id: &'static str,
    pub name: &'static str,
    /// Brings its window to the front.
    pub raise: fn(),
}

static OWNER: OnceLock<Owner> = OnceLock::new();

/// Says which app this is; to be called first of all.
pub fn own(owner: Owner) {
    let _ = OWNER.set(owner);
}

fn owner() -> &'static Owner {
    OWNER.get_or_init(|| Owner { id: "org.larks.Files", name: "Files", raise: || {} })
}

/// `one` for a single item, else `many` with the count in it.
pub fn count(number: usize, one: &'static str, many: &'static str) -> String {
    if number == 1 {
        larks_look::words::tr(one).to_owned()
    } else {
        larks_look::words::fill(many, &[("count", &number.to_string())])
    }
}

/// How round what stands for a file is, of its size.
pub const ROUND: f32 = 0.22;

/// The icon of a kind of file, and its colours: the tile's when dark and when
/// light, and the icon's.
pub fn looks(kind: Kind) -> (Icon, u32, u32, u32) {
    match kind {
        Kind::Folder => (Icon::Folder, 0xA1C9FF, 0xD0E4FF, 0x04409F),
        Kind::Image => (Icon::Photos, 0x60D5F3, 0xACEDFF, 0x004E5D),
        Kind::Video => (Icon::Play, 0xFFB3AE, 0xFFDADC, 0x8A1A16),
        Kind::Audio => (Icon::Music, 0xFFB683, 0xFFDCC3, 0x753403),
        Kind::Document => (Icon::FileText, 0xFCBD00, 0xFFE07C, 0x6D3A01),
        Kind::Text => (Icon::FileText, 0xC7C7C7, 0xE3E3E3, 0x474747),
        Kind::Archive => (Icon::Zip, 0xD9BAFD, 0xEEDCFE, 0x5629A4),
        Kind::App => (Icon::Android, 0x80DA88, 0xBEEFBB, 0x00522C),
        Kind::Other => (Icon::FileText, 0xC7C7C7, 0xE3E3E3, 0x474747),
    }
}

/// An icon on a round-cornered tile of its colour, `size` dp wide.
pub fn tile(look: &Look, (glyph, dark, light, ink): (Icon, u32, u32, u32), size: f32) -> Div {
    let fill = if look.appearance == Appearance::Dark { dark } else { light };
    div()
        .flex_none()
        .size(dp(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(dp(size * ROUND))
        .bg(solid(fill))
        .child(icon(glyph, dp(size * 0.58), solid(ink)))
}

/// The circle that goes out from the button that was pressed last.
#[derive(Default)]
pub struct Pulse(Option<(&'static str, Tween)>);

impl Pulse {
    pub fn go(&mut self, id: &'static str, look: &Look) {
        self.0 = Some((id, look.tween(moves::PULSE)));
    }

    pub fn running(&self, now: Instant) -> bool {
        self.0.as_ref().is_some_and(|(_, tween)| tween.running(now))
    }

    /// The one of the button `id`, `size` dp wide.
    pub fn ring(&self, id: &'static str, size: f32, ink: Hsla) -> Option<Div> {
        let now = Instant::now();
        let (_, tween) = self.0.as_ref().filter(|(pressed, tween)| *pressed == id && tween.running(now))?;
        let gone = larks_look::decelerate(tween.progress(now));
        let wide = size * (0.6 + 0.9 * gone);
        Some(
            div()
                .absolute()
                .left(dp((size - wide) / 2.))
                .top(dp((size - wide) / 2.))
                .size(dp(wide))
                .rounded_full()
                .bg(ink.opacity(0.32 * (1. - gone))),
        )
    }
}

/// A round button with nothing under its icon; what a click does is up to
/// whoever has it, `Pulse::go` first.
pub fn button(id: &'static str, glyph: Icon, ink: Hsla, pulse: &Pulse) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(dp(mobile::TOUCH))
        .flex()
        .items_center()
        .justify_center()
        .relative()
        .rounded_full()
        .cursor_pointer()
        .active(move |style| style.bg(ink.opacity(0.14)))
        .children(pulse.ring(id, mobile::TOUCH, ink))
        .child(icon(glyph, dp(24.), ink))
}
