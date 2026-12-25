//! The Settings window: its state, what each action does, and how its
//! screens are stacked and animated. The screens are drawn in the modules
//! below, all to Larks's mobile materials (Islands,
//! larks/docs/MOBILE_APP_MATERIALS.md): the home screen lists the pages in
//! group islands; a page holds its settings in section islands; Wi-Fi has
//! its own screens, in `networks`.

mod android;
mod bound;
mod cellular;
mod chips;
mod colors;
mod devices;
mod dialogs;
mod dns;
mod dragging;
mod fingers;
mod forms;
mod gaming;
mod highlight;
mod app_notifications;
mod history;
mod home;
mod hotspot;
mod languages;
mod launcher;
mod lights;
mod flash;
mod live_display;
mod monitor;
mod network;
mod networks;
mod page;
mod panel;
mod parts;
mod phone;
mod power;
mod privacy;
mod screen_saver;
mod scrollbar;
mod slider;
mod sounds;
mod style;
mod switch;
mod system;
mod text_size;
mod texts;
mod theme_colors;
pub use theme_colors::{STYLE_NAMES, STYLES};
mod digits;
mod pin_page;
mod verify;
mod verify_mark;
mod vpn;
mod wallpapers;

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use futures_lite::FutureExt;

use gpui::{
    AnyElement, App, AsyncApp, Context, Div, Entity, FocusHandle, Focusable, Font, KeyboardInset,
    ScrollHandle, SharedString, Subscription, Task, WeakEntity, Window, actions, div, prelude::*,
    px,
};
use larks_look::mobile::{ScrollAway, bottom_inset, content_bottom};
use larks_look::{INSET, Look, SettingsWatch, Tween, decelerate, ease_out_cubic, motion, stagger};
use larks_look_gpui::input::{Submitted, TextInput};
use larks_look_gpui::{Toast, backing, dp, solid, sp, weight};

use crate::posts;
use crate::about;
use crate::apps;
use crate::battery;
use crate::bluetooth;
use crate::catalog::{self, Content, Item, Page};
use crate::clock;
use crate::fingerprint;
use crate::games::Games;
use crate::larks;
use crate::mobile;
use crate::recents;
use crate::sizes;
use crate::values::Values;
use crate::wallpaper;
use crate::wifi;

actions!(settings, [Back]);

/// What Android says over Hotspot and tethering.
const TETHERING: &str = "Use hotspot and tethering to provide internet to other devices through your \
    Wi-Fi or mobile data connection. Apps can also create a hotspot to share content with nearby devices.";

/// Items past this many arrive together: further ones are off screen.
const STAGGERED: usize = 12;

#[derive(Clone)]
enum Screen {
    /// The pages, in their groups; with text in the search field, what it
    /// finds.
    Home,
    Page(&'static Page),
    /// The Wi-Fi networks the phone remembers.
    SavedNetworks,
    /// One saved network, by `wifi::Saved::id`, opened from the saved
    /// networks or from the Wi-Fi page.
    Network {
        id: SharedString,
        from_saved: bool,
    },
    /// A saved network's Privacy page, by its `Saved::id`.
    NetworkPrivacy {
        id: SharedString,
    },
    /// The code that shares a saved network, by its `Saved::id`.
    ShareNetwork {
        id: SharedString,
    },
    /// One paired Bluetooth device, by its BlueZ object.
    Device {
        path: SharedString,
    },
    /// The wallpapers to pick from.
    Wallpapers,
    /// Android 17 "Colors" picker + Evolver Monet customization.
    Colors,
    /// A wallpaper under the lock and home screens, before it is set.
    WallpaperPreview,
    /// The wallpapers to pick from for the monitor beside the phone.
    MonitorWallpapers,
    /// The files to pick a wallpaper from, for the phone or the monitor.
    WallpaperFiles {
        monitor: bool,
    },
    /// The pictures to pick the status bar logo from.
    LogoFiles,
    QsHeaderFiles,
    /// The ringtones or notification sounds to pick from.
    Sounds(larks_look::sounds::Kind),
    /// Live camera QR code scanner for importing a WireGuard VPN profile.
    VpnQr,
    /// The fingers that unlock the phone.
    Fingers,
    /// The time zones to pick from, with a search field.
    Zones,
    /// One Android app, by its package.
    AndroidApp {
        package: SharedString,
    },
    /// What one Linux app takes on the storage, by its desktop entry.
    AppStorage {
        id: SharedString,
    },
    /// One app's notifications, by what it is blocked as.
    AppNotifications {
        key: SharedString,
    },
    /// The lights' effects for events, from the Lights page.
    LightEffects,
    /// Virtual DualSense controller emulator settings, from Game Mode.
    VirtualDualSense,
    /// Button remapper, from Game Mode.
    ButtonRemapper,
    /// Which apps are games.
    Games,
    /// One keyboard language that is added, from the Languages page.
    KeyboardLanguage {
        id: SharedString,
    },
    /// The keyboard languages to add, from the Languages page.
    AddKeyboard,
    /// One keyboard language before it is added, from Add keyboard.
    AddLanguage {
        id: SharedString,
    },
}

impl PartialEq for Screen {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Screen::Home, Screen::Home)
            | (Screen::SavedNetworks, Screen::SavedNetworks)
            | (Screen::Wallpapers, Screen::Wallpapers)
            | (Screen::Colors, Screen::Colors)
            | (Screen::WallpaperPreview, Screen::WallpaperPreview)
            | (Screen::MonitorWallpapers, Screen::MonitorWallpapers)
            | (Screen::Fingers, Screen::Fingers)
            | (Screen::LogoFiles, Screen::LogoFiles)
            | (Screen::QsHeaderFiles, Screen::QsHeaderFiles)
            | (Screen::VpnQr, Screen::VpnQr)
            | (Screen::Zones, Screen::Zones)
            | (Screen::LightEffects, Screen::LightEffects)
            | (Screen::VirtualDualSense, Screen::VirtualDualSense)
            | (Screen::ButtonRemapper, Screen::ButtonRemapper)
            | (Screen::Games, Screen::Games)
            | (Screen::AddKeyboard, Screen::AddKeyboard) => true,
            (Screen::AppStorage { id: a }, Screen::AppStorage { id: b })
            | (Screen::AppNotifications { key: a }, Screen::AppNotifications { key: b })
            | (Screen::KeyboardLanguage { id: a }, Screen::KeyboardLanguage { id: b })
            | (Screen::AddLanguage { id: a }, Screen::AddLanguage { id: b }) => a == b,
            (Screen::WallpaperFiles { monitor: a }, Screen::WallpaperFiles { monitor: b }) => {
                a == b
            }
            (Screen::Sounds(a), Screen::Sounds(b)) => a == b,
            (Screen::Page(a), Screen::Page(b)) => std::ptr::eq(*a, *b),
            (Screen::Network { id: a, .. }, Screen::Network { id: b, .. })
            | (Screen::NetworkPrivacy { id: a }, Screen::NetworkPrivacy { id: b })
            | (Screen::ShareNetwork { id: a }, Screen::ShareNetwork { id: b }) => a == b,
            (Screen::Device { path: a }, Screen::Device { path: b }) => a == b,
            (Screen::AndroidApp { package: a }, Screen::AndroidApp { package: b }) => a == b,
            _ => false,
        }
    }
}

impl Screen {
    /// The name its scroll position is kept under.
    fn key(&self) -> &'static str {
        match self {
            Screen::Home => "home",
            Screen::Page(page) => page.id,
            Screen::SavedNetworks => "saved-networks",
            Screen::Network { .. } => "network",
            Screen::NetworkPrivacy { .. } => "network-privacy",
            Screen::ShareNetwork { .. } => "share-network",
            Screen::Device { .. } => "device",
            Screen::Wallpapers => "wallpapers",
            Screen::Colors => "colors",
            Screen::WallpaperPreview => "wallpaper-preview",
            Screen::MonitorWallpapers => "monitor-wallpapers",
            Screen::WallpaperFiles { .. } => "wallpaper-files",
            Screen::LogoFiles => "logo-files",
            Screen::QsHeaderFiles => "qs-header-files",
            Screen::Sounds(_) => "sounds",
            Screen::VpnQr => "vpn-qr",
            Screen::Fingers => "fingers",
            Screen::Zones => "zones",
            Screen::AndroidApp { .. } => "android-app",
            Screen::AppStorage { .. } => "app-storage",
            Screen::AppNotifications { .. } => "app-notifications",
            Screen::LightEffects => "light-effects",
            Screen::VirtualDualSense => "virtual-dualsense",
            Screen::ButtonRemapper => "button-remapper",
            Screen::Games => "games",
            Screen::KeyboardLanguage { .. } => "keyboard-language",
            Screen::AddKeyboard => "add-keyboard",
            Screen::AddLanguage { .. } => "add-language",
        }
    }

    /// Whether this is the page with id `id`.
    fn is_page(&self, id: &str) -> bool {
        matches!(self, Screen::Page(page) if page.id == id)
    }

    /// Wi-Fi shows networks in range here, so it keeps looking for them.
    fn scans(&self) -> bool {
        matches!(self, Screen::Page(page) if matches!(page.content, Content::Wifi))
            || matches!(self, Screen::SavedNetworks | Screen::Network { .. })
    }

    /// The Display page shows the panel's brightness and refresh rate, and
    /// the rate has a page of its own.
    fn shows_panel(&self) -> bool {
        matches!(self, Screen::Page(page)
            if matches!(page.content, Content::Display(_)) || ["display.rate", "display.size"].contains(&page.id))
    }

    fn shows_mobile(&self) -> bool {
        matches!(self, Screen::Page(page) if matches!(page.content, Content::Mobile))
    }

    /// Bluetooth shows devices nearby here, so it keeps looking for them.
    fn looks(&self) -> bool {
        matches!(self, Screen::Page(page) if matches!(page.content, Content::Bluetooth))
            || matches!(self, Screen::Device { .. })
    }
}

/// Which of the screens drawn at once: the one shown, or the one leaving
/// during a switch, which takes no input.
#[derive(Clone, Copy, PartialEq)]
enum Layer {
    Shown,
    Leaving,
}

impl Layer {
    fn live(self) -> bool {
        self == Layer::Shown
    }
}

/// Where an island is drawn while its screen comes or goes: faded and moved
/// down by `offset` lp.
#[derive(Clone, Copy)]
struct Motion {
    opacity: f32,
    offset: f32,
}

/// From the window's edge to the cards, in dp.
const GUTTER: f32 = 16.0;

/// Where the bar over a screen has things, as Android's Settings: the home
/// screen's search bar is as tall as a card, a page's title less.
struct Bar {
    /// From the window's top edge to what the bar holds, lp.
    top: f32,
    /// Height of that, in dp.
    holds: f32,
    /// Height of the bar, lp: the content scrolls under it.
    height: f32,
    /// From the window's top edge to where the content starts, lp.
    content: f32,
}

fn bar(screen: &Screen) -> Bar {
    match screen {
        Screen::Home => Bar {
            top: 12.5,
            holds: 72.0,
            height: 126.0,
            content: 138.5,
        },
        _ => Bar {
            top: INSET,
            holds: 46.4,
            height: 82.5,
            content: 106.5,
        },
    }
}

/// How far the screen pushed aside moves left, in screen widths, as the
/// new one slides over it.
const PARALLAX: f32 = 0.3;

/// How the shown screen came in: at launch, its islands rising one after
/// another; opened from another screen, sliding in from the right over it
/// as it moves left and fades; or back from one, which slides away to the
/// right.
struct Arrival {
    clock: Tween,
    launch: bool,
    back: bool,
    leaving: Option<Screen>,
}

impl Arrival {
    /// Island `index`, counted from the top: only launch moves islands one
    /// by one; a push moves the whole screen.
    fn item(&self, index: usize, now: Instant) -> Motion {
        if !self.launch {
            return Motion {
                opacity: 1.0,
                offset: 0.0,
            };
        }
        let delay = stagger(
            motion::LAUNCH_DELAY,
            motion::LAUNCH_STEP,
            index.min(STAGGERED),
        );
        let t = ease_out_cubic(self.clock.segment(delay, motion::LAUNCH).progress(now));
        Motion {
            opacity: t,
            offset: f32::from(dp(motion::LAUNCH_RISE)) * (1.0 - t),
        }
    }

    /// The contents of the top group, which fade in at launch.
    fn group(&self, now: Instant) -> f32 {
        if self.launch {
            self.clock.segment(0, motion::GROUP_FADE).progress(now)
        } else {
            1.0
        }
    }

    /// How far the push has come, 0 to 1, while the leaving screen shows.
    fn gone(&self, now: Instant) -> Option<f32> {
        let push = self.clock.segment(0, motion::SLIDE);
        (self.leaving.is_some() && push.running(now)).then(|| decelerate(push.progress(now)))
    }

    /// Where a screen, and its top group's contents, are during a push:
    /// moved right by so many widths, and faded.
    fn shift(&self, layer: Layer, now: Instant) -> (f32, f32) {
        let Some(push) = self.gone(now) else {
            return (0.0, 1.0);
        };
        match (layer, self.back) {
            (Layer::Shown, false) => (1.0 - push, 1.0),
            (Layer::Leaving, false) => (-PARALLAX * push, 1.0 - push),
            (Layer::Shown, true) => (-PARALLAX * (1.0 - push), push),
            (Layer::Leaving, true) => (push, 1.0),
        }
    }

    fn running(&self, now: Instant) -> bool {
        let end = if self.launch {
            stagger(motion::LAUNCH_DELAY, motion::LAUNCH_STEP, STAGGERED) + motion::LAUNCH
        } else {
            motion::SLIDE
        };
        self.clock.segment(end, 0).running(now)
    }
}

/// How much of the window the on-screen keyboard covers, in lp, as the shell
/// moves it from `from` to `to` over `motion`.
struct Keyboard {
    from: f32,
    to: f32,
    motion: Tween,
}

impl Keyboard {
    /// The height now, decelerating like the shell's keyboard.
    fn height(&self, now: Instant) -> f32 {
        larks_look::lerp(
            self.from,
            self.to,
            ease_out_cubic(self.motion.progress(now)),
        )
    }
}

/// What runs when one of a dialog's options is picked.
type OnPick = Rc<dyn Fn(&mut Settings, usize, &mut Window, &mut Context<Settings>)>;
/// What runs when an option of a many-pick dialog is ticked or unticked:
/// with every option's mark after the change.
type OnPickMany = Rc<dyn Fn(&mut Settings, &[bool], &mut Context<Settings>)>;
/// What runs when a dialog is confirmed.
type OnConfirm = Rc<dyn Fn(&mut Settings, &mut Window, &mut Context<Settings>)>;

/// A dialog on the gesture zone, over the dimmed screen.
#[derive(Clone)]
enum Dialog {
    /// One of a few options, the picked one marked.
    Pick {
        title: SharedString,
        options: Vec<SharedString>,
        picked: usize,
        pick: OnPick,
    },
    /// LiveDisplay's calibration: what it was, and what it is now.
    Calibrate {
        old: live_display::Calibration,
        now: live_display::Calibration,
    },
    /// The screen flash's colour: its place in Android's.
    Flash { picked: usize },
    /// The panel's shorter side in dp, typed as Android's DensityPreference
    /// takes it.
    Width,
    /// The panel's brightness, over the top of the page as Android has it.
    Brightness,
    /// EvolutionX's clock background chips, each shown with the time on
    /// it; the picked one outlined.
    Chips {
        title: SharedString,
        picked: usize,
        pick: OnPick,
        /// The status bar logos instead, each shown at 24 dp.
        logos: bool,
    },
    /// Options to tick any of: it stays open, each tick counting at once.
    /// At least one stays ticked.
    PickMany {
        title: SharedString,
        options: Vec<SharedString>,
        picked: Vec<bool>,
        pick: OnPickMany,
    },
    /// Something that cannot be undone.
    Confirm {
        title: SharedString,
        consequence: SharedString,
        action: &'static str,
        confirm: OnConfirm,
    },
    /// The password of a network, to join it; `error` says why it is asked
    /// again.
    Password {
        network: wifi::Network,
        error: Option<&'static str>,
    },
    /// A network that does not say its name; `error` says why it is asked
    /// again.
    Hidden { error: Option<&'static str> },
    /// The SIM's PIN; `error` says why it is asked again.
    Pin { error: Option<&'static str> },
    /// What Settings' Bluetooth agent asks while pairing with `name`.
    Pairing {
        name: SharedString,
        request: bluetooth::Request,
    },
    /// The phone's name, as nearby devices see it.
    Rename,
    /// A text setting (EvolutionX's text input dialog).
    Text { item: &'static Item },
    /// Whether to keep a screen's new refresh rate or scale, `value`, or go
    /// back to `back`; Larks keeps the change under `token`.
    Keep {
        token: u64,
        value: SharedString,
        back: SharedString,
    },
    /// The lock PIN, or a new one, on pages of its own: `pin_page_layer`.
    PinPage(pin_page::PinPage),
    /// The lock PIN or a fingerprint, before what is behind it opens: a
    /// sheet of its own, `verify_sheet`.
    Verify,
    /// A saved network's password and address; `error` says what is wrong
    /// with what was typed.
    Modify {
        id: SharedString,
        by_hand: bool,
        error: Option<&'static str>,
    },
    /// The account password, to remove the lock PIN.
    ClearPin { error: Option<&'static str> },
    /// A name for the fingerprint `finger`, which can also be removed here.
    Finger { finger: String },
    /// The date, or the time of day, to set the clock to; `error` says why
    /// it is asked again.
    Clock {
        date: bool,
        error: Option<&'static str>,
    },
    /// The time of day a schedule turns something on or off; `error` says
    /// why it is asked again.
    Daily {
        item: &'static Item,
        error: Option<&'static str>,
    },
    /// A colour setting (EvolutionX's ColorPickerDialog): `old` as it was,
    /// the colour being picked as hue, saturation and value, and its alpha.
    Color {
        item: &'static Item,
        old: u32,
        hsv: [f32; 3],
        alpha: u32,
    },
    /// The Wi-Fi hotspot's SSID.
    HotspotSsid,
    /// The Wi-Fi hotspot's WPA2 password.
    HotspotPassword,
    /// The hostname of a Private DNS provider.
    /// The Private DNS modes; the last one has a field under it.
    Dns {
        options: Vec<SharedString>,
        picked: usize,
    },
}

/// What the lock PIN opens.
#[derive(Clone)]
enum Behind {
    /// The code that shares a saved network, by its `Saved::id`.
    Share(SharedString),
}

/// Wi-Fi as Settings knows it.
#[derive(Default)]
struct Wifi {
    state: wifi::State,
    link: Option<wifi::Link>,
    /// Read once at least; until then the page shows nothing.
    read: bool,
    /// The network being joined from here, by SSID, until it is or fails.
    joining: Option<Vec<u8>>,
    /// Why joining a network failed last, by SSID, until it is tried again.
    failed: HashMap<Vec<u8>, &'static str>,
    /// The link's speeds, read while a network's page is shown.
    speeds: wifi::Speeds,
}

/// Larks as Settings knows it: its settings document and the panel.
struct Larks {
    link: larks::Link,
    /// None while larksd does not answer.
    document: Option<serde_json::Value>,
    /// Whether Larks's settings have been read, or found missing, once.
    read: bool,
    /// The panel and its brightness, read while the Display page shows.
    output: Option<larks::Output>,
    brightness: Option<f32>,
    /// The brightness the slider last asked for, and whether a request for
    /// it is on its way.
    wanted: Option<u8>,
    sending: bool,
}

impl Larks {
    fn prefs(&self) -> Option<larks::Prefs> {
        self.document.as_ref().map(larks::Prefs::of)
    }
}

/// How the lock screen opens, read when the security page shows.
#[derive(Default)]
struct Lock {
    /// The lock PIN's length, 0 for the password; None until read, or when
    /// Larks's helper does not answer.
    pin_length: Option<u32>,
    /// A change is on its way to the helper.
    busy: bool,
    /// Takes back what the PIN's page said.
    later: Option<Task<()>>,
}

/// The fingers as Settings knows them.
#[derive(Default)]
struct Fingers {
    /// fprintd's names for them; None without a reader, or until read.
    enrolled: Option<Vec<String>>,
    /// Whether the reader has been asked once.
    read: bool,
    /// The names given to fingerprints, by fprintd's slot.
    names: HashMap<String, String>,
    /// The finger being added, while it is.
    adding: Option<Adding>,
    /// Which finger is on the reader is being checked.
    check: Option<fingers::Check>,
    /// A finger being removed.
    removing: Option<String>,
    /// Larks's fingerprint session, which adds and removes them, and the
    /// task following what it says; open after the PIN, while the
    /// fingerprints show.
    session: Option<(fingerprint::Session, Task<()>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AddStage {
    /// How it goes, before a first finger.
    Guide,
    Touching,
    /// The last touch is in: the ring closes.
    Filled,
    Added,
}

/// A finger being added and how far it is.
struct Adding {
    /// fprintd's slot, and the name it gets once added.
    finger: &'static str,
    name: String,
    progress: fingerprint::Progress,
    stage: AddStage,
    /// The part of the ring that was full, and how it goes on from there.
    moved: (f32, Tween),
    /// What the last touch was told, until the next one counts.
    again: Option<&'static str>,
    /// Where the sensor is, as `fingerprint::sensor` says.
    sensor: Option<fingerprint::Sensor>,
    /// The touches the reader takes, where the phone says so.
    touches: Option<u32>,
}

/// The wallpapers as Settings knows them.
#[derive(Default)]
struct Wallpapers {
    /// What every screen shows, as the shell names it.
    current: Option<String>,
    choices: Vec<wallpaper::Choice>,
    /// Each picture's thumbnail, by its resource, once made.
    thumbs: HashMap<String, std::path::PathBuf>,
    /// Reading the pictures and making their thumbnails.
    reading: Option<Task<()>>,
    /// What Wallhaven offers.
    online: wallpapers::Online,
    /// Where the shown wallpaper sits, as the sliders have it.
    placement: wallpaper::Placement,
    /// What they are for: the home screen, the lock screen or the monitor.
    target: wallpaper::Target,
    /// The lock screen's own wallpaper; None while it shows the home
    /// screen's.
    lock: Option<String>,
    /// The folder a file is picked from.
    files: wallpapers::Files,
    /// What the monitor shows, for its page's row.
    monitor: Option<String>,
    /// The shown wallpaper whole, for the placement preview: its resource,
    /// the picture and its size.
    preview: Option<(String, std::path::PathBuf, (u32, u32))>,
}

/// What the phone is, read each time About opens.
#[derive(Default)]
struct About {
    facts: Option<about::Facts>,
    /// Larks's version, once larksd has said it.
    larks: Option<String>,
}

/// The storage, read when its page opens.
#[derive(Default)]
struct Storage {
    /// Bytes used and in all where the home folder is.
    used: Option<(u64, u64)>,
    /// Bytes in the home folder, once counted.
    home: Option<about::HomeUse>,
    /// What each app takes, the largest first, once counted.
    apps: Option<Vec<sizes::AppSize>>,
    /// Counting them.
    counting: Option<Task<()>>,
}

/// What the Apps page shows, read when it opens.
#[derive(Default)]
struct Installed {
    apps: Vec<apps::App>,
    /// The ones opened last, the latest first.
    recent: Vec<recents::Recent>,
    /// LarksDroid starts with the session.
    larksdroid: bool,
}

/// The battery as Settings knows it.
#[derive(Default)]
struct Power {
    /// None while UPower does not run.
    state: Option<battery::State>,
    /// Whether UPower has been read, or found missing, once.
    read: bool,
}

/// The mobile network as Settings knows it.
#[derive(Default)]
struct Mobile {
    state: mobile::State,
    /// None while dmail does not run.
    link: Option<mobile::Link>,
    /// Heard from dmail once at least; until then the page shows nothing.
    read: bool,
    /// The recovery step running, as its row says it meanwhile.
    busy: Option<&'static str>,
    /// Bytes received and sent on the data link, read while the page shows.
    traffic: Option<(u64, u64)>,
}

/// Bluetooth as Settings knows it.
#[derive(Default)]
struct Bluetooth {
    state: bluetooth::State,
    /// None while BlueZ does not run.
    link: Option<bluetooth::Link>,
    /// Heard from BlueZ once at least; until then the page shows nothing.
    read: bool,
    /// The device being paired, connected or disconnected from here, and
    /// what its row says meanwhile.
    busy: Option<(String, &'static str)>,
    /// Why the last action on a device failed, by its object, until the
    /// next one.
    failed: HashMap<String, &'static str>,
}

pub struct Settings {
    look: Look,
    font: Font,
    focus_handle: FocusHandle,
    values: Values,
    search: Entity<TextInput>,
    /// The home screen's top group holds the search field.
    searching: bool,
    /// The home screen's top group leaves as the pages scroll on, and comes
    /// back as they scroll back.
    top_away: ScrollAway,
    /// Each screen's scroll position, by `Screen::key`. A page opened afresh
    /// starts at its top; one gone back to is where it was left.
    scrolls: HashMap<&'static str, ScrollHandle>,
    /// The bar that shows how far a page is scrolled.
    scrollbar: scrollbar::Scrollbar,
    /// The finger on something that can be tapped.
    held: Option<switch::Held>,
    /// When the panel last got the calibration a finger is changing.
    calibrated: Option<Instant>,
    /// The screen flash being shown to judge its colour, and what ends it.
    flashing: Option<(u32, gpui::Task<()>)>,
    /// The section Settings was opened at.
    highlight: Option<highlight::Highlight>,
    /// The home grid picked but not applied yet: a row and its option.
    grid: Vec<(&'static str, usize)>,
    /// The display size picked last, while an earlier one is being applied.
    size_wanted: Option<f64>,
    sizing: bool,
    /// Which of the text previews shows.
    text_preview: usize,
    dialog: Option<(Dialog, Tween)>,
    /// The dialog that is fading out, if one just closed.
    closing: Option<(Dialog, Tween)>,
    /// What has the focus, for the line under a dialog's field.
    focused: Option<FocusHandle>,
    dns_scroll: gpui::ScrollHandle,
    /// The network dialog's fields for an address set by hand, and their
    /// list.
    ip_fields: [Entity<TextInput>; 5],
    form_scroll: gpui::ScrollHandle,
    /// The network on the Share page.
    shared: Option<network::Shared>,
    /// Who is asked for, while the PIN or a fingerprint is.
    verify: Option<verify::Verify>,
    /// Fingerprints refused in a row, and until when none is taken.
    refused: (u32, Option<Instant>),
    /// The password dialog's field, and whether it shows what is typed.
    password: Entity<TextInput>,
    revealed: bool,
    /// The hidden network dialog's name field.
    hidden_name: Entity<TextInput>,
    /// The SIM PIN dialog's field.
    pin: Entity<TextInput>,
    /// The lock PIN dialogs' fields: the PIN set now, a new one and the new
    /// one again.
    current_pin: Entity<TextInput>,
    new_pin: Entity<TextInput>,
    pin_again: Entity<TextInput>,
    account_password: Entity<TextInput>,
    /// The pairing dialog's field, for a PIN or passkey to type.
    code_field: Entity<TextInput>,
    /// The phone's Bluetooth name, while renaming.
    name_field: Entity<TextInput>,
    /// A fingerprint's name, while naming one.
    finger_field: Entity<TextInput>,
    /// The date or the time, while setting the clock.
    clock_field: Entity<TextInput>,
    /// The colour dialog's hex field.
    hex_field: Entity<TextInput>,
    /// A text setting's field (the custom carrier label, a date format).
    text_field: Entity<TextInput>,
    /// The smallest width, on the number keys.
    width_field: Entity<TextInput>,
    /// What to look for on Wallhaven.
    wallhaven_field: Entity<TextInput>,
    /// Add keyboard's search field.
    language_search: Entity<TextInput>,
    app_search: Entity<TextInput>,
    zone_search: Entity<TextInput>,
    /// The time zones to pick from, as last read.
    zones: Vec<clock::Zone>,
    /// The App notifications page's list, and whether its menu is open.
    app_posts: posts::Posts,
    app_filter: posts::Filter,
    app_filter_open: bool,
    /// The slider under a finger or the mouse.
    /// The key of the slider the finger holds.
    sliding: Option<&'static str>,
    /// A short note above the gesture zone, until its task hides it.
    toast: Option<(Toast, Task<()>)>,
    screen: Screen,
    arrival: Arrival,
    /// The on-screen keyboard, while a field has it.
    keyboard: Keyboard,
    wifi: Wifi,
    mobile: Mobile,
    power: Power,
    lights: lights::State,
    slider: slider::State,
    /// The keyboard's languages.
    languages: languages::Languages,
    gaming: gaming::State,
    privacy: privacy::State,
    larks: Larks,
    /// Screens opened from a page they are not in, each with that page.
    detours: Vec<(Screen, Screen)>,
    lock: Lock,
    fingers: Fingers,
    about: About,
    /// The clock as timedated says; None while it does not answer.
    clock: Option<clock::State>,
    storage: Storage,
    /// What the notification history shows, newest first.
    arrived: Vec<history::Arrived>,
    installed: Installed,
    wallpapers: Wallpapers,
    theme_colors: theme_colors::ThemeColors,
    /// Home as the shell draws it for the pages that show it.
    home_pictures: launcher::HomePictures,
    /// A row being put elsewhere in its list.
    dragging: Option<dragging::Drag>,
    style: style::Style,
    bluetooth: Bluetooth,
    hotspot: hotspot::State,
    dns: dns::State,
    vpn: vpn::State,
    android: android::Android,
    /// The monitor beside the phone, read every few seconds; None without
    /// one.
    monitor: Option<larks::Monitor>,
    _monitor: Task<()>,
    /// The densities LarksDroid gives Android apps by screen, read when the
    /// Monitor page opens.
    densities: crate::larksdroid::Densities,
    /// Device pixels per pixel of the window, as the compositor scales it.
    scale: f32,
    /// The window in device pixels, wide by high: the phone's screen.
    window_pixels: (u32, u32),
    _settings: Task<()>,
    _wifi: Task<()>,
    /// Joining a network, until it is joined or fails.
    _joining: Task<()>,
    _mobile: Task<()>,
    _power: Task<()>,
    _display: Task<()>,
    /// Reading the panel again every second, while the Display page shows.
    reading_panel: Option<Task<()>>,
    sounds: sounds::Sounds,
    /// Reading the clock again every second, while Date and time shows.
    reading_clock: Option<Task<()>>,
    /// Reading the data link's traffic every two seconds, while Mobile
    /// network shows; its times move on meanwhile.
    reading_mobile: Option<Task<()>>,
    /// Unlocking the SIM, until dmail answers.
    _unlocking: Task<()>,
    _bluetooth: Task<()>,
    /// Pairing, connecting or disconnecting a device, until it is done.
    _device_action: Task<()>,
    /// Looks for Bluetooth devices while a Bluetooth screen is shown.
    looking: Option<Task<()>>,
    /// Asks for networks in range every few seconds, while a Wi-Fi screen
    /// shows them.
    scanning: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Settings {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Settings {
    /// Opens on the home screen, or on the page with id `page`.
    pub fn new(page: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let look = Look::load().material();
        let search = cx.new(|cx| TextInput::new("Search settings", &look, 1, cx));
        let password = cx.new(|cx| {
            let mut input = TextInput::new("Password", &look, 1, cx);
            input.set_secret(true, cx);
            input
        });
        let hidden_name = cx.new(|cx| TextInput::new("Network name", &look, 1, cx));
        let ip_fields =
            network::IP_FIELDS.map(|(_, hint)| cx.new(|cx| TextInput::new(hint, &look, 1, cx)));
        let code_field = cx.new(|cx| TextInput::new("Code", &look, 1, cx));
        let name_field = cx.new(|cx| TextInput::new("Phone name", &look, 1, cx));
        let finger_field = cx.new(|cx| TextInput::new("Fingerprint name", &look, 1, cx));
        let clock_field = cx.new(|cx| TextInput::new("", &look, 1, cx));
        let text_field = cx.new(|cx| TextInput::new("", &look, 1, cx));
        let width_field = cx.new(|cx| {
            let mut field = TextInput::new("", &look, 1, cx);
            field.set_digits();
            field
        });
        let hex_field = cx.new(|cx| TextInput::new("#ff000000", &look, 1, cx));
        let wallhaven_field = cx.new(|cx| TextInput::new("Search Wallhaven", &look, 1, cx));
        let language_search = cx.new(|cx| TextInput::new("Search language", &look, 1, cx));
        let app_search = cx.new(|cx| TextInput::new("Search apps", &look, 1, cx));
        let zone_search = cx.new(|cx| TextInput::new("Search cities and countries", &look, 1, cx));
        let pin = cx.new(|cx| {
            let mut input = TextInput::new("PIN", &look, 1, cx);
            input.set_secret(true, cx);
            input
        });
        // Those of the PIN's pages, in the middle of their line.
        let secret = |digits: bool, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut input = TextInput::new("", &look, 1, cx);
                input.set_secret(true, cx);
                input.set_centered();
                input.set_size(dp(24.), dp(32.), cx);
                if digits {
                    input.set_digits();
                }
                input
            })
        };
        let current_pin = secret(true, cx);
        let new_pin = secret(true, cx);
        let pin_again = secret(true, cx);
        let account_password = secret(false, cx);
        let mut subscriptions = vec![
            cx.observe(&search, |_, _, cx| cx.notify()),
            cx.observe(&password, |_, _, cx| cx.notify()),
            cx.observe(&hidden_name, |_, _, cx| cx.notify()),
            cx.observe(&pin, |_, _, cx| cx.notify()),
            cx.observe(&language_search, |_, _, cx| cx.notify()),
            cx.observe(&app_search, |_, _, cx| cx.notify()),
            cx.observe(&zone_search, |_, _, cx| cx.notify()),
            cx.observe(&current_pin, |_, _, cx| cx.notify()),
            cx.observe(&new_pin, |_, _, cx| cx.notify()),
            cx.observe(&pin_again, |_, _, cx| cx.notify()),
            cx.observe(&account_password, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &account_password,
                window,
                |this, _, _: &Submitted, window, cx| this.submit_dialog(window, cx),
            ),
            cx.observe(&code_field, |_, _, cx| cx.notify()),
            cx.observe(&name_field, |_, _, cx| cx.notify()),
            cx.observe(&finger_field, |_, _, cx| cx.notify()),
            cx.observe(&clock_field, |_, _, cx| cx.notify()),
            cx.observe(&hex_field, |_, _, cx| cx.notify()),
            cx.subscribe_in(&hex_field, window, |this, _, _: &Submitted, window, cx| {
                this.submit_dialog(window, cx)
            }),
            cx.observe(&wallhaven_field, |this, _, cx| this.typed_wallhaven(cx)),
            cx.subscribe_in(
                &wallhaven_field,
                window,
                |this, _, _: &Submitted, window, cx| this.submit_wallhaven(window, cx),
            ),
            cx.subscribe_in(
                &clock_field,
                window,
                |this, _, _: &Submitted, window, cx| this.submit_dialog(window, cx),
            ),
            cx.subscribe_in(
                &finger_field,
                window,
                |this, _, _: &Submitted, window, cx| this.submit_dialog(window, cx),
            ),
            cx.subscribe_in(&code_field, window, |this, _, _: &Submitted, window, cx| {
                this.submit_dialog(window, cx)
            }),
            cx.subscribe_in(&name_field, window, |this, _, _: &Submitted, window, cx| {
                this.submit_dialog(window, cx)
            }),
            cx.observe(&text_field, |_, _, cx| cx.notify()),
            cx.observe(&width_field, |_, _, cx| cx.notify()),
            cx.subscribe_in(&width_field, window, |this, _, _: &Submitted, window, cx| {
                this.submit_width(window, cx)
            }),
            cx.subscribe_in(&text_field, window, |this, _, _: &Submitted, window, cx| {
                this.submit_dialog(window, cx)
            }),
            cx.subscribe_in(&pin, window, |this, _, _: &Submitted, window, cx| {
                this.submit_dialog(window, cx)
            }),
            cx.subscribe_in(
                &current_pin,
                window,
                |this, _, _: &Submitted, window, cx| this.submit_dialog(window, cx),
            ),
            cx.subscribe_in(&new_pin, window, |this, _, _: &Submitted, window, cx| {
                this.submit_dialog(window, cx)
            }),
            cx.subscribe_in(&pin_again, window, |this, _, _: &Submitted, window, cx| {
                this.submit_dialog(window, cx)
            }),
            cx.subscribe_in(&password, window, |this, _, _: &Submitted, window, cx| {
                this.submit_dialog(window, cx)
            }),
            cx.subscribe_in(
                &hidden_name,
                window,
                |this, _, _: &Submitted, window, cx| this.submit_dialog(window, cx),
            ),
        ];
        for field in &ip_fields {
            subscriptions.push(cx.observe(field, |_, _, cx| cx.notify()));
            subscriptions.push(cx.subscribe_in(
                field,
                window,
                |this, _, _: &Submitted, window, cx| this.submit_dialog(window, cx),
            ));
        }
        // Whoever comes back to the app is asked anew.
        subscriptions.push(
            cx.observe_window_visibility(window, |this, seen, window, cx| {
                if !seen.is_visible()
                    && matches!(this.dialog, Some((Dialog::Verify | Dialog::PinPage(_), _)))
                {
                    this.dismiss(window, cx);
                }
                // Nor does the reader wait for a finger behind another app.
                if !seen.is_visible()
                    && this
                        .fingers
                        .adding
                        .as_ref()
                        .is_some_and(|adding| adding.stage == AddStage::Touching)
                {
                    this.leave_adding(cx);
                }
                if !seen.is_visible() {
                    this.stop_check(cx);
                }
            }),
        );
        // Larks stops lifting the window for the keyboard and reports it
        // instead; elsewhere the window stays as it is.
        if window.handle_keyboard_inset() {
            subscriptions.push(cx.observe_keyboard_inset(window, |this, window, cx| {
                this.keyboard_moved(window.keyboard_inset(), window, cx)
            }));
        }
        let screen = page
            .as_deref()
            .and_then(start_screen)
            .unwrap_or(Screen::Home);
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        let arrival = Arrival {
            clock: look.tween(0),
            launch: true,
            back: false,
            leaving: None,
        };
        let keyboard = Keyboard {
            from: 0.0,
            to: 0.0,
            motion: look.tween(0),
        };
        let mut settings = Self {
            look,
            font,
            focus_handle: cx.focus_handle(),
            values: Values::load(),
            search,
            searching: false,
            top_away: ScrollAway::default(),
            scrollbar: scrollbar::Scrollbar::default(),
            held: None,
            calibrated: None,
            flashing: None,
            scrolls: HashMap::new(),
            highlight: None,
            grid: Vec::new(),
            size_wanted: None,
            sizing: false,
            text_preview: 0,
            dialog: None,
            closing: None,
            focused: None,
            ip_fields,
            form_scroll: gpui::ScrollHandle::new(),
            shared: None,
            verify: None,
            refused: (0, None),
            dns_scroll: gpui::ScrollHandle::new(),
            password,
            revealed: false,
            hidden_name,
            pin,
            current_pin,
            new_pin,
            pin_again,
            account_password,
            code_field,
            name_field,
            finger_field,
            clock_field,
            hex_field,
            text_field,
            width_field,
            wallhaven_field,
            language_search,
            app_search,
            zone_search,
            zones: Vec::new(),
            app_posts: posts::Posts::new(),
            app_filter: posts::Filter::default(),
            app_filter_open: false,
            sliding: None,
            toast: None,
            screen,
            arrival,
            keyboard,
            wifi: Wifi::default(),
            _settings: cx.spawn(async move |this, cx| Self::follow_settings(this, cx).await),
            _wifi: cx.spawn(async move |this, cx| Self::follow_wifi(this, cx).await),
            _joining: Task::ready(()),
            mobile: Mobile::default(),
            _mobile: cx.spawn(async move |this, cx| Self::follow_mobile(this, cx).await),
            power: Power::default(),
            lights: lights::State::load(),
            slider: slider::State::load(),
            languages: languages::Languages::default(),
            gaming: gaming::State::load(),
            privacy: privacy::State::load(),
            _power: cx.spawn(async move |this, cx| Self::follow_power(this, cx).await),
            detours: Vec::new(),
            larks: Larks {
                link: larks::Link::new(),
                document: None,
                read: false,
                output: None,
                brightness: None,
                wanted: None,
                sending: false,
            },
            lock: Lock::default(),
            fingers: Fingers::default(),
            // The home screen names the model under About.
            about: About {
                facts: Some(about::read()),
                larks: None,
            },
            clock: None,
            storage: Storage::default(),
            arrived: Vec::new(),
            installed: Installed::default(),
            wallpapers: Wallpapers {
                current: wallpaper::current(&wallpaper::Target::Home),
                lock: wallpaper::own_lock(),
                ..Wallpapers::default()
            },
            theme_colors: theme_colors::ThemeColors::read(),
            home_pictures: Default::default(),
            dragging: None,
            style: style::Style::default(),
            _display: cx.spawn(async move |this, cx| Self::follow_display(this, cx).await),
            reading_panel: None,
            sounds: sounds::Sounds::default(),
            reading_clock: None,
            reading_mobile: None,
            _unlocking: Task::ready(()),
            bluetooth: Bluetooth::default(),
            hotspot: hotspot::State::new(),
            dns: dns::State::new(),
            vpn: vpn::State::new(),
            android: android::Android::default(),
            monitor: None,
            densities: Default::default(),
            _monitor: cx.spawn_in(window, async move |this, cx| {
                Self::follow_monitor(this, cx).await
            }),
            scale: 1.0,
            window_pixels: (0, 0),
            _bluetooth: cx.spawn_in(window, async move |this, cx| {
                Self::follow_bluetooth(this, cx).await
            }),
            _device_action: Task::ready(()),
            looking: None,
            scanning: None,
            _subscriptions: subscriptions,
        };
        settings.follow_screen(cx);
        if let Some(arg) = page.as_deref() {
            settings.ask_uninstall_from(arg, cx);
            settings.highlight_from(arg, cx);
        }
        settings
    }

    /// Takes Larks's look afresh whenever its settings change.
    async fn follow_settings(this: WeakEntity<Self>, cx: &mut AsyncApp) {
        let mut watch = match SettingsWatch::new() {
            Ok(watch) => watch,
            Err(error) => return eprintln!("settings: following Larks's settings: {error}"),
        };
        loop {
            if let Err(error) = watch.changed().await {
                return eprintln!("settings: following Larks's settings: {error}");
            }
            let look = cx.background_spawn(async { Look::load().material() }).await;
            let taken = this.update(cx, |view, cx| view.take_look(look, cx));
            if taken.is_err() {
                return;
            }
        }
    }

    fn take_look(&mut self, look: Look, cx: &mut Context<Self>) {
        if self.colors_outdated(&look) {
            return;
        }
        self.font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        for input in [
            &self.search,
            &self.password,
            &self.hidden_name,
            &self.pin,
            &self.code_field,
            &self.name_field,
            &self.finger_field,
            &self.clock_field,
            &self.hex_field,
            &self.text_field,
            &self.width_field,
            &self.wallhaven_field,
            &self.language_search,
            &self.app_search,
            &self.zone_search,
        ]
        .into_iter()
        .chain(&self.ip_fields)
        {
            input.update(cx, |input, cx| input.restyle(&look, cx));
        }
        self.look = look;
        cx.notify();
    }

    /// Follows the Wi-Fi manager for as long as the window lives.
    async fn follow_wifi(this: WeakEntity<Self>, cx: &mut AsyncApp) {
        let (updates, received) = async_channel::unbounded();
        let _follow = cx.background_spawn(wifi::follow(updates));
        while let Ok(update) = received.recv().await {
            let taken = this.update(cx, |view, cx| {
                match update {
                    wifi::Update::Link(link) => view.wifi.link = link,
                    wifi::Update::State(state) => {
                        view.wifi.state = state;
                        view.wifi.read = true;
                    }
                }
                cx.notify();
            });
            if taken.is_err() {
                return;
            }
        }
    }

    /// Follows dmail for as long as the window lives.
    async fn follow_mobile(this: WeakEntity<Self>, cx: &mut AsyncApp) {
        let (updates, received) = async_channel::unbounded();
        let _follow = cx.background_spawn(mobile::follow(updates));
        while let Ok(update) = received.recv().await {
            let taken = this.update(cx, |view, cx| {
                let (link, state) = update.unzip();
                let mobile = &mut view.mobile;
                mobile.state = state.unwrap_or_default();
                mobile.traffic = mobile::traffic(&mobile.state.interface);
                mobile.link = link;
                mobile.read = true;
                cx.notify();
            });
            if taken.is_err() {
                return;
            }
        }
    }

    async fn follow_display(this: WeakEntity<Self>, cx: &mut AsyncApp) {
        let Ok(link) = this.update(cx, |view, _| view.larks.link.clone()) else {
            return;
        };
        let (updates, received) = async_channel::unbounded();
        let _follow = cx.background_spawn(larks::follow(link, updates));
        while let Ok(document) = received.recv().await {
            let taken = this.update(cx, |view, cx| {
                view.larks.document = document;
                view.larks.read = true;
                view.follow_home(cx);
                cx.notify();
            });
            if taken.is_err() {
                return;
            }
        }
    }

    async fn follow_power(this: WeakEntity<Self>, cx: &mut AsyncApp) {
        let (updates, received) = async_channel::unbounded();
        let _follow = cx.background_spawn(battery::follow(updates));
        while let Ok(state) = received.recv().await {
            let taken = this.update(cx, |view, cx| {
                view.power = Power { state, read: true };
                cx.notify();
            });
            if taken.is_err() {
                return;
            }
        }
    }

    /// Follows BlueZ for as long as the window lives, and answers its
    /// pairing questions.
    async fn follow_bluetooth(this: WeakEntity<Self>, cx: &mut gpui::AsyncWindowContext) {
        let (updates, received) = async_channel::unbounded();
        let (requests, asked) = async_channel::unbounded();
        let _follow = cx.background_spawn(bluetooth::follow(updates, requests));
        loop {
            let next = async { received.recv().await.map(Ok) }
                .or(async { asked.recv().await.map(Err) })
                .await;
            let taken = match next {
                Ok(Ok(update)) => this.update(cx, |view, cx| {
                    let bt = &mut view.bluetooth;
                    let (link, state) = update.unzip();
                    bt.link = link;
                    bt.state = state.unwrap_or_default();
                    bt.read = true;
                    cx.notify();
                }),
                Ok(Err(request)) => this.update_in(cx, |view, window, cx| {
                    view.pairing_request(request, window, cx)
                }),
                Err(_) => return,
            };
            if taken.is_err() {
                return;
            }
        }
    }

    /// Shows the page with id `id` when asked from outside, by
    /// `settings <page>` while Settings runs.
    pub fn show_page(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match start_screen(id) {
            Some(screen) => {
                self.open(screen, window, cx);
                self.ask_uninstall_from(id, cx);
                self.highlight_from(id, cx);
            }
            None => eprintln!("settings: no page {id}"),
        }
    }

    /// Opens `screen` from a page it is not in; Back returns here.
    fn open_aside(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        let from = self.screen.clone();
        self.open(screen.clone(), window, cx);
        self.detours.push((screen, from));
    }

    fn open(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        self.open_at(screen, false, window, cx);
    }

    /// Switches to `screen`: the shown one leaves as the new one arrives, in
    /// reverse when going `back`.
    fn open_at(&mut self, screen: Screen, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if screen == self.screen {
            return;
        }
        self.dialog = None;
        self.sliding = None;
        if screen == Screen::Home || self.screen == Screen::Home {
            self.detours.clear();
        }
        let leaving = std::mem::replace(&mut self.screen, screen);
        if !back {
            self.scrolls.insert(self.screen.key(), ScrollHandle::new());
        }
        self.top_away = ScrollAway::shown(self.scrolled(&self.screen).unwrap_or(0.0));
        self.arrival = Arrival {
            clock: self.look.tween(0),
            launch: false,
            back,
            leaving: Some(leaving),
        };
        if self.screen == Screen::VpnQr {
            self.start_vpn_qr(window, cx);
        } else {
            self.stop_vpn_qr(window);
        }
        self.follow_shared(cx);
        self.follow_screen(cx);
        // A page closes the on-screen keyboard; search keeps its text.
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// Scans for networks while a Wi-Fi screen is shown, and looks for
    /// Bluetooth devices while a Bluetooth one is; each stops after.
    fn follow_screen(&mut self, cx: &mut Context<Self>) {
        self.follow_scanning(cx);
        self.follow_looking(cx);
        self.follow_panel(cx);
        self.follow_volumes(cx);
        self.follow_gaming(cx);
        self.follow_clock(cx);
        self.follow_home(cx);
        self.follow_traffic(cx);
        self.follow_android(cx);
        if ["storage", "storage.apps", "storage.games"]
            .iter()
            .any(|page| self.screen.is_page(page))
            || matches!(self.screen, Screen::AppStorage { .. })
        {
            self.read_storage(cx);
        }
        self.app_filter_open = false;
        if self.screen.is_page("notifications.apps") {
            self.app_posts = posts::read();
            if !self.arrival.back {
                self.app_filter = posts::Filter::default();
            }
        }
        if (self.screen.is_page("display.fullscreen")
            || self.screen.is_page("notifications.apps")
            || matches!(self.screen, Screen::Games))
            && !self.arrival.back
        {
            self.app_search.update(cx, |search, cx| search.clear(cx));
        }
        if self.screen.is_page("apps") {
            self.installed.recent = recents::read();
        }
        if self.screen.is_page("keyboard.languages")
            || self.screen.is_page("keyboard")
            || matches!(
                self.screen,
                Screen::KeyboardLanguage { .. } | Screen::AddKeyboard | Screen::AddLanguage { .. }
            )
        {
            self.read_languages(cx);
        }
        if self.screen.is_page("apps.all")
            || self.screen.is_page("apps")
            || self.screen.is_page("appdrawer.hidden")
            || self.screen.is_page("display.fullscreen")
            || self.screen.is_page("notifications.apps")
            || self.screen.is_page("slider")
            || self.screen.is_page("display.size")
            || self.screen.is_page("notifications.history")
            || matches!(self.screen, Screen::Games)
        {
            if matches!(self.screen, Screen::Games) {
                self.gaming.games = Games::read();
            }
            self.read_apps(cx);
        }
        if self.screen.is_page("notifications.history") {
            self.read_history(cx);
        }
        if ["privacy", "permissions", "location"]
            .iter()
            .any(|page| self.screen.is_page(page))
        {
            self.read_privacy(cx);
        }
        if self.screen.is_page("security") {
            self.read_lock(cx);
        }
        if self.screen.is_page("about") {
            self.read_about(cx);
        }
        if self.screen.is_page("style") {
            self.wallpapers.current = wallpaper::current(&wallpaper::Target::Home);
            self.wallpapers.lock = wallpaper::own_lock();
        }
        if let Screen::Page(page) = self.screen
            && Self::is_style_page(page.id)
        {
            self.read_style(cx);
        }
        if self.screen.is_page("monitor") {
            self.read_monitor_wallpaper();
            self.read_densities(cx);
        }
        if self.screen.is_page("display.livedisplay") {
            self.read_home_wallpaper(cx);
        }
        if self.screen.is_page("display.size") {
            self.densities = crate::larksdroid::densities();
        }
        match self.screen {
            Screen::Colors => self.read_theme_colors(cx),
            Screen::WallpaperPreview => self.read_tried(cx),
            Screen::Wallpapers => {
                let target = match self.wallpapers.target {
                    wallpaper::Target::Lock => wallpaper::Target::Lock,
                    _ => wallpaper::Target::Home,
                };
                self.read_wallpapers(target, cx)
            }
            Screen::MonitorWallpapers => {
                let target = self
                    .monitor
                    .as_ref()
                    .map_or(wallpaper::Target::Home, |monitor| {
                        wallpaper::Target::Output(monitor.name.clone())
                    });
                self.read_wallpapers(target, cx)
            }
            Screen::WallpaperFiles { .. } | Screen::LogoFiles | Screen::QsHeaderFiles => {
                self.read_files(None, cx)
            }
            Screen::Sounds(kind) => self.read_sounds(kind, cx),
            Screen::Page(page) if page.id == "tethering" || page.id.starts_with("hotspot") => {
                self.refresh_hotspot(cx)
            }
            Screen::Page(page) if matches!(page.content, Content::Vpn) => self.refresh_vpn(cx),
            Screen::Page(page) if matches!(page.content, Content::Dns) => self.refresh_dns(cx),
            _ => {}
        }
        if self.screen == Screen::Fingers {
            self.read_fingers(cx);
        } else {
            self.fingers.adding = None;
            self.fingers.check = None;
            self.fingers.removing = None;
            self.fingers.session = None;
        }
    }

    /// The shade changes the brightness too, so the Display page reads the
    /// panel again every second.
    fn follow_panel(&mut self, cx: &mut Context<Self>) {
        if !self.screen.shows_panel() {
            self.reading_panel = None;
            return;
        }
        if self.reading_panel.is_some() {
            return;
        }
        self.reading_panel = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok(link) = this.update(cx, |view, _| view.larks.link.clone()) else {
                    return;
                };
                let panel = Self::read_panel(link).await;
                if this
                    .update(cx, |view, cx| view.take_panel(panel, cx))
                    .is_err()
                {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        }));
    }

    /// Until there is Wi-Fi to scan with, it looks again every second.
    fn follow_scanning(&mut self, cx: &mut Context<Self>) {
        if !self.screen.scans() {
            self.scanning = None;
            return;
        }
        if self.scanning.is_some() {
            return;
        }
        self.scanning = Some(cx.spawn(async move |this, cx| {
            loop {
                let asked = this.update(cx, |view, _| {
                    let wifi = &view.wifi;
                    let device = wifi.state.device.clone().filter(|_| wifi.state.enabled);
                    wifi.link.clone().zip(device)
                });
                let wait = match asked {
                    Ok(Some((link, device))) => {
                        let interface = device.interface.clone();
                        let speeds = cx
                            .background_spawn(async move { wifi::Speeds::read(&interface) })
                            .await;
                        let _ = this.update(cx, |view, cx| {
                            view.wifi.speeds = speeds;
                            cx.notify();
                        });
                        link.scan(&device).await;
                        wifi::RESCAN
                    }
                    Ok(None) => Duration::from_secs(1),
                    Err(_) => return,
                };
                cx.background_executor().timer(wait).await;
            }
        }));
    }

    /// Discovery stops when the controller does, so it is asked again every
    /// few seconds; on leaving, it stops.
    fn follow_looking(&mut self, cx: &mut Context<Self>) {
        if !self.screen.looks() {
            if self.looking.take().is_some() {
                let bt = &self.bluetooth;
                if let Some((link, adapter)) = bt.link.clone().zip(bt.state.adapter.clone()) {
                    cx.background_spawn(async move { link.stop_looking(&adapter).await })
                        .detach();
                }
            }
            return;
        }
        if self.looking.is_some() {
            return;
        }
        self.looking = Some(cx.spawn(async move |this, cx| {
            loop {
                let asked = this.update(cx, |view, _| {
                    let bt = &view.bluetooth;
                    let adapter = bt.state.adapter.clone().filter(|adapter| adapter.powered);
                    bt.link.clone().zip(adapter)
                });
                let wait = match asked {
                    Ok(Some((link, adapter))) => {
                        if let Err(error) = link.look(&adapter).await {
                            eprintln!("settings: looking for Bluetooth devices: {error}");
                        }
                        bluetooth::REDISCOVER
                    }
                    Ok(None) => Duration::from_secs(1),
                    Err(_) => return,
                };
                cx.background_executor().timer(wait).await;
            }
        }));
    }

    /// The screen Back goes to from `screen`.
    fn parent(screen: &Screen) -> Screen {
        let wifi = catalog::page("wifi").map_or(Screen::Home, Screen::Page);
        match screen {
            Screen::Network {
                from_saved: true, ..
            } => Screen::SavedNetworks,
            Screen::Network { .. } | Screen::SavedNetworks => wifi,
            Screen::NetworkPrivacy { id } | Screen::ShareNetwork { id } => Screen::Network {
                id: id.clone(),
                from_saved: false,
            },
            Screen::Device { .. } => catalog::page("bluetooth").map_or(Screen::Home, Screen::Page),
            Screen::Wallpapers | Screen::Colors => {
                catalog::page("style").map_or(Screen::Home, Screen::Page)
            }
            Screen::WallpaperPreview => Screen::Wallpapers,
            Screen::MonitorWallpapers => {
                catalog::page("monitor").map_or(Screen::Home, Screen::Page)
            }
            Screen::WallpaperFiles { monitor: true } => Screen::MonitorWallpapers,
            Screen::WallpaperFiles { monitor: false } => Screen::Wallpapers,
            Screen::LogoFiles => catalog::page("statusbar").map_or(Screen::Home, Screen::Page),
            Screen::QsHeaderFiles => {
                catalog::sub_page("quicksettings.header").map_or(Screen::Home, Screen::Page)
            }
            Screen::Sounds(_) => catalog::page("sound").map_or(Screen::Home, Screen::Page),
            Screen::VpnQr => catalog::page("vpn").map_or(Screen::Home, Screen::Page),
            Screen::Fingers => catalog::page("security").map_or(Screen::Home, Screen::Page),
            Screen::Zones => catalog::page("time").map_or(Screen::Home, Screen::Page),
            Screen::LightEffects => catalog::page("lights").map_or(Screen::Home, Screen::Page),
            Screen::VirtualDualSense | Screen::ButtonRemapper | Screen::Games => {
                catalog::page("gamemode").map_or(Screen::Home, Screen::Page)
            }
            Screen::KeyboardLanguage { .. } | Screen::AddKeyboard => languages::languages_screen(),
            Screen::AddLanguage { .. } => Screen::AddKeyboard,
            Screen::AndroidApp { .. } => {
                catalog::page("android").map_or(Screen::Home, Screen::Page)
            }
            Screen::AppStorage { .. } => {
                catalog::page("storage.apps").map_or(Screen::Home, Screen::Page)
            }
            Screen::AppNotifications { .. } => {
                catalog::page("notifications.apps").map_or(Screen::Home, Screen::Page)
            }
            Screen::Page(page) => catalog::parent(page.id).map_or(Screen::Home, Screen::Page),
            Screen::Home => Screen::Home,
        }
    }

    /// Larks's Back gesture, Escape and the top group's back button: undoes
    /// the innermost state. A dialog closes; then search ends and its field
    /// clears; then a screen goes back to the one it came from; at home, the
    /// window closes.
    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            self.dismiss(window, cx);
        } else if self.fingers.check.is_some() {
            self.stop_check(cx);
        } else if self.fingers.adding.is_some() {
            self.leave_adding(cx);
        } else if self.screen == Screen::Home && self.searching {
            self.end_search(window, cx);
        } else if self.stop_editing_languages(cx) {
        } else if self.screen == Screen::Home {
            window.remove_window();
        } else {
            let parent = self
                .detours
                .pop_if(|(to, _)| *to == self.screen)
                .map_or_else(|| Self::parent(&self.screen), |(_, from)| from);
            self.open_at(parent, true, window, cx);
        }
    }

    fn start_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.searching = true;
        self.top_away = ScrollAway::shown(self.scrolled(&Screen::Home).unwrap_or(0.0));
        window.focus(&self.search.focus_handle(cx), cx);
        cx.notify();
    }

    fn end_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.searching = false;
        self.search.update(cx, |search, cx| search.clear(cx));
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// The scroll position of `screen`, made when first asked for.
    fn scroll(&mut self, screen: &Screen) -> ScrollHandle {
        self.scrolls.entry(screen.key()).or_default().clone()
    }

    /// How far `screen` is scrolled, lp, once it has been drawn.
    fn scrolled(&self, screen: &Screen) -> Option<f32> {
        self.scrolls
            .get(screen.key())
            .map(|scroll| -f32::from(scroll.offset().y))
    }

    /// Moves the top group with the home screen's scroll. It stays while
    /// searching, and on pages.
    fn follow_scroll(&mut self) {
        match self.scrolled(&self.screen) {
            Some(offset) if self.screen == Screen::Home && !self.searching => {
                self.top_away.follow(offset, bar(&Screen::Home).height);
            }
            offset => self.top_away = ScrollAway::shown(offset.unwrap_or(0.0)),
        }
    }

    fn show(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        // One asked again, with what went wrong, does not come in again.
        let shown = match &self.dialog {
            Some((_, shown)) => *shown,
            None => self.look.tween(0),
        };
        if !matches!(dialog, Dialog::Verify) {
            self.stop_verify();
        }
        self.dialog = Some((dialog, shown));
        cx.notify();
    }

    /// Closes the dialog, and the keyboard with it. A password or PIN typed
    /// in it goes too.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Closing a pairing question answers it: no.
        if matches!(self.dialog, Some((Dialog::Pairing { .. }, _))) {
            return self.answer_pairing(None, window, cx);
        }
        // Closing the refresh-rate question goes back to the old rate.
        if let Some((Dialog::Keep { token, .. }, _)) = self.dialog {
            return self.answer_keep(token, false, window, cx);
        }
        // Closing the calibration goes back to the old one.
        if let Some((Dialog::Calibrate { old, .. }, _)) = self.dialog {
            self.keep_calibration(old, cx);
        }
        if self.close_dialog() {
            self.clear_secrets(cx);
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    /// Lets the dialog fade out; whether there was one.
    fn close_dialog(&mut self) -> bool {
        let Some((dialog, _)) = self.dialog.take() else {
            return false;
        };
        self.stop_verify();
        self.flashing = None;
        self.closing = Some((dialog, self.look.tween(0)));
        true
    }

    /// Says `note` on a toast for a moment.
    fn note(&mut self, note: impl Into<SharedString>, cx: &mut Context<Self>) {
        let toast = Toast::new(&self.look, note, "Settings");
        let wake = toast.wake(cx);
        self.toast = Some((toast, wake));
        cx.notify();
    }

    /// Follows the keyboard to its new height, over the shell's motion there.
    fn keyboard_moved(
        &mut self,
        inset: KeyboardInset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The user put the keyboard away, by dragging it down or with Back:
        // the field it typed into lets go of the focus, so a tap brings it back.
        if inset.height == px(0.) && self.keyboard.to > 0.0 {
            window.focus(&self.focus_handle, cx);
        }
        self.keyboard = Keyboard {
            from: self.keyboard.height(Instant::now()),
            to: f32::from(inset.height),
            motion: self.look.tween(inset.duration.as_millis() as u64),
        };
        cx.notify();
    }

    fn animating(&self, now: Instant) -> bool {
        let tweens = [
            self.dialog
                .as_ref()
                .map(|(dialog, shown)| shown.segment(0, dialogs::fade(dialog, true))),
            self.closing
                .as_ref()
                .map(|(dialog, left)| left.segment(0, dialogs::fade(dialog, false))),
            Some(self.keyboard.motion),
        ];
        self.toast.as_ref().is_some_and(|(toast, _)| toast.animating(now))
            || self.arrival.running(now)
            || self
                .verify
                .as_ref()
                .is_some_and(|verify| verify.animating(now))
            || self
                .fingers
                .adding
                .as_ref()
                .is_some_and(|adding| adding.moved.1.running(now))
            || self
                .fingers
                .check
                .as_ref()
                .is_some_and(|check| check.animating(now))
            || self.style_animating(now)
            || self.scrollbar.showing(now)
            || self.lights.animating(now)
            || self.slider.animating(now)
            || self.gaming.animating(now)
            || self
                .highlight
                .as_ref()
                .is_some_and(|each| each.animating(now))
            || tweens.iter().flatten().any(|tween| tween.running(now))
    }

    /// Island `index` of a screen: where it is while the window launches.
    fn item_motion(&self, index: usize, now: Instant) -> Motion {
        self.arrival.item(index, now)
    }

    /// Padding under a screen's last island: clear of the gesture zone, or
    /// of the keyboard while it is up.
    fn list_bottom(&self, now: Instant) -> f32 {
        content_bottom(self.keyboard.height(now), 0.0, 0.0)
    }

    /// One screen: its islands, scrolling from the top group's upper edge to
    /// the window's lower one, under the group, the gesture zone and the
    /// keyboard, and its bottom zone; `width` wide, moved as a push has it.
    fn layer(
        &mut self,
        screen: &Screen,
        layer: Layer,
        width: f32,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scroll = self.scroll(screen);
        let parts = match screen {
            Screen::Home => self.home(layer, cx),
            Screen::Page(page) => match page.content {
                Content::Pages(pages) => vec![self.pages(pages, layer, cx)],
                Content::Settings(_) if Self::is_style_page(page.id) => Vec::new(),
                Content::Settings(sections) => {
                    let mut parts = self.page(sections, layer, cx);
                    if page.id == "tethering" {
                        parts.insert(0, self.intro(TETHERING));
                    }
                    if page.id == "apps" {
                        self.recent_apps(&mut parts, layer, cx);
                    }
                    if page.id == "connected"
                        && let Some(name) = self.phone_name()
                    {
                        let said = larks_look::words::fill(
                            "Visible as '{name}' to other devices",
                            &[("name", &name)],
                        );
                        parts.push(self.footer(said));
                    }
                    self.formed(page.id, parts, width, layer, cx)
                }
                Content::Wifi => self.wifi_page(layer, cx),
                Content::Mobile => self.mobile_page(layer, cx),
                Content::Bluetooth => self.bluetooth_page(layer, cx),
                Content::Hotspot(sections) => self.hotspot_page(sections, layer, cx),
                Content::BatteryInfo => self.battery_info_page(),
                Content::Permissions => self.permissions_page(layer, cx),
                Content::Location => self.location_page(layer, cx),
                Content::Vpn => self.vpn_page(layer, cx),
                Content::Dns => self.dns_page(layer, cx),
                Content::Battery(sections) => self.battery_page(sections, layer, cx),
                Content::Display(sections) => self.display_page(sections, layer, cx),
                Content::Lights => self.lights_page(layer, cx),
                Content::Slider => self.slider_page(layer, cx),
                Content::KeyboardLanguages => self.languages_page(layer, cx),
                Content::Gaming => self.gaming_page(layer, cx),
                Content::Privacy(sections) => self.privacy_page(sections, layer, cx),
                Content::About => self.about_page(layer, cx),
                Content::Storage => self.storage_page(layer, cx),
                Content::AppSizes { games } => self.app_sizes_page(games, layer, cx),
                Content::SavedDevices => self.saved_devices_page(layer, cx),
                Content::FullScreen => self.full_screen_page(layer, cx),
                Content::AppNotifications => self.app_notifications_page(layer, cx),
                Content::Drawer(sections) => self.drawer_page(sections, layer, cx),
                Content::Apps(sections) => self.apps_page(sections, layer, cx),
                Content::History(sections) => self.history_page(sections, layer, cx),
                Content::Android(sections) => self.android_page(sections, layer, cx),
                Content::Monitor(sections) => self.monitor_page(sections, layer, cx),
                Content::Unavailable => Vec::new(),
            },
            Screen::SavedNetworks => self.saved_networks(layer, cx),
            Screen::Network { id, .. } => self.network(id, layer, cx),
            Screen::NetworkPrivacy { id } => self.network_privacy(id, layer, cx),
            Screen::ShareNetwork { .. } => self.share_screen(),
            Screen::Device { path } => self.device_screen(path, layer, cx),
            Screen::Wallpapers | Screen::MonitorWallpapers => {
                self.wallpapers_screen(width, layer, cx)
            }
            Screen::Colors | Screen::WallpaperPreview => Vec::new(),
            Screen::WallpaperFiles { .. } | Screen::LogoFiles | Screen::QsHeaderFiles => {
                self.files_screen(width, layer, cx)
            }
            Screen::Sounds(kind) => self.sounds_screen(*kind, layer, cx),
            Screen::VpnQr => self.vpn_qr_screen(layer, cx),
            Screen::Fingers => self.fingers_screen(layer, cx),
            Screen::Zones => self.zones_screen(layer, cx),
            Screen::AndroidApp { package } => self.android_app_screen(package, layer, cx),
            Screen::AppStorage { id } => self.app_storage_screen(id),
            Screen::AppNotifications { key } => self.app_notifications_screen(key, layer, cx),
            Screen::LightEffects => self.light_effects_screen(layer, cx),
            Screen::VirtualDualSense => self.virtual_dualsense_screen(layer, cx),
            Screen::ButtonRemapper => self.button_remapper_screen(layer, cx),
            Screen::Games => self.games_screen(layer, cx),
            Screen::KeyboardLanguage { id } => self.keyboard_language_screen(id, layer, cx),
            Screen::AddKeyboard => self.add_keyboard_screen(layer, cx),
            Screen::AddLanguage { id } => self.add_language_screen(id),
        };
        if layer.live() {
            self.follow_highlight(&scroll, now);
        }
        let height = self.window_pixels.1 as f32 / self.scale;
        let size = (width, height);
        let colors = match screen {
            Screen::Colors => Some(self.colors_screen(size, layer, cx)),
            Screen::WallpaperPreview => Some(self.tried_screen(size, layer, now, cx)),
            Screen::Page(page) => match page.id {
                "style" => Some(self.style_screen(size, layer, now, cx)),
                "style.clock" => Some(self.clock_screen(size, layer, cx)),
                "lockdisplay.shortcuts" => Some(self.shortcuts_screen(size, layer, cx)),
                _ => None,
            },
            _ => None,
        };
        let content = div()
            .id(screen.key())
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .px(dp(GUTTER))
            .pt(px(bar(screen).content - INSET))
            .pb(px(self.list_bottom(now)))
            .flex()
            .flex_col()
            .gap(px(INSET))
            .children(
                parts
                    .into_iter()
                    .enumerate()
                    .map(|(ix, part)| parts::place(part, self.item_motion(ix, now))),
            );
        let (shift, opacity) = self.arrival.shift(layer, now);
        let mut layer_div = div()
            .id(match layer {
                Layer::Shown => "shown",
                Layer::Leaving => "leaving",
            })
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(shift * width))
            .w(px(width))
            .opacity(opacity)
            // Above the top group the gutter stays on the backing, which
            // Larks paints the status strip with.
            .child(
                div()
                    .absolute()
                    .top(px(INSET))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .child(colors.unwrap_or_else(|| content.into_any_element())),
            );
        if layer.live() {
            layer_div = layer_div
                .children(self.scroll_thumb(height, now))
                .child(self.bottom_zone(now, cx))
                .on_click(cx.listener(|this, _, window, cx| this.dismiss(window, cx)));
        }
        layer_div.into_any_element()
    }

    /// What sits on the gesture zone, or rides on the keyboard while it is
    /// up: a notice chip, and a language to add.
    fn bottom_zone(&self, now: Instant, cx: &mut Context<Self>) -> Div {
        let adding = match (&self.screen, &self.dialog) {
            (Screen::AddLanguage { id }, None) => Some(self.add_language_bar(id, cx)),
            _ => None,
        };
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .px(px(INSET))
            .pb(px(bottom_inset(self.keyboard.height(now))))
            .children(adding)
    }

    /// The bar over the content: the shown screen's contents, and the
    /// leaving one's during a push, each moving with its screen.
    fn top_group(&self, width: f32, now: Instant, cx: &mut Context<Self>) -> Div {
        let contents = |screen: &Screen, layer: Layer, cx: &mut Context<Self>| {
            let (shift, opacity) = self.arrival.shift(layer, now);
            let bar = bar(screen);
            div()
                .id(match layer {
                    Layer::Shown => "shown-top",
                    Layer::Leaving => "leaving-top",
                })
                .absolute()
                .top_0()
                .h(px(bar.height))
                .pt(px(bar.top))
                .left(px(shift * width))
                .w_full()
                .px(dp(GUTTER))
                .bg(backing(&self.look))
                .opacity(opacity * self.arrival.group(now))
                .child(
                    div()
                        .h(dp(bar.holds))
                        .child(self.top_contents(screen, layer, cx)),
                )
        };
        let leaving = self
            .arrival
            .leaving
            .as_ref()
            .filter(|_| self.arrival.gone(now).is_some())
            .map(|screen| contents(screen, Layer::Leaving, cx));
        let shown = contents(&self.screen, Layer::Shown, cx);
        let height = self
            .arrival
            .leaving
            .as_ref()
            .filter(|_| leaving.is_some())
            .map_or(0.0, |screen| bar(screen).height)
            .max(bar(&self.screen).height);
        div()
            .absolute()
            .top(px(-self.top_away.away()))
            .left_0()
            .right_0()
            .h(px(height))
            .occlude()
            .overflow_hidden()
            .children(leaving)
            .child(shown)
    }

    /// What the top group holds on `screen`.
    fn top_contents(&self, screen: &Screen, layer: Layer, cx: &mut Context<Self>) -> Div {
        let title: SharedString = match screen {
            Screen::Home => return self.home_top(layer, cx),
            Screen::Colors => return self.colors_top(layer, cx),
            Screen::WallpaperPreview => return self.tried_top(layer, cx),
            Screen::Page(page) if page.id == "style.clock" => return self.clock_top(layer, cx),
            Screen::Page(page) if page.id == "lockdisplay.shortcuts" => {
                return self.shortcuts_top(layer, cx);
            }
            Screen::Page(page) => page.title.into(),
            Screen::SavedNetworks => "Saved networks".into(),
            Screen::LightEffects => "Light effect settings".into(),
            Screen::VirtualDualSense => "Virtual DualSense".into(),
            Screen::ButtonRemapper => "Button remapper".into(),
            Screen::Games => "Games".into(),
            Screen::Network { .. } => "Network details".into(),
            Screen::NetworkPrivacy { .. } => "Privacy".into(),
            Screen::ShareNetwork { .. } => "Share Wi‑Fi".into(),
            Screen::Device { path } => self
                .bluetooth
                .state
                .device(path)
                .map(|device| device.name.clone().into())
                .unwrap_or_default(),
            Screen::Wallpapers => "Wallpaper".into(),
            Screen::MonitorWallpapers => "Monitor wallpaper".into(),
            Screen::WallpaperFiles { .. } | Screen::LogoFiles | Screen::QsHeaderFiles => {
                "Pick a file".into()
            }
            Screen::Sounds(larks_look::sounds::Kind::Ringtone) => "Phone ringtone".into(),
            Screen::Sounds(larks_look::sounds::Kind::Notification) => {
                "Default notification sound".into()
            }
            Screen::VpnQr => "Scan QR code".into(),
            Screen::Fingers => "Fingerprint Unlock".into(),
            Screen::Zones => "Time zone".into(),
            Screen::KeyboardLanguage { id } | Screen::AddLanguage { id } => {
                self.language_name(id).into()
            }
            Screen::AddKeyboard => "Add keyboard".into(),
            Screen::AppStorage { .. } => "Storage".into(),
            Screen::AppNotifications { .. } => "App notifications".into(),
            Screen::AndroidApp { package } => self
                .android_app(package)
                .map(|app| app.name.clone().into())
                .unwrap_or_default(),
        };
        let action = match screen {
            Screen::Network { id, .. } => self
                .network_top_action(id, layer, cx)
                .map(IntoElement::into_any_element),
            screen => screen
                .is_page("keyboard.languages")
                .then(|| self.languages_top_action(layer, cx).into_any_element()),
        };
        self.top_row()
            .child(self.back_button(layer, cx))
            .child(self.title(title))
            .children(action)
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        self.scale = window.scale_factor();
        let viewport = window.viewport_size();
        self.window_pixels = (
            (f32::from(viewport.width) * self.scale).round() as u32,
            (f32::from(viewport.height) * self.scale).round() as u32,
        );
        self.follow_scroll();
        self.follow_scrollbar(now);
        self.focused = window.focused(cx);
        self.keep_verify_upright(viewport);
        if self.closing.as_ref().is_some_and(|(dialog, left)| {
            !left.segment(0, dialogs::fade(dialog, false)).running(now)
        }) {
            self.closing = None;
        }
        if self.animating(now) {
            window.request_animation_frame();
        }
        // Colours not applied yet tint their own page only.
        let kept_look = (self.screen == Screen::Colors)
            .then(|| self.colors_preview())
            .flatten()
            .map(|look| std::mem::replace(&mut self.look, look));
        let width = f32::from(window.viewport_size().width);
        let leaving = self
            .arrival
            .leaving
            .clone()
            .filter(|_| self.arrival.gone(now).is_some())
            .map(|screen| self.layer(&screen, Layer::Leaving, width, now, cx));
        let screen = self.screen.clone();
        let shown = self.layer(&screen, Layer::Shown, width, now, cx);
        let page = div()
            .size_full()
            .relative()
            .key_context("Settings")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .on_key_down(cx.listener(Self::verify_key))
            .bg(backing(&self.look))
            .font(self.font.clone())
            .font_weight(weight(gpui::FontWeight::NORMAL))
            .text_size(sp(16.))
            .line_height(gpui::relative(parts::LINE))
            .text_color(solid(self.look.palette.foreground))
            .children(leaving)
            .child(shown)
            .child(self.top_group(width, now, cx))
            .children(self.dialog_layers(now, cx))
            .children(self.brightness_popup(now, cx))
            .children(self.verify_sheet(window.viewport_size(), now, cx))
            .children(self.adding_page(window.viewport_size(), now, cx))
            .children(self.check_layer(window.viewport_size(), now, cx))
            .children(self.pin_page_layer(window.viewport_size(), now, cx))
            .children(self.toast.as_ref().and_then(|(toast, _)| {
                toast.over(&self.look, now, self.keyboard.height(now))
            }));
        if let Some(look) = kept_look {
            self.look = look;
        }
        page
    }
}

/// The screen a `settings <page>` argument names: a page by its id, or one
/// paired Bluetooth device as `bluetooth:<its BlueZ object path>` (the Quick
/// Settings dialog's gear, as Android's opens the device's details).
fn start_screen(arg: &str) -> Option<Screen> {
    if let Some(path) = arg.strip_prefix("bluetooth:") {
        return path.starts_with("/org/bluez/").then(|| Screen::Device {
            path: SharedString::from(path.to_owned()),
        });
    }
    if let Some(package) = android_page(arg) {
        return Some(Screen::AndroidApp {
            package: SharedString::from(package.to_owned()),
        });
    }
    if arg == "colors" {
        return Some(Screen::Colors);
    }
    let page = highlight::target(arg).map_or(arg, |(page, _)| page);
    catalog::page(page).map(Screen::Page)
}

/// The Android app of an `android-app:<package>` page (App info on home's
/// icon menu) or an `uninstall-app:<package>` one, which also asks to
/// uninstall it.
fn android_page(arg: &str) -> Option<&str> {
    let package = arg
        .strip_prefix("android-app:")
        .or_else(|| arg.strip_prefix(UNINSTALL_PAGE))?;
    let plain = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    };
    (package.contains('.') && package.split('.').all(plain)).then_some(package)
}

const UNINSTALL_PAGE: &str = "uninstall-app:";

#[cfg(test)]
mod start_screen_tests {
    use super::*;

    #[test]
    fn android_pages_take_only_package_names() {
        assert_eq!(
            android_page("android-app:org.example.app"),
            Some("org.example.app")
        );
        assert_eq!(
            android_page("uninstall-app:org.example_1"),
            Some("org.example_1")
        );
        for arg in [
            "android-app:",
            "android-app:one",
            "android-app:a..b",
            "android-app:a.b/c",
            "apps",
        ] {
            assert_eq!(android_page(arg), None, "{arg}");
        }
        assert!(matches!(
            start_screen("android-app:org.example"),
            Some(Screen::AndroidApp { package }) if package.as_ref() == "org.example"
        ));
    }
}
