//! The apps' icons: Google's Material Symbols (Rounded, filled), the ones
//! Android's own apps draw, in one color. They are under the Apache License
//! 2.0, in `LICENSE-material-symbols` beside this crate's manifest. The ones in
//! `icons/` are the Android Open Source Project's and Evolution X's, from the
//! Settings app, under the same license, or drawn here to match. An app
//! serves them by passing `Assets` to `Application::with_assets`.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString, Svg, prelude::*, svg};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Accessibility,
    Airplane,
    Alert,
    Android,
    Apps,
    Archive,
    Back,
    Backspace,
    Battery,
    Bell,
    Block,
    Bluetooth,
    Check,
    Chevron,
    Close,
    Computer,
    Copy,
    Delete,
    Delivered,
    Display,
    Fingerprint,
    Flip,
    Gamepad,
    Gridlines,
    HangUp,
    Headphones,
    Hold,
    Home,
    Hotspot,
    Incoming,
    Info,
    Keyboard,
    Keypad,
    Language,
    Light,
    Location,
    Lock,
    Message,
    Missed,
    Moon,
    More,
    Mouse,
    Mute,
    Network,
    New,
    Outgoing,
    Palette,
    Person,
    Phone,
    Photos,
    Pin,
    Progress,
    Read,
    Recent,
    Retry,
    Search,
    Send,
    Settings,
    Share,
    Shield,
    Slider,
    Smartphone,
    Sim,
    Speaker,
    Star,
    Starred,
    Storage,
    Timer,
    Unarchive,
    Unread,
    Update,
    Vibrate,
    Wifi,
    WifiFair,
    WifiFull,
    WifiGood,
    WifiWeak,
    Eye,
    Add,
    Music,
    Remove,
    Reset,
    Frame,
    Bucket,
    // Android Settings' own drawings, in `icons/`.
    AccessAudio,
    AccessCaption,
    AccessCaptioning,
    AccessControls,
    AccessFlash,
    AccessHearing,
    AccessMagnify,
    AccessMenu,
    AccessMotion,
    AccessReader,
    AccessSpeak,
    AccessSwitch,
    AccessText,
    AccessTiming,
    AccessVibration,
    AccessVoice,
    AirplaneMode,
    AtAGlance,
    AudioSharing,
    Backup,
    BluetoothRow,
    Buttons,
    Cast,
    Clock,
    Controller,
    DataUsage,
    Developer,
    Dock,
    EvolverLock,
    EvolverMisc,
    EvolverPower,
    EvolverQuicksettings,
    EvolverStatusbar,
    EvolverThemes,
    General,
    GestureLine,
    Gestures,
    HandGesture,
    HomeScreen,
    KeyboardRow,
    MainAbout,
    MainAccessibility,
    MainAccounts,
    MainApps,
    MainBattery,
    MainDevices,
    MainDisplay,
    MainEmergency,
    MainEvolver,
    MainLocation,
    MainNetwork,
    MainNotifications,
    MainSafety,
    MainSound,
    MainStorage,
    MainSupervision,
    MainSystem,
    MainWallpaper,
    MediaOutput,
    ModeAdd,
    ModeBedtime,
    ModeDnd,
    ModeDriving,
    ModeTransit,
    Nfc,
    Print,
    PrivateDns,
    Profiles,
    QuickShare,
    Restore,
    Rules,
    SimCard,
    StorageAudio,
    StorageBin,
    StorageDocuments,
    StorageGames,
    StorageImages,
    StorageOther,
    BrightnessMedium,
    BrightnessManual,
    BrightnessAuto,
    StorageSystem,
    StorageVideos,
    SystemUpdate,
    Tethering,
    Translate,
    Usb,
    Users,
    VolumeAlarm,
    VolumeCall,
    VolumeNotification,
    VolumeRing,
    VpnKey,
    Wellbeing,
    WifiSignal,
    QrScan,
    Flashlight,
    DimBubble,
    DimShapes,
    DimBubbleTwo,
    DimShapesTwo,
    Calculator,
    BellOff,
    NowPlaying,
    Camera,
    Pause,
    SkipNext,
    SkipPrevious,
    Calendar,
    LinkOff,
    Wand,
    TextSize,
    Widgets,
    Edit,
    Frequency,
    Money,
    NetworkLock,
    LockOutline,
    QrCode,
    WifiPrivacy,
    Checklist,
    Finger,
    PinEnter,
    PinDelete,
    Folder,
    Cut,
    Paste,
    ViewList,
    ViewGrid,
    SelectAll,
    Refresh,
    Menu,
    Sort,
    Play,
    Zip,
    FileText,
    FlashOn,
    FlashOff,
    FlashAuto,
    Sun,
    Video,
}

const ALL: &[Icon] = & [
    Icon::Accessibility,
    Icon::Airplane,
    Icon::Alert,
    Icon::Android,
    Icon::Apps,
    Icon::Archive,
    Icon::Back,
    Icon::Backspace,
    Icon::Battery,
    Icon::Bell,
    Icon::Block,
    Icon::Bluetooth,
    Icon::Check,
    Icon::Chevron,
    Icon::Close,
    Icon::Computer,
    Icon::Copy,
    Icon::Delete,
    Icon::Delivered,
    Icon::Display,
    Icon::Fingerprint,
    Icon::Flip,
    Icon::Gamepad,
    Icon::Gridlines,
    Icon::HangUp,
    Icon::Headphones,
    Icon::Hold,
    Icon::Home,
    Icon::Hotspot,
    Icon::Incoming,
    Icon::Info,
    Icon::Keyboard,
    Icon::Keypad,
    Icon::Language,
    Icon::Light,
    Icon::Location,
    Icon::Lock,
    Icon::Message,
    Icon::Missed,
    Icon::Moon,
    Icon::More,
    Icon::Mouse,
    Icon::Mute,
    Icon::Network,
    Icon::New,
    Icon::Outgoing,
    Icon::Palette,
    Icon::Person,
    Icon::Phone,
    Icon::Photos,
    Icon::Pin,
    Icon::Progress,
    Icon::Read,
    Icon::Recent,
    Icon::Retry,
    Icon::Search,
    Icon::Send,
    Icon::Settings,
    Icon::Share,
    Icon::Shield,
    Icon::Slider,
    Icon::Smartphone,
    Icon::Sim,
    Icon::Speaker,
    Icon::Star,
    Icon::Starred,
    Icon::Storage,
    Icon::Timer,
    Icon::Unarchive,
    Icon::Unread,
    Icon::Update,
    Icon::Vibrate,
    Icon::Wifi,
    Icon::WifiFair,
    Icon::WifiFull,
    Icon::WifiGood,
    Icon::WifiWeak,
    Icon::Eye,
    Icon::Add,
    Icon::Music,
    Icon::Remove,
    Icon::Reset,
    Icon::Frame,
    Icon::Bucket,
    Icon::AccessAudio,
    Icon::AccessCaption,
    Icon::AccessCaptioning,
    Icon::AccessControls,
    Icon::AccessFlash,
    Icon::AccessHearing,
    Icon::AccessMagnify,
    Icon::AccessMenu,
    Icon::AccessMotion,
    Icon::AccessReader,
    Icon::AccessSpeak,
    Icon::AccessSwitch,
    Icon::AccessText,
    Icon::AccessTiming,
    Icon::AccessVibration,
    Icon::AccessVoice,
    Icon::AirplaneMode,
    Icon::AtAGlance,
    Icon::AudioSharing,
    Icon::Backup,
    Icon::BluetoothRow,
    Icon::Buttons,
    Icon::Cast,
    Icon::Clock,
    Icon::Controller,
    Icon::DataUsage,
    Icon::Developer,
    Icon::Dock,
    Icon::EvolverLock,
    Icon::EvolverMisc,
    Icon::EvolverPower,
    Icon::EvolverQuicksettings,
    Icon::EvolverStatusbar,
    Icon::EvolverThemes,
    Icon::General,
    Icon::GestureLine,
    Icon::Gestures,
    Icon::HandGesture,
    Icon::HomeScreen,
    Icon::KeyboardRow,
    Icon::MainAbout,
    Icon::MainAccessibility,
    Icon::MainAccounts,
    Icon::MainApps,
    Icon::MainBattery,
    Icon::MainDevices,
    Icon::MainDisplay,
    Icon::MainEmergency,
    Icon::MainEvolver,
    Icon::MainLocation,
    Icon::MainNetwork,
    Icon::MainNotifications,
    Icon::MainSafety,
    Icon::MainSound,
    Icon::MainStorage,
    Icon::MainSupervision,
    Icon::MainSystem,
    Icon::MainWallpaper,
    Icon::MediaOutput,
    Icon::ModeAdd,
    Icon::ModeBedtime,
    Icon::ModeDnd,
    Icon::ModeDriving,
    Icon::ModeTransit,
    Icon::Nfc,
    Icon::Print,
    Icon::PrivateDns,
    Icon::Profiles,
    Icon::QuickShare,
    Icon::Restore,
    Icon::Rules,
    Icon::SimCard,
    Icon::StorageAudio,
    Icon::StorageBin,
    Icon::StorageDocuments,
    Icon::StorageGames,
    Icon::StorageImages,
    Icon::StorageOther,
    Icon::BrightnessMedium,
    Icon::BrightnessManual,
    Icon::BrightnessAuto,
    Icon::StorageSystem,
    Icon::StorageVideos,
    Icon::SystemUpdate,
    Icon::Tethering,
    Icon::Translate,
    Icon::Usb,
    Icon::Users,
    Icon::VolumeAlarm,
    Icon::VolumeCall,
    Icon::VolumeNotification,
    Icon::VolumeRing,
    Icon::VpnKey,
    Icon::Wellbeing,
    Icon::WifiSignal,
    Icon::QrScan,
    Icon::Flashlight,
    Icon::DimBubble,
    Icon::DimShapes,
    Icon::DimBubbleTwo,
    Icon::DimShapesTwo,
    Icon::Calculator,
    Icon::BellOff,
    Icon::NowPlaying,
    Icon::Camera,
    Icon::Pause,
    Icon::SkipNext,
    Icon::SkipPrevious,
    Icon::Calendar,
    Icon::LinkOff,
    Icon::Wand,
    Icon::TextSize,
    Icon::Widgets,
    Icon::Edit,
    Icon::Frequency,
    Icon::Money,
    Icon::NetworkLock,
    Icon::LockOutline,
    Icon::QrCode,
    Icon::WifiPrivacy,
    Icon::Checklist,
    Icon::Finger,
    Icon::PinEnter,
    Icon::PinDelete,
    Icon::Folder,
    Icon::Cut,
    Icon::Paste,
    Icon::ViewList,
    Icon::ViewGrid,
    Icon::SelectAll,
    Icon::Refresh,
    Icon::Menu,
    Icon::Sort,
    Icon::Play,
    Icon::Zip,
    Icon::FileText,
    Icon::FlashOn,
    Icon::FlashOff,
    Icon::FlashAuto,
    Icon::Sun,
    Icon::Video,
];

impl Icon {
    fn name(self) -> &'static str {
        match self {
            Icon::Accessibility => "accessibility",
            Icon::Airplane => "airplane",
            Icon::Alert => "alert",
            Icon::Android => "android",
            Icon::Apps => "apps",
            Icon::Archive => "archive",
            Icon::Back => "back",
            Icon::Backspace => "backspace",
            Icon::Battery => "battery",
            Icon::Bell => "bell",
            Icon::Block => "block",
            Icon::Bluetooth => "bluetooth",
            Icon::Check => "check",
            Icon::Chevron => "chevron",
            Icon::Close => "close",
            Icon::Computer => "computer",
            Icon::Copy => "copy",
            Icon::Delete => "delete",
            Icon::Delivered => "delivered",
            Icon::Display => "display",
            Icon::Fingerprint => "fingerprint",
            Icon::Flip => "flip",
            Icon::Gamepad => "gamepad",
            Icon::Gridlines => "gridlines",
            Icon::HangUp => "hang-up",
            Icon::Headphones => "headphones",
            Icon::Hold => "hold",
            Icon::Home => "home",
            Icon::Hotspot => "hotspot",
            Icon::Incoming => "incoming",
            Icon::Info => "info",
            Icon::Keyboard => "keyboard",
            Icon::Keypad => "keypad",
            Icon::Language => "language",
            Icon::Light => "light",
            Icon::Location => "location",
            Icon::Lock => "lock",
            Icon::Message => "message",
            Icon::Missed => "missed",
            Icon::Moon => "moon",
            Icon::More => "more",
            Icon::Mouse => "mouse",
            Icon::Mute => "mute",
            Icon::Network => "network",
            Icon::New => "new",
            Icon::Outgoing => "outgoing",
            Icon::Palette => "palette",
            Icon::Person => "person",
            Icon::Phone => "phone",
            Icon::Photos => "photos",
            Icon::Pin => "pin",
            Icon::Progress => "progress",
            Icon::Read => "read",
            Icon::Recent => "recent",
            Icon::Retry => "retry",
            Icon::Search => "search",
            Icon::Send => "send",
            Icon::Settings => "settings",
            Icon::Share => "share",
            Icon::Shield => "shield",
            Icon::Slider => "slider",
            Icon::Smartphone => "smartphone",
            Icon::Sim => "sim",
            Icon::Speaker => "speaker",
            Icon::Star => "star",
            Icon::Starred => "starred",
            Icon::Storage => "storage",
            Icon::Timer => "timer",
            Icon::Unarchive => "unarchive",
            Icon::Unread => "unread",
            Icon::Update => "update",
            Icon::Vibrate => "vibrate",
            Icon::Wifi => "wifi",
            Icon::WifiFair => "wifi-fair",
            Icon::WifiFull => "wifi-full",
            Icon::WifiGood => "wifi-good",
            Icon::WifiWeak => "wifi-weak",
            Icon::Eye => "eye",
            Icon::Add => "add",
            Icon::Music => "music",
            Icon::Remove => "remove",
            Icon::Reset => "reset",
            Icon::Frame => "frame",
            Icon::Bucket => "bucket",
            Icon::AccessAudio => "a11y-audio",
            Icon::AccessCaption => "a11y-caption",
            Icon::AccessCaptioning => "a11y-captioning",
            Icon::AccessControls => "a11y-controls",
            Icon::AccessFlash => "a11y-flash",
            Icon::AccessHearing => "a11y-hearing",
            Icon::AccessMagnify => "a11y-magnify",
            Icon::AccessMenu => "a11y-menu",
            Icon::AccessMotion => "a11y-motion",
            Icon::AccessReader => "a11y-reader",
            Icon::AccessSpeak => "a11y-speak",
            Icon::AccessSwitch => "a11y-switch",
            Icon::AccessText => "a11y-text",
            Icon::AccessTiming => "a11y-timing",
            Icon::AccessVibration => "a11y-vibration",
            Icon::AccessVoice => "a11y-voice",
            Icon::AirplaneMode => "airplane-mode",
            Icon::AtAGlance => "at-a-glance",
            Icon::AudioSharing => "audio-sharing",
            Icon::Backup => "backup",
            Icon::BluetoothRow => "bluetooth-row",
            Icon::Buttons => "buttons",
            Icon::Cast => "cast",
            Icon::Clock => "clock",
            Icon::Controller => "controller",
            Icon::DataUsage => "data-usage",
            Icon::Developer => "developer",
            Icon::Dock => "dock",
            Icon::EvolverLock => "evolver-lock",
            Icon::EvolverMisc => "evolver-misc",
            Icon::EvolverPower => "evolver-power",
            Icon::EvolverQuicksettings => "evolver-quicksettings",
            Icon::EvolverStatusbar => "evolver-statusbar",
            Icon::EvolverThemes => "evolver-themes",
            Icon::General => "general",
            Icon::GestureLine => "gesture-line",
            Icon::Gestures => "gestures",
            Icon::HandGesture => "hand-gesture",
            Icon::HomeScreen => "home-screen",
            Icon::KeyboardRow => "keyboard-row",
            Icon::MainAbout => "main-about",
            Icon::MainAccessibility => "main-accessibility",
            Icon::MainAccounts => "main-accounts",
            Icon::MainApps => "main-apps",
            Icon::MainBattery => "main-battery",
            Icon::MainDevices => "main-devices",
            Icon::MainDisplay => "main-display",
            Icon::MainEmergency => "main-emergency",
            Icon::MainEvolver => "main-evolver",
            Icon::MainLocation => "main-location",
            Icon::MainNetwork => "main-network",
            Icon::MainNotifications => "main-notifications",
            Icon::MainSafety => "main-safety",
            Icon::MainSound => "main-sound",
            Icon::MainStorage => "main-storage",
            Icon::MainSupervision => "main-supervision",
            Icon::MainSystem => "main-system",
            Icon::MainWallpaper => "main-wallpaper",
            Icon::MediaOutput => "media-output",
            Icon::ModeAdd => "mode-add",
            Icon::ModeBedtime => "mode-bedtime",
            Icon::ModeDnd => "mode-dnd",
            Icon::ModeDriving => "mode-driving",
            Icon::ModeTransit => "mode-transit",
            Icon::Nfc => "nfc",
            Icon::Print => "print",
            Icon::PrivateDns => "private-dns",
            Icon::Profiles => "profiles",
            Icon::QuickShare => "quick-share",
            Icon::Restore => "restore",
            Icon::Rules => "rules",
            Icon::SimCard => "sim-card",
            Icon::StorageAudio => "storage-audio",
            Icon::StorageBin => "storage-bin",
            Icon::StorageDocuments => "storage-documents",
            Icon::StorageGames => "storage-games",
            Icon::StorageImages => "storage-images",
            Icon::StorageOther => "storage-other",
            Icon::BrightnessMedium => "brightness-medium",
            Icon::BrightnessManual => "brightness-manual",
            Icon::BrightnessAuto => "brightness-auto",
            Icon::StorageSystem => "storage-system",
            Icon::StorageVideos => "storage-videos",
            Icon::SystemUpdate => "system-update",
            Icon::Tethering => "tethering",
            Icon::Translate => "translate",
            Icon::Usb => "usb",
            Icon::Users => "users",
            Icon::VolumeAlarm => "volume-alarm",
            Icon::VolumeCall => "volume-call",
            Icon::VolumeNotification => "volume-notification",
            Icon::VolumeRing => "volume-ring",
            Icon::VpnKey => "vpn-key",
            Icon::Wellbeing => "wellbeing",
            Icon::WifiSignal => "wifi-signal",
            Icon::QrScan => "qr-scan",
            Icon::Flashlight => "flashlight",
            Icon::DimBubble => "dim-bubble",
            Icon::DimShapes => "dim-shapes",
            Icon::DimBubbleTwo => "dim-bubble-two",
            Icon::DimShapesTwo => "dim-shapes-two",
            Icon::Calculator => "calculator",
            Icon::BellOff => "bell-off",
            Icon::NowPlaying => "now-playing",
            Icon::Camera => "camera",
            Icon::Pause => "pause",
            Icon::SkipNext => "skip-next",
            Icon::SkipPrevious => "skip-previous",
            Icon::Calendar => "calendar",
            Icon::LinkOff => "link-off",
            Icon::Wand => "wand",
            Icon::TextSize => "text-size",
            Icon::Widgets => "widgets",
            Icon::Edit => "edit",
            Icon::Frequency => "frequency",
            Icon::Money => "money",
            Icon::NetworkLock => "network-lock",
            Icon::LockOutline => "lock-outline",
            Icon::QrCode => "qr-code",
            Icon::WifiPrivacy => "wifi-privacy",
            Icon::Checklist => "checklist",
            Icon::Finger => "finger",
            Icon::PinEnter => "pin-enter",
            Icon::PinDelete => "pin-delete",
            Icon::Folder => "folder",
            Icon::Cut => "cut",
            Icon::Paste => "paste",
            Icon::ViewList => "view-list",
            Icon::ViewGrid => "view-grid",
            Icon::SelectAll => "select-all",
            Icon::Refresh => "refresh",
            Icon::Menu => "menu",
            Icon::Sort => "sort",
            Icon::Play => "play",
            Icon::Zip => "zip",
            Icon::FileText => "file-text",
            Icon::FlashOn => "flash-on",
            Icon::FlashOff => "flash-off",
            Icon::FlashAuto => "flash-auto",
            Icon::Sun => "sun",
            Icon::Video => "video",
        }
    }

    fn path(self) -> String {
        format!("icons/{}.svg", self.name())
    }

    /// The drawing Android's Settings has for it, a whole svg file; none for
    /// the icons kept as an outline.
    fn drawing(self) -> Option<&'static str> {
        Some(match self {
            Icon::Folder => include_str!("../icons/folder.svg"),
            Icon::Cut => include_str!("../icons/cut.svg"),
            Icon::Paste => include_str!("../icons/paste.svg"),
            Icon::ViewList => include_str!("../icons/view-list.svg"),
            Icon::ViewGrid => include_str!("../icons/view-grid.svg"),
            Icon::SelectAll => include_str!("../icons/select-all.svg"),
            Icon::Refresh => include_str!("../icons/refresh.svg"),
            Icon::Menu => include_str!("../icons/menu.svg"),
            Icon::Sort => include_str!("../icons/sort.svg"),
            Icon::Play => include_str!("../icons/play.svg"),
            Icon::Zip => include_str!("../icons/zip.svg"),
            Icon::FileText => include_str!("../icons/file-text.svg"),
            Icon::FlashOn => include_str!("../icons/flash-on.svg"),
            Icon::FlashOff => include_str!("../icons/flash-off.svg"),
            Icon::FlashAuto => include_str!("../icons/flash-auto.svg"),
            Icon::Sun => include_str!("../icons/sun.svg"),
            Icon::Video => include_str!("../icons/video.svg"),
            Icon::AccessAudio => include_str!("../icons/a11y-audio.svg"),
            Icon::AccessCaption => include_str!("../icons/a11y-caption.svg"),
            Icon::AccessCaptioning => include_str!("../icons/a11y-captioning.svg"),
            Icon::AccessControls => include_str!("../icons/a11y-controls.svg"),
            Icon::AccessFlash => include_str!("../icons/a11y-flash.svg"),
            Icon::AccessHearing => include_str!("../icons/a11y-hearing.svg"),
            Icon::AccessMagnify => include_str!("../icons/a11y-magnify.svg"),
            Icon::AccessMenu => include_str!("../icons/a11y-menu.svg"),
            Icon::AccessMotion => include_str!("../icons/a11y-motion.svg"),
            Icon::AccessReader => include_str!("../icons/a11y-reader.svg"),
            Icon::AccessSpeak => include_str!("../icons/a11y-speak.svg"),
            Icon::AccessSwitch => include_str!("../icons/a11y-switch.svg"),
            Icon::AccessText => include_str!("../icons/a11y-text.svg"),
            Icon::AccessTiming => include_str!("../icons/a11y-timing.svg"),
            Icon::AccessVibration => include_str!("../icons/a11y-vibration.svg"),
            Icon::AccessVoice => include_str!("../icons/a11y-voice.svg"),
            Icon::AirplaneMode => include_str!("../icons/airplane-mode.svg"),
            Icon::AtAGlance => include_str!("../icons/at-a-glance.svg"),
            Icon::AudioSharing => include_str!("../icons/audio-sharing.svg"),
            Icon::Backup => include_str!("../icons/backup.svg"),
            Icon::BluetoothRow => include_str!("../icons/bluetooth-row.svg"),
            Icon::Buttons => include_str!("../icons/buttons.svg"),
            Icon::DimBubble => include_str!("../icons/dim-bubble.svg"),
            Icon::DimShapes => include_str!("../icons/dim-shapes.svg"),
            Icon::DimBubbleTwo => include_str!("../icons/dim-bubble-two.svg"),
            Icon::DimShapesTwo => include_str!("../icons/dim-shapes-two.svg"),
            Icon::Cast => include_str!("../icons/cast.svg"),
            Icon::Clock => include_str!("../icons/clock.svg"),
            Icon::Controller => include_str!("../icons/controller.svg"),
            Icon::DataUsage => include_str!("../icons/data-usage.svg"),
            Icon::Developer => include_str!("../icons/developer.svg"),
            Icon::Dock => include_str!("../icons/dock.svg"),
            Icon::EvolverLock => include_str!("../icons/evolver-lock.svg"),
            Icon::EvolverMisc => include_str!("../icons/evolver-misc.svg"),
            Icon::EvolverPower => include_str!("../icons/evolver-power.svg"),
            Icon::EvolverQuicksettings => include_str!("../icons/evolver-quicksettings.svg"),
            Icon::EvolverStatusbar => include_str!("../icons/evolver-statusbar.svg"),
            Icon::EvolverThemes => include_str!("../icons/evolver-themes.svg"),
            Icon::General => include_str!("../icons/general.svg"),
            Icon::GestureLine => include_str!("../icons/gesture-line.svg"),
            Icon::Gestures => include_str!("../icons/gestures.svg"),
            Icon::HandGesture => include_str!("../icons/hand-gesture.svg"),
            Icon::HomeScreen => include_str!("../icons/home-screen.svg"),
            Icon::KeyboardRow => include_str!("../icons/keyboard-row.svg"),
            Icon::MainAbout => include_str!("../icons/main-about.svg"),
            Icon::MainAccessibility => include_str!("../icons/main-accessibility.svg"),
            Icon::MainAccounts => include_str!("../icons/main-accounts.svg"),
            Icon::MainApps => include_str!("../icons/main-apps.svg"),
            Icon::MainBattery => include_str!("../icons/main-battery.svg"),
            Icon::MainDevices => include_str!("../icons/main-devices.svg"),
            Icon::MainDisplay => include_str!("../icons/main-display.svg"),
            Icon::MainEmergency => include_str!("../icons/main-emergency.svg"),
            Icon::MainEvolver => include_str!("../icons/main-evolver.svg"),
            Icon::MainLocation => include_str!("../icons/main-location.svg"),
            Icon::MainNetwork => include_str!("../icons/main-network.svg"),
            Icon::MainNotifications => include_str!("../icons/main-notifications.svg"),
            Icon::MainSafety => include_str!("../icons/main-safety.svg"),
            Icon::MainSound => include_str!("../icons/main-sound.svg"),
            Icon::MainStorage => include_str!("../icons/main-storage.svg"),
            Icon::MainSupervision => include_str!("../icons/main-supervision.svg"),
            Icon::MainSystem => include_str!("../icons/main-system.svg"),
            Icon::MainWallpaper => include_str!("../icons/main-wallpaper.svg"),
            Icon::MediaOutput => include_str!("../icons/media-output.svg"),
            Icon::ModeAdd => include_str!("../icons/mode-add.svg"),
            Icon::ModeBedtime => include_str!("../icons/mode-bedtime.svg"),
            Icon::ModeDnd => include_str!("../icons/mode-dnd.svg"),
            Icon::ModeDriving => include_str!("../icons/mode-driving.svg"),
            Icon::ModeTransit => include_str!("../icons/mode-transit.svg"),
            Icon::Nfc => include_str!("../icons/nfc.svg"),
            Icon::Print => include_str!("../icons/print.svg"),
            Icon::PrivateDns => include_str!("../icons/private-dns.svg"),
            Icon::Profiles => include_str!("../icons/profiles.svg"),
            Icon::QuickShare => include_str!("../icons/quick-share.svg"),
            Icon::Restore => include_str!("../icons/restore.svg"),
            Icon::Rules => include_str!("../icons/rules.svg"),
            Icon::SimCard => include_str!("../icons/sim-card.svg"),
            Icon::StorageAudio => include_str!("../icons/storage-audio.svg"),
            Icon::StorageBin => include_str!("../icons/storage-bin.svg"),
            Icon::StorageDocuments => include_str!("../icons/storage-documents.svg"),
            Icon::StorageGames => include_str!("../icons/storage-games.svg"),
            Icon::StorageImages => include_str!("../icons/storage-images.svg"),
            Icon::StorageOther => include_str!("../icons/storage-other.svg"),
            Icon::BrightnessMedium => include_str!("../icons/brightness-medium.svg"),
            Icon::BrightnessManual => include_str!("../icons/brightness-manual.svg"),
            Icon::BrightnessAuto => include_str!("../icons/brightness-auto.svg"),
            Icon::StorageSystem => include_str!("../icons/storage-system.svg"),
            Icon::StorageVideos => include_str!("../icons/storage-videos.svg"),
            Icon::SystemUpdate => include_str!("../icons/system-update.svg"),
            Icon::Tethering => include_str!("../icons/tethering.svg"),
            Icon::Translate => include_str!("../icons/translate.svg"),
            Icon::Usb => include_str!("../icons/usb.svg"),
            Icon::Users => include_str!("../icons/users.svg"),
            Icon::VolumeAlarm => include_str!("../icons/volume-alarm.svg"),
            Icon::VolumeCall => include_str!("../icons/volume-call.svg"),
            Icon::VolumeNotification => include_str!("../icons/volume-notification.svg"),
            Icon::VolumeRing => include_str!("../icons/volume-ring.svg"),
            Icon::VpnKey => include_str!("../icons/vpn-key.svg"),
            Icon::Wellbeing => include_str!("../icons/wellbeing.svg"),
            Icon::Info => include_str!("../icons/info.svg"),
            Icon::Vibrate => include_str!("../icons/vibrate.svg"),
            Icon::WifiFair => include_str!("../icons/wifi-fair.svg"),
            Icon::WifiFull => include_str!("../icons/wifi-full.svg"),
            Icon::WifiGood => include_str!("../icons/wifi-good.svg"),
            Icon::WifiWeak => include_str!("../icons/wifi-weak.svg"),
            Icon::Eye => include_str!("../icons/eye.svg"),
            Icon::WifiSignal => include_str!("../icons/wifi-signal.svg"),
            Icon::QrScan => include_str!("../icons/qr-scan.svg"),
            Icon::Edit => include_str!("../icons/edit.svg"),
            Icon::Frequency => include_str!("../icons/frequency.svg"),
            Icon::Money => include_str!("../icons/money.svg"),
            Icon::NetworkLock => include_str!("../icons/network-lock.svg"),
            Icon::LockOutline => include_str!("../icons/lock-outline.svg"),
            Icon::QrCode => include_str!("../icons/qr-code.svg"),
            Icon::WifiPrivacy => include_str!("../icons/wifi-privacy.svg"),
            Icon::Checklist => include_str!("../icons/checklist.svg"),
            Icon::Finger => include_str!("../icons/finger.svg"),
            Icon::PinEnter => include_str!("../icons/pin-enter.svg"),
            Icon::PinDelete => include_str!("../icons/pin-delete.svg"),
            Icon::Flashlight => include_str!("../icons/flashlight.svg"),
            Icon::Calculator => include_str!("../icons/calculator.svg"),
            Icon::BellOff => include_str!("../icons/bell-off.svg"),
            Icon::NowPlaying => include_str!("../icons/now-playing.svg"),
            Icon::Camera => include_str!("../icons/camera.svg"),
            Icon::Pause => include_str!("../icons/pause.svg"),
            Icon::SkipNext => include_str!("../icons/skip-next.svg"),
            Icon::SkipPrevious => include_str!("../icons/skip-previous.svg"),
            Icon::Calendar => include_str!("../icons/calendar.svg"),
            Icon::LinkOff => include_str!("../icons/link-off.svg"),
            Icon::Wand => include_str!("../icons/wand.svg"),
            Icon::TextSize => include_str!("../icons/text-size.svg"),
            Icon::Widgets => include_str!("../icons/widgets.svg"),
            _ => return None,
        })
    }

    /// The filled outline, on Material Symbols' 960-unit square.
    fn outline(self) -> &'static str {
        match self {
            Icon::Accessibility => {
                "M480-720q-33 0-56.5-23.5T400-800q0-33 23.5-56.5T480-880q33 0 56.5 23.5T560-800q0 33-23.5 56.5T480-720ZM360-120v-480q-49-4-99-11t-98-18q-17-4-27.5-19t-5.5-32q5-17 21-25t34-4q70 15 145.5 22t149.5 7q74 0 149.5-7T775-709q18-4 34 4t21 25q5 17-5.5 32T797-629q-48 11-98 18t-99 11v480q0 17-11.5 28.5T560-80q-17 0-28.5-11.5T520-120v-200h-80v200q0 17-11.5 28.5T400-80q-17 0-28.5-11.5T360-120Z"
            }
            Icon::Airplane => {
                "M480-120 377-91q-14 4-25.5-4.5T340-118q0-12 3-19.5t8-11.5l69-51v-220l-291 86q-19 5-34-6t-15-31q0-15 5-25t14-15l321-189v-220q0-25 17.5-42.5T480-880q25 0 42.5 17.5T540-820v220l321 189q9 5 14 15t5 25q0 20-15 31t-34 6l-291-86v220l69 51q5 4 8 11.5t3 19.5q0 14-11.5 22.5T583-91l-103-29Z"
            }
            Icon::Alert => {
                "M480-280q17 0 28.5-11.5T520-320q0-17-11.5-28.5T480-360q-17 0-28.5 11.5T440-320q0 17 11.5 28.5T480-280Zm0-160q17 0 28.5-11.5T520-480v-160q0-17-11.5-28.5T480-680q-17 0-28.5 11.5T440-640v160q0 17 11.5 28.5T480-440Zm0 360q-83 0-156-31.5T197-197q-54-54-85.5-127T80-480q0-83 31.5-156T197-763q54-54 127-85.5T480-880q83 0 156 31.5T763-763q54 54 85.5 127T880-480q0 83-31.5 156T763-197q-54 54-127 85.5T480-80Z"
            }
            Icon::Android => {
                "M40-240q9-107 65.5-197T256-580l-74-128q-6-9-3-19t13-15q8-5 18-2t16 12l74 128q86-36 180-36t180 36l74-128q6-9 16-12t18 2q10 5 13 15t-3 19l-74 128q94 53 150.5 143T920-240H40Zm240-110q21 0 35.5-14.5T330-400q0-21-14.5-35.5T280-450q-21 0-35.5 14.5T230-400q0 21 14.5 35.5T280-350Zm400 0q21 0 35.5-14.5T730-400q0-21-14.5-35.5T680-450q-21 0-35.5 14.5T630-400q0 21 14.5 35.5T680-350Z"
            }
            Icon::Apps => {
                "M240-160q-33 0-56.5-23.5T160-240q0-33 23.5-56.5T240-320q33 0 56.5 23.5T320-240q0 33-23.5 56.5T240-160Zm240 0q-33 0-56.5-23.5T400-240q0-33 23.5-56.5T480-320q33 0 56.5 23.5T560-240q0 33-23.5 56.5T480-160Zm240 0q-33 0-56.5-23.5T640-240q0-33 23.5-56.5T720-320q33 0 56.5 23.5T800-240q0 33-23.5 56.5T720-160ZM240-400q-33 0-56.5-23.5T160-480q0-33 23.5-56.5T240-560q33 0 56.5 23.5T320-480q0 33-23.5 56.5T240-400Zm240 0q-33 0-56.5-23.5T400-480q0-33 23.5-56.5T480-560q33 0 56.5 23.5T560-480q0 33-23.5 56.5T480-400Zm240 0q-33 0-56.5-23.5T640-480q0-33 23.5-56.5T720-560q33 0 56.5 23.5T800-480q0 33-23.5 56.5T720-400ZM240-640q-33 0-56.5-23.5T160-720q0-33 23.5-56.5T240-800q33 0 56.5 23.5T320-720q0 33-23.5 56.5T240-640Zm240 0q-33 0-56.5-23.5T400-720q0-33 23.5-56.5T480-800q33 0 56.5 23.5T560-720q0 33-23.5 56.5T480-640Zm240 0q-33 0-56.5-23.5T640-720q0-33 23.5-56.5T720-800q33 0 56.5 23.5T800-720q0 33-23.5 56.5T720-640Z"
            }
            Icon::Archive => {
                "M200-120q-33 0-56.5-23.5T120-200v-499q0-14 4.5-27t13.5-24l50-61q11-14 27.5-21.5T250-840h460q18 0 34.5 7.5T772-811l50 61q9 11 13.5 24t4.5 27v499q0 33-23.5 56.5T760-120H200Zm16-600h528l-34-40H250l-34 40Zm264 160q-17 0-28.5 11.5T440-520v128l-36-36q-11-11-28-11t-28 11q-11 11-11 28t11 28l104 104q12 12 28 12t28-12l104-104q11-11 11-28t-11-28q-11-11-28-11t-28 11l-36 36v-128q0-17-11.5-28.5T480-560Z"
            }
            Icon::Back => {
                "m313-440 196 196q12 12 11.5 28T508-188q-12 11-28 11.5T452-188L188-452q-6-6-8.5-13t-2.5-15q0-8 2.5-15t8.5-13l264-264q11-11 27.5-11t28.5 11q12 12 12 28.5T508-715L313-520h447q17 0 28.5 11.5T800-480q0 17-11.5 28.5T760-440H313Z"
            }
            Icon::Backspace => {
                "M360-200q-20 0-37.5-9T294-234L153-434q-15-21-15-46t15-46l141-200q11-16 28.5-25t37.5-9h400q33 0 56.5 23.5T840-680v400q0 33-23.5 56.5T760-200H360Zm200-224 76 76q11 11 28 11t28-11q11-11 11-28t-11-28l-76-76 76-76q11-11 11-28t-11-28q-11-11-28-11t-28 11l-76 76-76-76q-11-11-28-11t-28 11q-11 11-11 28t11 28l76 76-76 76q-11 11-11 28t11 28q11 11 28 11t28-11l76-76Z"
            }
            Icon::Battery => {
                "M320-80q-17 0-28.5-11.5T280-120v-640q0-17 11.5-28.5T320-800h80v-40q0-17 11.5-28.5T440-880h80q17 0 28.5 11.5T560-840v40h80q17 0 28.5 11.5T680-760v640q0 17-11.5 28.5T640-80H320Z"
            }
            Icon::Bell => {
                "M200-200q-17 0-28.5-11.5T160-240q0-17 11.5-28.5T200-280h40v-280q0-83 50-147.5T420-792v-28q0-25 17.5-42.5T480-880q25 0 42.5 17.5T540-820v28q80 20 130 84.5T720-560v280h40q17 0 28.5 11.5T800-240q0 17-11.5 28.5T760-200H200ZM480-80q-33 0-56.5-23.5T400-160h160q0 33-23.5 56.5T480-80Z"
            }
            Icon::Block => {
                "M480-80q-83 0-156-31.5T197-197q-54-54-85.5-127T80-480q0-83 31.5-156T197-763q54-54 127-85.5T480-880q83 0 156 31.5T763-763q54 54 85.5 127T880-480q0 83-31.5 156T763-197q-54 54-127 85.5T480-80Zm0-80q54 0 104-17.5t92-50.5L228-676q-33 42-50.5 92T160-480q0 134 93 227t227 93Zm252-124q33-42 50.5-92T800-480q0-134-93-227t-227-93q-54 0-104 17.5T284-732l448 448Z"
            }
            Icon::Bluetooth => {
                "M440-137v-247L284-228q-11 11-28 11t-28-11q-11-11-11-28t11-28l196-196-196-196q-11-11-11-28t11-28q11-11 28-11t28 11l156 156v-247q0-18 12-29.5t28-11.5q8 0 15 3t13 9l172 172q6 6 8.5 13t2.5 15q0 8-2.5 15t-8.5 13L536-480l144 144q6 6 8.5 13t2.5 15q0 8-2.5 15t-8.5 13L508-108q-6 6-13 9t-15 3q-16 0-28-11.5T440-137Zm80-439 76-76-76-74v150Zm0 342 76-74-76-76v150Z"
            }
            Icon::Check => {
                "m382-354 339-339q12-12 28-12t28 12q12 12 12 28.5T777-636L410-268q-12 12-28 12t-28-12L182-440q-12-12-11.5-28.5T183-497q12-12 28.5-12t28.5 12l142 143Z"
            }
            Icon::Chevron => {
                "M504-480 348-636q-11-11-11-28t11-28q11-11 28-11t28 11l184 184q6 6 8.5 13t2.5 15q0 8-2.5 15t-8.5 13L404-268q-11 11-28 11t-28-11q-11-11-11-28t11-28l156-156Z"
            }
            Icon::Close => {
                "M480-424 284-228q-11 11-28 11t-28-11q-11-11-11-28t11-28l196-196-196-196q-11-11-11-28t11-28q11-11 28-11t28 11l196 196 196-196q11-11 28-11t28 11q11 11 11 28t-11 28L536-480l196 196q11 11 11 28t-11 28q-11 11-28 11t-28-11L480-424Z"
            }
            Icon::Computer => {
                "M80-120q-17 0-28.5-11.5T40-160q0-17 11.5-28.5T80-200h800q17 0 28.5 11.5T920-160q0 17-11.5 28.5T880-120H80Zm80-120q-33 0-56.5-23.5T80-320v-440q0-33 23.5-56.5T160-840h640q33 0 56.5 23.5T880-760v440q0 33-23.5 56.5T800-240H160Z"
            }
            Icon::Copy => {
                "M360-240q-33 0-56.5-23.5T280-320v-480q0-33 23.5-56.5T360-880h360q33 0 56.5 23.5T800-800v480q0 33-23.5 56.5T720-240H360ZM200-80q-33 0-56.5-23.5T120-160v-520q0-17 11.5-28.5T160-720q17 0 28.5 11.5T200-680v520h400q17 0 28.5 11.5T640-120q0 17-11.5 28.5T600-80H200Z"
            }
            Icon::Delete => {
                "M280-120q-33 0-56.5-23.5T200-200v-520q-17 0-28.5-11.5T160-760q0-17 11.5-28.5T200-800h160q0-17 11.5-28.5T400-840h160q17 0 28.5 11.5T600-800h160q17 0 28.5 11.5T800-760q0 17-11.5 28.5T760-720v520q0 33-23.5 56.5T680-120H280Zm120-160q17 0 28.5-11.5T440-320v-280q0-17-11.5-28.5T400-640q-17 0-28.5 11.5T360-600v280q0 17 11.5 28.5T400-280Zm160 0q17 0 28.5-11.5T600-320v-280q0-17-11.5-28.5T560-640q-17 0-28.5 11.5T520-600v280q0 17 11.5 28.5T560-280Z"
            }
            Icon::Delivered => {
                "m424-408-86-86q-11-11-28-11t-28 11q-11 11-11 28t11 28l114 114q12 12 28 12t28-12l226-226q11-11 11-28t-11-28q-11-11-28-11t-28 11L424-408Zm56 328q-83 0-156-31.5T197-197q-54-54-85.5-127T80-480q0-83 31.5-156T197-763q54-54 127-85.5T480-880q83 0 156 31.5T763-763q54 54 85.5 127T880-480q0 83-31.5 156T763-197q-54 54-127 85.5T480-80Z"
            }
            Icon::Display => {
                "M346-160H240q-33 0-56.5-23.5T160-240v-106l-77-78q-11-12-17-26.5T60-480q0-15 6-29.5T83-536l77-78v-106q0-33 23.5-56.5T240-800h106l78-77q12-11 26.5-17t29.5-6q15 0 29.5 6t26.5 17l78 77h106q33 0 56.5 23.5T800-720v106l77 78q11 12 17 26.5t6 29.5q0 15-6 29.5T877-424l-77 78v106q0 33-23.5 56.5T720-160H614l-78 77q-12 11-26.5 17T480-60q-15 0-29.5-6T424-83l-78-77Zm134-120q83 0 141.5-58.5T680-480q0-83-58.5-141.5T480-680v400Z"
            }
            Icon::Fingerprint => {
                "M481-781q106 0 200 45.5T838-604q7 9 4.5 16t-8.5 12q-6 5-14 4.5t-14-8.5q-55-78-141.5-119.5T481-741q-97 0-182 41.5T158-580q-6 9-14 10t-14-4q-7-5-8.5-12.5T126-602q62-85 155.5-132T481-781Zm0 94q135 0 232 90t97 223q0 50-35.5 83.5T688-257q-51 0-87.5-33.5T564-374q0-33-24.5-55.5T481-452q-34 0-58.5 22.5T398-374q0 97 57.5 162T604-121q9 3 12 10t1 15q-2 7-8 12t-15 3q-104-26-170-103.5T358-374q0-50 36-84t87-34q51 0 87 34t36 84q0 33 25 55.5t59 22.5q34 0 58-22.5t24-55.5q0-116-85-195t-203-79q-118 0-203 79t-85 194q0 24 4.5 60t21.5 84q3 9-.5 16T208-205q-8 3-15.5-.5T182-217q-15-39-21.5-77.5T154-374q0-133 96.5-223T481-687Zm0-192q64 0 125 15.5T724-819q9 5 10.5 12t-1.5 14q-3 7-10 11t-17-1q-53-27-109.5-41.5T481-839q-58 0-114 13.5T260-783q-8 5-16 2.5T232-791q-4-8-2-14.5t10-11.5q56-30 117-46t124-16Zm0 289q93 0 160 62.5T708-374q0 9-5.5 14.5T688-354q-8 0-14-5.5t-6-14.5q0-75-55.5-125.5T481-550q-76 0-130.5 50.5T296-374q0 81 28 137.5T406-123q6 6 6 14t-6 14q-6 6-14 6t-14-6q-59-62-90.5-126.5T256-374q0-91 66-153.5T481-590Zm-1 196q9 0 14.5 6t5.5 14q0 75 54 123t126 48q6 0 17-1t23-3q9-2 15.5 2.5T744-191q2 8-3 14t-13 8q-18 5-31.5 5.5t-16.5.5q-89 0-154.5-60T460-374q0-8 5.5-14t14.5-6Z"
            }
            Icon::Flip => {
                "M480-80q-128 0-230.5-73T104-344q-5-15 3-28t24-18q16-5 30.5 3.5T182-363q36 91 117 147t181 56q86 0 160-42.5T756-320h-76q-17 0-28.5-11.5T640-360q0-17 11.5-28.5T680-400h160q17 0 28.5 11.5T880-360v160q0 17-11.5 28.5T840-160q-17 0-28.5-11.5T800-200v-40q-57 76-141 118T480-80Zm0-720q-86 0-160 42.5T204-640h76q17 0 28.5 11.5T320-600q0 17-11.5 28.5T280-560H120q-17 0-28.5-11.5T80-600v-160q0-17 11.5-28.5T120-800q17 0 28.5 11.5T160-760v40q57-76 141-118t179-42q128 0 230.5 73T856-616q5 15-3 28t-24 18q-16 5-30.5-3.5T778-597q-36-91-117-147t-181-56Zm0 440q-50 0-85-35t-35-85q0-50 35-85t85-35q50 0 85 35t35 85q0 50-35 85t-85 35Z"
            }
            Icon::Gamepad => {
                "M189-160q-60 0-102.5-43T42-307q0-9 1-18t3-18l84-336q14-54 57-87.5t98-33.5h390q55 0 98 33.5t57 87.5l84 336q2 9 3.5 18.5T919-306q0 61-43.5 103.5T771-160q-42 0-78-22t-54-60l-28-58q-5-10-15-15t-21-5H385q-11 0-21 5t-15 15l-28 58q-18 38-54 60t-78 22Zm351-360q17 0 28.5-11.5T580-560q0-17-11.5-28.5T540-600q-17 0-28.5 11.5T500-560q0 17 11.5 28.5T540-520Zm80-80q17 0 28.5-11.5T660-640q0-17-11.5-28.5T620-680q-17 0-28.5 11.5T580-640q0 17 11.5 28.5T620-600Zm0 160q17 0 28.5-11.5T660-480q0-17-11.5-28.5T620-520q-17 0-28.5 11.5T580-480q0 17 11.5 28.5T620-440Zm80-80q17 0 28.5-11.5T740-560q0-17-11.5-28.5T700-600q-17 0-28.5 11.5T660-560q0 17 11.5 28.5T700-520Zm-360 60q13 0 21.5-8.5T370-490v-40h40q13 0 21.5-8.5T440-560q0-13-8.5-21.5T410-590h-40v-40q0-13-8.5-21.5T340-660q-13 0-21.5 8.5T310-630v40h-40q-13 0-21.5 8.5T240-560q0 13 8.5 21.5T270-530h40v40q0 13 8.5 21.5T340-460Z"
            }
            Icon::Gridlines => {
                "M200-120h107v-187H120v107q0 33 23.5 56.5T200-120Zm187 0h186v-187H387v187Zm266 0h107q33 0 56.5-23.5T840-200v-107H653v187ZM120-387h187v-186H120v186Zm267 0h186v-186H387v186Zm266 0h187v-186H653v186ZM120-653h187v-187H200q-33 0-56.5 23.5T120-760v107Zm267 0h186v-187H387v187Zm266 0h187v-107q0-33-23.5-56.5T760-840H653v187Z"
            }
            Icon::HangUp => {
                "M480-640q118 0 232.5 47.5T916-450q12 12 12 28t-12 28l-92 90q-11 11-25.5 12t-26.5-8l-116-88q-8-6-12-14t-4-18v-114q-38-12-78-19t-82-7q-42 0-82 7t-78 19v114q0 10-4 18t-12 14l-116 88q-12 9-26.5 8T136-304l-92-90q-12-12-12-28t12-28q88-95 203-142.5T480-640Z"
            }
            Icon::Headphones => {
                "M280-120h-80q-33 0-56.5-23.5T120-200v-280q0-75 28.5-140.5t77-114q48.5-48.5 114-77T480-840q75 0 140.5 28.5t114 77q48.5 48.5 77 114T840-480v280q0 33-23.5 56.5T760-120h-80q-33 0-56.5-23.5T600-200v-160q0-33 23.5-56.5T680-440h80v-40q0-117-81.5-198.5T480-760q-117 0-198.5 81.5T200-480v40h80q33 0 56.5 23.5T360-360v160q0 33-23.5 56.5T280-120Z"
            }
            Icon::Hold => {
                "M640-200q-33 0-56.5-23.5T560-280v-400q0-33 23.5-56.5T640-760q33 0 56.5 23.5T720-680v400q0 33-23.5 56.5T640-200Zm-320 0q-33 0-56.5-23.5T240-280v-400q0-33 23.5-56.5T320-760q33 0 56.5 23.5T400-680v400q0 33-23.5 56.5T320-200Z"
            }
            Icon::Home => {
                "M160-200v-360q0-19 8.5-36t23.5-28l240-180q21-16 48-16t48 16l240 180q15 11 23.5 28t8.5 36v360q0 33-23.5 56.5T720-120H600q-17 0-28.5-11.5T560-160v-200q0-17-11.5-28.5T520-400h-80q-17 0-28.5 11.5T400-360v200q0 17-11.5 28.5T360-120H240q-33 0-56.5-23.5T160-200Z"
            }
            Icon::Hotspot => {
                "M233-179q-12 12-29 12t-28-13q-45-53-70.5-119T80-440q0-83 31.5-156T197-723q54-54 127-85.5T480-840q83 0 156 31.5T763-723q54 54 85.5 127T880-440q0 75-25.5 141T784-180q-11 13-27.5 13.5T728-178q-11-11-11-28t11-30q34-42 53-94t19-110q0-134-93-227t-227-93q-134 0-227 93t-93 227q0 58 19 109.5t54 93.5q11 13 11.5 29.5T233-179Zm113-113q-12 12-29 12.5T290-293q-23-31-36.5-68T240-440q0-100 70-170t170-70q100 0 170 70t70 170q0 42-13.5 79.5T670-293q-10 13-27 13.5T614-291q-11-11-11.5-28t9.5-31q13-20 20.5-42.5T640-440q0-66-47-113t-113-47q-66 0-113 47t-47 113q0 26 7.5 48t20.5 42q10 14 9.5 30.5T346-292Zm134-68q-33 0-56.5-23.5T400-440q0-33 23.5-56.5T480-520q33 0 56.5 23.5T560-440q0 33-23.5 56.5T480-360Z"
            }
            Icon::Incoming => {
                "M240-200q-17 0-28.5-11.5T200-240v-320q0-17 11.5-28.5T240-600q17 0 28.5 11.5T280-560v224l436-436q11-11 28-11t28 11q11 11 11 28t-11 28L336-280h224q17 0 28.5 11.5T600-240q0 17-11.5 28.5T560-200H240Z"
            }
            Icon::Keyboard => {
                "M160-200q-33 0-56.5-23.5T80-280v-400q0-33 23.5-56.5T160-760h640q33 0 56.5 23.5T880-680v400q0 33-23.5 56.5T800-200H160Zm200-120h240q17 0 28.5-11.5T640-360q0-17-11.5-28.5T600-400H360q-17 0-28.5 11.5T320-360q0 17 11.5 28.5T360-320ZM240-560q17 0 28.5-11.5T280-600q0-17-11.5-28.5T240-640q-17 0-28.5 11.5T200-600q0 17 11.5 28.5T240-560Zm120 0q17 0 28.5-11.5T400-600q0-17-11.5-28.5T360-640q-17 0-28.5 11.5T320-600q0 17 11.5 28.5T360-560Zm120 0q17 0 28.5-11.5T520-600q0-17-11.5-28.5T480-640q-17 0-28.5 11.5T440-600q0 17 11.5 28.5T480-560Zm120 0q17 0 28.5-11.5T640-600q0-17-11.5-28.5T600-640q-17 0-28.5 11.5T560-600q0 17 11.5 28.5T600-560Zm120 0q17 0 28.5-11.5T760-600q0-17-11.5-28.5T720-640q-17 0-28.5 11.5T680-600q0 17 11.5 28.5T720-560ZM240-440q17 0 28.5-11.5T280-480q0-17-11.5-28.5T240-520q-17 0-28.5 11.5T200-480q0 17 11.5 28.5T240-440Zm120 0q17 0 28.5-11.5T400-480q0-17-11.5-28.5T360-520q-17 0-28.5 11.5T320-480q0 17 11.5 28.5T360-440Zm120 0q17 0 28.5-11.5T520-480q0-17-11.5-28.5T480-520q-17 0-28.5 11.5T440-480q0 17 11.5 28.5T480-440Zm120 0q17 0 28.5-11.5T640-480q0-17-11.5-28.5T600-520q-17 0-28.5 11.5T560-480q0 17 11.5 28.5T600-440Zm120 0q17 0 28.5-11.5T760-480q0-17-11.5-28.5T720-520q-17 0-28.5 11.5T680-480q0 17 11.5 28.5T720-440Z"
            }
            Icon::Keypad => {
                "M480-40q-33 0-56.5-23.5T400-120q0-33 23.5-56.5T480-200q33 0 56.5 23.5T560-120q0 33-23.5 56.5T480-40ZM240-760q-33 0-56.5-23.5T160-840q0-33 23.5-56.5T240-920q33 0 56.5 23.5T320-840q0 33-23.5 56.5T240-760Zm0 240q-33 0-56.5-23.5T160-600q0-33 23.5-56.5T240-680q33 0 56.5 23.5T320-600q0 33-23.5 56.5T240-520Zm0 240q-33 0-56.5-23.5T160-360q0-33 23.5-56.5T240-440q33 0 56.5 23.5T320-360q0 33-23.5 56.5T240-280Zm480-480q-33 0-56.5-23.5T640-840q0-33 23.5-56.5T720-920q33 0 56.5 23.5T800-840q0 33-23.5 56.5T720-760ZM480-280q-33 0-56.5-23.5T400-360q0-33 23.5-56.5T480-440q33 0 56.5 23.5T560-360q0 33-23.5 56.5T480-280Zm240 0q-33 0-56.5-23.5T640-360q0-33 23.5-56.5T720-440q33 0 56.5 23.5T800-360q0 33-23.5 56.5T720-280Zm0-240q-33 0-56.5-23.5T640-600q0-33 23.5-56.5T720-680q33 0 56.5 23.5T800-600q0 33-23.5 56.5T720-520Zm-240 0q-33 0-56.5-23.5T400-600q0-33 23.5-56.5T480-680q33 0 56.5 23.5T560-600q0 33-23.5 56.5T480-520Zm0-240q-33 0-56.5-23.5T400-840q0-33 23.5-56.5T480-920q33 0 56.5 23.5T560-840q0 33-23.5 56.5T480-760Z"
            }
            Icon::Language => {
                "M480-80q-82 0-155-31.5t-127.5-86Q143-252 111.5-325T80-480q0-83 31.5-155.5t86-127Q252-817 325-848.5T480-880q83 0 155.5 31.5t127 86q54.5 54.5 86 127T880-480q0 82-31.5 155t-86 127.5q-54.5 54.5-127 86T480-80Zm0-82q26-36 45-75t31-83H404q12 44 31 83t45 75Zm-104-16q-18-33-31.5-68.5T322-320H204q29 50 72.5 87t99.5 55Zm208 0q56-18 99.5-55t72.5-87H638q-9 38-22.5 73.5T584-178ZM170-400h136q-3-20-4.5-39.5T300-480q0-21 1.5-40.5T306-560H170q-5 20-7.5 39.5T160-480q0 21 2.5 40.5T170-400Zm216 0h188q3-20 4.5-39.5T580-480q0-21-1.5-40.5T574-560H386q-3 20-4.5 39.5T380-480q0 21 1.5 40.5T386-400Zm268 0h136q5-20 7.5-39.5T800-480q0-21-2.5-40.5T790-560H654q3 20 4.5 39.5T660-480q0 21-1.5 40.5T654-400Zm-16-240h118q-29-50-72.5-87T584-782q18 33 31.5 68.5T638-640Zm-234 0h152q-12-44-31-83t-45-75q-26 36-45 75t-31 83Zm-200 0h118q9-38 22.5-73.5T376-782q-56 18-99.5 55T204-640Z"
            }
            Icon::Light => {
                "M480-80q-33 0-56.5-23.5T400-160h160q0 33-23.5 56.5T480-80ZM360-200q-17 0-28.5-11.5T320-240q0-17 11.5-28.5T360-280h240q17 0 28.5 11.5T640-240q0 17-11.5 28.5T600-200H360Zm-30-120q-69-41-109.5-110T180-580q0-125 87.5-212.5T480-880q125 0 212.5 87.5T780-580q0 81-40.5 150T630-320H330Z"
            }
            Icon::Location => {
                "M480-107q-14 0-28-5t-25-15q-65-60-115-117t-83.5-110.5q-33.5-53.5-51-103T160-552q0-150 96.5-239T480-880q127 0 223.5 89T800-552q0 45-17.5 94.5t-51 103Q698-301 648-244T533-127q-11 10-25 15t-28 5Zm0-373q33 0 56.5-23.5T560-560q0-33-23.5-56.5T480-640q-33 0-56.5 23.5T400-560q0 33 23.5 56.5T480-480Z"
            }
            Icon::Lock => {
                "M240-80q-33 0-56.5-23.5T160-160v-400q0-33 23.5-56.5T240-640h40v-80q0-83 58.5-141.5T480-920q83 0 141.5 58.5T680-720v80h40q33 0 56.5 23.5T800-560v400q0 33-23.5 56.5T720-80H240Zm240-200q33 0 56.5-23.5T560-360q0-33-23.5-56.5T480-440q-33 0-56.5 23.5T400-360q0 33 23.5 56.5T480-280ZM360-640h240v-80q0-50-35-85t-85-35q-50 0-85 35t-35 85v80Z"
            }
            Icon::Message => {
                "m240-240-92 92q-19 19-43.5 8.5T80-177v-623q0-33 23.5-56.5T160-880h640q33 0 56.5 23.5T880-800v480q0 33-23.5 56.5T800-240H240Zm40-160h240q17 0 28.5-11.5T560-440q0-17-11.5-28.5T520-480H280q-17 0-28.5 11.5T240-440q0 17 11.5 28.5T280-400Zm0-120h400q17 0 28.5-11.5T720-560q0-17-11.5-28.5T680-600H280q-17 0-28.5 11.5T240-560q0 17 11.5 28.5T280-520Zm0-120h400q17 0 28.5-11.5T720-680q0-17-11.5-28.5T680-720H280q-17 0-28.5 11.5T240-680q0 17 11.5 28.5T280-640Z"
            }
            Icon::Missed => {
                "M200-543v143q0 17-11.5 28.5T160-360q-17 0-28.5-11.5T120-400v-240q0-17 11.5-28.5T160-680h240q17 0 28.5 11.5T440-640q0 17-11.5 28.5T400-600H256l224 224 276-276q12-12 28-11.5t28 12.5q11 12 11.5 28T812-595L537-320q-12 12-27 18t-30 6q-15 0-30-6t-27-18L200-543Z"
            }
            Icon::Moon => {
                "M320-440h320q17 0 28.5-11.5T680-480q0-17-11.5-28.5T640-520H320q-17 0-28.5 11.5T280-480q0 17 11.5 28.5T320-440ZM480-80q-83 0-156-31.5T197-197q-54-54-85.5-127T80-480q0-83 31.5-156T197-763q54-54 127-85.5T480-880q83 0 156 31.5T763-763q54 54 85.5 127T880-480q0 83-31.5 156T763-197q-54 54-127 85.5T480-80Z"
            }
            Icon::More => {
                "M480-160q-33 0-56.5-23.5T400-240q0-33 23.5-56.5T480-320q33 0 56.5 23.5T560-240q0 33-23.5 56.5T480-160Zm0-240q-33 0-56.5-23.5T400-480q0-33 23.5-56.5T480-560q33 0 56.5 23.5T560-480q0 33-23.5 56.5T480-400Zm0-240q-33 0-56.5-23.5T400-720q0-33 23.5-56.5T480-800q33 0 56.5 23.5T560-720q0 33-23.5 56.5T480-640Z"
            }
            Icon::Mouse => {
                "M480-80q-117 0-198.5-81.5T200-360v-160h560v160q0 117-81.5 198.5T480-80ZM200-600q0-105 68-183.5T440-877v277H200Zm320 0v-277q104 15 172 93.5T760-600H520Z"
            }
            Icon::Mute => {
                "M672-377q-14-8-18-24.5t4-30.5q7-11 11.5-23.5T676-481q4-17 15.5-28t28.5-11q17 0 28 12t9 29q-3 23-10.5 45T727-392q-8 14-24.5 18.5T672-377ZM532-542 383-691q-11-11-17-25.5t-6-30.5v-13q0-50 35-85t85-35q50 0 85 35t35 85v189q0 27-24.5 37.5T532-542Zm-92 382v-84q-92-12-157.5-77T203-479q-2-17 9-29t28-12q17 0 28.5 11.5T284-480q14 70 69.5 115T480-320q34 0 64.5-10.5T600-360l57 57q-29 23-63.5 38.5T520-244v84q0 17-11.5 28.5T480-120q-17 0-28.5-11.5T440-160Zm324 76L84-764q-11-11-11-28t11-28q11-11 28-11t28 11l680 680q11 11 11 28t-11 28q-11 11-28 11t-28-11Z"
            }
            Icon::Network => {
                "M260-160q-25 0-42.5-17.5T200-220v-120q0-25 17.5-42.5T260-400q25 0 42.5 17.5T320-340v120q0 25-17.5 42.5T260-160Zm240 0q-25 0-42.5-17.5T440-220v-320q0-25 17.5-42.5T500-600q25 0 42.5 17.5T560-540v320q0 25-17.5 42.5T500-160Zm240 0q-25 0-42.5-17.5T680-220v-520q0-25 17.5-42.5T740-800q25 0 42.5 17.5T800-740v520q0 25-17.5 42.5T740-160Z"
            }
            Icon::New => {
                "M440-440H240q-17 0-28.5-11.5T200-480q0-17 11.5-28.5T240-520h200v-200q0-17 11.5-28.5T480-760q17 0 28.5 11.5T520-720v200h200q17 0 28.5 11.5T760-480q0 17-11.5 28.5T720-440H520v200q0 17-11.5 28.5T480-200q-17 0-28.5-11.5T440-240v-200Z"
            }
            Icon::Outgoing => {
                "M680-624 244-188q-11 11-28 11t-28-11q-11-11-11-28t11-28l436-436H400q-17 0-28.5-11.5T360-720q0-17 11.5-28.5T400-760h320q17 0 28.5 11.5T760-720v320q0 17-11.5 28.5T720-360q-17 0-28.5-11.5T680-400v-224Z"
            }
            Icon::Palette => {
                "M480-80q-82 0-155-31.5t-127.5-86Q143-252 111.5-325T80-480q0-83 32.5-156t88-127Q256-817 330-848.5T488-880q80 0 151 27.5t124.5 76q53.5 48.5 85 115T880-518q0 115-70 176.5T640-280h-74q-9 0-12.5 5t-3.5 11q0 12 15 34.5t15 51.5q0 50-27.5 74T480-80ZM260-440q26 0 43-17t17-43q0-26-17-43t-43-17q-26 0-43 17t-17 43q0 26 17 43t43 17Zm120-160q26 0 43-17t17-43q0-26-17-43t-43-17q-26 0-43 17t-17 43q0 26 17 43t43 17Zm200 0q26 0 43-17t17-43q0-26-17-43t-43-17q-26 0-43 17t-17 43q0 26 17 43t43 17Zm120 160q26 0 43-17t17-43q0-26-17-43t-43-17q-26 0-43 17t-17 43q0 26 17 43t43 17Z"
            }
            Icon::Person => {
                "M480-480q-66 0-113-47t-47-113q0-66 47-113t113-47q66 0 113 47t47 113q0 66-47 113t-113 47ZM160-240v-32q0-34 17.5-62.5T224-378q62-31 126-46.5T480-440q66 0 130 15.5T736-378q29 15 46.5 43.5T800-272v32q0 33-23.5 56.5T720-160H240q-33 0-56.5-23.5T160-240Z"
            }
            Icon::Phone => {
                "M798-120q-125 0-247-54.5T329-329Q229-429 174.5-551T120-798q0-18 12-30t30-12h162q14 0 25 9.5t13 22.5l26 140q2 16-1 27t-11 19l-97 98q20 37 47.5 71.5T387-386q31 31 65 57.5t72 48.5l94-94q9-9 23.5-13.5T670-390l138 28q14 4 23 14.5t9 23.5v162q0 18-12 30t-30 12Z"
            }
            Icon::Photos => {
                "M200-120q-33 0-56.5-23.5T120-200v-560q0-33 23.5-56.5T200-840h560q33 0 56.5 23.5T840-760v560q0 33-23.5 56.5T760-120H200Zm80-160h400q12 0 18-11t-2-21L586-459q-6-8-16-8t-16 8L450-320l-74-99q-6-8-16-8t-16 8l-80 107q-8 10-2 21t18 11Z"
            }
            Icon::Pin => {
                "M640-760v280l68 68q6 6 9 13.5t3 15.5v23q0 17-11.5 28.5T680-320H520v223q0 8-3 15.5T508-68l-14 14q-6 6-14 6t-14-6l-14-14q-6-6-9-13.5T440-97v-223H280q-17 0-28.5-11.5T240-360v-23q0-8 3-15.5t9-13.5l68-68v-280q-17 0-28.5-11.5T280-800q0-17 11.5-28.5T320-840h320q17 0 28.5 11.5T680-800q0 17-11.5 28.5T640-760Z"
            }
            Icon::Progress => {
                "M480-80q-82 0-155-31.5t-127.5-86Q143-252 111.5-325T80-480q0-83 31.5-155.5t86-127Q252-817 325-848.5T480-880q17 0 28.5 11.5T520-840q0 17-11.5 28.5T480-800q-133 0-226.5 93.5T160-480q0 133 93.5 226.5T480-160q133 0 226.5-93.5T800-480q0-17 11.5-28.5T840-520q17 0 28.5 11.5T880-480q0 82-31.5 155t-86 127.5q-54.5 54.5-127 86T480-80Z"
            }
            Icon::Read => {
                "m521-896 321 192q18 11 28 30t10 40v434q0 33-23.5 56.5T800-120H160q-33 0-56.5-23.5T80-200v-434q0-21 10-40t28-30l321-192q19-11 41-11t41 11Zm-41 442 312-186-312-186-312 186 312 186Z"
            }
            Icon::Recent => {
                "M520-496v-144q0-17-11.5-28.5T480-680q-17 0-28.5 11.5T440-640v159q0 8 3 15.5t9 13.5l132 132q11 11 28 11t28-11q11-11 11-28t-11-28L520-496ZM480-80q-83 0-156-31.5T197-197q-54-54-85.5-127T80-480q0-83 31.5-156T197-763q54-54 127-85.5T480-880q83 0 156 31.5T763-763q54 54 85.5 127T880-480q0 83-31.5 156T763-197q-54 54-127 85.5T480-80Z"
            }
            Icon::Retry => {
                "M480-160q-134 0-227-93t-93-227q0-134 93-227t227-93q69 0 132 28.5T720-690v-70q0-17 11.5-28.5T760-800q17 0 28.5 11.5T800-760v200q0 17-11.5 28.5T760-520H560q-17 0-28.5-11.5T520-560q0-17 11.5-28.5T560-600h128q-32-56-87.5-88T480-720q-100 0-170 70t-70 170q0 100 70 170t170 70q68 0 124.5-34.5T692-367q8-14 22.5-19.5t29.5-.5q16 5 23 21t-1 30q-41 80-117 128t-169 48Z"
            }
            Icon::Search => {
                "M380-320q-109 0-184.5-75.5T120-580q0-109 75.5-184.5T380-840q109 0 184.5 75.5T640-580q0 44-14 83t-38 69l224 224q11 11 11 28t-11 28q-11 11-28 11t-28-11L532-372q-30 24-69 38t-83 14Zm0-80q75 0 127.5-52.5T560-580q0-75-52.5-127.5T380-760q-75 0-127.5 52.5T200-580q0 75 52.5 127.5T380-400Z"
            }
            Icon::Send => {
                "M176-183q-20 8-38-3.5T120-220v-180l320-80-320-80v-180q0-22 18-33.5t38-3.5l616 260q25 11 25 37t-25 37L176-183Z"
            }
            Icon::Settings => {
                "M433-80q-27 0-46.5-18T363-142l-9-66q-13-5-24.5-12T307-235l-62 26q-25 11-50 2t-39-32l-47-82q-14-23-8-49t27-43l53-40q-1-7-1-13.5v-27q0-6.5 1-13.5l-53-40q-21-17-27-43t8-49l47-82q14-23 39-32t50 2l62 26q11-8 23-15t24-12l9-66q4-26 23.5-44t46.5-18h94q27 0 46.5 18t23.5 44l9 66q13 5 24.5 12t22.5 15l62-26q25-11 50-2t39 32l47 82q14 23 8 49t-27 43l-53 40q1 7 1 13.5v27q0 6.5-2 13.5l53 40q21 17 27 43t-8 49l-48 82q-14 23-39 32t-50-2l-60-26q-11 8-23 15t-24 12l-9 66q-4 26-23.5 44T527-80h-94Zm49-260q58 0 99-41t41-99q0-58-41-99t-99-41q-59 0-99.5 41T342-480q0 58 40.5 99t99.5 41Z"
            }
            Icon::Share => {
                "M720-80q-50 0-85-35t-35-85q0-7 1-14.5t3-13.5L322-392q-17 15-38 23.5t-44 8.5q-50 0-85-35t-35-85q0-50 35-85t85-35q23 0 44 8.5t38 23.5l282-164q-2-6-3-13.5t-1-14.5q0-50 35-85t85-35q50 0 85 35t35 85q0 50-35 85t-85 35q-23 0-44-8.5T638-672L356-508q2 6 3 13.5t1 14.5q0 7-1 14.5t-3 13.5l282 164q17-15 38-23.5t44-8.5q50 0 85 35t35 85q0 50-35 85t-85 35Z"
            }
            Icon::Shield => {
                "M480-84q-7 0-13-1t-12-3q-135-45-215-166.5T160-516v-189q0-25 14.5-45t37.5-29l240-90q14-5 28-5t28 5l240 90q23 9 37.5 29t14.5 45v189q0 140-80 261.5T505-88q-6 2-12 3t-13 1Z"
            }
            Icon::Slider => {
                "M480-120q-17 0-28.5-11.5T440-160v-160q0-17 11.5-28.5T480-360q17 0 28.5 11.5T520-320v40h280q17 0 28.5 11.5T840-240q0 17-11.5 28.5T800-200H520v40q0 17-11.5 28.5T480-120Zm-320-80q-17 0-28.5-11.5T120-240q0-17 11.5-28.5T160-280h160q17 0 28.5 11.5T360-240q0 17-11.5 28.5T320-200H160Zm160-160q-17 0-28.5-11.5T280-400v-40H160q-17 0-28.5-11.5T120-480q0-17 11.5-28.5T160-520h120v-40q0-17 11.5-28.5T320-600q17 0 28.5 11.5T360-560v160q0 17-11.5 28.5T320-360Zm160-80q-17 0-28.5-11.5T440-480q0-17 11.5-28.5T480-520h320q17 0 28.5 11.5T840-480q0 17-11.5 28.5T800-440H480Zm160-160q-17 0-28.5-11.5T600-640v-160q0-17 11.5-28.5T640-840q17 0 28.5 11.5T680-800v40h120q17 0 28.5 11.5T840-720q0 17-11.5 28.5T800-680H680v40q0 17-11.5 28.5T640-600Zm-480-80q-17 0-28.5-11.5T120-720q0-17 11.5-28.5T160-760h320q17 0 28.5 11.5T520-720q0 17-11.5 28.5T480-680H160Z"
            }
            Icon::Smartphone => {
                "M280-40q-33 0-56.5-23.5T200-120v-720q0-33 23.5-56.5T280-920h400q33 0 56.5 23.5T760-840v720q0 33-23.5 56.5T680-40H280Zm0-200h400v-480H280v480Z"
            }
            Icon::Sim => {
                "M320-200q17 0 28.5-11.5T360-240q0-17-11.5-28.5T320-280q-17 0-28.5 11.5T280-240q0 17 11.5 28.5T320-200Zm0-160q17 0 28.5-11.5T360-400v-80q0-17-11.5-28.5T320-520q-17 0-28.5 11.5T280-480v80q0 17 11.5 28.5T320-360Zm160 160q17 0 28.5-11.5T520-240v-80q0-17-11.5-28.5T480-360q-17 0-28.5 11.5T440-320v80q0 17 11.5 28.5T480-200Zm0-240q17 0 28.5-11.5T520-480q0-17-11.5-28.5T480-520q-17 0-28.5 11.5T440-480q0 17 11.5 28.5T480-440Zm160 240q17 0 28.5-11.5T680-240q0-17-11.5-28.5T640-280q-17 0-28.5 11.5T600-240q0 17 11.5 28.5T640-200Zm0-160q17 0 28.5-11.5T680-400v-80q0-17-11.5-28.5T640-520q-17 0-28.5 11.5T600-480v80q0 17 11.5 28.5T640-360ZM240-80q-33 0-56.5-23.5T160-160v-447q0-16 6-30.5t17-25.5l194-194q11-11 25.5-17t30.5-6h287q33 0 56.5 23.5T800-800v640q0 33-23.5 56.5T720-80H240Z"
            }
            Icon::Speaker => {
                "M760-481q0-83-44-151.5T598-735q-15-7-22-21.5t-2-29.5q6-16 21.5-23t31.5 0q97 43 155 131.5T840-481q0 108-58 196.5T627-153q-16 7-31.5 0T574-176q-5-15 2-29.5t22-21.5q74-34 118-102.5T760-481ZM280-360H160q-17 0-28.5-11.5T120-400v-160q0-17 11.5-28.5T160-600h120l132-132q19-19 43.5-8.5T480-703v446q0 27-24.5 37.5T412-228L280-360Zm380-120q0 42-19 79.5T591-339q-10 6-20.5.5T560-356v-250q0-12 10.5-17.5t20.5.5q31 25 50 63t19 80Z"
            }
            Icon::Star => {
                "m354-287 126-76 126 77-33-144 111-96-146-13-58-136-58 135-146 13 111 97-33 143Zm126 18L314-169q-11 7-23 6t-21-8q-9-7-14-17.5t-2-23.5l44-189-147-127q-10-9-12.5-20.5T140-571q4-11 12-18t22-9l194-17 75-178q5-12 15.5-18t21.5-6q11 0 21.5 6t15.5 18l75 178 194 17q14 2 22 9t12 18q4 11 1.5 22.5T809-528L662-401l44 189q3 13-2 23.5T690-171q-9 7-21 8t-23-6L480-269Zm0-201Z"
            }
            Icon::Starred => {
                "M480-269 314-169q-11 7-23 6t-21-8q-9-7-14-17.5t-2-23.5l44-189-147-127q-10-9-12.5-20.5T140-571q4-11 12-18t22-9l194-17 75-178q5-12 15.5-18t21.5-6q11 0 21.5 6t15.5 18l75 178 194 17q14 2 22 9t12 18q4 11 1.5 22.5T809-528L662-401l44 189q3 13-2 23.5T690-171q-9 7-21 8t-23-6L480-269Z"
            }
            Icon::Storage => {
                "M200-160q-33 0-56.5-23.5T120-240q0-33 23.5-56.5T200-320h560q33 0 56.5 23.5T840-240q0 33-23.5 56.5T760-160H200Zm0-480q-33 0-56.5-23.5T120-720q0-33 23.5-56.5T200-800h560q33 0 56.5 23.5T840-720q0 33-23.5 56.5T760-640H200Zm0 240q-33 0-56.5-23.5T120-480q0-33 23.5-56.5T200-560h560q33 0 56.5 23.5T840-480q0 33-23.5 56.5T760-400H200Zm40-280q17 0 28.5-11.5T280-720q0-17-11.5-28.5T240-760q-17 0-28.5 11.5T200-720q0 17 11.5 28.5T240-680Zm0 240q17 0 28.5-11.5T280-480q0-17-11.5-28.5T240-520q-17 0-28.5 11.5T200-480q0 17 11.5 28.5T240-440Zm0 240q17 0 28.5-11.5T280-240q0-17-11.5-28.5T240-280q-17 0-28.5 11.5T200-240q0 17 11.5 28.5T240-200Z"
            }
            Icon::Timer => {
                "M400-840q-17 0-28.5-11.5T360-880q0-17 11.5-28.5T400-920h160q17 0 28.5 11.5T600-880q0 17-11.5 28.5T560-840H400Zm80 440q17 0 28.5-11.5T520-440v-160q0-17-11.5-28.5T480-640q-17 0-28.5 11.5T440-600v160q0 17 11.5 28.5T480-400Zm0 320q-74 0-139.5-28.5T226-186q-49-49-77.5-114.5T120-440q0-74 28.5-139.5T226-694q49-49 114.5-77.5T480-800q62 0 119 20t107 58l28-28q11-11 28-11t28 11q11 11 11 28t-11 28l-28 28q38 50 58 107t20 119q0 74-28.5 139.5T734-186q-49 49-114.5 77.5T480-80Z"
            }
            Icon::Unarchive => {
                "M480-253q17 0 28.5-11.5T520-293v-128l36 36q11 11 28 11t28-11q11-11 11-28t-11-28L508-544q-12-12-28-12t-28 12L348-441q-11 11-11 28t11 28q11 11 28 11t28-11l36-36v128q0 17 11.5 28.5T480-253ZM200-120q-33 0-56.5-23.5T120-200v-499q0-14 4.5-27t13.5-24l50-61q11-14 27.5-21.5T250-840h460q18 0 34.5 7.5T772-811l50 61q9 11 13.5 24t4.5 27v499q0 33-23.5 56.5T760-120H200Zm16-600h528l-34-40H250l-34 40Z"
            }
            Icon::Unread => {
                "M760-640q-50 0-85-35t-35-85q0-50 35-85t85-35q50 0 85 35t35 85q0 50-35 85t-85 35ZM160-160q-33 0-56.5-23.5T80-240v-480q0-33 23.5-56.5T160-800h364q16 0 26.5 12t9.5 28q0 11 1 20.5t3 19.5q7 32 23 59.5t39 48.5l-146 92-268-168q-17-11-34.5-1T160-659q0 9 4 16.5t12 12.5l283 177q10 6 21 6t21-6l190-119q17 6 34 9t35 3q18 0 36-3t35-10q17-7 33 2t16 26v305q0 33-23.5 56.5T800-160H160Z"
            }
            Icon::Update => {
                "M280-40q-33 0-56.5-23.5T200-120v-720q0-33 23.5-56.5T280-920h400q33 0 56.5 23.5T760-840v720q0 33-23.5 56.5T680-40H280Zm0-200h400v-480H280v480Zm160-234v-126q0-17 11.5-28.5T480-640q17 0 28.5 11.5T520-600v126l36-35q11-11 27.5-11t28.5 12q11 11 11 28t-11 28L508-348q-12 12-28 12t-28-12L348-452q-11-11-11.5-27.5T348-508q11-11 27.5-11.5T404-509l36 35Z"
            }
            Icon::Wifi => {
                "M480-120q-42 0-71-29t-29-71q0-42 29-71t71-29q42 0 71 29t29 71q0 42-29 71t-71 29Zm0-440q75 0 142.5 24T745-470q20 15 20.5 39.5T748-388q-17 17-42 17.5T661-384q-38-26-84-41t-97-15q-51 0-97 15t-84 41q-20 14-45 13t-42-18q-17-18-17-42.5t20-39.5q55-42 122.5-65.5T480-560Zm0-240q125 0 235.5 41T914-643q20 17 21 42t-17 43q-17 17-42 17.5T831-556q-72-59-161.5-91.5T480-680q-100 0-189.5 32.5T129-556q-20 16-45 15.5T42-558q-18-18-17-43t21-42q88-75 198.5-116T480-800Z"
            }
            Icon::Add => {
                "M440-440H240q-17 0-28.5-11.5T200-480q0-17 11.5-28.5T240-520h200v-200q0-17 11.5-28.5T480-760q17 0 28.5 11.5T520-720v200h200q17 0 28.5 11.5T760-480q0 17-11.5 28.5T720-440H520v200q0 17-11.5 28.5T480-200q-17 0-28.5-11.5T440-240v-200Z"
            }
            Icon::Music => {
                "M400-120q-66 0-113-47t-47-113q0-66 47-113t113-47q23 0 42.5 5.5T480-418v-342q0-33 23.5-56.5T560-840h120q17 0 28.5 11.5T720-800v80q0 17-11.5 28.5T680-680H560v400q0 66-47 113t-113 47Z"
            }
            Icon::Remove => {
                "M240-440q-17 0-28.5-11.5T200-480q0-17 11.5-28.5T240-520h480q17 0 28.5 11.5T760-480q0 17-11.5 28.5T720-440H240Z"
            }
            Icon::Reset => {
                "M480-120q-138 0-240.5-91.5T122-440h82q14 104 92.5 172T480-200q117 0 198.5-81.5T760-480q0-117-81.5-198.5T480-760q-69 0-129 32t-101 88h110v80H120v-240h80v94q51-64 124.5-99T480-840q75 0 140.5 28.5t114 77q48.5 48.5 77 114T840-480q0 75-28.5 140.5t-77 114q-48.5 48.5-114 77T480-120Zm0-280q-33 0-56.5-23.5T400-480q0-33 23.5-56.5T480-560q33 0 56.5 23.5T560-480q0 33-23.5 56.5T480-400Z"
            }
            Icon::Frame => {
                "M160 -800h280V-880H160c-44 0 -80 36 -80 80v280h80V-800zM400 -440l-160 200h480l-120 -160 -81.2 108.4L400 -440zM680 -620c0 -33.2 -26.8 -60 -60 -60S560 -653.2 560 -620s26.8 60 60 60S680 -586.8 680 -620zM800 -880h-280v80h280v280h80V-800c0 -44 -36 -80 -80 -80zM800 -160h-280v80h280c44 0 80 -36 80 -80v-280h-80v280zM160 -440H80v280c0 44 36 80 80 80h280v-80H160v-280z"
            }
            Icon::Bucket => {
                "M662.4 -602.4L304.8 -960L248.4 -903.6l95.2 95.2l-206 206c-23.6 23.6 -23.6 61.6 0 84.8l220 220c11.6 11.6 27.2 17.6 42.4 17.6s30.8 -6 42.4 -17.6l220 -220c23.6 -23.2 23.6 -61.2 0 -84.8zM208.4 -560L400 -751.6L591.6 -560H208.4zM760 -500s-80 86.8 -80 140c0 44 36 80 80 80s80 -36 80 -80c0 -53.2 -80 -140 -80 -140z"
            }
            _ => "",
        }
    }
}

/// `icon`, `size` lp square, in `color`. GPUI paints an svg only in its own
/// text color, never the one it sits in, so the color is not optional.
pub fn icon(icon: Icon, size: gpui::Pixels, color: gpui::Hsla) -> Svg {
    svg()
        .path(icon.path())
        .flex_none()
        .size(size)
        .text_color(color)
}

/// Serves the icons to GPUI under `icons/`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let Some(name) = path
            .strip_prefix("icons/")
            .and_then(|file| file.strip_suffix(".svg"))
        else {
            return Ok(None);
        };
        Ok(ALL.iter().find(|icon| icon.name() == name).map(|icon| {
            if let Some(drawing) = icon.drawing() {
                return Cow::Borrowed(drawing.as_bytes());
            }
            Cow::Owned(
                format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 -960 960 960" fill="black"><path d="{}"/></svg>"#,
                    icon.outline()
                )
                .into_bytes(),
            )
        }))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ALL
            .iter()
            .map(|icon| SharedString::from(icon.path()))
            .filter(|icon_path| icon_path.starts_with(path))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_a_drawing() {
        for (ix, icon) in ALL.iter().enumerate() {
            assert!(
                icon.drawing().is_some() || !icon.outline().is_empty(),
                "{icon:?} draws nothing"
            );
            assert!(
                ALL[..ix].iter().all(|other| other.name() != icon.name()),
                "{icon:?} shares its name"
            );
        }
    }
}
