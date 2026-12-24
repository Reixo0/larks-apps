//! What Settings lists: its pages, in groups on the home screen, and the
//! settings on each page, in sections. Wi-Fi, the mobile network,
//! Bluetooth, the display and the battery are real and have screens of
//! their own. A setting on a page says where its value lives (`Source`):
//! in Larks's settings document, in Larks's volumes, worked out by
//! Settings itself, or made up for now, kept by the app (`values`) and
//! reaching nothing on the phone.

use larks_look::sounds;
use larks_look_gpui::Icon;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::larks::Role;

pub struct Page {
    /// For `settings <page>`, and the start of its items' keys.
    pub id: &'static str,
    pub title: &'static str,
    pub icon: Icon,
    /// What the page holds, under its title on the home screen.
    pub summary: &'static str,
    pub content: Content,
}

pub enum Content {
    /// Pages of one kind, as cards of their own.
    Pages(&'static [Page]),
    /// Settings in sections, kept by the app.
    Settings(&'static [Section]),
    /// The phone's Wi-Fi, through its manager: screens of their own.
    Wifi,
    /// The modem, through dmail.
    Mobile,
    /// Bluetooth, through BlueZ.
    Bluetooth,
    /// Private DNS, through nx809j-network.
    Dns,
    /// Wi-Fi hotspot, through NetworkManager; then what Android has too.
    Hotspot(&'static [Section]),
    /// WireGuard and VPN profiles, through NetworkManager.
    Vpn,
    /// The battery's level, through UPower, then settings in sections.
    Battery(&'static [Section]),
    /// The battery's readings, through UPower.
    BatteryInfo,
    /// The display, through larksd.
    Display(&'static [Section]),
    /// The RGB lights, through their LEDs. Listed only on a phone with them.
    Lights,
    /// What the game mode slider does, for nx809j-slider. Listed only with
    /// it.
    Slider,
    /// The keyboard's languages: on, off, and downloads.
    KeyboardLanguages,
    /// Gaming: controller emulation and custom performance profile.
    Gaming,
    /// What the phone is, from the kernel, BlueZ, dmail and larksd.
    About,
    /// The storage: used and free, and what uses it.
    Storage,
    /// Each app's size, or each game's.
    AppSizes { games: bool },
    /// The Bluetooth devices paired with the phone.
    SavedDevices,
    /// Which Android apps fill the screen whatever aspect ratio they allow.
    FullScreen,
    /// Which apps may show notifications, and when each last did.
    AppNotifications,
    /// Settings in sections; the camera and the microphone for every app,
    /// through the phone's privacy service, start the second.
    Privacy(&'static [Section]),
    /// Which apps may use the camera, the microphone and location.
    Permissions,
    /// Location for every app and each.
    Location,
    /// The app drawer's settings in sections, then which apps it shows.
    Drawer(&'static [Section]),
    /// Settings in sections, then the apps installed.
    Apps(&'static [Section]),
    /// Settings in sections, then the notifications of the last day.
    History(&'static [Section]),
    /// Android through LarksDroid: the switch in sections, then how it runs
    /// and its apps.
    Android(&'static [Section]),
    /// The monitor beside the phone: its scale, then settings in sections.
    /// Listed only while one is plugged in.
    Monitor(&'static [Section]),
    /// Listed, but not on the phone yet: its row shows faint and opens
    /// nothing.
    Unavailable,
}

/// Settings that belong together: one island, under a chip when titled.
pub struct Section {
    pub title: Option<&'static str>,
    pub items: &'static [Item],
    /// Not on the phone yet: the island says this instead of its items,
    /// which stay here for when it is.
    pub pending: Option<&'static str>,
}

pub struct Item {
    /// Unique in the app: the page's id, a dot, the setting's name.
    pub key: &'static str,
    pub title: &'static str,
    pub detail: Option<&'static str>,
    pub icon: Option<Icon>,
    pub kind: Kind,
    pub source: Source,
    /// Shown only while another row, by its key, has one of these options
    /// picked.
    pub only: Option<(&'static str, &'static [usize])>,
}

/// Where a setting's value lives.
#[derive(Clone, Copy)]
pub enum Source {
    /// Made up: kept by Settings, reaching nothing.
    Made,
    /// Not on the phone yet: the row shows faint on its kind's start and
    /// cannot be changed.
    Fixed,
    /// A key in Larks's settings document, by its path
    /// (`notifications.doNotDisturb`): a toggle's on or off.
    Larks(&'static str),
    /// A choice in Larks's document: the words its options are kept as.
    Words(&'static str, &'static [&'static str]),
    /// A number in Larks's document, from the first to the second, on a
    /// slider.
    Range(&'static str, f32, f32),
    /// A choice in Larks's document kept as a whole number: the numbers
    /// its options are kept as.
    Numbers(&'static str, &'static [i64]),
    /// A colour in Larks's document, kept as the whole number 0xAARRGGBB.
    Color(&'static str),
    /// A kind of sound's volume, through Larks.
    Volume(Role),
    /// A sound picked on a screen of its own.
    Sound(sounds::Kind),
    /// A row that leads to the page with this id, listed elsewhere.
    Page(&'static str),
    /// Worked out by Settings by the item's key: the screen lock, the
    /// lock's delay, the accent, the wallpaper.
    Own,
}

impl Source {
    /// Whether the row can be changed.
    pub fn changes(self) -> bool {
        !matches!(self, Source::Fixed)
    }
}

pub enum Kind {
    /// On or off, and which it starts as.
    Toggle(bool),
    /// A level from 0 to 1, and where it starts.
    Slider(f32),
    /// A few short options side by side, and the one it starts on.
    Segmented(&'static [&'static str], usize),
    /// Options picked in a dialog, and the one it starts on.
    Choice(&'static [&'static str], usize),
    /// A value to read, not to change.
    Info(&'static str),
    /// A row that opens a screen of its own, its value at its end.
    Opens,
    /// A colour, 0xAARRGGBB, and the one it starts as: picked in a dialog
    /// (EvolutionX's ColorPickerPreference), shown at the row's end.
    Color(u32),
}

const fn item(key: &'static str, title: &'static str, kind: Kind) -> Item {
    Item {
        key,
        title,
        detail: None,
        icon: None,
        kind,
        source: Source::Made,
        only: None,
    }
}

impl Item {
    const fn detail(mut self, detail: &'static str) -> Self {
        self.detail = Some(detail);
        self
    }

    const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    const fn from(mut self, source: Source) -> Self {
        self.source = source;
        self
    }

    const fn fixed(self) -> Self {
        self.from(Source::Fixed)
    }

    const fn larks(self, path: &'static str) -> Self {
        self.from(Source::Larks(path))
    }

    const fn only(mut self, key: &'static str, options: &'static [usize]) -> Self {
        self.only = Some((key, options));
        self
    }
}

/// EvolutionX can also put these on the home wallpaper; Larks's are the lock
/// screen's.
const WALLPAPER_EFFECTS: &[&str] = &["Disabled", "Lock wallpaper"];

/// Android's font sizes (entryvalues_font_size).
const FONT_SIZES: &[&str] = &["85%", "100%", "115%", "130%", "150%", "180%", "200%"];

/// Its display sizes: DisplayDensityUtils' steps of 15 % between 70 % and
/// what leaves a screen of this width 320 dp, and the panel's scale at each.
const ANDROID_SIZES: &[&str] = &["Small", "Default", "Large", "Larger"];
const DISPLAY_SIZES: &[&str] = &["Smaller", "Small", "Default", "Large", "Larger"];
pub const DISPLAY_SCALES: [f64; 5] = [1.4, 1.7, 2.0, 2.3, 2.6];

/// A row Android has and this phone does not yet: faint and still, with
/// what it says there under it.
const fn soon(key: &'static str, title: &'static str) -> Item {
    item(key, title, Kind::Opens).fixed()
}

/// The same with a switch, as Android starts it.
const fn soon_switch(key: &'static str, title: &'static str, on: bool) -> Item {
    item(key, title, Kind::Toggle(on)).fixed()
}

/// A row that leads to the page `page`, listed elsewhere or in this one.
const fn link(key: &'static str, title: &'static str, page: &'static str) -> Item {
    item(key, title, Kind::Opens).from(Source::Page(page))
}

const fn section(title: &'static str, items: &'static [Item]) -> Section {
    Section {
        title: Some(title),
        items,
        pending: None,
    }
}

/// A section with no chip over it: a page's first, main switch.
const fn lead(items: &'static [Item]) -> Section {
    Section {
        title: None,
        items,
        pending: None,
    }
}

/// The switch on the fingerprint screen, over the fingers.
pub static FINGERPRINT_UNLOCK: Item = item(
    "fingerprint.unlock",
    "Unlock your phone",
    Kind::Toggle(true),
)
.larks("lockScreen.fingerprintUnlock");

/// Whether Settings' own question takes a finger; else only the PIN.
pub static FINGERPRINT_APPS: Item = item(
    "fingerprint.apps",
    "Verify that it's you in apps",
    Kind::Toggle(true),
);

pub static FINGERPRINT_SCREEN_OFF: Item = item(
    "fingerprint.screenoff",
    "Screen-off Fingerprint Unlock",
    Kind::Toggle(true),
)
.detail("Use Fingerprint Unlock even when the screen is off")
.larks("lockScreen.screenOffFingerprintUnlock");

/// How long the session stays open once the screen goes dark, in seconds;
/// "Never" follows them in the choice.
pub const LOCK_DELAYS: [(&str, u32); 6] = [
    ("Instantly", 0),
    ("5 seconds", 5),
    ("30 seconds", 30),
    ("1 minute", 60),
    ("5 minutes", 5 * 60),
    ("10 minutes", 10 * 60),
];

/// EvolutionX's status bar date formats (status_bar_date_format_entries_values),
/// java.text.SimpleDateFormat patterns; its "Custom" entry is not here yet.
pub const DATE_FORMATS: &[&str] = &[
    "dd/MM/yy",
    "MM/dd/yy",
    "yyyy-MM-dd",
    "yyyy-dd-MM",
    "dd-MM-yyyy",
    "MM-dd-yyyy",
    "MMM dd",
    "MMM dd, yyyy",
    "MMMM dd, yyyy",
    "EEE",
    "EEE dd",
    "EEE dd/MM",
    "EEE MM/dd",
    "EEE dd MMM",
    "EEE MMM dd",
    "EEE MMMM dd",
    "EEEE dd/MM",
    "EEEE MM/dd",
];

pub static GROUPS: &[&[Page]] = &[
&[
Page {
id: "evolver",
title: "The Evolver",
icon: Icon::MainEvolver,
summary: "Evolving your device, your way",
content: Content::Pages(&[
Page {
id: "themes",
title: "Themes",
icon: Icon::EvolverThemes,
summary: "Monet engine, fonts, icons, animations",
content: Content::Settings(&[section("Fonts", &[soon("themes.font", "Font styles").detail("Default"),
soon("themes.emoji", "Emoji style").detail("Default")]),
section("Monet & Colors", &[item("themes.monet", "Monet settings", Kind::Opens)
.detail("Customize Android's built-in theme engine"),
soon("themes.gradient", "Gradient customization").detail("Apply gradient colors to system elements")]),
section("Icons", &[soon("themes.icons", "Icons").detail("Customize system appearance with themes and icon packs"),
soon("themes.shape", "Icon shape").detail("Default")]),
section("Visual effects", &[soon("themes.boot", "Boot animation").detail("Default"),
item(
"themes.screenoff",
"Screen off animation",
Kind::Choice(&["Default", "CRT", "Scale"], 0),
)
.from(Source::Words(
"animations.screenOffAnimation",
&["default", "crt", "scale"],
)),
item(
"themes.udfpsicon",
"UDFPS icon",
Kind::Choice(&["Android 16", "Outline", "Minimal", "Ring"], 0),
)
.detail("Larks fingerprint icon styles")
.from(Source::Words(
"lockScreen.udfpsIcon",
&["default", "outline", "minimal", "ring"],
)),
item(
"themes.udfpsanim",
"UDFPS animation",
Kind::Choice(&["None", "Pulse", "Ripple", "Orbit", "Glow"], 0),
)
.detail("Larks fingerprint animations")
.from(Source::Words(
"lockScreen.udfpsAnimation",
&["none", "pulse", "ripple", "orbit", "glow"],
)),
item("themes.corners", "Roundness", Kind::Slider(0.5))
.from(Source::Range("appearance.cornerRadiusScale", 0.0, 2.0))]),
section("Wallpaper customization", &[soon_switch("themes.zoom", "Wallpaper zoom", false).detail("Turn off to show the wallpaper without extra zoom"),
soon("themes.glymps", "Wallpaper Glymps").detail("Change the wallpaper each time the screen turns on"),
item("themes.wallpaper", "Wallpaper", Kind::Opens).detail("Configure wallpaper styles and effects")]),
section("Audio", &[soon("themes.locksound", "Lock sound").detail("Default"),
soon("themes.unlocksound", "Unlock sound").detail("None")])]),
},
Page {
id: "lockscreen",
title: "Lock screen",
icon: Icon::EvolverLock,
summary: "Interface, Now Playing, fingerprint",
content: Content::Settings(&[section("Clock", &[item("lockscreen.clocks", "Lockscreen Clocks", Kind::Opens).detail("Set your clock style and widgets")
.fixed()]),
section("Media", &[item("lockscreen.nowplaying", "Now Playing", Kind::Opens)
.detail("Show currently playing music info on the lock screen and AOD"),
item("lockscreen.edgelight", "Edge light", Kind::Opens)
.detail("Light up the edges of the screen on notification pulse"),
item("lockscreen.mediaart", "Media cover art", Kind::Opens)
.detail("Display media cover art when available"),
item("lockscreen.pulse", "Pulse visualizer", Kind::Opens).detail("Show a bar visualizer on the lock screen while music is playing")
.fixed()]),
section("Interface", &[item("lockscreen.ambientwallpaper", "Show lock screen wallpaper", Kind::Toggle(false)).detail("Show the lock screen wallpaper on ambient display")
.larks("lockScreen.ambientWallpaper"),
item("lockscreen.depth", "Depth wallpaper", Kind::Toggle(false))
.detail("Draw the wallpaper subject in front of the lock screen clock")
.larks("lockScreen.depthWallpaper"),
item("lockscreen.chargingstats", "Charging stats", Kind::Toggle(true))
.detail("Display current, voltage, wattage, and temperature while charging")
.larks("lockScreen.chargingStats")]),
section("Weather", &[item("lockscreen.smartspace", "Smartspace", Kind::Toggle(true))
.detail("Show Google Smartspace when available")
.fixed(),
item("lockscreen.weathersettings", "Weather settings", Kind::Opens)
.detail("Set up icon pack and weather service")
.fixed(),
item("lockscreen.weather", "Weather", Kind::Toggle(false))
.detail("Display current weather on the lock screen")
.fixed(),
item("lockscreen.weatherlocation", "Show location", Kind::Toggle(false))
.detail("Display the current weather location")
.fixed(),
item("lockscreen.weathertext", "Show condition", Kind::Toggle(true))
.detail("Display the current weather condition")
.fixed(),
item("lockscreen.weatherwind", "Wind info", Kind::Toggle(false))
.detail("Display current wind speed and direction")
.fixed(),
item("lockscreen.weatherhumidity", "Humidity info", Kind::Toggle(false))
.detail("Display current humidity percentage")
.fixed()]),
section("Charging effects", &[item("lockscreen.charginganimation", "Charging animation", Kind::Opens)
.detail("Show visual effects when charging on the lock screen or AOD")]),
section("Fingerprint", &[item("lockscreen.ripple", "Ripple animation", Kind::Toggle(true))
.detail("Show ripple animation when unlocked with fingerprint")
.larks("lockScreen.fingerprintRipple"),
item("lockscreen.fpsuccess", "Authentication success vibration", Kind::Toggle(true))
.detail("Vibrate when fingerprint authentication is successful")
.larks("lockScreen.fingerprintSuccessVibrate"),
item("lockscreen.fperror", "Authentication error vibration", Kind::Toggle(true))
.detail("Vibrate when fingerprint authentication fails")
.larks("lockScreen.fingerprintErrorVibrate")]),
section("Power menu", &[item("lockscreen.powermenu", "Show on secure lock screen", Kind::Toggle(true))
.detail("Show the power menu while the device is locked")
.larks("lockScreen.powerMenuOnLockScreen")])]),
},
Page {
id: "statusbar",
title: "Status bar",
icon: Icon::EvolverStatusbar,
summary: "Gestures, icons, logo, padding",
content: Content::Settings(&[section("Gestures", &[item("statusbar.sleep", "Tap to sleep", Kind::Toggle(true))
.detail("Double-tap on the status bar or lockscreen to turn off the display")
.larks("statusBar.tapToSleep"),
item("statusbar.brightness", "Brightness control", Kind::Toggle(false))
.detail("Adjust brightness by sliding across the status bar")
.larks("statusBar.brightnessControl"),
item(
"statusbar.brightnesslock",
"Brightness control on lockscreen",
Kind::Toggle(false),
)
.detail("Allow brightness control on the lock screen status bar")
.larks("statusBar.brightnessControlLockscreen")
.only("statusbar.brightness", &[1]),
item(
"statusbar.pulldown",
"Quick pulldown",
Kind::Choice(
&[
"Off",
"Right",
"Left",
"Always show quick settings on status bar pull down",
],
0,
),
)
.from(Source::Numbers("statusBar.quickPulldown", &[0, 1, 2, 3]))]),
section("Features", &[item("statusbar.lyrics", "Status bar lyrics", Kind::Toggle(false))
.detail("Show lyrics in status bar")
.larks("statusBar.lyrics"),
item("statusbar.dynamicbar", "Dynamic Bar", Kind::Opens)
.detail("Show a dynamic chip in the status bar for live events"),
item("statusbar.cutout", "Cutout progress ring", Kind::Opens)
.detail("Show a progress ring around the camera cutout"),
item("statusbar.traffic", "Network traffic monitor", Kind::Opens)
.detail("Display and customize current network traffic levels")]),
section("Icons", &[item("statusbar.tuner", "Status bar tuner", Kind::Opens)
.detail("Choose which system icons can be shown"),
item(
"statusbar.clockposition",
"Clock position",
Kind::Choice(&["Right", "Center", "Left"], 2),
)
.from(Source::Numbers("statusBar.clockPosition", &[0, 1, 2])),
item("statusbar.clock", "Clock & date", Kind::Opens).detail("Customize clock & date"),
item(
"statusbar.clockchip",
"Clock background chip",
Kind::Choice(CLOCK_CHIPS, 0),
)
.from(Source::Numbers(
"statusBar.clockChip",
&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
)),
item(
"statusbar.clockchip.start",
"Gradient start color",
Kind::Color(0xffff6b6b),
)
.detail("Color at the start of the gradient")
.from(Source::Color("statusBar.clockChipGradientStart"))
.only("statusbar.clockchip", &[13]),
item(
"statusbar.clockchip.end",
"Gradient end color",
Kind::Color(0xff4ecdc4),
)
.detail("Color at the end of the gradient")
.from(Source::Color("statusBar.clockChipGradientEnd"))
.only("statusbar.clockchip", &[13]),
item(
"statusbar.clockchip.angle",
"Gradient angle",
Kind::Slider(0.0),
)
.detail("Direction of the gradient (0\u{b0} = left to right, 90\u{b0} = top to bottom)")
.from(Source::Range("statusBar.clockChipGradientAngle", 0.0, 360.0))
.only("statusbar.clockchip", &[13]),
item(
"statusbar.clockchip.mask",
"Clock text style",
Kind::Choice(&["Default", "Transparent (mask)"], 0),
)
.from(Source::Numbers("statusBar.clockChipMaskText", &[0, 1]))
.only("statusbar.clockchip", &[13]),
item("statusbar.btbattery", "Bluetooth battery status", Kind::Toggle(true))
.detail("Display battery status for the connected Bluetooth device, if available")
.larks("statusBar.bluetoothBattery"),
item("statusbar.colored", "Colored icons", Kind::Toggle(false))
.detail("Use launcher icons for app notifications")
.larks("statusBar.coloredIcons"),
item("statusbar.notifcount", "Notification count", Kind::Toggle(false))
.detail("Display the number of pending notifications on each app icon")
.larks("statusBar.notificationCount")]),
section("Battery", &[item(
"statusbar.batterystyle",
"Battery style",
Kind::Choice(
&["Icon landscape (right)", "Circle", "Dotted circle", "Text"],
0,
),
)
.from(Source::Numbers("statusBar.batteryStyle", &[0, 1, 3, 2])),
item(
"statusbar.batterypercent",
"Battery percentage",
Kind::Choice(&["Hidden", "Inside the icon", "Next to the icon"], 0),
)
.from(Source::Numbers("statusBar.batteryPercent", &[0, 1, 2]))
.only("statusbar.batterystyle", &[0, 1, 2]),
item("statusbar.batterybar", "Battery bar", Kind::Opens)
.detail("Display and customize a battery bar above the status bar")]),
section("Carrier label", &[item(
"statusbar.carrier",
"Show carrier label",
Kind::Choice(
&[
"Never",
"Lockscreen only",
"Status bar only",
"Lockscreen & status bar",
],
1,
),
)
.from(Source::Numbers("statusBar.carrierLabel", &[0, 1, 2, 3])),
item("statusbar.customcarrier", "Custom carrier label", Kind::Opens)
.only("statusbar.carrier", &[1, 2, 3])]),
section("Logo", &[item("statusbar.logo", "Logo", Kind::Toggle(false))
.detail("Display a custom logo on the status bar")
.larks("statusBar.logo"),
item(
"statusbar.logo.position",
"Logo position",
Kind::Choice(&["Left", "Right"], 0),
)
.from(Source::Numbers("statusBar.logoPosition", &[0, 1]))
.only("statusbar.logo", &[1]),
item("statusbar.logo.style", "Logo style", Kind::Choice(LOGO_STYLES, 0))
.from(Source::Numbers(
"statusBar.logoStyle",
&[
0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17,
18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32,
33, 34,
],
))
.only("statusbar.logo", &[1]),
item(
"statusbar.logo.image",
"Select custom logo image",
Kind::Opens,
)
.only("statusbar.logo.style", &[34]),
item(
"statusbar.logo.color",
"Color",
Kind::Choice(&["Default (White)", "Accent", "Custom"], 0),
)
.from(Source::Numbers("statusBar.logoColor", &[0, 1, 2]))
.only("statusbar.logo", &[1]),
item(
"statusbar.logo.custom",
"Custom",
Kind::Color(0xffffffff),
)
.from(Source::Color("statusBar.logoColorCustom"))
.only("statusbar.logo.color", &[2])]),
section("Extra padding", &[item("statusbar.padstart", "Start padding", Kind::Slider(0.5))
.from(Source::Range("statusBar.paddingStart", -30.0, 30.0)),
item("statusbar.padtop", "Top padding", Kind::Slider(0.5))
.from(Source::Range("statusBar.paddingTop", -30.0, 30.0)),
item("statusbar.padend", "End padding", Kind::Slider(0.5))
.from(Source::Range("statusBar.paddingEnd", -30.0, 30.0))])]),
},
Page {
            id: "quicksettings",
            title: "Quick settings",
            icon: Icon::EvolverQuicksettings,
            summary: "Interface, brightness slider, layout",
            content: Content::Settings(&[
                section(
                    "Interface",
                    &[
                        item("quicksettings.header", "Header image", Kind::Opens)
                            .detail("Select a background image for quick settings"),
                        item(
                            "quicksettings.clock",
                            "QS header clock style",
                            Kind::Choice(&["Default", "Chip", "Oxygen", "Analog", "Simple"], 0),
                        )
                        .from(Source::Numbers("quickSettings.headerClockStyle", &[0, 1, 2, 3, 4])),
                        item("quicksettings.waveform", "Waveform seekbar", Kind::Toggle(false))
                            .detail("Show an animated waveform effect for media playback progress")
                            .larks("quickSettings.mediaWaveform"),
                        item("quicksettings.squiggle", "Squiggle animation", Kind::Toggle(true))
                            .detail("Show seekbar squiggle animation in the media panel during playback")
                            .larks("quickSettings.mediaSquiggle"),
                        item("quicksettings.compactmedia", "Compact media player", Kind::Toggle(false))
                            .detail("Use compact mode for the quick settings media player")
                            .larks("quickSettings.compactMedia"),
                    ],
                ),
                section(
                    "Brightness slider",
                    &[
                        item(
                            "quicksettings.brightness",
                            "Brightness slider",
                            Kind::Choice(&["Never show", "Show when expanded", "Always show"], 1),
                        )
                        .from(Source::Numbers("quickSettings.brightnessSlider", &[0, 1, 2])),
                        item(
                            "quicksettings.slidermode",
                            "Slider mode",
                            Kind::Choice(
                                &[
                                    "Only brightness slider",
                                    "Both brightness and volume sliders",
                                    "Volume slider below brightness slider",
                                    "Only volume slider",
                                ],
                                1,
                            ),
                        )
                        .from(Source::Numbers("quickSettings.sliderMode", &[0, 1, 3, 2])),
                        item(
                            "quicksettings.slidershape",
                            "Brightness slider shape",
                            Kind::Choice(&["Default", "Circle", "Rounded square", "Square"], 0),
                        )
                        .from(Source::Numbers("quickSettings.brightnessSliderShape", &[0, 1, 2, 3])),
                        item("quicksettings.sliderposition", "Slider position", Kind::Segmented(&["Top", "Bottom"], 0))
                            .from(Source::Numbers("quickSettings.sliderPosition", &[0, 1])),
                        item("quicksettings.sliderhaptic", "Haptic feedback", Kind::Toggle(true))
                            .detail("Vibrate when adjusting brightness with the slider")
                            .larks("quickSettings.brightnessSliderHaptic"),
                        item("quicksettings.autobrightness", "Auto-brightness icon", Kind::Toggle(true))
                            .detail("Show adaptive brightness toggle next to the slider")
                            .larks("quickSettings.autoBrightnessButton"),
                        item("quicksettings.ringer", "Ringer mode", Kind::Toggle(true))
                            .detail("Show ringer mode icon with the volume slider")
                            .larks("quickSettings.showRingerMode"),
                    ],
                ),
                section(
                    "Layout",
                    &[
                        item("quicksettings.panelstyle", "QS panel style", Kind::Segmented(&["Card", "Classic"], 0))
                            .from(Source::Numbers("quickSettings.panelStyle", &[0, 1])),
                        item(
                            "quicksettings.tileshape",
                            "Tile shape",
                            Kind::Choice(
                                &["Dynamic", "Rounded square (smooth)", "Rounded square", "Square", "Circle"],
                                0,
                            ),
                        )
                        .from(Source::Numbers("quickSettings.tileShape", &[0, 1, 2, 3, 4])),
                        item(
                            "quicksettings.iconshape",
                            "Tile icon shape",
                            Kind::Choice(&["Default", "Circle", "Rounded square", "Square", "Squircle"], 0),
                        )
                        .from(Source::Numbers("quickSettings.tileIconShape", &[0, 1, 2, 3, 4])),
                        item("quicksettings.hidelabel", "Hide label", Kind::Toggle(false))
                            .detail("Show icon only in tile")
                            .larks("quickSettings.hideLabel"),
                        item(
                            "quicksettings.tileanimation",
                            "Tile animation",
                            Kind::Choice(
                                &[
                                    "Default", "Bounce", "Ripple", "Flip", "Fade", "Pulse", "Shake", "Wobble",
                                    "Spin", "Squish", "Tilt", "Heartbeat", "Swing",
                                ],
                                0,
                            ),
                        )
                        .from(Source::Numbers("quickSettings.tileAnimation", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12])),
                        item("quicksettings.columns", "Columns & rows", Kind::Opens)
                            .detail("Customize QS columns and rows"),
                        item("quicksettings.tilehaptic", "Haptic feedback", Kind::Toggle(true))
                            .detail("Vibrate when tapping QS tiles")
                            .larks("quickSettings.tileHaptic"),
                    ],
                ),
                section(
                    "Footer",
                    &[
                        item("quicksettings.datausage", "Data usage", Kind::Toggle(false))
                            .detail("Display data usage in the quick settings footer")
                            .larks("quickSettings.dataUsage"),
                        item(
                            "quicksettings.datausagewindow",
                            "Data usage period",
                            Kind::Segmented(&["Daily", "Weekly"], 0),
                        )
                        .from(Source::Numbers("quickSettings.dataUsageWindow", &[0, 1]))
                        .only("quicksettings.datausage", &[1]),
                        item("quicksettings.edit", "Edit tiles icon", Kind::Toggle(true))
                            .larks("quickSettings.showEdit"),
                        item("quicksettings.power", "Power menu shortcut", Kind::Toggle(true))
                            .larks("quickSettings.showPowerMenu"),
                        item("quicksettings.settings", "Settings shortcut", Kind::Toggle(true))
                            .larks("quickSettings.showSettings"),
                    ],
                ),
                section(
                    "Lock screen",
                    &[
                        item("quicksettings.lockpull", "QS pull on secure lock screen", Kind::Toggle(true))
                            .detail("Allow swiping down on the lock screen to open quick settings")
                            .larks("quickSettings.lockPull"),
                        item("quicksettings.securetiles", "Secure tiles require unlock", Kind::Toggle(true))
                            .detail("Require unlocking before interacting with secure tiles")
                            .larks("quickSettings.secureTilesRequireUnlock"),
                    ],
                ),
            ]),
        },
Page {
id: "alerts",
title: "Notifications",
icon: Icon::MainNotifications,
summary: "Heads up, edge light, sounds",
content: Content::Settings(&[section("Heads up", &[item(
"alerts.headsup",
"Heads-up",
Kind::Toggle(true),
).detail("Display priority notifications in a small floating window")
.larks("notifications.headsUp"),
item(
"alerts.compact",
"Compact heads-up",
Kind::Toggle(false),
).detail("Display notifications in a compact size")
.larks("notifications.compactHeadsUp")
.only("alerts.headsup", &[1]),
item(
"alerts.lessboring",
"Less boring",
Kind::Toggle(false),
).detail("Show pop-up notifications only for alarms, calls, and messaging apps")
.larks("notifications.lessBoringHeadsUp")
.only("alerts.headsup", &[1]),
item(
"alerts.timeout",
"Time out",
Kind::Choice(
&[
"1 second",
"2 seconds",
"3 seconds",
"4 seconds",
"5 seconds",
"6 seconds",
"7 seconds",
"8 seconds",
"9 seconds",
"10 seconds",
],
4,
),
)
.from(Source::Numbers(
"notifications.headsUpTimeout",
&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
))
.only("alerts.headsup", &[1])]),
section("Interface", &[item(
"alerts.translucent",
"Translucent notifications",
Kind::Toggle(true),
).detail("Use a translucent background for notifications in quick settings")
.larks("alerts.translucent"),
item(
"alerts.translucentlock",
"Translucent lock screen notifications",
Kind::Toggle(true),
).detail("Use a translucent background for notifications on the lock screen")
.larks("notifications.translucentLock"),
soon_switch("alerts.kill", "Kill app", false).detail("Show a kill app button in the notification long-press menu")]),
section("Sounds & vibration", &[item(
"alerts.screenon",
"Alert while display is on",
Kind::Toggle(true),
).detail("Play sound and vibration for notifications while the display is on")
.larks("notifications.alertScreenOn")])]),
},
Page {
id: "powermenu",
title: "Power menu",
icon: Icon::EvolverPower,
summary: "Actions, lock screen",
content: Content::Settings(&[lead(&[item("powermenu.redesigned", "Redesigned power menu", Kind::Toggle(true)).detail("Use the new power menu with a customizable, draggable tile layout. Disable to use the classic power menu.").larks("powerMenu.redesigned"),
item("powermenu.advanceddialog", "Enable Advanced Reboot", Kind::Toggle(true)).detail("Unlocks a new dialog that allows advanced rebooting").larks("powerMenu.restartChoices").only("powermenu.redesigned", &[1])]),
section("Interface", &[link("powermenu.actions", "Power menu actions", "powermenu.actions").detail("Choose which actions are displayed")]),
section("Advanced reboot options", &[item("powermenu.advanced", "Advanced restart", Kind::Toggle(true))
.detail("Include options to restart into Android, recovery, bootloader or shell in the power menu")
.larks("power.advancedRestart"),
item("powermenu.advancedsecured", "Show on secure lock screen", Kind::Toggle(true))
.detail("Display advanced restart options on the secure lock screen")
.larks("power.advancedRestartSecured")
.only("powermenu.advanced", &[1])])]),
},
Page {
id: "misc",
title: "Miscellaneous",
icon: Icon::EvolverMisc,
summary: "Gestures, flashlight, screenshots",
content: Content::Settings(&[section("Gestures", &[soon("misc.threefinger", "Three-finger swipe").detail("No action"),
soon_switch("misc.shake", "Shake gestures", false).detail("Shake your device to perform actions"),
soon("misc.shakeaction", "Shake gesture action").detail("No action"),
item("misc.shakesensitivity", "Shake sensitivity", Kind::Slider(0.5)).fixed()]),
section("Blink flashlight on incoming call", &[soon("misc.blink", "Blink flashlight on incoming call").detail("Disabled"),
soon_switch("misc.blinkdnd", "Ignore Do Not Disturb", false).detail("Blink even when Do Not Disturb is active"),
soon("misc.blinkrate", "Blink rate").detail("1 Hz")]),
section("General", &[soon_switch("misc.rotatebutton", "Floating rotate button", true).detail("Show a floating button to rotate when the device orientation changes"),
soon_switch("misc.flashsms", "Disable flash SMS", false).detail("Convert full-screen flash messages into standard notifications."),
soon("misc.smartpixels", "Smart Pixels").detail("Save battery by disabling a portion of screen pixels"),
soon_switch("misc.cliponly", "Copy to clipboard only", false).detail("Copy screenshot to clipboard instead of saving in storage"),
soon_switch("misc.secureflag", "Ignore secure window flags", false).detail("Allow screenshots of apps that block them"),
soon_switch("misc.shotstatusbar", "Hide status bar in screenshots", false).detail("Crop the status bar area out of full screenshots")]),
section("Developer options", &[soon("misc.usb", "USB configuration").detail("Choose the default behavior when connected to a device via USB"),
item(
"misc.screenshotflash",
"Show screenshot flash",
Kind::Toggle(true),
).detail("Briefly flash the screen when a screenshot is taken")
.larks("gestures.screenshotFlash")])]),
},
]),
},
],
&[
Page {
id: "network",
title: "Network and internet",
icon: Icon::MainNetwork,
summary: "Mobile, Wi-Fi, hotspot",
content: Content::Pages(&[
Page {
                id: "wifi",
                title: "Internet",
                icon: Icon::WifiSignal,
                summary: "Networks, scanning, saved passwords",
                content: Content::Wifi,
            },
Page {
                id: "mobile",
                title: "SIMs",
                icon: Icon::SimCard,
                summary: "Data, SIM, network",
                content: Content::Mobile,
            },
Page {
id: "tethering",
title: "Hotspot and tethering",
icon: Icon::Tethering,
summary: "Off",
content: Content::Settings(&[lead(&[link("tethering.wifi", "Wi-Fi hotspot", "hotspot"),
soon_switch("tethering.usb", "USB tethering", false).detail("Share phone’s internet connection via USB"),
soon_switch("tethering.bluetooth", "Bluetooth tethering", false).detail("Share phone’s internet connection via Bluetooth"),
soon_switch("tethering.ethernet", "Ethernet tethering", false).detail("Share phone’s internet connection via Ethernet"),
soon_switch("tethering.vpn", "Use VPN for connected devices", false).detail("When this device is using a VPN, all devices connected to the hotspot will use the same VPN")])]),
},
Page {
id: "datasaver",
title: "Data Saver",
icon: Icon::DataUsage,
summary: "Off",
content: Content::Unavailable,
},
Page {
                id: "vpn",
                title: "VPN",
                icon: Icon::VpnKey,
                summary: "WireGuard and VPN profiles",
                content: Content::Vpn,
            },
Page {
id: "dns",
title: "Private DNS",
icon: Icon::PrivateDns,
summary: "Off",
content: Content::Dns,
},
Page {
id: "mobilesecurity",
title: "Mobile network security",
icon: Icon::Shield,
summary: "Network type, encryption, notification controls",
content: Content::Unavailable,
},
]),
},
Page {
id: "connected",
title: "Connected devices",
icon: Icon::MainDevices,
summary: "Bluetooth, pairing",
content: Content::Settings(&[section("Other devices", &[soon("connected.usb", "USB").icon(Icon::Usb).detail("Charging this device")]),
lead(&[link("connected.pair", "Pair new device", "bluetooth").icon(Icon::ModeAdd),
soon("connected.timeout", "Bluetooth timeout").detail("Do not automatically turn off Bluetooth")]),
section("Saved devices", &[link("connected.saved", "See all", "connected.devices").icon(Icon::Chevron)]),
lead(&[link("connected.preferences", "Connection preferences", "connected.preferences").detail("Bluetooth, NFC, printing")])]),
},
Page {
                id: "monitor",
                title: "Monitor",
                icon: Icon::Computer,
                summary: "Scale, windows, wallpaper",
                content: Content::Monitor(&[section(
                    "Desktop",
                    &[
                        item(
                            "monitor.layout",
                            "Windows",
                            Kind::Segmented(&["Stacking", "Tiling", "Scrolling"], 0),
                        )
                        .from(Source::Words(
                            "layout.windowLayout",
                            &["stacking", "dwindle", "scrolling"],
                        )),
                        item("monitor.corners", "Roundness", Kind::Slider(0.25)).from(
                            Source::Range("appearance.monitorCornerRadiusScale", 0.0, 2.0),
                        ),
                        item("monitor.wallpaper", "Wallpaper", Kind::Opens)
                            .icon(Icon::Photos)
                            .from(Source::Own),
                    ],
                )]),
            },
],
&[
Page {
id: "apps",
title: "Apps",
icon: Icon::MainApps,
summary: "Recent apps, default apps",
content: Content::Settings(&[lead(&[link("apps.all", "See all apps", "apps.all").detail("Everything installed")]),
section("General", &[soon("apps.defaults", "Default apps").detail("Browser, Phone and Messages"),
soon("apps.cloned", "Cloned apps").detail("Use two accounts of an app at the same time"),
soon("apps.lock", "App lock").detail("Protect apps using your device credential"),
link("apps.games", "Game space", "gamemode").detail("Enhance your gaming experience"),
soon("apps.screentime", "Screen time").detail("How long each app is on the screen"),
soon("apps.backup", "Local app backup and restore").detail("Save APKs and app data as normal tar archives in internal storage"),
soon("apps.sidebar", "Sidebar").detail("Quickly open apps in a floating window"),
item("apps.firefox", "Firefox phone layout", Kind::Toggle(true)).from(Source::Own).detail("Address bar at the bottom and larger menus. Changes when Firefox next starts"),
soon("apps.unused", "Unused apps"),
soon("apps.battery", "App battery usage").detail("Set battery usage for apps"),
soon("apps.special", "Special app access")])]),
},
Page {
                id: "android",
                title: "Android (LarksDroid)",
                icon: Icon::Android,
                summary: "Android apps, through LarksDroid",
                content: Content::Android(&[lead(&[item(
                    "android.run",
                    "Run Android apps",
                    Kind::Toggle(true),
                )
                .detail("In their own windows, through LarksDroid")
                .icon(Icon::Android)
                .from(Source::Own)])]),
            },
Page {
id: "notifications",
title: "Notifications",
icon: Icon::MainNotifications,
summary: "Notification history, lock screen",
content: Content::Settings(&[section("Manage", &[item("notifications.apps", "App notifications", Kind::Opens).detail("Control notifications from individual apps").from(Source::Page("notifications.apps")),
item(
"notifications.history",
"Notification history",
Kind::Opens,
).detail("Show recent and snoozed notifications")
.from(Source::Page("notifications.history"))]),
section("Conversation", &[soon("notifications.conversations", "Conversations").detail("No priority conversations"),
soon("notifications.bubbles", "Bubbles").detail("Conversations can appear as floating icons")]),
section("Privacy", &[soon("notifications.access", "Notification read, reply and control").detail("Control which apps and devices can read notifications"),
item("notifications.lockscreen", "Notifications on lock screen", Kind::Opens)]),
section("General", &[item("notifications.cooldown", "Notification cooldown", Kind::Opens),
item("notifications.flash", "Flash notifications", Kind::Opens),
soon("notifications.emergency", "Wireless emergency alerts"),
item("notifications.silent", "Hide silent notifications in status bar", Kind::Toggle(true)).from(Source::Own),
item(
"notifications.snooze",
"Allow notification snoozing",
Kind::Toggle(false),
)
.detail("Hold a notification, then tap the clock")
.larks("notifications.snooze"),
item(
"notifications.dots",
"Notification dot on app icon",
Kind::Toggle(true),
)
.larks("home.notificationDots"),
link("notifications.popups", "Heads-up", "alerts").detail("Display priority notifications in a small floating window")])]),
},
Page {
id: "sound",
title: "Sound and vibration",
icon: Icon::MainSound,
summary: "Volume and haptics",
content: Content::Settings(&[lead(&[item("sound.output", "Audio will play on", Kind::Opens).icon(Icon::MediaOutput)
.from(Source::Own),
item("sound.media", "Media volume", Kind::Slider(0.0))
.from(Source::Volume(Role::Media)).icon(Icon::StorageAudio),
item("sound.call", "Call volume", Kind::Slider(0.0))
.from(Source::Volume(Role::Call)).icon(Icon::VolumeCall),
item("sound.ring", "Ring volume", Kind::Slider(0.0))
.from(Source::Volume(Role::Ringtone)).icon(Icon::VolumeRing),
item(
"sound.notificationvolume",
"Notification volume",
Kind::Slider(0.0),
)
.from(Source::Volume(Role::Notification)).icon(Icon::VolumeNotification),
item("sound.alarm", "Alarm volume", Kind::Slider(0.0))
.from(Source::Volume(Role::Alarm)).icon(Icon::VolumeAlarm),
]),
lead(&[item("sound.vibration", "Vibration and haptics", Kind::Opens).detail("Control vibration levels for calls, notifications and alarms"),
item(
"sound.pattern",
"Ringtone vibration pattern",
Kind::Choice(
&[
"Dzzz-dzzz",
"Dzzz-da",
"Mm-mm-mm",
"Da-da-dzzz",
"Da-dzzz-da",
"Custom",
],
0,
),
)
.from(Source::Words(
"sound.ringPattern",
&[
"dzzz-dzzz",
"dzzz-da",
"mm-mm-mm",
"da-da-dzzz",
"da-dzzz-da",
"custom",
],
))
]),
section("Sound patterns", &[item("sound.ringtone", "Phone ringtone", Kind::Opens)
.from(Source::Sound(sounds::Kind::Ringtone)),
item(
"sound.notification",
"Default notification sound",
Kind::Opens,
)
.from(Source::Sound(sounds::Kind::Notification)),
soon("sound.alarmsound", "Default alarm sound").detail("Set in the Clock app")]),
section("Audio", &[item("sound.appvolume", "Per-app volume control", Kind::Toggle(false)).detail("Show per-app volume button into volume dialog")
.larks("sound.appVolume"),
soon_switch("sound.multifocus", "Multi audio focus", false).detail("Allow multiple apps to play audio simultaneously"),
soon("sound.livecaption", "Live Caption").detail("Automatically caption speech"),
soon("sound.player", "Media").detail("Show player"),
item(
"sound.alarmOutput",
"Alarm output",
Kind::Choice(
&["Speaker and headphones", "Speaker only", "Current output"],
0,
),
)
.from(Source::Words(
"sound.alarmOutput",
&["both", "speaker", "output"],
))]),
section("System sounds and vibrations", &[item("sound.dialtones", "Dial pad tones", Kind::Toggle(true))
.larks("sound.dialTones"),
item("sound.lock", "Screen locking sound", Kind::Toggle(true))
.larks("sound.lockSounds"),
item("sound.charging", "Charging sounds", Kind::Opens),
soon_switch("sound.tap", "Tap and click sounds", false),
item("sound.screenshot", "Screenshot sound", Kind::Toggle(true))
.larks("sound.screenshotSound")])]),
},
Page {
id: "modes",
title: "Modes",
icon: Icon::ModeDnd,
summary: "Do Not Disturb, Bedtime, Driving",
content: Content::Settings(&[lead(&[item("modes.dnd", "Do Not Disturb", Kind::Toggle(false))
.detail("No popups, sounds or vibration")
.larks("notifications.doNotDisturb").icon(Icon::ModeDnd),
soon("modes.bedtime", "Bedtime").detail("Not set").icon(Icon::ModeBedtime),
soon("modes.driving", "Driving").detail("Not set").icon(Icon::ModeDriving),
soon("modes.games", "Game Dashboard").detail("Not set").icon(Icon::ModeDnd),
soon("modes.create", "Create your own mode").icon(Icon::ModeAdd)])]),
},
Page {
id: "display",
title: "Display and touch",
icon: Icon::MainDisplay,
summary: "Dark theme, font size, touch",
content: Content::Display(&[section("Brightness", &[item("display.adaptive", "Adaptive brightness", Kind::Opens)
.from(Source::Own),
soon("display.hdr", "Enhanced HDR brightness"),
item("display.dim", "Extra dim", Kind::Opens).detail("Dim screen beyond the minimum brightness")]),
section("Lock display", &[link("display.lockscreen", "Lock screen", "lockdisplay").detail("Shortcuts, notifications, when to show"),
item("display.aod", "Always-on display", Kind::Opens).detail("Show time, date and notifications while the screen is off"),
item("display.timeout", "Screen timeout", Kind::Opens).from(Source::Own),
item("display.wakeguard", "Prevent accidental wake-up", Kind::Toggle(false)).detail("Check the proximity sensor prior to waking up screen").larks("display.preventAccidentalWake"),
item("display.facedown", "Face down detection", Kind::Toggle(true)).detail("Turn off screen after a short period when device is flipped over").larks("display.faceDownDetection")]),
section("Appearance", &[item("display.dark", "Dark theme", Kind::Opens).from(Source::Own),
item("display.size", "Display size and text", Kind::Opens).detail("Font size, display size, bold text, outline text"),
link("display.navigation", "Navigation mode", "navigation").detail("Gesture navigation"),
item("display.saver", "Screen saver", Kind::Opens).from(Source::Own),
item("display.width", "Smallest width", Kind::Opens).from(Source::Own)]),
section("Color", &[item("display.livedisplay", "LiveDisplay", Kind::Opens).detail("Optimize your screen based on time of day and ambient conditions to improve readability and reduce eyestrain"),
item("display.nightlight", "Night Light", Kind::Opens)
.from(Source::Own),
item("display.contrast", "Color contrast", Kind::Opens).from(Source::Own)]),
section("Other display controls", &[item("display.rotation", "Rotation settings", Kind::Opens).from(Source::Own),
item("display.rate", "Screen refresh rate", Kind::Opens).from(Source::Own),
item(
"display.cutout",
"Display cutout",
Kind::Choice(&["Device default", "Render apps below cutout area", "Corner cutout", "Double cutout", "Punch hole cutout", "Hide", "notchbarkiller", "notchbarkillerleft", "Tall cutout", "Waterfall cutout", "Wide cutout"], 0),
)
.from(Source::Words(
"display.cutout",
&["standard", "below", "corner", "double", "hole", "hide", "notchbarkiller", "notchbarkillerleft", "tall", "waterfall", "wide"],
)),
item("display.blurs", "Allow window-level blurs", Kind::Opens).from(Source::Own),
item("display.fullscreen", "Full screen apps", Kind::Opens).detail("Android apps that fill the whole screen").from(Source::Own),
soon("display.motioncues", "Vehicle Motion Cues").detail("Show animated dots on screen edges that move with vehicle motion to help prevent motion sickness"),
item("display.wake", "Tap to wake", Kind::Toggle(true)).detail("Double-tap anywhere on the screen to wake device").larks("display.tapToWake"),
item("display.sleep", "Tap to sleep", Kind::Toggle(false))
.detail("Double-tap on the status bar or lockscreen to turn off the display")
.larks("statusBar.tapToSleep"),
item("display.plug", "Wake on plug", Kind::Toggle(false)).detail("Turn the screen on when connecting or disconnecting a power source").larks("display.wakeOnPlug")])]),
},
Page {
id: "style",
title: "Wallpaper and style",
icon: Icon::MainWallpaper,
summary: "Colors, themed icons, app grid",
content: Content::Settings(&[lead(&[item("style.wallpaper", "Wallpaper", Kind::Opens)
.from(Source::Own).icon(Icon::Photos)]),
section("Lock screen", &[item("style.clock", "Clock", Kind::Opens),
link("style.shortcuts", "Shortcuts", "lockdisplay.shortcuts"),
link("style.notifications", "Notifications on lock screen", "notifications.lockscreen").detail("Manage how notifications appear and what to show"),
link("style.more", "More lock screen settings", "lockdisplay").detail("Privacy, Now Playing and more")]),
section("Home screen", &[soon("style.pack", "Theme pack").detail("No theme"),
item("style.accent", "Colors", Kind::Opens)
.from(Source::Own),
link("style.contrast", "Color contrast", "display.contrast"),
soon("style.icons", "Icons").detail("Default")])]),
},
Page {
id: "launcher",
title: "Home",
icon: Icon::Home,
summary: "Layout, dock, app drawer",
content: Content::Pages(&[
Page {
id: "general",
title: "General",
icon: Icon::General,
summary: "Rotation, icons, notification dots",
content: Content::Settings(&[lead(&[item(
"general.rotate",
"Home screen rotation",
Kind::Toggle(true),
)
.detail("Turn with the phone when auto-rotate is on; apps always do")
.larks("home.rotate")]),
section("Font", &[soon("general.font", "General").detail("Google Sans Flex"),
soon("general.fontheading", "Headings").detail("Google Sans Flex"),
soon("general.fontbody", "Body").detail("Google Sans Flex")]),
section("Icons", &[soon("general.iconpack", "Icon pack").detail("System icons"),
soon("general.themed", "Themed icons").detail("Off"),
soon("general.shape", "Icon shape").detail("System"),
item("general.wrap", "Auto-adapt icons", Kind::Toggle(false))
.detail("Put icons without an Android shape on a white circle")
.larks("home.wrapIcons")]),
section("Colors", &[link("general.theme", "Theme", "display.dark").detail("System"),
item("general.accent", "Accent color", Kind::Opens).from(Source::Own)]),
section("Notification dots", &[item("general.dots", "Notification dots", Kind::Toggle(true))
.detail("On the icons of apps with notifications")
.larks("home.layout.notificationDots"),
soon("general.dotcolor", "Notification dot color").detail("System"),
item("general.dotcount", "Show notification counter", Kind::Toggle(false))
.larks("home.layout.notificationCount")
.only("general.dots", &[1])])]),
},
Page {
id: "homescreen",
title: "Home screen",
icon: Icon::HomeScreen,
summary: "Grid, icons, home options menu",
content: Content::Settings(&[section("General", &[item("homescreen.newapps", "Add new apps to home screen", Kind::Toggle(true))
.detail("Off, or with home locked, they are only in the app drawer")
.larks("home.layout.addNewApps"),
item("homescreen.doubletap", "Double tap", Kind::Choice(&["Do nothing", "Sleep", "Open Recents", "Open notification panel", "Open Quick Settings", "Open app drawer", "Open app search"], 0))
.from(Source::Numbers("home.layout.doubleTap", &[0, 1, 2, 3, 4, 5, 6])),
item("homescreen.infinite", "Infinite scrolling", Kind::Toggle(false)).detail("Swipe to loop between the first and last pages")
.larks("home.layout.infiniteScroll")]),
section("Home screen actions", &[item("homescreen.clear", "Clear home screen", Kind::Opens).from(Source::Own)]),
section("Style", &[item("homescreen.textcolor", "Text color", Kind::Choice(&["Managed by Larks", "Light", "Dark"], 0))
.from(Source::Numbers("home.layout.textColor", &[0, 1, 2])),
soon("homescreen.closing", "App closing animation").detail("None")]),
section("Wallpaper", &[soon_switch("homescreen.scroll", "Scroll wallpaper", false),
soon_switch("homescreen.zoom", "Wallpaper depth effect", false).detail("Zoom in and out of the wallpaper when transitioning between areas of the launcher"),
item("homescreen.shadow", "Top shadow", Kind::Toggle(false))
.larks("home.layout.topShadow")]),
section("Layout", &[item("homescreen.grid", "Home screen grid", Kind::Opens).from(Source::Own),
item("homescreen.sides", "Horizontal padding", Kind::Slider(0.5000))
.from(Source::Range("home.layout.sideFactor", 0.0, 2.0)),
item("homescreen.vertical", "Vertical padding", Kind::Slider(0.5000))
.from(Source::Range("home.layout.verticalFactor", 0.0, 2.0)),
item("homescreen.lock", "Lock home screen", Kind::Toggle(false)).detail("Prevent changes to the home screen layout")
.larks("home.locked")]),
section("Pop-up menu", &[item("homescreen.popup", "Edit pop-up menu items", Kind::Opens)]),
section("Status bar", &[item("homescreen.statusbar", "Show status bar", Kind::Toggle(true))
.larks("home.layout.statusBar"),
item("homescreen.darkstatusbar", "Dark status bar", Kind::Toggle(false))
.larks("home.layout.darkStatusBar")
.only("homescreen.statusbar", &[1])]),
section("Icons", &[item("homescreen.iconsize", "Icon size", Kind::Slider(0.5))
.from(Source::Range("home.iconSizeFactor", 0.5, 1.5)),
item("homescreen.labels", "Show labels", Kind::Toggle(true))
.larks("home.showLabels"),
item("homescreen.labelsize", "Label size", Kind::Slider(0.5))
.from(Source::Range("home.labelSizeFactor", 0.5, 1.5))
.only("homescreen.labels", &[1])]),
section("Widgets", &[soon_switch("homescreen.rounded", "Rounded corners", true),
soon_switch("homescreen.overlap", "Allow overlap", false),
item("homescreen.unconstrained", "Remove size constraints", Kind::Toggle(false)).detail("Remove the minimum and maximum size restrictions of widgets")
.larks("home.layout.widgetAnySize"),
item("homescreen.forceresize", "Enforce widget resizing", Kind::Toggle(false)).detail("Allow resizing of widgets that are constrained to a specific size")
.larks("home.layout.widgetForceResize"),
item("homescreen.widgetpadding", "Widget padding", Kind::Slider(0.5000))
.from(Source::Range("home.layout.widgetPaddingFactor", 0.0, 2.0))])]),
},
Page {
id: "glance",
title: "At a Glance",
icon: Icon::AtAGlance,
summary: "Date, battery, now playing",
content: Content::Settings(&[lead(&[item("glance.show", "Show on home screen", Kind::Toggle(true))
.detail("The date, and what is going on, across the top of home")
.larks("home.layout.glance")]),
section("What to show", &[soon_switch("glance.weather", "Weather", false),
item("glance.battery", "Battery status", Kind::Toggle(true))
.larks("home.glanceBattery")
.only("glance.show", &[1]),
item("glance.torch", "Flashlight status", Kind::Toggle(true))
.larks("home.glanceTorch")
.only("glance.show", &[1]),
item("glance.media", "Now Playing", Kind::Toggle(true))
.larks("home.glanceNowPlaying")
.only("glance.show", &[1])]),
section("Date & time", &[soon_switch("glance.date", "Date", true),
soon("glance.calendar", "Calendar").detail("Gregorian"),
item("glance.time", "Time", Kind::Toggle(true))
.larks("home.glanceShowsTime")
.only("glance.show", &[1]),
soon("glance.format", "Time format").detail("System")])]),
},
Page {
id: "dock",
title: "Dock",
icon: Icon::Dock,
summary: "Icons, background",
content: Content::Settings(&[lead(&[item("dock.show", "Show dock", Kind::Toggle(true))
.larks("home.showDock")]),
section("Style", &[item("dock.plate", "Show background", Kind::Toggle(false))
.larks("home.layout.dockBackground")
.only("dock.show", &[1]),
item("dock.color", "Background color", Kind::Choice(&["Default", "Accent", "Wallpaper", "Custom"], 0))
.from(Source::Numbers("home.layout.dockColor", &[0, 1, 2, 3]))
.only("dock.plate", &[1]),
item("dock.color.custom", "Custom color", Kind::Color(0xff000000))
.from(Source::Color("home.layout.dockColorCustom"))
.only("dock.color", &[3]),
item("dock.opacity", "Background opacity", Kind::Slider(0.5789))
.from(Source::Range("home.layout.dockOpacity", 0.05, 1.0))
.only("dock.plate", &[1]),
item("dock.radius", "Background corners", Kind::Slider(0.4000))
.from(Source::Range("home.layout.dockRadius", 0.0, 100.0))
.only("dock.plate", &[1]),
item("dock.margin.left", "Left margin", Kind::Slider(0.2500))
.from(Source::Range("home.layout.dockMarginLeft", 0.0, 100.0))
.only("dock.plate", &[1]),
item("dock.margin.right", "Right margin", Kind::Slider(0.2500))
.from(Source::Range("home.layout.dockMarginRight", 0.0, 100.0))
.only("dock.plate", &[1]),
item("dock.margin.top", "Top margin", Kind::Slider(0.0000))
.from(Source::Range("home.layout.dockMarginTop", 0.0, 100.0))
.only("dock.plate", &[1]),
item("dock.margin.bottom", "Bottom margin", Kind::Slider(1.0000))
.from(Source::Range("home.layout.dockMarginBottom", 0.0, 100.0))
.only("dock.plate", &[1])]),
section("Search bar", &[soon("dock.search", "Search bar settings")]),
section("Grid", &[item(
"dock.icons",
"Dock icons",
Kind::Segmented(&["3", "4", "5", "6", "7"], 2),
)
.from(Source::Numbers("home.dockIcons", &[3, 4, 5, 6, 7]))
.only("dock.show", &[1]),
soon("dock.rows", "Dock rows").detail("1"),
soon("dock.pages", "Dock pages").detail("1"),
item("dock.bottom", "Bottom padding", Kind::Slider(0.5882))
.from(Source::Range("home.layout.dockBottomFactor", 0.0, 1.7))
.only("dock.show", &[1]),
item("dock.indicator", "Page indicator height", Kind::Slider(1.0000))
.from(Source::Range("home.layout.indicatorFactor", 0.0, 1.0))]),
section("Icons", &[item("dock.labels", "Show labels", Kind::Toggle(false))
.larks("home.layout.dockLabels")
.only("dock.show", &[1])])]),
},
Page {
id: "appdrawer",
title: "App drawer",
icon: Icon::MainApps,
summary: "Grid, style, search, hidden apps",
content: Content::Settings(&[section("Layout", &[soon("appdrawer.folders", "App drawer folders")]),
section("General", &[item("appdrawer.hidden", "Hidden apps", Kind::Opens).from(Source::Own),
item("appdrawer.searchbar", "Search bar settings", Kind::Opens),
item("appdrawer.suggestions", "Suggestions", Kind::Opens)]),
section("Style", &[soon("appdrawer.color", "Background color").detail("System"),
item("appdrawer.opacity", "Background opacity", Kind::Slider(0.5000))
.from(Source::Range("home.drawer.opacity", 0.0, 1.0)),
item("appdrawer.searchbackground", "Show background behind search bar", Kind::Toggle(true))
.larks("home.drawer.searchBackground")
.only("appdrawer.searchbar.on", &[1])]),
section("Grid", &[item("appdrawer.columns", "App drawer columns", Kind::Choice(&["3", "4", "5", "6", "7", "8", "9", "10"], 2))
.from(Source::Numbers("home.drawer.columns", &[3, 4, 5, 6, 7, 8, 9, 10])),
item("appdrawer.rowheight", "Row height", Kind::Slider(0.5833))
.from(Source::Range("home.drawer.rowHeightFactor", 0.3, 1.5)),
item("appdrawer.sides", "Horizontal padding", Kind::Slider(0.0667))
.from(Source::Range("home.drawer.sideFactor", 0.0, 1.5)),
item("appdrawer.top", "Top padding", Kind::Slider(0.0000))
.from(Source::Range("home.drawer.topFactor", 1.0, 2.0))]),
section("Icons", &[item("appdrawer.iconsize", "Icon size", Kind::Slider(0.5000))
.from(Source::Range("home.drawer.iconSizeFactor", 0.5, 1.5)),
item("appdrawer.labels", "Show labels", Kind::Toggle(true))
.larks("home.drawer.showLabels"),
item("appdrawer.labelsize", "Label size", Kind::Slider(0.5000))
.from(Source::Range("home.drawer.labelSizeFactor", 0.5, 1.5))
.only("appdrawer.labels", &[1]),
item("appdrawer.twolines", "Use multiple lines", Kind::Toggle(true))
.detail("A single long word is still cut short, as on Android")
.larks("home.drawer.twoLines")
.only("appdrawer.labels", &[1])]),
section("Advanced", &[item("appdrawer.remember", "Remember position", Kind::Toggle(false))
.detail("Open where you left the list")
.larks("home.drawer.rememberPosition"),
item("appdrawer.scrollbar", "Show scrollbar", Kind::Toggle(true))
.larks("home.drawer.scrollbar")])]),
},
Page {
id: "folders",
title: "Folders",
icon: Icon::StorageDocuments,
summary: "Shape, grid, icons",
content: Content::Settings(&[section("General", &[soon("folders.shape", "Folder shape").detail("System"),
soon("folders.color", "Icon background color").detail("System"),
item("folders.preview", "Icon preview background opacity", Kind::Slider(1.0000))
.from(Source::Range("home.folder.previewOpacity", 0.0, 1.0)),
item("folders.opacity", "Folder background opacity", Kind::Slider(1.0000))
.from(Source::Range("home.folder.opacity", 0.0, 1.0))]),
section("Grid", &[item("folders.columns", "Maximum folder columns", Kind::Segmented(&["2", "3", "4", "5"], 2))
.from(Source::Numbers("home.folder.columns", &[2, 3, 4, 5])),
item("folders.rows", "Maximum folder rows", Kind::Segmented(&["2", "3", "4", "5"], 2))
.from(Source::Numbers("home.folder.rows", &[2, 3, 4, 5]))]),
section("Icons", &[item("folders.labels", "Show labels", Kind::Toggle(true))
.larks("home.folder.showLabels"),
item("folders.labelsize", "Label size", Kind::Slider(0.5000))
.from(Source::Range("home.folder.labelSizeFactor", 0.5, 1.5))
.only("folders.labels", &[1])])]),
},
Page {
id: "homesearch",
title: "Search bar",
icon: Icon::Search,
summary: "Dock and app drawer",
content: Content::Unavailable,
},
Page {
id: "homegestures",
title: "Gestures",
icon: Icon::GestureLine,
summary: "Double tap, swipes, buttons",
content: Content::Unavailable,
},
]),
},
],
&[
Page {
                id: "storage",
                title: "Storage",
                icon: Icon::MainStorage,
                summary: "Used and free space",
                content: Content::Storage,
            },
Page {
id: "battery",
title: "Battery",
icon: Icon::MainBattery,
summary: "Charge, health",
content: Content::Battery(&[lead(&[soon("battery.usage", "Battery usage").detail("View usage since last full charge"),
soon("battery.saver", "Battery Saver").detail("Off"),
soon("battery.adaptive", "Adaptive preferences"),
soon("battery.apps", "App battery usage"),
soon("battery.widget", "Battery widget").detail("Add to home screen to see battery levels for your devices")]),
lead(&[soon("battery.charging", "Charging control").detail("Disabled")]),
lead(&[item("battery.information", "Battery information", Kind::Opens),
soon("battery.stats", "Battery stats").detail("View detailed battery usage stats")])]),
},
Page {
id: "system",
title: "System",
icon: Icon::MainSystem,
summary: "Languages, gestures, time",
content: Content::Settings(&[section("Update device", &[soon("system.updates", "Software updates").detail("Updates come with the system packages").icon(Icon::SystemUpdate)]),
section("Languages and input", &[link("system.language", "Language and region", "language").detail("System languages, app languages, regional preferences, speech").icon(Icon::Translate)]),
section("Interaction", &[link("system.navigation", "Navigation mode", "navigation").detail("Gesture navigation").icon(Icon::HandGesture),
link("system.keyboard", "Keyboard", "keyboard").detail("Languages, tools").icon(Icon::KeyboardRow),
soon("system.controller", "Game controller").icon(Icon::Controller),
link("system.gestures", "Gestures", "gestures").icon(Icon::Gestures)]),
section("Automation", &[soon("system.rules", "Rules").detail("0 rules").icon(Icon::Rules)]),
section("System management", &[link("system.time", "Date and time", "time").detail("Time zone, 24-hour clock").icon(Icon::Clock),
soon("system.users", "Users").detail("Signed in as Owner").icon(Icon::Users),
soon("system.usb", "USB configuration").icon(Icon::Usb)]),
section("Advanced", &[link("system.buttons", "Buttons", "buttons").icon(Icon::Buttons),
soon("system.profiles", "System profiles").icon(Icon::Profiles),
soon("system.backup", "Backup").icon(Icon::Backup),
soon("system.developer", "Developer options").icon(Icon::Developer)]),
section("Manage data", &[soon("system.reset", "Reset options").icon(Icon::Restore)])]),
},
Page {
                id: "about",
                title: "About phone",
                icon: Icon::MainAbout,
                summary: "Name, model, versions",
                content: Content::About,
            },
],
&[
Page {
id: "securityprivacy",
title: "Security and privacy",
icon: Icon::MainSafety,
summary: "App security, device lock, permissions",
content: Content::Settings(&[section("Security", &[link("securityprivacy.unlock", "Device unlock", "security").detail("Screen lock, Fingerprint")]),
section("Privacy", &[link("securityprivacy.controls", "Privacy controls", "privacy").detail("Permissions, controls"),
soon("securityprivacy.dashboard", "Privacy dashboard").detail("Which apps used permissions recently"),
soon("securityprivacy.space", "Private space").detail("Keep private apps locked and hidden")]),
section("Other settings", &[link("securityprivacy.more", "More security and privacy", "moresecurity").detail("Notifications, SIM lock and more")])]),
},
Page {
id: "location",
title: "Location",
icon: Icon::MainLocation,
summary: "Apps with access to location",
content: Content::Location,
},
Page {
id: "accounts",
title: "Accounts and backup",
icon: Icon::MainAccounts,
summary: "Back up data, copy data from another device",
content: Content::Unavailable,
},
Page {
id: "wellbeing",
title: "Digital Wellbeing",
icon: Icon::Wellbeing,
summary: "Screen time, app timers, bedtime schedules",
content: Content::Unavailable,
},
Page {
id: "parental",
title: "Parental controls",
icon: Icon::MainSupervision,
summary: "Digital ground rules and screen time limits",
content: Content::Unavailable,
},
Page {
id: "safety",
title: "Safety and emergency",
icon: Icon::MainEmergency,
summary: "Emergency SOS, medical info, alerts",
content: Content::Unavailable,
},
],
&[
Page {
id: "accessibility",
title: "Accessibility",
icon: Icon::MainAccessibility,
summary: "Display, interaction, audio",
content: Content::Settings(&[section("Screen reader", &[soon("accessibility.reader", "Screen reader").icon(Icon::AccessReader).detail("Off"),
soon("accessibility.speak", "Select to Speak").icon(Icon::AccessSpeak).detail("Off")]),
section("Display", &[link("accessibility.size", "Display size and text", "display.size").icon(Icon::AccessText).detail("Font size, display size, bold text, outline text"),
item("accessibility.motion", "Color and motion", Kind::Opens).icon(Icon::AccessMotion).detail("Dark theme, color correction, remove animations"),
soon("accessibility.magnification", "Magnification").icon(Icon::AccessMagnify).detail("Off")]),
section("Interaction controls", &[soon("accessibility.menu", "Accessibility Menu").icon(Icon::AccessMenu).detail("Off"),
soon("accessibility.timing", "Timing controls").icon(Icon::AccessTiming).detail("Touch and hold delay, time to take action"),
item("accessibility.system", "System controls", Kind::Opens).icon(Icon::AccessControls).detail("Navigation mode, one-handed mode, auto-rotate"),
soon("accessibility.voice", "Voice Access").icon(Icon::AccessVoice).detail("Off"),
soon("accessibility.switch", "Switch Access").icon(Icon::AccessSwitch).detail("Off"),
link("accessibility.vibration", "Vibration and haptics", "sound.vibration").icon(Icon::AccessVibration).detail("Control vibration levels for calls, notifications and alarms")]),
section("Captions", &[soon("accessibility.livecaption", "Live Caption").icon(Icon::AccessCaption).detail("Off"),
soon("accessibility.captions", "Caption preferences").icon(Icon::AccessCaptioning).detail("Off")]),
section("Audio", &[link("accessibility.flash", "Flash notifications", "notifications.flash").icon(Icon::AccessFlash),
soon("accessibility.audio", "Audio adjustment").icon(Icon::AccessAudio).detail("Mono audio, audio balance"),
soon("accessibility.hearing", "Hearing devices").icon(Icon::AccessHearing).detail("Set up and manage hearing aids and other amplification devices")]),
section("General", &[soon("accessibility.shortcuts", "Accessibility shortcuts").detail("Accessibility button, volume keys shortcut"),
soon("accessibility.speech", "Text-to-speech output").detail("Adjust speech rate and pitch")])]),
},
],
&[
Page {
                id: "gamemode",
                title: "Game Mode",
                icon: Icon::Gamepad,
                summary: "Controller emulator, clocks, cooling",
                content: Content::Gaming,
            },
Page {
                id: "slider",
                title: "Slider",
                icon: Icon::Slider,
                summary: "What the game mode slider does",
                content: Content::Slider,
            },
Page {
                id: "lights",
                title: "Lights",
                icon: Icon::Light,
                summary: "Logo, triggers, fan",
                content: Content::Lights,
            },
],
];

/// Whether a monitor is plugged in beside the phone, as Settings last
/// found: its page is listed only then.
static MONITOR: AtomicBool = AtomicBool::new(false);
static LIGHTS: AtomicBool = AtomicBool::new(false);
static SLIDER: AtomicBool = AtomicBool::new(false);

pub fn set_monitor(plugged: bool) {
    MONITOR.store(plugged, Ordering::Relaxed);
}

pub fn set_slider(present: bool) {
    SLIDER.store(present, Ordering::Relaxed);
}

pub fn set_lights(present: bool) {
    LIGHTS.store(present, Ordering::Relaxed);
}

/// Whether the home screen lists `page` now.
pub fn shown(page: &Page) -> bool {
    match page.content {
        Content::Monitor(_) => MONITOR.load(Ordering::Relaxed),
        Content::Lights => LIGHTS.load(Ordering::Relaxed),
        Content::Slider => SLIDER.load(Ordering::Relaxed),
        _ => true,
    }
}

/// The pages the home screen leads to, in its order, each followed by the
/// pages in it.
pub fn listed() -> impl Iterator<Item = &'static Page> {
    grouped().filter(|page| shown(page))
}

/// The same pages, also those this phone has nothing for.
fn grouped() -> impl Iterator<Item = &'static Page> {
    GROUPS
        .iter()
        .flat_map(|pages| *pages)
        .flat_map(|page| std::iter::once(page).chain(held(page)))
}

/// The pages in `page`.
fn held(page: &'static Page) -> &'static [Page] {
    match page.content {
        Content::Pages(pages) => pages,
        _ => &[],
    }
}

/// The page with id `id`, if it opens.
pub fn page(id: &str) -> Option<&'static Page> {
    grouped()
        .chain(SUB_PAGES.iter().map(|(_, page)| page))
        .find(|page| page.id == id && !matches!(page.content, Content::Unavailable))
}

/// The listed pages and the pages opened from their rows.
fn every_page() -> impl Iterator<Item = &'static Page> {
    listed().chain(SUB_PAGES.iter().map(|(_, page)| page))
}

/// The page an Opens row with key `key` opens, if it is one of
/// [`SUB_PAGES`].
pub fn sub_page(key: &str) -> Option<&'static Page> {
    SUB_PAGES
        .iter()
        .map(|(_, page)| page)
        .find(|page| page.id == key)
}

/// The page a sub-page, or a page in another, was opened from, for Back.
pub fn parent(id: &str) -> Option<&'static Page> {
    SUB_PAGES
        .iter()
        .find(|(_, page)| page.id == id)
        .and_then(|(parent, _)| page(parent))
        .or_else(|| listed().find(|page| held(page).iter().any(|page| page.id == id)))
}

const fn tuner(key: &'static str, title: &'static str, on: bool, path: &'static str) -> Item {
    item(key, title, Kind::Toggle(on)).larks(path)
}

/// Android's schedules, and what Larks keeps them as.
const SCHEDULES: &[&str] = &[
    "None",
    "Turns on at custom time",
    "Turns on from sunset to sunrise",
];
/// EvolutionX's for the always-on display (doze_always_on_auto_mode_entries).
const ALWAYS_ON_SCHEDULES: &[&str] = &[
    "Disabled",
    "Turns on from sunset to sunrise",
    "Turns on from sunset till a time",
    "Turns on from a time till sunrise",
    "Turns on at custom time",
];
/// The screen flash's own switch, on the row that picks its colour.
static SCREEN_FLASH: Item = item("notifications.flash.screen", "Screen flash", Kind::Toggle(false))
    .larks("notifications.screenFlash");

/// Android's contrasts, and Material's levels for them.
pub const CONTRASTS: &[&str] = &["Default", "Medium", "High"];
pub const CONTRAST_LEVELS: [f64; 3] = [0.0, 0.5, 1.0];
const SCHEDULE_WORDS: &[&str] = &["none", "custom", "sun"];

/// Pages not listed on their own, each opened by the row in its parent
/// whose key is its id: (the parent's id, the page).
static SUB_PAGES: &[(&str, Page)] = &[
(
"notifications",
Page {
id: "notifications.cooldown",
title: "Notification cooldown",
icon: Icon::Bell,
summary: "Lower the volume of many notifications in a row",
content: Content::Settings(&[lead(&[item(
"notifications.cooldown.use",
"Use notification cooldown",
Kind::Toggle(false),
)
.larks("notifications.cooldown")])]),
},
),
(
"notifications",
Page {
id: "notifications.flash",
title: "Flash notifications",
icon: Icon::Bell,
summary: "Camera light or screen for notifications and alarms",
content: Content::Settings(&[lead(&[
item("notifications.flash.camera", "Camera flash", Kind::Toggle(false)).larks("notifications.cameraFlash"),
item("notifications.flash.screen", "Screen flash", Kind::Opens).from(Source::Own),
])]),
},
),
(
"lockdisplay",
Page {
id: "lockdisplay.schedule",
title: "Always on display schedule",
icon: Icon::Clock,
summary: "Turn it on by the sun or the time",
content: Content::Settings(&[lead(&[
item("lockdisplay.schedule.mode", "Schedule", Kind::Choice(ALWAYS_ON_SCHEDULES, 0))
.from(Source::Words("lockScreen.alwaysOnSchedule", &["none", "sun", "sunset", "sunrise", "custom"])),
item("lockdisplay.schedule.start", "Start time", Kind::Opens)
.from(Source::Own)
.only("lockdisplay.schedule.mode", &[3, 4]),
item("lockdisplay.schedule.end", "End time", Kind::Opens)
.from(Source::Own)
.only("lockdisplay.schedule.mode", &[2, 4]),
])]),
},
),
(
"style",
Page {
id: "style.clock",
title: "Clock",
icon: Icon::Clock,
summary: "The lock screen's clock",
content: Content::Settings(&[lead(&[item("style.clock.size", "Clock size", Kind::Slider(0.5))
.from(Source::Range("lockScreen.clockScale", 0.65, 1.4))])]),
},
),
(
"appdrawer",
Page {
id: "appdrawer.suggestions",
title: "Suggestions",
icon: Icon::MainApps,
summary: "Apps you may want next",
content: Content::Settings(&[lead(&[item("appdrawer.suggestions.on", "Show suggestion features", Kind::Toggle(true)).larks("home.drawer.suggestions")]),
section("App suggestions", &[soon("appdrawer.suggestions.provider", "Suggestions provider").detail("Larks"),
soon_switch("appdrawer.suggestions.usage", "Use device usage data", false).detail("Use your device's usage statistics to make suggestions more accurate"),
soon("appdrawer.suggestions.blocked", "Blocked apps").detail("0 apps")])]),
},
),
(
"navigation",
Page {
id: "navigation.gesture",
title: "Gesture navigation settings",
icon: Icon::HandGesture,
summary: "Back gesture, navigation bar hint",
content: Content::Settings(&[lead(&[item("navigation.gesture.navbarhint", "Navigation bar hint", Kind::Toggle(true))
.detail("Show the gesture navigation pill at the bottom of the screen")
.larks("gestures.navigationBarHint"),
item("navigation.gesture.predictiveback", "Predictive back animations", Kind::Toggle(true))
.detail("Preview the home screen behind the app while swiping back")
.larks("gestures.predictiveBack"),
item("navigation.gesture.backarrow", "Show back arrow", Kind::Toggle(true))
.detail("Show an animated arrow when swiping from the screen edge")
.larks("gestures.backGestureArrow"),
item("navigation.gesture.backhaptic", "Haptic feedback", Kind::Toggle(true))
.detail("Vibrate when the back gesture activates")
.larks("gestures.backGestureHaptic"),
item(
"navigation.gesture.backheight",
"Back gesture height",
Kind::Choice(&["Full", "Three quarters", "Half", "Bottom"], 0),
)
.detail("Screen edge height that triggers the back gesture")
.from(Source::Numbers("gestures.backGestureHeight", &[0, 1, 2, 3])),
item(
"navigation.gesture.leftsensitivity",
"Left edge sensitivity",
Kind::Choice(&["Low", "Default", "High"], 1),
)
.from(Source::Numbers("gestures.backSensitivityLeft", &[0, 1, 2])),
item(
"navigation.gesture.rightsensitivity",
"Right edge sensitivity",
Kind::Choice(&["Low", "Default", "High"], 1),
)
.from(Source::Numbers("gestures.backSensitivityRight", &[0, 1, 2])),
soon("navigation.gesture.longswipe", "Edge long swipe action").detail("No action")])]),
},
),
(
"lockdisplay",
Page {
id: "lockdisplay.shortcuts",
title: "Shortcuts",
icon: Icon::Lock,
summary: "Left and right shortcut",
content: Content::Settings(&[lead(&[item(
"lockdisplay.shortcuts.left",
"Left shortcut",
Kind::Choice(&["None", "Flashlight", "Camera", "Do not disturb", "Mute"], 1),
)
.from(Source::Words(
"lockScreen.leftShortcut",
&["none", "flashlight", "camera", "dnd", "mute"],
)),
item(
"lockdisplay.shortcuts.right",
"Right shortcut",
Kind::Choice(&["None", "Flashlight", "Camera", "Do not disturb", "Mute"], 2),
)
.from(Source::Words(
"lockScreen.rightShortcut",
&["none", "flashlight", "camera", "dnd", "mute"],
))])]),
},
),
(
"display",
Page {
id: "display.rate",
title: "Screen refresh rate",
icon: Icon::Display,
summary: "Minimum and peak refresh rate",
content: Content::Settings(&[lead(&[item("display.rate.minimum", "Minimum refresh rate", Kind::Opens).from(Source::Own),
item("display.rate.peak", "Peak refresh rate", Kind::Opens).from(Source::Own),
soon("display.rate.apps", "Per-app refresh rate config").detail("Configure refresh rate individually for each app"),
item("display.rate.extreme", "Extreme refresh rate", Kind::Toggle(false)).detail("Force highest refresh rate for all apps").larks("display.extremeRefreshRate")])]),
},
),
(
"gestures",
Page {
id: "gestures.doublepower",
title: "Double-press power button",
icon: Icon::Gestures,
summary: "Open the camera with the power button",
content: Content::Settings(&[lead(&[item("gestures.doublepower.use", "Use double-press", Kind::Toggle(false)).larks("buttons.doublePressCamera")]),
section("Double-press power button to open", &[item("gestures.doublepower.camera", "Camera", Kind::Toggle(true)).from(Source::Own).only("gestures.doublepower.use", &[1]),
soon_switch("gestures.doublepower.wallet", "Wallet", false)])]),
},
),
(
"gestures",
Page {
id: "gestures.holdpower",
title: "Press and hold power button",
icon: Icon::Gestures,
summary: "What the held power button opens",
content: Content::Settings(&[section("Press and hold the power button to access", &[item("gestures.holdpower.menu", "Power menu", Kind::Toggle(true)).from(Source::Own),
soon_switch("gestures.holdpower.assistant", "Digital assistant", false)])]),
},
),
(
"display",
Page {
id: "display.timeout",
title: "Screen timeout",
icon: Icon::Display,
summary: "When the idle screen turns off",
content: Content::Settings(&[lead(&[soon_switch("display.timeout.attention", "Screen attention", false).detail("Prevents your screen from turning off if you're looking at it")])]),
},
),
(
"display",
Page {
id: "display.livedisplay",
title: "LiveDisplay",
icon: Icon::Display,
summary: "Reading mode and color calibration",
content: Content::Settings(&[lead(&[item("display.livedisplay.reading", "Reading mode", Kind::Toggle(false)).detail("Grayscale mode for long-term reading").larks("display.readingMode")]),
section("Advanced", &[item("display.livedisplay.calibration", "Color calibration", Kind::Opens).detail("Calibrate on-screen colors")])]),
},
),
(
"display",
Page {
id: "display.fullscreen",
title: "Full screen apps",
icon: Icon::Apps,
summary: "Android apps that fill the whole screen",
content: Content::FullScreen,
},
),
(
"display",
Page {
id: "display.dim",
title: "Extra dim",
icon: Icon::Display,
summary: "Dim screen beyond the minimum brightness",
content: Content::Settings(&[lead(&[item("display.dim.use", "Make screen extra dim", Kind::Toggle(false)).larks("display.extraDim")]),
section("Options", &[item("display.dim.intensity", "Intensity", Kind::Slider(8.0 / 13.0))
.from(Source::Range("display.extraDimStrength", 90.0, 25.0)).only("display.dim.use", &[1]),
item("display.dim.keep", "Keep on after device restarts", Kind::Toggle(false)).larks("display.extraDimPersist").only("display.dim.use", &[1]),
soon_switch("display.dim.shortcut", "Extra dim shortcut", false).detail("Off")])]),
},
),
(
"display",
Page {
id: "display.saver",
title: "Screen saver",
icon: Icon::Display,
summary: "What the screen shows while the phone charges",
content: Content::Settings(&[lead(&[item("display.saver.use", "Use screen saver", Kind::Toggle(false)).larks("display.screenSaver")]),
lead(&[soon("display.saver.when", "When to show").detail("While charging")]),
lead(&[soon_switch("display.saver.lowlight", "Low light mode", true).detail("On/Low light clock will show when your environment is dark")])]),
},
),
(
"display",
Page {
id: "display.size",
title: "Display size and text",
icon: Icon::Display,
summary: "Font size, display size, bold text, outline text",
content: Content::Settings(&[section("Size options", &[item("display.size.font", "Font size", Kind::Choice(FONT_SIZES, 1))
.from(Source::Numbers("display.fontSize", &[85, 100, 115, 130, 150, 180, 200])).detail("Make text bigger or smaller"),
item("display.size.scale", "Display size", Kind::Choice(DISPLAY_SIZES, 2)).from(Source::Own).detail("Make Larks and Linux apps bigger or smaller"),
item("display.size.android", "Android apps", Kind::Choice(ANDROID_SIZES, 1)).from(Source::Own).detail("Make Android apps bigger or smaller. Open ones may restart.")]),
section("Style options", &[item("display.size.bold", "Bold text", Kind::Toggle(false)).larks("display.boldText"),
soon_switch("display.size.outline", "Outline text", false).detail("Add a black or white background around text to increase the contrast")])]),
},
),
(
"display",
Page {
id: "display.contrast",
title: "Color contrast",
icon: Icon::Display,
summary: "Default, medium or high contrast",
content: Content::Settings(&[lead(&[item("display.contrast.level", "Color contrast", Kind::Choice(CONTRASTS, 0)).from(Source::Own)]),
lead(&[soon_switch("display.contrast.outline", "Outline text", false).detail("Add a black or white background around text to increase the contrast")])]),
},
),
(
"sound",
Page {
id: "sound.charging",
title: "Charging sounds",
icon: Icon::MainSound,
summary: "Sound and vibration when charging starts",
content: Content::Settings(&[lead(&[item("sound.charging.use", "Enable charging sounds", Kind::Toggle(true)).detail("Play a sound when you connect a power source").larks("sound.chargingSounds"),
item("sound.charging.vibrate", "Vibrate", Kind::Toggle(true)).larks("sound.chargingVibration").only("sound.charging.use", &[1])]),
section("Notification sounds", &[soon("sound.charging.wired", "Wired charging").detail("ChargingStarted")])]),
},
),
(
"accessibility",
Page {
id: "accessibility.system",
title: "System controls",
icon: Icon::AccessControls,
summary: "Navigation mode, auto-rotate",
content: Content::Settings(&[lead(&[link("accessibility.system.navigation", "Navigation mode", "navigation").detail("Gesture navigation"),
soon("accessibility.system.onehanded", "One-handed mode").detail("Off"),
soon_switch("accessibility.system.endcall", "Power button ends call", false),
item("accessibility.system.rotate", "Auto-rotate screen", Kind::Toggle(true)).from(Source::Own)])]),
},
),
(
"themes",
Page {
            id: "themes.monet",
            title: "Color Customization",
            icon: Icon::Palette,
            summary: "Customize Android's built-in theme engine",
            content: Content::Settings(&[
                section(
                    "Color Settings",
                    &[
                        item(
                            "themes.monet.wallpaper",
                            "Use Wallpaper Colors",
                            Kind::Toggle(true),
                        )
                        .detail("Extract colors from your wallpaper")
                        .from(Source::Own),
                        item(
                            "themes.monet.source",
                            "Wallpaper",
                            Kind::Choice(&["Home screen", "Lock screen"], 0),
                        )
                        .from(Source::Words(
                            "appearance.accentSource",
                            &["wallpaper", "lockWallpaper"],
                        ))
                        .only("themes.monet.wallpaper", &[1]),
                        item(
                            "themes.monet.seed",
                            "Custom Seed Color",
                            Kind::Color(0xff1b_6ef3),
                        )
                        .from(Source::Color("appearance.customAccentColor")),
                        item("themes.monet.pick", "Pick from Wallpaper", Kind::Opens)
                            .detail("Extract color from your current wallpaper"),
                        item(
                            "themes.monet.style",
                            "Theme Style",
                            Kind::Choice(&crate::settings::STYLE_NAMES, 0),
                        )
                        .from(Source::Words(
                            "appearance.paletteStyle",
                            &crate::settings::STYLES,
                        ))
                        .only("themes.monet.fidelity", &[0]),
                    ],
                ),
                section(
                    "Advanced Settings",
                    &[
                        item(
                            "themes.monet.fidelity",
                            "Color Fidelity",
                            Kind::Toggle(false),
                        )
                        .detail("Preserve the original seed color more accurately")
                        .larks("appearance.paletteFidelity"),
                        item(
                            "themes.monet.contrast",
                            "Contrast Level",
                            Kind::Slider(0.5),
                        )
                        .from(Source::Range("appearance.paletteContrast", -1.0, 1.0)),
soon_switch("themes.monet.secondary", "Enable secondary seed", false).detail("Drive secondary and tertiary palettes from a separate seed color for two-tone theming."),
item("themes.monet.chroma1", "Primary chroma", Kind::Slider(0.5)).fixed(),
item("themes.monet.chroma2", "Secondary chroma", Kind::Slider(0.5)).fixed(),
item("themes.monet.chroma3", "Tertiary chroma", Kind::Slider(0.5)).fixed(),
item("themes.monet.chroma4", "Neutral chroma", Kind::Slider(0.5)).fixed(),
item("themes.monet.chroma5", "Neutral variant chroma", Kind::Slider(0.5)).fixed(),
item("themes.monet.hue", "Hue rotation", Kind::Slider(0.5)).fixed().detail("Rotate the seed color hue"),
item("themes.monet.biaslight", "Lightness bias (light mode)", Kind::Slider(0.5)).fixed(),
item("themes.monet.biasdark", "Lightness bias (dark mode)", Kind::Slider(0.5)).fixed(),
                    ],
                ),
            ]),
        },
),
(
"display",
Page {
            id: "display.adaptive",
            title: "Adaptive brightness",
            icon: Icon::Light,
            summary: "Brightness from the light around",
            content: Content::Settings(&[lead(&[
                item(
                    "display.adaptive.use",
                    "Use adaptive brightness",
                    Kind::Toggle(false),
                )
                .larks("display.adaptiveBrightness"),
                item(
                    "display.adaptive.oneshot",
                    "One shot auto-brightness",
                    Kind::Toggle(false),
                )
                .detail("Brightness adjustment will only occur at the moment the screen is turned on")
                .larks("display.adaptiveOneShot")
                .only("display.adaptive.use", &[1]),
            ])]),
        },
),
(
"display",
Page {
            id: "display.dark",
            title: "Dark theme",
            icon: Icon::Moon,
            summary: "Dark background, schedule",
            content: Content::Settings(&[lead(&[item("display.dark.use", "Use Dark theme", Kind::Toggle(true))
.detail("Use a dark background to reduce battery usage and make your screen more comfortable to view. Your theme will change if you have a schedule, when the screen is off.")
.from(Source::Own)]),
section("Options", &[item("display.dark.standard", "Standard", Kind::Toggle(true)).from(Source::Own).detail("Turns on Dark theme for your device and apps that support Dark theme"),
soon_switch("display.dark.expanded", "Expanded", false).detail("Automatically applies Dark theme to most apps that don't support it, helping to improve accessibility."),
soon_switch("display.dark.black", "Pure black", false).detail("Pure black background for dark theme")]),
section("Timing", &[item("display.dark.schedule", "Schedule", Kind::Choice(SCHEDULES, 0))
                            .from(Source::Words("display.darkSchedule", SCHEDULE_WORDS)),
                        item("display.dark.start", "Start time", Kind::Opens)
                            .from(Source::Own)
                            .only("display.dark.schedule", &[1]),
                        item("display.dark.end", "End time", Kind::Opens)
                            .from(Source::Own)
                            .only("display.dark.schedule", &[1]),])]),
        },
),
(
"display",
Page {
            id: "display.nightlight",
            title: "Night Light",
            icon: Icon::Moon,
            summary: "Warmer colors at night",
            content: Content::Settings(&[lead(&[item("display.nightlight.use", "Use Night Light", Kind::Toggle(false))
.detail("Night Light tints your screen amber. This makes it easier to look at your screen or read in dim light, and may help you fall asleep more easily.")
.larks("display.nightLight"),
item(
                            "display.nightlight.schedule",
                            "Schedule",
                            Kind::Choice(SCHEDULES, 0),
                        )
                        .from(Source::Words("display.nightLightSchedule", SCHEDULE_WORDS)),
                        item("display.nightlight.start", "Start time", Kind::Opens)
                            .from(Source::Own)
                            .only("display.nightlight.schedule", &[1]),
                        item("display.nightlight.end", "End time", Kind::Opens)
                            .from(Source::Own)
                            .only("display.nightlight.schedule", &[1]),
item("display.nightlight.intensity", "Intensity", Kind::Slider(0.829))
.from(Source::Range("display.nightLightIntensity", 0.0, 1.0))
.only("display.nightlight.use", &[1])])]),
        },
),
(
"notifications",
Page {
            id: "notifications.apps",
            title: "App notifications",
            icon: Icon::Bell,
            summary: "Control notifications from individual apps",
            content: Content::AppNotifications,
        },
),
(
"notifications",
Page {
            id: "notifications.history",
            title: "Notification history",
            icon: Icon::Bell,
            summary: "Notifications from the last 24 hours",
            content: Content::History(&[lead(&[item(
                "notifications.history.use",
                "Use notification history",
                Kind::Toggle(false),
            )
            .detail("Turning it off deletes the history")
            .larks("notifications.history")])]),
        },
),
(
"sound",
Page {
            id: "sound.vibration",
            title: "Vibration and haptics",
            icon: Icon::Vibrate,
            summary: "Calls, notifications, touch",
            content: Content::Settings(&[
                lead(&[
                    item(
                        "sound.vibration.use",
                        "Use vibration and haptics",
                        Kind::Toggle(true),
                    )
                    .larks("sound.vibration"),
                ]),
                section(
                    "Calls",
                    &[
                        item("sound.vibration.ring", "Ring vibration", Kind::Toggle(true))
                            .larks("sound.ringVibration")
                            .only("sound.vibration.use", &[1]),
soon_switch("sound.vibration.ramp", "Vibrate first, then ring gradually", false),
                        item(
                            "sound.vibration.pattern",
                            "Ringtone vibration pattern",
                            Kind::Choice(
                                &[
                                    "Dzzz-dzzz",
                                    "Dzzz-da",
                                    "Mm-mm-mm",
                                    "Da-da-dzzz",
                                    "Da-dzzz-da",
                                    "Custom",
                                ],
                                0,
                            ),
                        )
                        .from(Source::Words(
                            "sound.ringPattern",
                            &[
                                "dzzz-dzzz",
                                "dzzz-da",
                                "mm-mm-mm",
                                "da-da-dzzz",
                                "da-dzzz-da",
                                "custom",
                            ],
                        ))
                        .only("sound.vibration.ring", &[1]),
                        item(
                            "sound.vibration.custom1",
                            "First vibration",
                            Kind::Slider(0.0),
                        )
                        .from(Source::Range("sound.ringCustom1", 0.0, 1000.0))
                        .only("sound.vibration.pattern", &[5]),
                        item(
                            "sound.vibration.custom2",
                            "Second vibration",
                            Kind::Slider(0.8),
                        )
                        .from(Source::Range("sound.ringCustom2", 0.0, 1000.0))
                        .only("sound.vibration.pattern", &[5]),
                        item(
                            "sound.vibration.custom3",
                            "Third vibration",
                            Kind::Slider(0.8),
                        )
                        .from(Source::Range("sound.ringCustom3", 0.0, 1000.0))
                        .only("sound.vibration.pattern", &[5]),
                    ],
                ),
                section(
                    "Notifications and alarms",
                    &[item(
                        "sound.vibration.notifications",
                        "Notification vibration",
                        Kind::Toggle(true),
                    )
                    .larks("sound.notificationVibrate")
                    .only("sound.vibration.use", &[1]),
soon_switch("sound.vibration.alarm", "Alarm vibration", true)],
                ),
                section(
                    "Interactive haptics",
                    &[
                        item("sound.vibration.touch", "Touch feedback", Kind::Toggle(true))
                            .larks("sound.touchVibration")
                            .only("sound.vibration.use", &[1]),
soon_switch("sound.vibration.media", "Media vibration", false),
                        item(
                            "sound.vibration.keyboard",
                            "Keyboard vibration",
                            Kind::Toggle(true),
                        )
                        .larks("sound.keyboardVibration")
                        .only("sound.vibration.use", &[1]),
                    ],
                ),
                section(
                    "In-call vibration options",
                    &[
                        item(
                            "sound.vibration.connect",
                            "Vibrate on connect",
                            Kind::Toggle(false),
                        )
                        .larks("sound.vibrateOnConnect")
                        .only("sound.vibration.use", &[1]),
                        item(
                            "sound.vibration.waiting",
                            "Vibrate on call waiting",
                            Kind::Toggle(false),
                        )
                        .larks("sound.vibrateOnCallWaiting")
                        .only("sound.vibration.use", &[1]),
                        item(
                            "sound.vibration.disconnect",
                            "Vibrate on disconnect",
                            Kind::Toggle(false),
                        )
                        .larks("sound.vibrateOnDisconnect")
                        .only("sound.vibration.use", &[1]),
                    ],
                ),
            ]),
        },
),
(
"keyboard",
Page {
            id: "keyboard.languages",
            title: "Languages",
            icon: Icon::Language,
            summary: "Keyboard languages",
            content: Content::KeyboardLanguages,
        },
),
(
"powermenu",
Page {
id: "powermenu.actions",
title: "Power menu actions",
icon: Icon::EvolverPower,
summary: "Choose which actions are displayed",
content: Content::Settings(&[lead(&[item("powermenu.actions.screenshot", "Screenshot", Kind::Toggle(true)).larks("powerMenu.actions.screenshot"),
soon_switch("powermenu.actions.onthego", "On-The-Go mode", false),
item("powermenu.actions.airplane", "Airplane mode", Kind::Toggle(false)).larks("powerMenu.actions.airplane"),
soon_switch("powermenu.actions.users", "Users", false),
item("powermenu.actions.lockdown", "Lockdown", Kind::Toggle(true)).larks("powerMenu.actions.lockdown"),
soon_switch("powermenu.actions.emergency", "Emergency", false),
soon_switch("powermenu.actions.devicecontrols", "Device controls", false)]),
section("Larks", &[item("powermenu.actions.lock", "Lock", Kind::Toggle(true)).larks("powerMenu.actions.lock"),
item("powermenu.actions.torch", "Flashlight", Kind::Toggle(true)).larks("powerMenu.actions.torch"),
item("powermenu.actions.rgb", "RGB lights", Kind::Toggle(true)).larks("powerMenu.actions.rgb_lights")])]),
},
),
(
"statusbar",
Page {
            id: "statusbar.tuner",
            title: "Status bar tuner",
            icon: Icon::Settings,
            summary: "Choose which system icons can be shown",
            // SystemUI's status_bar_prefs.xml, in its order; the hidden ones
            // are in icon_blacklist, rotate and headset hidden until set.
            content: Content::Settings(&[lead(&[
                tuner(
                    "statusbar.tuner.rotate",
                    "Auto-rotate screen",
                    false,
                    "statusBar.iconRotate",
                ),
                tuner(
                    "statusbar.tuner.headset",
                    "Headset",
                    false,
                    "statusBar.iconHeadset",
                ),
                tuner(
                    "statusbar.tuner.firewall",
                    "Firewall",
                    true,
                    "statusBar.iconFirewall",
                ),
                tuner(
                    "statusbar.tuner.work",
                    "Work profile",
                    true,
                    "statusBar.iconManagedProfile",
                ),
                tuner("statusbar.tuner.cast", "Cast", true, "statusBar.iconCast"),
                tuner(
                    "statusbar.tuner.hotspot",
                    "Hotspot",
                    true,
                    "statusBar.iconHotspot",
                ),
                tuner(
                    "statusbar.tuner.bluetooth",
                    "Bluetooth",
                    true,
                    "statusBar.iconBluetooth",
                ),
                tuner("statusbar.tuner.nfc", "NFC", true, "statusBar.iconNfc"),
                tuner(
                    "statusbar.tuner.zen",
                    "Do Not Disturb",
                    true,
                    "statusBar.iconZen",
                ),
                tuner("statusbar.tuner.mute", "Mute", true, "statusBar.iconMute"),
                tuner(
                    "statusbar.tuner.vibrate",
                    "Vibrate",
                    true,
                    "statusBar.iconVolume",
                ),
                tuner("statusbar.tuner.wifi", "Wi-Fi", true, "statusBar.iconWifi"),
                tuner(
                    "statusbar.tuner.ethernet",
                    "Ethernet",
                    true,
                    "statusBar.iconEthernet",
                ),
                tuner(
                    "statusbar.tuner.mobile",
                    "Mobile data",
                    true,
                    "statusBar.iconMobile",
                ),
                tuner(
                    "statusbar.tuner.datasaver",
                    "Data saver",
                    true,
                    "statusBar.iconDataSaver",
                ),
                tuner(
                    "statusbar.tuner.callstrength",
                    "Call strength",
                    true,
                    "statusBar.iconCallStrength",
                ),
                tuner(
                    "statusbar.tuner.airplane",
                    "Airplane mode",
                    true,
                    "statusBar.iconAirplane",
                ),
                tuner(
                    "statusbar.tuner.roaming",
                    "Roaming indicator",
                    true,
                    "statusBar.iconRoaming",
                ),
                tuner(
                    "statusbar.tuner.hdcalling",
                    "HD calling (VoLTE/VoNR)",
                    false,
                    "statusBar.iconHdCalling",
                ),
                tuner(
                    "statusbar.tuner.vowifi",
                    "Wi-Fi calling (VoWiFi)",
                    false,
                    "statusBar.iconVowifi",
                ),
                tuner("statusbar.tuner.vpn", "VPN", true, "statusBar.iconVpn"),
                tuner(
                    "statusbar.tuner.battery",
                    "Battery",
                    true,
                    "statusBar.iconBattery",
                ),
                tuner(
                    "statusbar.tuner.alarm",
                    "Alarm",
                    true,
                    "statusBar.iconAlarmClock",
                ),
                tuner(
                    "statusbar.tuner.clock",
                    "Clock",
                    true,
                    "statusBar.iconClock",
                ),
                tuner(
                    "statusbar.tuner.lowpriority",
                    "Show low-priority notification icons",
                    false,
                    "statusBar.iconLowPriority",
                ),
                tuner(
                    "statusbar.tuner.fourg",
                    "4G icon",
                    false,
                    "statusBar.iconFourG",
                ),
                tuner(
                    "statusbar.tuner.datadisabled",
                    "Data disabled icon",
                    true,
                    "statusBar.iconDataDisabled",
                ),
                tuner(
                    "statusbar.tuner.wifistandard",
                    "WiFi standard",
                    false,
                    "statusBar.iconWifiStandard",
                ),
                tuner(
                    "statusbar.tuner.camera",
                    "Mic and camera privacy indicator",
                    true,
                    "statusBar.iconCameraPrivacy",
                ),
                tuner(
                    "statusbar.tuner.location",
                    "Location privacy indicator",
                    true,
                    "statusBar.iconLocationPrivacy",
                ),
                tuner(
                    "statusbar.tuner.projection",
                    "Media projection privacy indicator",
                    true,
                    "statusBar.iconProjectionPrivacy",
                ),
            ])]),
        },
),
(
"statusbar",
Page {
            id: "statusbar.dynamicbar",
            title: "Dynamic Bar",
            icon: Icon::Settings,
            summary: "Show a dynamic chip in the status bar for live events",
            content: Content::Settings(&[
                lead(&[
                    item("statusbar.dynamicbar.on", "Dynamic Bar", Kind::Toggle(false))
                        .detail("Smart status bar chip for active events like recording, media, timers, and more")
                        .larks("statusBar.dynamicBar"),
                    item("statusbar.dynamicbar.keyguard", "Dynamic Bar on lock screen", Kind::Toggle(true))
                        .detail("Replace the keyguard indication with a Dynamic Bar chip on the lock screen")
                        .larks("statusBar.dynamicBarKeyguard")
                        .only("statusbar.dynamicbar.on", &[1]),
                    item(
                        "statusbar.dynamicbar.keyguardbattery",
                        "Battery info on lock screen",
                        Kind::Choice(&["Never show", "Only when charging", "Always show"], 1),
                    )
                    .from(Source::Numbers("statusBar.dynamicBarKeyguardBattery", &[0, 1, 2]))
                    .only("statusbar.dynamicbar.keyguard", &[1]),
                ]),
                section(
                    "Events",
                    &[
                item("statusbar.dynamicbar.event.audiorecording", "Audio recording", Kind::Toggle(true))
                    .detail("Voice recorder and audio capture")
                    .larks("statusBar.dynamicBarEventAudiorecording")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.media", "Media playback", Kind::Toggle(true))
                    .detail("Now playing music and audio controls")
                    .larks("statusBar.dynamicBarEventMedia")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.call", "Ongoing call", Kind::Toggle(true))
                    .detail("Incoming and active calls")
                    .larks("statusBar.dynamicBarEventCall")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.notification", "Notifications", Kind::Toggle(true))
                    .detail("Incoming notification alerts")
                    .larks("statusBar.dynamicBarEventNotification")
                    .only("statusbar.dynamicbar.on", &[1]),
                item(
                    "statusbar.dynamicbar.compact",
                    "Compact notifications",
                    Kind::Toggle(true),
                )
                .detail("Show notifications as a small chip first; tap to expand")
                .larks("statusBar.dynamicBarCompactNotifications")
                .only("statusbar.dynamicbar.event.notification", &[1]),
                item("statusbar.dynamicbar.event.timer", "Timer", Kind::Toggle(true))
                    .detail("Countdown timer from the Clock app")
                    .larks("statusBar.dynamicBarEventTimer")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.stopwatch", "Stopwatch", Kind::Toggle(true))
                    .detail("Running stopwatch from the Clock app")
                    .larks("statusBar.dynamicBarEventStopwatch")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.alarm", "Alarm", Kind::Toggle(true))
                    .detail("Ringing and upcoming alarms")
                    .larks("statusBar.dynamicBarEventAlarm")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.charging", "Charging started", Kind::Toggle(true))
                    .detail("Battery level when plugged in")
                    .larks("statusBar.dynamicBarEventCharging")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.bluetooth", "Bluetooth", Kind::Toggle(true))
                    .detail("Device connection status")
                    .larks("statusBar.dynamicBarEventBluetooth")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.hotspot", "Hotspot", Kind::Toggle(true))
                    .detail("Mobile hotspot active indicator")
                    .larks("statusBar.dynamicBarEventHotspot")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.ringer", "Ringer mode", Kind::Toggle(true))
                    .detail("Silent, vibrate, and ring mode changes")
                    .larks("statusBar.dynamicBarEventRinger")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.vpn", "VPN", Kind::Toggle(true))
                    .detail("Active VPN connection indicator")
                    .larks("statusBar.dynamicBarEventVpn")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.clipboard", "Clipboard", Kind::Toggle(true))
                    .detail("Copied text and image preview")
                    .larks("statusBar.dynamicBarEventClipboard")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.torch", "Flashlight", Kind::Toggle(true))
                    .detail("Flashlight toggle and brightness")
                    .larks("statusBar.dynamicBarEventTorch")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.promoted", "Ongoing activities", Kind::Toggle(true))
                    .detail("Navigation, deliveries, and other live activities")
                    .larks("statusBar.dynamicBarEventPromoted")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.sports", "Sports", Kind::Toggle(true))
                    .detail("Live scores and game updates")
                    .larks("statusBar.dynamicBarEventSports")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.appswitch", "Recent app switch", Kind::Toggle(true))
                    .detail("Show chip when switching between recent apps")
                    .larks("statusBar.dynamicBarEventAppswitch")
                    .only("statusbar.dynamicbar.on", &[1]),
                item("statusbar.dynamicbar.event.biometric", "Biometric unlock", Kind::Toggle(true))
                    .detail("Show chip on fingerprint or face unlock")
                    .larks("statusBar.dynamicBarEventBiometric")
                    .only("statusbar.dynamicbar.on", &[1]),
                    ],
                ),
                section(
                    "About Dynamic Bar",
                    &[item("statusbar.dynamicbar.about", "Dynamic Bar", Kind::Info(""))
                        .detail("Dynamic Bar transforms your status bar into an interactive hub. Chips appear and animate based on system events, giving you at-a-glance info without interrupting your workflow.\n\nEach event type has its own accent color and expanded card with quick actions.")],
                ),
            ]),
        },
),
(
"statusbar",
Page {
            id: "statusbar.traffic",
            title: "Network traffic monitor",
            icon: Icon::Settings,
            summary: "Display and customize current network traffic levels",
            content: Content::Settings(&[lead(&[
                item(
                    "statusbar.traffic.on",
                    "Network traffic monitor",
                    Kind::Toggle(false),
                )
                .detail("Display and customize current network traffic levels")
                .larks("statusBar.networkTraffic"),
                item(
                    "statusbar.traffic.mode",
                    "Display mode",
                    Kind::Choice(&["Upload and download", "Upload only", "Download only"], 0),
                )
                .from(Source::Numbers("statusBar.networkTrafficMode", &[0, 1, 2]))
                .only("statusbar.traffic.on", &[1]),
                item(
                    "statusbar.traffic.autohide",
                    "Auto-hide",
                    Kind::Toggle(true),
                )
                .detail("Hide the traffic monitor when inactive")
                .larks("statusBar.networkTrafficAutoHide")
                .only("statusbar.traffic.on", &[1]),
                item(
                    "statusbar.traffic.threshold",
                    "Inactivity threshold",
                    Kind::Slider(0.0),
                )
                .from(Source::Range(
                    "statusBar.networkTrafficThreshold",
                    0.0,
                    10000.0,
                ))
                .only("statusbar.traffic.autohide", &[1]),
                item(
                    "statusbar.traffic.interval",
                    "Refresh interval",
                    Kind::Slider(1.0 / 9.0),
                )
                .detail("How often the speed measurement is updated")
                .from(Source::Range("statusBar.networkTrafficInterval", 1.0, 10.0))
                .only("statusbar.traffic.on", &[1]),
                item(
                    "statusbar.traffic.units",
                    "Measurement units",
                    Kind::Choice(&["Bits per second (b/s)", "Bytes per second (B/s)"], 1),
                )
                .from(Source::Numbers("statusBar.networkTrafficUnits", &[0, 1]))
                .only("statusbar.traffic.on", &[1]),
                item(
                    "statusbar.traffic.hidearrows",
                    "Hide arrows",
                    Kind::Toggle(false),
                )
                .detail("Hide the network traffic indicator arrows")
                .larks("statusBar.networkTrafficHideArrows")
                .only("statusbar.traffic.on", &[1]),
            ])]),
        },
),
(
"statusbar",
Page {
            id: "statusbar.cutout",
            title: "Cutout progress ring",
            icon: Icon::Settings,
            summary: "Show a progress ring around the camera cutout",
            content: Content::Settings(&[
lead(&[item("statusbar.cutout.on", "Cutout progress ring", Kind::Toggle(false)).detail("Show a progress ring around the camera cutout").larks("statusBar.cutoutProgress"),
item("statusbar.cutout.colormode", "Ring color mode", Kind::Choice(&["Accent", "Rainbow", "Custom"], 0)).from(Source::Numbers("statusBar.cutoutRingColorMode", &[0, 1, 2])).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.color", "Ring color", Kind::Color(0xff2196f3)).from(Source::Color("statusBar.cutoutRingColor")).only("statusbar.cutout.colormode", &[2]),
item("statusbar.cutout.errorcolor", "Error color", Kind::Color(0xfff44336)).from(Source::Color("statusBar.cutoutErrorColor")).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.flashcolor", "Finish flash color", Kind::Color(0xffffffff)).from(Source::Color("statusBar.cutoutFlashColor")).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.opacity", "Ring opacity", Kind::Slider(0.9)).from(Source::Range("statusBar.cutoutOpacity", 0.0, 100.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.stroke", "Stroke width", Kind::Slider(0.2)).from(Source::Range("statusBar.cutoutStrokeWidth", 5.0, 80.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.gap", "Ring gap", Kind::Slider(0.16)).from(Source::Range("statusBar.cutoutRingGap", 1000.0, 2000.0)).only("statusbar.cutout.on", &[1])]),
section("Battery ring", &[item("statusbar.cutout.battery", "Battery indicator ring", Kind::Toggle(false)).detail("Show battery level as a ring around the cutout when charging or fully charged").larks("statusBar.cutoutBatteryRing").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.charging", "Charging ring", Kind::Toggle(true)).detail("Show battery level as a ring around the cutout while charging").larks("statusBar.cutoutChargingRing").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.pulse", "Charging pulse", Kind::Toggle(true)).detail("Animate a repeating pulse from the center outward while charging").larks("statusBar.cutoutChargingPulse").only("statusbar.cutout.charging", &[1])]),
section("Music ring", &[item("statusbar.cutout.music", "Music ring", Kind::Toggle(false)).detail("Show a visualizer ring tracking media playback progress").larks("statusBar.cutoutMusicRing").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.musiccolor", "Color mode", Kind::Choice(&["Album icon color", "System accent", "Album art", "Custom color"], 0)).from(Source::Numbers("statusBar.cutoutMusicColorMode", &[0, 1, 2, 3])).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.musiccustom", "Custom color", Kind::Color(0xff9c27b0)).from(Source::Color("statusBar.cutoutMusicColor")).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.musicopacity", "Ring opacity", Kind::Slider(0.85)).from(Source::Range("statusBar.cutoutMusicOpacity", 0.0, 100.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.musicstroke", "Stroke width", Kind::Slider(0.2)).from(Source::Range("statusBar.cutoutMusicStrokeWidth", 5.0, 80.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.musicclockwise", "Clockwise direction", Kind::Toggle(true)).larks("statusBar.cutoutMusicClockwise").only("statusbar.cutout.on", &[1])]),
section("Behavior", &[item("statusbar.cutout.clockwise", "Clockwise direction", Kind::Toggle(true)).detail("Fill the ring clockwise; disable for counter-clockwise").larks("statusBar.cutoutClockwise").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.mintime", "Minimum display time", Kind::Toggle(true)).detail("Keep the ring visible for a minimum duration so brief downloads don't flash").larks("statusBar.cutoutMinimumTime").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.minms", "Minimum duration", Kind::Slider(0.137931)).from(Source::Range("statusBar.cutoutMinimumMs", 100.0, 3000.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.easing", "Progress easing", Kind::Choice(&["Linear", "Accelerate", "Decelerate", "Ease in\u{2013}out"], 0)).from(Source::Numbers("statusBar.cutoutEasing", &[0, 1, 2, 3])).only("statusbar.cutout.on", &[1])]),
section("Background ring", &[item("statusbar.cutout.bgring", "Show background ring", Kind::Toggle(true)).detail("Draw a faint full ring behind the progress arc").larks("statusBar.cutoutBgRing").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.bgcolor", "Background ring color", Kind::Color(0xff808080)).from(Source::Color("statusBar.cutoutBgRingColor")).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.bgopacity", "Background ring opacity", Kind::Slider(0.3)).from(Source::Range("statusBar.cutoutBgRingOpacity", 0.0, 100.0)).only("statusbar.cutout.on", &[1])]),
section("Glow effect", &[item("statusbar.cutout.glow", "Glow effect", Kind::Toggle(false)).detail("Add a halo around the progress ring").larks("statusBar.cutoutGlow").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.glowradius", "Glow radius", Kind::Slider(0.214286)).from(Source::Range("statusBar.cutoutGlowRadius", 10.0, 150.0)).only("statusbar.cutout.on", &[1])]),
section("Finish animation", &[item("statusbar.cutout.finish", "Finish animation style", Kind::Choice(&["Pop", "Segmented cascade", "Snap (instant)"], 0)).from(Source::Numbers("statusBar.cutoutFinishStyle", &[0, 1, 2])).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.hold", "Hold duration", Kind::Slider(0.25)).from(Source::Range("statusBar.cutoutFinishHoldMs", 0.0, 2000.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.exit", "Exit duration", Kind::Slider(0.25)).from(Source::Range("statusBar.cutoutFinishExitMs", 0.0, 2000.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.flash", "Flash on finish", Kind::Toggle(true)).detail("Briefly flash the ring with the finish color when complete").larks("statusBar.cutoutFinishFlash").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.finishpulse", "Completion pulse", Kind::Toggle(true)).detail("Brief brightness pulse before the finish animation").larks("statusBar.cutoutFinishPulse").only("statusbar.cutout.on", &[1])]),
section("Ring geometry", &[item("statusbar.cutout.pill", "Pill mode", Kind::Toggle(false)).detail("Use a pill-shaped path for elongated cutouts").larks("statusBar.cutoutPill").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.scalex", "Horizontal scale", Kind::Slider(0.2)).from(Source::Range("statusBar.cutoutScaleX", 500.0, 3000.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.scaley", "Vertical scale", Kind::Slider(0.2)).from(Source::Range("statusBar.cutoutScaleY", 500.0, 3000.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.offsetx", "Horizontal offset", Kind::Slider(0.5)).from(Source::Range("statusBar.cutoutOffsetX", -200.0, 200.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.offsety", "Vertical offset", Kind::Slider(0.5)).from(Source::Range("statusBar.cutoutOffsetY", -200.0, 200.0)).only("statusbar.cutout.on", &[1])]),
section("Labels", &[item("statusbar.cutout.percent", "Show percentage", Kind::Toggle(false)).detail("Display download progress as a percentage").larks("statusBar.cutoutShowPercent").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.percentsize", "Percentage text size", Kind::Slider(0.142857)).from(Source::Range("statusBar.cutoutPercentSize", 60.0, 200.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.percentbold", "Bold percentage", Kind::Toggle(true)).larks("statusBar.cutoutPercentBold").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.percentplace", "Percentage position", Kind::Choice(&["Right", "Left", "Top", "Bottom", "Top right", "Top left", "Bottom right", "Bottom left"], 0)).from(Source::Numbers("statusBar.cutoutPercentPosition", &[0, 1, 2, 3, 4, 5, 6, 7])).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.filename", "Show filename", Kind::Toggle(false)).detail("Display the name of the file being downloaded").larks("statusBar.cutoutShowFilename").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.filenamesize", "Filename text size", Kind::Slider(0.153846)).from(Source::Range("statusBar.cutoutFilenameSize", 50.0, 180.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.filenamebold", "Bold filename", Kind::Toggle(false)).larks("statusBar.cutoutFilenameBold").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.filenameplace", "Filename position", Kind::Choice(&["Right", "Left", "Top", "Bottom", "Top right", "Top left", "Bottom right", "Bottom left"], 4)).from(Source::Numbers("statusBar.cutoutFilenamePosition", &[0, 1, 2, 3, 4, 5, 6, 7])).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.filenamelength", "Max filename length", Kind::Slider(0.272727)).from(Source::Range("statusBar.cutoutFilenameLength", 5.0, 60.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.filenamecut", "Filename truncation", Kind::Choice(&["Middle", "Start", "End"], 0)).from(Source::Numbers("statusBar.cutoutFilenameTruncation", &[0, 1, 2])).only("statusbar.cutout.on", &[1])]),
section("Download count badge", &[item("statusbar.cutout.badge", "Show download count badge", Kind::Toggle(false)).detail("Show a badge with the number of active downloads").larks("statusBar.cutoutBadge").only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.badgesize", "Badge text size", Kind::Slider(0.333333)).from(Source::Range("statusBar.cutoutBadgeSize", 60.0, 180.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.badgex", "Badge horizontal offset", Kind::Slider(0.5)).from(Source::Range("statusBar.cutoutBadgeOffsetX", -100.0, 100.0)).only("statusbar.cutout.on", &[1]),
item("statusbar.cutout.badgey", "Badge vertical offset", Kind::Slider(0.5)).from(Source::Range("statusBar.cutoutBadgeOffsetY", -100.0, 100.0)).only("statusbar.cutout.on", &[1])]),
            ]),
        },
),
(
"statusbar",
Page {
            id: "statusbar.batterybar",
            title: "Battery bar",
            icon: Icon::Settings,
            summary: "Display and customize a battery bar above the status bar",
            content: Content::Settings(&[lead(&[
                item(
                    "statusbar.batterybar.on",
                    "Battery bar",
                    Kind::Toggle(false),
                )
                .detail("Display and customize a battery bar above the status bar")
                .larks("statusBar.batteryBar"),
                item(
                    "statusbar.batterybar.thickness",
                    "Thickness",
                    Kind::Slider(1.0 / 3.0),
                )
                .from(Source::Range("statusBar.batteryBarThickness", 1.0, 4.0))
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.style",
                    "Alignment",
                    Kind::Choice(&["Regular", "Center mirrored", "Reversed"], 0),
                )
                .from(Source::Numbers("statusBar.batteryBarStyle", &[0, 1, 2]))
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.blend",
                    "Blend colors",
                    Kind::Toggle(true),
                )
                .detail("Blend colors based on battery percentage")
                .larks("statusBar.batteryBarBlend")
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.reverse",
                    "Reverse color direction",
                    Kind::Toggle(false),
                )
                .detail("Full \u{2192} empty: red \u{2190} green \u{2190} blue \u{2190} red")
                .larks("statusBar.batteryBarBlendReverse")
                .only("statusbar.batterybar.blend", &[1]),
                item(
                    "statusbar.batterybar.color",
                    "Bar color",
                    Kind::Color(0xff76c124),
                )
                .from(Source::Color("statusBar.batteryBarColor"))
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.lowcolor",
                    "Low battery color",
                    Kind::Color(0xfff90028),
                )
                .from(Source::Color("statusBar.batteryBarLowColor"))
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.animate",
                    "Charging animation",
                    Kind::Toggle(true),
                )
                .larks("statusBar.batteryBarAnimate")
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.animatecolor",
                    "Charging animation color",
                    Kind::Color(0xffff2200),
                )
                .from(Source::Color("statusBar.batteryBarAnimateColor"))
                .only("statusbar.batterybar.animate", &[1]),
                item(
                    "statusbar.batterybar.usecharging",
                    "Custom charging color",
                    Kind::Toggle(true),
                )
                .larks("statusBar.batteryBarUseChargingColor")
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.chargingcolor",
                    "Charging color",
                    Kind::Color(0xffffc90f),
                )
                .from(Source::Color("statusBar.batteryBarChargingColor"))
                .only("statusbar.batterybar.usecharging", &[1]),
                item(
                    "statusbar.batterybar.gradient",
                    "Use gradient color",
                    Kind::Toggle(false),
                )
                .detail("Use a gradient scaled to battery level")
                .larks("statusBar.batteryBarGradient")
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.gradientlow",
                    "Low level color",
                    Kind::Color(0xffff4400),
                )
                .from(Source::Color("statusBar.batteryBarGradientLow"))
                .only("statusbar.batterybar.gradient", &[1]),
                item(
                    "statusbar.batterybar.gradienthigh",
                    "High level color",
                    Kind::Color(0xff99cc00),
                )
                .from(Source::Color("statusBar.batteryBarGradientHigh"))
                .only("statusbar.batterybar.gradient", &[1]),
            ])]),
        },
),
(
"quicksettings",
Page {
            id: "quicksettings.header",
            title: "Header image",
            icon: Icon::Settings,
            summary: "Select a background image for quick settings",
            content: Content::Settings(&[lead(&[
                item("quicksettings.header.on", "Header image", Kind::Toggle(false))
                    .detail("Select a background image for quick settings")
                    .larks("quickSettings.headerImage"),
soon("quicksettings.header.provider", "Header provider").detail("Image collection"),
soon("quicksettings.header.browse", "Browse installed headers").detail("Browse all available header collections"),
                item("quicksettings.header.image", "Select image", Kind::Opens)
                    .detail("Select a custom image from your files")
                    .only("quicksettings.header.on", &[1]),
                item(
                    "quicksettings.header.height",
                    "Header image height",
                    Kind::Slider(0.42),
                )
                .detail("Adjust the header image size")
                .from(Source::Range("quickSettings.headerImageHeight", 100.0, 200.0))
                .only("quicksettings.header.on", &[1]),
                item(
                    "quicksettings.header.shadow",
                    "Header image shadow",
                    Kind::Slider(0.0),
                )
                .detail("Improve visibility on bright images")
                .from(Source::Range("quickSettings.headerImageShadow", 0.0, 200.0))
                .only("quicksettings.header.on", &[1]),
            ])]),
        },
),
(
"quicksettings",
Page {
            id: "quicksettings.columns",
            title: "Columns & rows",
            icon: Icon::Gridlines,
            summary: "Customize QS columns and rows",
            content: Content::Settings(&[lead(&[
                item(
                    "quicksettings.columns.portrait",
                    "Columns (portrait)",
                    Kind::Slider(0.5),
                )
                .from(Source::Range("quickSettings.columnsPortrait", 2.0, 6.0)),
                item(
                    "quicksettings.columns.landscape",
                    "Columns (landscape)",
                    Kind::Slider(0.5),
                )
                .from(Source::Range("quickSettings.columnsLandscape", 2.0, 6.0)),
                item(
                    "quicksettings.columns.rows.portrait",
                    "Rows (portrait)",
                    Kind::Slider(0.67),
                )
                .from(Source::Range("quickSettings.rowsPortrait", 2.0, 5.0)),
                item(
                    "quicksettings.columns.rows.landscape",
                    "Rows (landscape)",
                    Kind::Slider(0.5),
                )
                .from(Source::Range("quickSettings.rowsLandscape", 1.0, 3.0)),
                item(
                    "quicksettings.columns.qqsrows.portrait",
                    "Quick QS rows (portrait)",
                    Kind::Slider(0.5),
                )
                .from(Source::Range("quickSettings.quickRowsPortrait", 1.0, 3.0)),
            ])]),
        },
),
(
"lockscreen",
Page {
            id: "lockscreen.nowplaying",
            title: "Now Playing",
            icon: Icon::Speaker,
            summary: "Currently playing music on the lock screen",
            content: Content::Settings(&[lead(&[
                item("lockscreen.nowplaying.on", "Now Playing", Kind::Toggle(false))
                    .detail("Show currently playing music info on the lock screen and AOD")
                    .larks("lockScreen.nowPlaying"),
                item("lockscreen.nowplaying.aod", "Show on AOD", Kind::Toggle(true))
                    .detail("Show currently playing track on always-on display")
                    .larks("lockScreen.nowPlayingAod")
                    .only("lockscreen.nowplaying.on", &[1]),
            ])]),
        },
),
(
"lockscreen",
Page {
            id: "lockscreen.mediaart",
            title: "Media cover art",
            icon: Icon::Photos,
            summary: "Album artwork on the lock screen",
            content: Content::Settings(&[lead(&[
                item("lockscreen.mediaart.on", "Media cover art", Kind::Toggle(false))
                    .detail("Display media cover art when available")
                    .larks("lockScreen.mediaArt"),
                item("lockscreen.mediaart.aod", "Show on AOD", Kind::Toggle(false))
                    .detail("Display media artwork on always-on display")
                    .larks("lockScreen.mediaArtAod")
                    .only("lockscreen.mediaart.on", &[1]),
                item("lockscreen.mediaart.aoddim", "AOD brightness", Kind::Slider(0.35))
                    .from(Source::Range("lockScreen.mediaArtAodDim", 0.0, 100.0))
                    .only("lockscreen.mediaart.aod", &[1]),
                item(
                    "lockscreen.mediaart.filter",
                    "Cover art filter",
                    Kind::Choice(
                        &["None", "Blur", "Grayscale", "Sepia", "Tint", "Invert", "Grayscale + blur"],
                        1,
                    ),
                )
                .from(Source::Numbers("lockScreen.mediaArtFilter", &[0, 1, 2, 3, 4, 5, 6]))
                .only("lockscreen.mediaart.on", &[1]),
                item("lockscreen.mediaart.fade", "Cover art fade level", Kind::Slider(0.4))
                    .detail("Set the fade level for media cover art")
                    .from(Source::Range("lockScreen.mediaArtFade", 0.0, 100.0))
                    .only("lockscreen.mediaart.on", &[1]),
                item("lockscreen.mediaart.blur", "Cover art blur level", Kind::Slider(0.45))
                    .detail("Blur intensity when blur filter is applied")
                    .from(Source::Range("lockScreen.mediaArtBlur", 0.0, 200.0))
                    .only("lockscreen.mediaart.on", &[1]),
            ])]),
        },
),
(
"evolver.lockscreen",
Page {
            id: "lockscreen.charginganimation",
            title: "Charging animation",
            icon: Icon::Battery,
            summary: "Visual charging effects on lock screen and AOD",
            content: Content::Settings(&[
                lead(&[
                    item("lockscreen.charginganimation.on", "Charging animation", Kind::Toggle(false))
                        .detail("Show visual effects when charging on the lock screen or AOD")
                        .larks("lockScreen.chargingAnimation"),
                    item(
                        "lockscreen.charginganimation.style",
                        "Effect type",
                        Kind::Choice(
                            &[
                                "Bubble Stream",
                                "Neon glow spray",
                                "Beam effects",
                                "Plasma effect",
                                "Quantum Sparks",
                                "Nebula Diffusion",
                                "Digital Matrix",
                                "Geoflow",
                            ],
                            3,
                        ),
                    )
                    .from(Source::Numbers(
                        "lockScreen.chargingAnimationStyle",
                        &[0, 1, 2, 3, 4, 5, 6, 7],
                    ))
                    .only("lockscreen.charginganimation.on", &[1]),
                    item("lockscreen.charginganimation.ripple", "Ripple opacity", Kind::Slider(0.60))
                        .detail("Adjust ripple wave visibility")
                        .from(Source::Range("lockScreen.chargingRippleOpacity", 0.0, 100.0))
                        .only("lockscreen.charginganimation.on", &[1]),
                    item("lockscreen.charginganimation.glow", "Glow intensity", Kind::Slider(0.80))
                        .detail("Adjust glow and particle brightness")
                        .from(Source::Range("lockScreen.chargingGlowIntensity", 0.0, 100.0))
                        .only("lockscreen.charginganimation.on", &[1]),
                    item("lockscreen.charginganimation.waves", "Number of waves", Kind::Slider(0.40))
                        .detail("Set how many waves appear")
                        .from(Source::Range("lockScreen.chargingArcCount", 1.0, 6.0))
                        .only("lockscreen.charginganimation.on", &[1]),
                ]),
                section(
                    "Appearance",
                    &[item(
                        "lockscreen.charginganimation.color",
                        "Color mode",
                        Kind::Choice(&["Default green", "Accent color", "Rainbow"], 0),
                    )
                    .from(Source::Numbers("lockScreen.chargingColorMode", &[0, 1, 2]))
                    .only("lockscreen.charginganimation.on", &[1])],
                ),
                section(
                    "Display options",
                    &[
                        item(
                            "lockscreen.charginganimation.lockscreen",
                            "Show on lock screen",
                            Kind::Toggle(true),
                        )
                        .detail("Show animation when the lock screen is visible")
                        .larks("lockScreen.chargingShowOnLockscreen")
                        .only("lockscreen.charginganimation.on", &[1]),
                        item(
                            "lockscreen.charginganimation.aod",
                            "Show on always-on display",
                            Kind::Toggle(true),
                        )
                        .detail("Show animation in ambient display mode")
                        .larks("lockScreen.chargingShowOnAod")
                        .only("lockscreen.charginganimation.on", &[1]),
                    ],
                ),
            ]),
        },
),
(
"evolver.lockscreen",
Page {
            id: "lockscreen.edgelight",
            title: "Edge light",
            icon: Icon::Bell,
            summary: "Light up screen edges on notification pulse",
            content: Content::Settings(&[lead(&[
                item("lockscreen.edgelight.on", "Edge light", Kind::Toggle(false))
                    .detail("Light up the edges of the screen on notification pulse")
                    .larks("lockScreen.edgeLight"),
                item("lockscreen.edgelight.pulses", "Pulse count", Kind::Slider(0.50))
                    .detail("Number of pulses for edge light")
                    .from(Source::Range("lockScreen.edgeLightPulseCount", 1.0, 5.0))
                    .only("lockscreen.edgelight.on", &[1]),
                item("lockscreen.edgelight.stroke", "Stroke width", Kind::Slider(0.20))
                    .detail("Set thickness of edge light bars")
                    .from(Source::Range("lockScreen.edgeLightStrokeWidth", 2.0, 32.0))
                    .only("lockscreen.edgelight.on", &[1]),
                item("lockscreen.edgelight.spread", "Glow spread", Kind::Slider(0.0))
                    .detail("How far inward the glow extends from the edge")
                    .from(Source::Range("lockScreen.edgeLightSpread", 0.0, 60.0))
                    .only("lockscreen.edgelight.on", &[1]),
                item("lockscreen.edgelight.intensity", "Glow intensity", Kind::Slider(0.0))
                    .detail("Peak brightness of the glow effect")
                    .from(Source::Range("lockScreen.edgeLightIntensity", 0.0, 100.0))
                    .only("lockscreen.edgelight.on", &[1]),
                item(
                    "lockscreen.edgelight.color",
                    "Color mode",
                    Kind::Choice(
                        &["Accent color", "Notification color", "Wallpaper color", "Rainbow", "Custom color"],
                        0,
                    ),
                )
                .from(Source::Words(
                    "lockScreen.edgeLightColorMode",
                    &["accent", "notification", "wallpaper", "rainbow", "custom"],
                ))
                .only("lockscreen.edgelight.on", &[1]),
                item(
                    "lockscreen.edgelight.style",
                    "Render style",
                    Kind::Choice(&["Default (left/right)", "Frame (all sides)"], 0),
                )
                .from(Source::Words("lockScreen.edgeLightStyle", &["default", "rounded"]))
                .only("lockscreen.edgelight.on", &[1]),
                item(
                    "lockscreen.edgelight.effect",
                    "Animation effect",
                    Kind::Choice(
                        &["Standard", "Breathing", "Wave", "Sparkle", "Chase", "Comet"],
                        0,
                    ),
                )
                .from(Source::Words(
                    "lockScreen.edgeLightAnimation",
                    &["none", "breathing", "wave", "sparkle", "chase", "comet"],
                ))
                .only("lockscreen.edgelight.on", &[1]),
            ])]),
        },
),
(
"themes",
Page {
id: "themes.wallpaper",
title: "Wallpaper",
icon: Icon::Photos,
summary: "Wallpaper styles and effects",
content: Content::Settings(&[section("Blur effect", &[item("themes.wallpaper.blureffect", "Blur effect", Kind::Choice(WALLPAPER_EFFECTS, 0)).from(Source::Own),
item("themes.wallpaper.blur", "Blur strength", Kind::Slider(0.0))
.from(Source::Range("lockScreen.blurRadius", 0.0, 32.0))
.only("themes.wallpaper.blureffect", &[1])]),
section("Visual effects", &[soon("themes.wallpaper.effect", "Effect type").detail("None")]),
section("Dim effect", &[item("themes.wallpaper.dimeffect", "Dim effect", Kind::Choice(WALLPAPER_EFFECTS, 0)).from(Source::Own),
item("themes.wallpaper.dim", "Dim strength", Kind::Slider(0.0))
.from(Source::Range("lockScreen.dimAmount", 0.0, 0.85))
.only("themes.wallpaper.dimeffect", &[1])])]),
},
),
(
"statusbar",
Page {
id: "statusbar.clock",
title: "Clock & date",
icon: Icon::Recent,
summary: "Customize clock & date",
content: Content::Settings(&[lead(&[item("statusbar.clock.autohide", "Auto-hide", Kind::Toggle(false))
.detail("Hide the clock when the launcher is visible")
.larks("statusBar.clockAutoHide"),
item("statusbar.clock.seconds", "Clock seconds", Kind::Toggle(false))
.detail("Display seconds next to the clock in the status bar")
.larks("statusBar.clockSeconds"),
item("statusbar.clock.period", "Period separator", Kind::Toggle(false))
.detail("Show the time with a period instead of a colon (10.45 instead of 10:45)")
.larks("statusBar.clockPeriodSeparator"),
item("statusbar.clock.bold", "Bold clock", Kind::Toggle(false))
.detail("Show the status bar clock in bold text")
.larks("statusBar.clockBold"),
item(
"statusbar.clock.ampm",
"AM/PM style",
Kind::Choice(&["Hidden", "Normal", "Small"], 0),
)
.from(Source::Numbers("statusBar.amPm", &[2, 0, 1]))]),
section("Date", &[item(
"statusbar.clock.date",
"Date",
Kind::Choice(&["Hidden", "Small", "Normal"], 0),
)
.from(Source::Numbers("statusBar.dateDisplay", &[0, 1, 2])),
item(
"statusbar.clock.dateposition",
"Date position",
Kind::Choice(&["Left of time", "Right of time"], 0),
)
.from(Source::Numbers("statusBar.datePosition", &[0, 1]))
.only("statusbar.clock.date", &[1, 2]),
item(
"statusbar.clock.datestyle",
"Date style",
Kind::Choice(&["Normal", "Lowercase", "Uppercase"], 0),
)
.from(Source::Numbers("statusBar.dateStyle", &[0, 1, 2]))
.only("statusbar.clock.date", &[1, 2]),
item(
"statusbar.clock.dateformat",
"Date format",
Kind::Choice(DATE_FORMATS, 9),
)
.from(Source::Words("statusBar.dateFormat", DATE_FORMATS))
.only("statusbar.clock.date", &[1, 2])])]),
},
),
(
"tethering",
Page {
                id: "hotspot",
                title: "Wi-Fi hotspot",
                icon: Icon::Hotspot,
                summary: "Share this phone's connection",
                content: Content::Hotspot(&[lead(&[link("hotspot.security", "Security", "hotspot.security"),
link("hotspot.speed", "Speed and compatibility", "hotspot.speed").detail("2.4 GHz / Compatible with most devices"),
soon("hotspot.instant", "Instant hotspot").detail("Off"),
link("hotspot.devices", "Connected devices", "hotspot.devices").detail("List and manage devices connected to the hotspot")])]),
            },
),
(
"hotspot",
Page {
id: "hotspot.security",
title: "Security",
icon: Icon::Hotspot,
summary: "",
content: Content::Settings(&[]),
},
),
(
"hotspot",
Page {
id: "hotspot.speed",
title: "Speed and compatibility",
icon: Icon::Hotspot,
summary: "",
content: Content::Settings(&[]),
},
),
(
"hotspot",
Page {
id: "hotspot.devices",
title: "Connected devices",
icon: Icon::Hotspot,
summary: "",
content: Content::Settings(&[lead(&[soon("hotspot.devices.limit", "Limit of connected devices")])]),
},
),
(
"connected",
Page {
                id: "bluetooth",
                title: "Bluetooth",
                icon: Icon::Bluetooth,
                summary: "Paired devices, visibility",
                content: Content::Bluetooth,
            },
),
(
"connected",
Page {
id: "connected.devices",
title: "Saved devices",
icon: Icon::Bluetooth,
summary: "Paired Bluetooth devices",
content: Content::SavedDevices,
},
),
(
"storage",
Page {
id: "storage.apps",
title: "Apps storage",
icon: Icon::Apps,
summary: "What each app takes",
content: Content::AppSizes { games: false },
},
),
(
"storage",
Page {
id: "storage.games",
title: "Games",
icon: Icon::StorageGames,
summary: "What each game takes",
content: Content::AppSizes { games: true },
},
),
(
"connected",
Page {
id: "connected.preferences",
title: "Connection preferences",
icon: Icon::Bluetooth,
summary: "Bluetooth, NFC, printing",
content: Content::Settings(&[lead(&[link("connected.preferences.bluetooth", "Bluetooth", "bluetooth").detail("Phone name, paired devices").icon(Icon::BluetoothRow),
soon("connected.preferences.audioshare", "Audio sharing").detail("Off").icon(Icon::AudioSharing),
soon("connected.preferences.streams", "Nearby audio streams").detail("Listen to Auracast broadcast").icon(Icon::AudioSharing),
soon("connected.preferences.nfc", "NFC").detail("Off").icon(Icon::Nfc),
soon("connected.preferences.cast", "Cast").detail("Not connected").icon(Icon::Cast),
soon("connected.preferences.printing", "Printing").detail("Off").icon(Icon::Print),
soon("connected.preferences.share", "Quick Share").detail("Share files with nearby devices").icon(Icon::QuickShare)])]),
},
),
(
"apps",
Page {
id: "apps.all",
title: "All apps",
icon: Icon::Apps,
summary: "Everything installed",
content: Content::Apps(&[]),
},
),
(
"notifications",
Page {
id: "notifications.lockscreen",
title: "Notifications on lock screen",
icon: Icon::Lock,
summary: "What the lock screen shows",
content: Content::Settings(&[lead(&[item("notifications.lockscreen.use", "Show on lock screen", Kind::Toggle(true)).from(Source::Own)]),
section("What to show on lock screen", &[soon_switch("notifications.lockscreen.viewed", "Show viewed notification icons", false),
soon_switch("notifications.lockscreen.silent", "Show silent notifications", true),
soon_switch("notifications.lockscreen.sensitive", "Show sensitive content", true)])]),
},
),
(
"display",
Page {
id: "lockdisplay",
title: "Lock screen",
icon: Icon::Lock,
summary: "Shortcuts, notifications, when to show",
content: Content::Settings(&[section("What to show", &[link("lockdisplay.notifications", "Notifications on lock screen", "notifications.lockscreen"),
soon("lockdisplay.widgets", "Widgets on lock screen").detail("Off"),
item("lockdisplay.text", "Add text on lock screen", Kind::Opens).from(Source::Own),
soon_switch("lockdisplay.controls", "Use device controls", false).detail("Without unlocking your phone"),
item("lockdisplay.shortcuts", "Shortcuts", Kind::Opens).from(Source::Own),
item("lockdisplay.dynamicclock", "Dynamic clock", Kind::Toggle(true)).detail("Clock size changes according to lock screen content")
.larks("lockScreen.dynamicClock")]),
section("When to show", &[item("lockdisplay.charging", "Always show when charging", Kind::Toggle(false)).detail("Display info when device is charging")
.larks("lockScreen.alwaysOnCharging"),
item("lockdisplay.schedule", "Always on display schedule", Kind::Opens),
item("lockdisplay.ticker", "Music ticker", Kind::Toggle(false)).detail("Show Ambient Display when a new music track is played")
.larks("lockScreen.musicTicker"),
item("lockdisplay.wake", "Wake screen for notifications", Kind::Toggle(true)).detail("When screen is dark, it turns on for new notifications")
.larks("notifications.wakeScreen"),
item("lockdisplay.aodbrightness", "Always on display brightness", Kind::Slider(50. / 254.))
.from(Source::Range("lockScreen.alwaysOnBrightness", 1.0, 255.0)),
item("lockdisplay.pulsebrightness", "Ambient display brightness", Kind::Slider(50. / 254.))
.from(Source::Range("lockScreen.pulseBrightness", 1.0, 255.0)),
item("lockdisplay.force", "Force brightness values", Kind::Toggle(false)).detail("Use custom brightness values instead of screen brightness")
.larks("lockScreen.forceAmbientBrightness")])]),
},
),
(
"display",
Page {
id: "display.aod",
title: "Always-on display",
icon: Icon::Lock,
summary: "Shows the time, date and more when the screen is off",
content: Content::Settings(&[lead(&[item("display.aod.on", "Always-on display", Kind::Toggle(false)).detail("Increased battery usage").larks("lockScreen.alwaysOnDisplay")]),
section("Wallpaper options", &[item("display.aod.wallpaper", "Show lock screen wallpaper", Kind::Toggle(false)).detail("Lock screen wallpaper is visible with always-on display").larks("lockScreen.ambientWallpaper").only("display.aod.on", &[1])])]),
},
),
(
"display",
Page {
id: "display.rotation",
title: "Rotation settings",
icon: Icon::Retry,
summary: "Auto-rotate screen",
content: Content::Settings(&[lead(&[item("display.rotation.use", "Auto-rotate screen", Kind::Toggle(false))
.from(Source::Own)]),
section("Rotation modes", &[soon_switch("display.rotation.r0", "0 degrees", true),
soon_switch("display.rotation.r90", "90 degrees", true),
soon_switch("display.rotation.r180", "180 degrees", false),
soon_switch("display.rotation.r270", "270 degrees", true)])]),
},
),
(
"display",
Page {
id: "display.blurs",
title: "Allow window-level blurs",
icon: Icon::Display,
summary: "Blur behind panels",
content: Content::Settings(&[lead(&[item(
"display.blurs.allow",
"Allow window-level blurs",
Kind::Toggle(true),
)
.larks("home.windowBlurs"),
item("display.blurs.strength", "Blur Strength", Kind::Slider(1.0))
.from(Source::Range("home.blurStrength", 0.0, 1.0))
.only("display.blurs.allow", &[1])])]),
},
),
(
"system",
Page {
id: "navigation",
title: "Navigation mode",
icon: Icon::HandGesture,
summary: "Gesture navigation",
content: Content::Settings(&[lead(&[item("navigation.gesture", "Gesture navigation", Kind::Toggle(true)).from(Source::Own)
.detail("To go home, swipe up from the bottom of the screen. To switch apps, swipe up from the bottom, hold, then release. To go back, swipe from either the left or right edge."),
soon_switch("navigation.buttons", "3-button navigation", false).detail("Go back, home and switch apps with buttons at the bottom of your screen.")])]),
},
),
(
"system",
Page {
id: "gestures",
title: "Gestures",
icon: Icon::Gestures,
summary: "Power button, one-handed mode",
content: Content::Settings(&[lead(&[soon("gestures.quicktap", "Quick Tap to start actions").detail("Off"),
item("gestures.doublepower", "Double-press power button", Kind::Opens).from(Source::Own),
item("gestures.sleep", "Double tap to turn off screen", Kind::Toggle(false)).detail("Double-tap on the status bar or lockscreen to turn off the display").larks("statusBar.tapToSleep"),
soon("gestures.check", "Double tap to check phone").detail("Pulse notifications by a double tap"),
soon("gestures.onehanded", "One-handed mode").detail("Off"),
item("gestures.holdpower", "Press and hold power button", Kind::Opens).detail("Access power menu")])]),
},
),
(
"system",
Page {
id: "buttons",
title: "Buttons",
icon: Icon::Buttons,
summary: "Power and volume buttons",
content: Content::Settings(&[section("Power button", &[item("buttons.endcall", "End call", Kind::Toggle(false)).detail("End the current call by pressing the power button").larks("buttons.powerEndsCall"),
item("buttons.torch", "Long press for torch", Kind::Toggle(false)).detail("Activate the torch by long pressing the power button while the display is off").larks("buttons.torchLongPress"),
item("buttons.torchoff", "Automatically turn torch off", Kind::Choice(&["Never", "1 minute", "2 minutes", "5 minutes", "10 minutes"], 0))
.from(Source::Numbers("buttons.torchTimeout", &[0, 60, 120, 300, 600])).only("buttons.torch", &[1])]),
section("Volume buttons", &[item("buttons.wake", "Wake device", Kind::Toggle(false)).larks("buttons.volumeWake"),
item("buttons.answer", "Answer call", Kind::Toggle(false)).detail("Answer incoming calls by pressing the volume buttons").larks("buttons.volumeAnswer"),
item("buttons.playback", "Control playback", Kind::Toggle(true)).detail("Seek music tracks by long pressing the volume keys while the display is off").larks("buttons.volumePlayback"),
item("buttons.cursor", "Keyboard cursor control", Kind::Choice(&["Disabled", "Volume up/down moves cursor left/right", "Volume up/down moves cursor right/left"], 0))
.from(Source::Numbers("buttons.volumeCursor", &[0, 1, 2])),
item("buttons.reorient", "Reorient", Kind::Toggle(false)).detail("Swap volume buttons when the screen is rotated").larks("buttons.volumeReorient"),
item("buttons.panel", "Volume panel position", Kind::Choice(&["Left", "Right"], 1))
.from(Source::Numbers("sound.volumePanelPosition", &[0, 1]))]),
section("Extras", &[item("buttons.partial", "Click to partial screenshot", Kind::Toggle(false)).detail("Short click Volume Down and Power to take partial screenshot").larks("buttons.partialScreenshot")])]),
},
),
(
"system",
Page {
id: "language",
title: "Language and region",
icon: Icon::Translate,
summary: "System languages, regional preferences",
content: Content::Settings(&[section("Preferred languages", &[item(
"language.system",
"System languages",
Kind::Choice(&["English", "简体中文"], 0),
)
.from(Source::Own)]),
section("More language settings", &[soon("language.apps", "App languages").detail("Choose the language for each app"),
soon("language.speech", "Speech").detail("Control speech recognition and output")]),
section("Regional preferences", &[soon("language.region", "Region").detail("Use default"),
soon("language.temperature", "Temperature").detail("Use default"),
soon("language.measurement", "Measurement system").detail("Use default"),
soon("language.firstday", "First day of week").detail("Use default")])]),
},
),
(
"system",
Page {
id: "keyboard",
title: "Keyboard",
icon: Icon::KeyboardRow,
summary: "Languages, tools",
content: Content::Settings(&[lead(&[item("keyboard.languages", "Languages", Kind::Opens)
.detail("Layouts, words and next words, and more to download"),
item("keyboard.pckeys", "PC keys row", Kind::Toggle(false))
.detail("Esc, Tab, Ctrl, Alt, Home, End, arrows")
.larks("osk.pcKeys"),
item("keyboard.correct", "Autocorrect", Kind::Toggle(true))
.detail("Fix misspelt words as you type")
.larks("osk.autocorrect"),
item(
"keyboard.popup",
"Show the key you press",
Kind::Toggle(false),
)
.fixed(),
item("keyboard.height", "Keyboard height", Kind::Slider(0.5)).fixed()]),
section("Tools", &[soon("keyboard.spell", "Spellchecker").detail("Off"),
soon("keyboard.dictionary", "Personal dictionary").detail("Add words to be used in apps such as spellchecker"),
soon("keyboard.physical", "Physical keyboard").detail("Not connected"),
soon_switch("keyboard.redirect", "Redirect vibration", false).detail("Send vibration to game controller when connected")])]),
},
),
(
"system",
Page {
id: "time",
title: "Date and time",
icon: Icon::Clock,
summary: "Time zone, 24-hour clock",
content: Content::Settings(&[lead(&[item("time.auto", "Automatic date and time", Kind::Toggle(true)).detail("Set automatically using your network")
.from(Source::Own),
item("time.date", "Date", Kind::Opens)
.from(Source::Own)
.only("time.auto", &[0]),
item("time.time", "Time", Kind::Opens)
.from(Source::Own)
.only("time.auto", &[0])]),
section("Time zone", &[soon_switch("time.autozone", "Automatic time zone", false).detail("Set automatically based on mobile networks near you"),
soon_switch("time.locationzone", "Use location for time zone", false),
item("time.zone", "Time zone", Kind::Opens)
.from(Source::Own)]),
section("12-hour/24-hour format", &[item("time.24", "Use 24-hour format", Kind::Toggle(true)).detail("13:00")
.larks("localization.twentyFourHourClock")]),
section("Notifications", &[soon_switch("time.zonechange", "Time zone change", false).detail("Receive a notification when your time zone is automatically updated"),
soon_switch("time.clockchange", "Scheduled clock change", false).detail("Receive a notification when your clock performs a scheduled change, for example for daylight saving time")])]),
},
),
(
"securityprivacy",
Page {
id: "security",
title: "Device unlock",
icon: Icon::Lock,
summary: "Screen lock, Fingerprint",
content: Content::Settings(&[lead(&[item(
"security.lock",
"Screen lock",
Kind::Choice(&["PIN", "Password"], 1),
)
.from(Source::Own),
item("security.pin", "Change PIN", Kind::Opens)
.from(Source::Own)
.only("security.lock", &[0]),
item(
"security.pin.autoconfirm",
"Auto-confirm unlock",
Kind::Toggle(false),
)
.detail("Unlock automatically if you input a correct PIN. This is slightly less secure than tapping Enter to confirm.")
.larks("lockScreen.autoPinConfirm")
.only("security.lock", &[0]),
item(
"security.pin.privacy",
"Enhanced PIN privacy",
Kind::Toggle(false),
)
.detail("Disable animations while entering PIN")
.larks("lockScreen.enhancedPinPrivacy")
.only("security.lock", &[0]),
item(
"security.pin.scramble",
"Scramble PIN layout",
Kind::Toggle(false),
)
.detail("Randomize keypad numbers each time")
.larks("lockScreen.scramblePinLayout")
.only("security.lock", &[0]),
item(
"security.after",
"Lock after the screen goes off",
Kind::Choice(
&[
"Instantly",
"5 seconds",
"30 seconds",
"1 minute",
"5 minutes",
"10 minutes",
"Never",
],
0,
),
)
.from(Source::Own)]),
section("Ways to unlock", &[item("security.fingerprint", "Fingerprint", Kind::Opens)
.from(Source::Own),
soon("security.face", "Face Unlock").detail("Not set up")])]),
},
),
(
"securityprivacy",
Page {
id: "privacy",
title: "Privacy controls",
icon: Icon::Shield,
summary: "Permissions, controls",
content: Content::Privacy(&[lead(&[link("privacy.permissions", "Permission manager", "permissions").detail("Control app access to your data")]),
section("Controls", &[soon_switch("privacy.clipboard", "Show clipboard access", false).detail("Show a message when apps access text, images or other content that you’ve copied"),
item(
"privacy.reveal",
"Show passwords for touchscreen",
Kind::Toggle(true),
).detail("Display characters briefly as you type on the touchscreen")
.fixed(),
link("privacy.location", "Location access", "location").detail("See apps and services that have access to location")])]),
},
),
(
"privacy",
Page {
id: "permissions",
title: "Permission manager",
icon: Icon::Shield,
summary: "Control app access to your data",
content: Content::Permissions,
},
),
(
"securityprivacy",
Page {
id: "moresecurity",
title: "More security and privacy",
icon: Icon::Shield,
summary: "Notifications, SIM lock and more",
content: Content::Settings(&[section("Privacy", &[link("moresecurity.notifications", "Notifications on lock screen", "notifications.lockscreen"),
soon_switch("moresecurity.media", "Show media on lock screen", true).detail("To quickly resume playback, media player stays open on lock screen"),
soon("moresecurity.mobile", "Mobile network security").detail("Network type, encryption, notification controls"),
soon("moresecurity.clipboard", "Clipboard auto clear").detail("Automatically clear clipboard at the scheduled time")]),
section("Security", &[soon("moresecurity.theft", "Theft protection").detail("Lock device's screen if theft is detected"),
soon("moresecurity.applock", "App lock").detail("Protect apps using your device credential"),
soon("moresecurity.sim", "Protect SIM card"),
soon("moresecurity.encryption", "Encryption and credentials"),
soon("moresecurity.pinning", "App pinning").detail("Off")])]),
},
),
(
"accessibility",
Page {
id: "accessibility.motion",
title: "Color and motion",
icon: Icon::Palette,
summary: "Dark theme, color correction, remove animations",
content: Content::Settings(&[lead(&[soon("accessibility.motion.correction", "Color correction").detail("Off"),
soon("accessibility.motion.inversion", "Color inversion").detail("Off"),
link("accessibility.motion.dark", "Dark theme", "display.dark"),
item("accessibility.motion.blur", "Reduce blur effects", Kind::Toggle(false)).from(Source::Own).detail("Make backgrounds and panels easier to see"),
soon_switch("accessibility.motion.animations", "Remove animations", false).detail("Reduce movement on the screen"),
item("accessibility.motion.cursor", "Text cursor blinking", Kind::Slider(0.5)).fixed().detail("Adjust the text cursor's blinking speed or turn off blinking")])]),
},
),
(
"homescreen",
Page {
id: "homescreen.grid",
title: "Home screen grid",
icon: Icon::Home,
summary: "Columns and rows",
content: Content::Settings(&[lead(&[item(
"homescreen.grid.columns",
"Columns",
Kind::Segmented(&["3", "4", "5", "6", "7"], 2),
)
.from(Source::Numbers("home.columns", &[3, 4, 5, 6, 7])),
item(
"homescreen.grid.rows",
"Rows",
Kind::Choice(&["3", "4", "5", "6", "7", "8", "9"], 3),
)
.from(Source::Numbers("home.rows", &[3, 4, 5, 6, 7, 8, 9])),
item(
"homescreen.grid.dock",
"Dock icons",
Kind::Segmented(&["3", "4", "5", "6", "7"], 2),
)
.from(Source::Numbers("home.dockIcons", &[3, 4, 5, 6, 7]))])]),
},
),
(
"homescreen",
Page {
id: "homescreen.popup",
title: "Pop-up menu",
icon: Icon::Home,
summary: "What the home options menu shows",
content: Content::Settings(&[section("Pop-up menu items", &[item("homescreen.popup.optwallpapers", "Wallpaper quick picker", Kind::Toggle(true))
.larks("home.optionWallpapers"),
item("homescreen.popup.optlock", "Lock home screen", Kind::Toggle(false))
.larks("home.optionLock"),
soon_switch("homescreen.popup.edit", "Edit home screen", false),
item("homescreen.popup.style", "Wallpaper and style", Kind::Toggle(true))
.larks("home.optionStyle"),
item("homescreen.popup.widgets", "Widgets", Kind::Toggle(true))
.larks("home.optionWidgets"),
item("homescreen.popup.apps", "Apps list", Kind::Toggle(true))
.larks("home.optionApps"),
item("homescreen.popup.home", "Home settings", Kind::Toggle(true)).fixed(),
item("homescreen.popup.optsystem", "System settings", Kind::Toggle(false))
.larks("home.optionSystemSettings"),
soon_switch("homescreen.popup.page", "Set as default page", false)])]),
},
),
(
"appdrawer",
Page {
id: "appdrawer.hidden",
title: "Hidden apps",
icon: Icon::Apps,
summary: "Which apps the drawer shows",
content: Content::Drawer(&[]),
},
),
(
"appdrawer",
Page {
id: "appdrawer.searchbar",
title: "Search bar settings",
icon: Icon::Search,
summary: "Search bar and keyboard",
content: Content::Settings(&[lead(&[item("appdrawer.searchbar.on", "Show search bar", Kind::Toggle(true))
.larks("home.drawer.searchBar"),
item("appdrawer.searchbar.keyboard", "Automatically show keyboard", Kind::Toggle(false))
.detail("Start typing as soon as the drawer opens")
.larks("home.drawer.showKeyboard")
.only("appdrawer.searchbar.on", &[1])])]),
},
),
(
"battery",
Page {
id: "battery.information",
title: "Battery information",
icon: Icon::Battery,
summary: "Health, temperature, charge cycles",
content: Content::BatteryInfo,
},
),
];

/// EvolutionX's whole-number seek bars (SystemSettingSeekBarPreference):
/// for a slider kept as a whole number, its range, step and the unit it
/// is shown in. The status bar paddings run -30 to 30 dp in ones.
pub fn whole_steps(key: &str) -> Option<(f32, f32, f32, &'static str)> {
    let Source::Range(_, low, high) = find(key)?.source else {
        return None;
    };
    match key {
        _ if key.starts_with("statusbar.pad") => Some((low, high, 1.0, "dp")),
        "display.dim.intensity" | "dock.radius" => Some((low, high, 1.0, "dp")),
        "statusbar.cutout.opacity"
        | "statusbar.cutout.musicopacity"
        | "statusbar.cutout.bgopacity" => {
            Some((low, high, 1.0, "%"))
        }
        "statusbar.cutout.stroke"
        | "statusbar.cutout.musicstroke"
        | "statusbar.cutout.glowradius"
        | "statusbar.cutout.offsetx"
        | "statusbar.cutout.offsety"
        | "statusbar.cutout.badgex"
        | "statusbar.cutout.badgey" => {
            Some((low, high, 5.0, "(\u{d7}0.1 dp)"))
        }
        "statusbar.cutout.gap" => {
            Some((low, high, 10.0, "(\u{d7}0.001)"))
        }
        "statusbar.cutout.minms" => {
            Some((low, high, 100.0, "ms"))
        }
        "statusbar.cutout.hold"
        | "statusbar.cutout.exit" => {
            Some((low, high, 50.0, "ms"))
        }
        "statusbar.cutout.scalex"
        | "statusbar.cutout.scaley" => {
            Some((low, high, 50.0, "(\u{d7}0.001)"))
        }
        "statusbar.cutout.percentsize"
        | "statusbar.cutout.filenamesize"
        | "statusbar.cutout.badgesize" => {
            Some((low, high, 5.0, "(\u{d7}0.1 sp)"))
        }
        "statusbar.cutout.filenamelength" => {
            Some((low, high, 1.0, ""))
        }
        _ if key.starts_with("dock.margin") => Some((low, high, 5.0, "px")),
        _ if key.starts_with("sound.vibration.custom") => Some((low, high, 100.0, "ms")),
        "statusbar.traffic.threshold" => Some((low, high, 10.0, "KB/s")),
        "statusbar.traffic.interval" => Some((low, high, 1.0, "seconds")),
        "statusbar.batterybar.thickness" => Some((low, high, 1.0, "dp")),
        "statusbar.clockchip.angle" => Some((low, high, 1.0, "\u{b0}")),
        "quicksettings.header.height" => Some((low, high, 1.0, "dp")),
        "lockdisplay.aodbrightness" | "lockdisplay.pulsebrightness" => {
            Some((low, high, 1.0, ""))
        }
        "quicksettings.header.shadow" => Some((low, high, 1.0, "")),
        "lockscreen.mediaart.aoddim"
        | "lockscreen.mediaart.fade"
        | "lockscreen.charginganimation.ripple"
        | "lockscreen.charginganimation.glow"
        | "lockscreen.edgelight.intensity" => Some((low, high, 1.0, "%")),
        "lockscreen.mediaart.blur"
        | "lockscreen.charginganimation.waves"
        | "lockscreen.edgelight.pulses" => Some((low, high, 1.0, "")),
        "lockscreen.edgelight.stroke" => Some((low, high, 2.0, "dp")),
        "lockscreen.edgelight.spread" => Some((low, high, 1.0, "dp")),
        "quicksettings.columns.portrait"
        | "quicksettings.columns.landscape"
        | "quicksettings.columns.rows.portrait"
        | "quicksettings.columns.rows.landscape"
        | "quicksettings.columns.qqsrows.portrait" => Some((low, high, 1.0, "")),
        _ => None,
    }
}

/// What a slider's level means, when it is not its place on the slider: the
/// launcher's sizes, margins and opacities say theirs, as Lawnchair does.
pub fn meant(key: &str, level: f32) -> f32 {
    match find(key).map(|item| item.source) {
        Some(Source::Range(path, low, high))
            if path.starts_with("home.") || path == "appearance.paletteContrast" =>
        {
            low + level * (high - low)
        }
        _ => level,
    }
}

/// How a slider's row is laid out, as on the page Android has it on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SliderLook {
    /// Only the title and the track.
    Plain,
    /// The value at the title's end: Lawnchair's.
    Side,
    /// The row's icon after the track, and no value: the volumes.
    Volume,
    /// The value under the title, a step less and more beside the track and
    /// back to the start under it: EvolutionX's CustomSeekBarPreference.
    Steps,
    /// A step less and more at the track's ends: Android's font size.
    Sizes,
}

pub fn slider_look(key: &str) -> SliderLook {
    let from = |pages: &[&str]| pages.iter().any(|page| key.starts_with(page));
    if [
        "display.brightness",
        "display.nightlight.intensity",
        "display.dim.intensity",
    ]
    .contains(&key)
    {
        SliderLook::Plain
    } else if key.starts_with("display.size.") {
        SliderLook::Sizes
    } else if find(key).is_some_and(|item| matches!(item.source, Source::Volume(_))) {
        SliderLook::Volume
    } else if from(&[
        "statusbar.",
        "quicksettings.",
        "lockscreen.",
        "lockdisplay.",
        "sound.",
        "themes.",
    ]) {
        SliderLook::Steps
    } else {
        SliderLook::Side
    }
}

/// The counts to pick from, when Lawnchair has a slider for them in place of
/// a dialog.
pub fn counts(item: &Item) -> Option<&'static [&'static str]> {
    let (Kind::Choice(options, _) | Kind::Segmented(options, _)) = item.kind else {
        return None;
    };
    [
        "dock.icons",
        "folders.columns",
        "folders.rows",
        "appdrawer.columns",
        "homescreen.grid.columns",
        "homescreen.grid.rows",
        "homescreen.grid.dock",
        "display.size.font",
        "display.size.scale",
        "display.size.android",
    ]
    .contains(&item.key)
    .then_some(options)
}

/// How much of a slider one step is.
pub fn level_step(key: &str) -> f32 {
    if let Some(options) = find(key).and_then(counts) {
        return 1.0 / (options.len() - 1) as f32;
    }
    whole_steps(key).map_or(0.01, |(low, high, step, _)| step / (high - low))
}

/// The level a slider starts on.
pub fn start_level(key: &str) -> Option<f32> {
    match find(key)?.kind {
        Kind::Slider(start) => Some(start),
        _ => None,
    }
}

/// The switch that turns what a page is about on or off, when `section`
/// leads with it: a pill over the page's cards.
pub fn main_switch(section: &'static Section) -> Option<&'static Item> {
    let item = section.items.first()?;
    let main = item.key.ends_with(".on")
        || item.key.ends_with(".use")
        || ["android.run", "dock.show", "glance.show"].contains(&item.key);
    (section.title.is_none() && main && matches!(item.kind, Kind::Toggle(_))).then_some(item)
}

/// Whether a toggle is one of a few to pick from, drawn with a radio mark
/// (Android's SelectorWithWidgetPreference).
pub fn is_radio(key: &str) -> bool {
    [
        "navigation.gesture",
        "navigation.buttons",
        "display.dark.standard",
        "display.dark.expanded",
        "gestures.doublepower.camera",
        "gestures.doublepower.wallet",
        "gestures.holdpower.menu",
        "gestures.holdpower.assistant",
    ]
    .contains(&key)
}

/// The main switch of the page `item` opens, when Android has it on the row
/// too.
pub fn linked_switch(item: &Item) -> Option<&'static Item> {
    if item.key == SCREEN_FLASH.key {
        return Some(&SCREEN_FLASH);
    }
    if [
        "sound.vibration",
        "notifications.history",
        "display.rotation",
        "display.blurs",
        "gestures.doublepower",
        "appdrawer.searchbar",
        "sound.charging",
        "notifications.lockscreen",
        "notifications.cooldown",
        "appdrawer.suggestions",
    ]
    .contains(&item.key)
    {
        return None;
    }
    let opened = match item.source {
        // Android has this one's switch on its row.
        Source::Page(id) if item.key == "accessibility.motion.dark" => page(id),
        _ => sub_page(item.key),
    };
    let (Content::Settings(sections) | Content::History(sections)) = opened?.content
    else {
        return None;
    };
    main_switch(sections.first()?)
}

/// EvolutionX's status bar logos (statusbar_logo_labels): LogoImage's
/// styles 0 to 33 ([crate::logos::LOGOS]), then the user's own picture.
pub const LOGO_STYLES: &[&str] = &[
    "Evolution X",
    "Android",
    "Adidas",
    "Alien",
    "Apple",
    "Avengers",
    "Batman",
    "Batman: The Dark Knight",
    "Beats",
    "Biohazard",
    "BlackBerry",
    "Cannabis",
    "Emoticon: Cool",
    "Emoticon: Devil",
    "Fire",
    "Heart",
    "Nike",
    "Pac-Man",
    "Puma",
    "ROG",
    "Spider-Man",
    "Superman",
    "Windows",
    "Xbox",
    "Ghost",
    "Ninja",
    "Robot",
    "Iron Man",
    "Captain America",
    "Flash",
    "Tux",
    "Ubuntu",
    "Linux Mint",
    "Amogus",
    "Custom image",
];

/// EvolutionX's clock background chips (statusbar_clock_chip_labels): none,
/// SystemUI's sb_date_bg1-12, and the custom gradient.
pub const CLOCK_CHIPS: &[&str] = &[
    "Disabled",
    "Solid accent",
    "Outline",
    "Solid accent gradient",
    "Solid gradient (side)",
    "Solid accent gradient (sharp)",
    "Gradient void",
    "Neumorph gradient",
    "Sharp gradient stroke",
    "Accent transparent",
    "Gradient light",
    "Sharp gradient corner",
    "Gradient void light",
    "Custom gradient",
];

/// The setting with key `key`.
pub fn find(key: &str) -> Option<&'static Item> {
    items()
        .map(|(_, _, item)| item)
        .find(|item| item.key == key)
}

/// Every setting on a listed page or a sub-page, with its page and section.
pub fn items() -> impl Iterator<Item = (&'static Page, &'static Section, &'static Item)> {
    every_page().flat_map(|page| {
        let sections = match page.content {
            Content::Settings(sections)
            | Content::Privacy(sections)
            | Content::Drawer(sections)
            | Content::Apps(sections)
            | Content::History(sections)
            | Content::Android(sections)
            | Content::Battery(sections)
            | Content::Display(sections)
            | Content::Monitor(sections)
            | Content::Hotspot(sections) => sections,
            Content::Pages(_)
            | Content::Wifi
            | Content::Mobile
            | Content::Bluetooth
            | Content::BatteryInfo
            | Content::Permissions
            | Content::Location
            | Content::Vpn
            | Content::Dns
            | Content::Lights
            | Content::Slider
            | Content::KeyboardLanguages
            | Content::Gaming
            | Content::About
            | Content::Storage
            | Content::AppSizes { .. }
            | Content::SavedDevices
            | Content::FullScreen
            | Content::AppNotifications
            | Content::Unavailable => &[],
        };
        sections
            .iter()
            .filter(|section| section.pending.is_none())
            .flat_map(move |section| section.items.iter().map(move |item| (page, section, item)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_start_with_their_page() {
        set_monitor(true);
        let mut keys = std::collections::HashSet::new();
        let mut strays = Vec::new();
        for (page, _, item) in items() {
            assert!(keys.insert(item.key), "{} twice", item.key);
            let rest = item.key.strip_prefix(page.id);
            if !rest.is_some_and(|rest| rest.starts_with('.')) {
                strays.push((page.id, item.key));
            }
        }
        assert!(strays.is_empty(), "{strays:#?}");
    }

    #[test]
    fn pages_lead_back_to_the_page_they_are_in() {
        let up = |id: &str| parent(id).map(|page| page.id);
        assert_eq!(up("wifi"), Some("network"));
        assert_eq!(up("glance"), Some("launcher"));
        assert_eq!(up("statusbar"), Some("evolver"));
        assert_eq!(up("statusbar.tuner"), Some("statusbar"));
        assert_eq!(up("hotspot"), Some("tethering"));
        assert_eq!(up("display"), None);
        assert_eq!(up("launcher"), None);
    }

    #[test]
    fn links_lead_somewhere() {
        for (_, _, item) in items() {
            if let Source::Page(id) = item.source {
                assert!(page(id).is_some(), "{} leads to {id}", item.key);
            }
        }
    }

    #[test]
    fn page_ids_are_unique() {
        let mut ids = std::collections::HashSet::new();
        for page in every_page() {
            assert!(ids.insert(page.id), "{} twice", page.id);
        }
    }

    #[test]
    fn launcher_sliders_say_their_size() {
        for (key, start) in [
            ("homescreen.iconsize", 1.0),
            ("dock.bottom", 1.0),
            ("dock.opacity", 0.6),
            ("dock.radius", 40.0),
            ("dock.margin.left", 25.0),
            ("dock.margin.bottom", 100.0),
            ("appdrawer.sides", 0.1),
            ("appdrawer.opacity", 0.5),
            ("folders.opacity", 1.0),
        ] {
            let Some(&Kind::Slider(level)) = find(key).map(|item| &item.kind) else {
                panic!("{key}");
            };
            assert!((meant(key, level) - start).abs() < 0.001, "{key}");
        }
        assert_eq!(meant("themes.wallpaper.dim", 0.5), 0.5);
    }

    #[test]
    fn defaults_are_options() {
        set_monitor(true);
        for (_, _, item) in items() {
            match item.kind {
                Kind::Segmented(options, start) | Kind::Choice(options, start) => {
                    assert!(start < options.len(), "{}", item.key)
                }
                Kind::Slider(start) => assert!((0.0..=1.0).contains(&start), "{}", item.key),
                _ => {}
            }
            if let (
                Source::Words(_, words),
                Kind::Segmented(options, _) | Kind::Choice(options, _),
            ) = (item.source, &item.kind)
            {
                assert_eq!(words.len(), options.len(), "{}", item.key);
            }
            if let (
                Source::Numbers(_, numbers),
                Kind::Segmented(options, _) | Kind::Choice(options, _),
            ) = (item.source, &item.kind)
            {
                assert_eq!(numbers.len(), options.len(), "{}", item.key);
            }
        }
    }

    #[test]
    fn own_choices_match_their_tables() {
        let options = |key: &str| match items().find(|(_, _, item)| item.key == key) {
            Some((
                _,
                _,
                Item {
                    kind: Kind::Choice(options, _),
                    ..
                },
            )) => options.to_vec(),
            _ => panic!("{key}"),
        };
        let delays: Vec<&str> = LOCK_DELAYS.iter().map(|(name, _)| *name).collect();
        assert_eq!(options("security.after")[..delays.len()], delays[..]);
        assert_eq!(options("security.after")[delays.len()..], ["Never"]);
    }
}
