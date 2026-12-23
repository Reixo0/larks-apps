//! Private DNS, as EvolutionX has it: a mode, a few known providers or one
//! typed in, and whether a VPN sets it aside. `nx809j-network` keeps what is
//! chosen and hands it to systemd-resolved, as root.

use std::fs;
use std::process::Command;
use std::rc::Rc;

use gpui::{Context, Div, Focusable, SharedString, Window, prelude::*};

use super::{Dialog, Layer, Settings};

const HELPER: &str = "/usr/libexec/nx809j-network";
const STATE: &str = "/etc/nx809j-network.json";

/// EvolutionX's providers, in its order.
const PROVIDERS: &[(&str, &str)] = &[
    ("Cloudflare DNS", "one.one.one.one"),
    (
        "Cloudflare Block Malware DNS",
        "security.cloudflare-dns.com",
    ),
    (
        "Cloudflare Block Malware and Adult Content DNS",
        "family.cloudflare-dns.com",
    ),
    ("AdGuard DNS", "dns.adguard.com"),
    ("Open DNS", "dns.opendns.com"),
    ("Cleanbrowsing DNS", "security-filter-dns.cleanbrowsing.org"),
    ("Quad9 DNS", "dns.quad9.net"),
    ("Quad9 Unsecured DNS", "dns10.quad9.net"),
    ("Quad9 with ECS DNS", "dns11.quad9.net"),
    ("Quad9 Unsecured with ECS DNS", "dns12.quad9.net"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Mode {
    #[default]
    Off,
    Automatic,
    Host(String),
}

impl Mode {
    /// Its place in the dialog: Off, the providers, Automatic, a hostname.
    fn option(&self) -> usize {
        match self {
            Self::Off => 0,
            Self::Automatic => PROVIDERS.len() + 1,
            Self::Host(host) => PROVIDERS
                .iter()
                .position(|(_, known)| known == host)
                .map_or(PROVIDERS.len() + 2, |ix| ix + 1),
        }
    }

    fn shown(&self) -> SharedString {
        match self {
            Self::Off => "Off".into(),
            Self::Automatic => "Automatic".into(),
            Self::Host(host) => PROVIDERS
                .iter()
                .find(|(_, known)| known == host)
                .map_or_else(|| host.clone().into(), |(name, _)| (*name).into()),
        }
    }

    fn arguments(&self) -> Vec<String> {
        match self {
            Self::Off => vec!["dns".into(), "off".into()],
            Self::Automatic => vec!["dns".into(), "auto".into()],
            Self::Host(host) => vec!["dns".into(), "host".into(), host.clone()],
        }
    }
}

/// What `nx809j-network` keeps.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Kept {
    mode: Mode,
    vpn_off: bool,
    /// Seconds an empty hotspot stays on; 0 for ever.
    pub(super) hotspot_idle: u32,
}

impl Kept {
    /// Nothing without the helper; the defaults before anything was chosen.
    fn read() -> Option<Self> {
        fs::metadata(HELPER).ok()?;
        Some(fs::read_to_string(STATE).map_or_else(|_| Self::default(), |text| Self::of(&text)))
    }

    fn of(text: &str) -> Self {
        let json: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
        let mode = match (json["mode"].as_str(), json["host"].as_str()) {
            (Some("auto"), _) => Mode::Automatic,
            (Some("host"), Some(host)) if !host.is_empty() => Mode::Host(host.to_owned()),
            _ => Mode::Off,
        };
        Self {
            mode,
            vpn_off: json["vpnOff"].as_bool().unwrap_or(false),
            hotspot_idle: json["hotspotIdle"]
                .as_u64()
                .and_then(|seconds| u32::try_from(seconds).ok())
                .unwrap_or(0),
        }
    }
}

/// Runs the helper as root; what it says when it fails is for the user.
pub(super) fn ask_helper(arguments: &[String]) -> Result<(), String> {
    let out = Command::new("sudo")
        .args(["-n", HELPER])
        .args(arguments)
        .output()
        .map_err(|error| error.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    Err(said
        .lines()
        .last()
        .unwrap_or("Not available")
        .trim()
        .to_owned())
}

pub(super) struct State {
    pub(super) kept: Option<Kept>,
    /// The mode on its way to the helper, which looks the provider up first.
    wanted: Option<Mode>,
    error: Option<SharedString>,
}

impl State {
    pub(super) fn new() -> Self {
        Self {
            kept: Kept::read(),
            wanted: None,
            error: None,
        }
    }
}

impl Settings {
    pub(super) fn refresh_dns(&mut self, cx: &mut Context<Self>) {
        self.dns.kept = Kept::read();
        self.dns.error = None;
        cx.notify();
    }

    pub(super) fn dns_summary(&self) -> SharedString {
        match &self.dns.kept {
            Some(kept) => kept.mode.shown(),
            None => "Not available".into(),
        }
    }

    pub(super) fn dns_page(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(kept) = &self.dns.kept else {
            return vec![self.note_line("Not available")];
        };
        let live = layer.live() && self.dns.wanted.is_none();
        let said = match (&self.dns.wanted, &self.dns.error) {
            (Some(_), _) => "Connecting…".into(),
            (None, Some(error)) => error.clone(),
            (None, None) => kept.mode.shown(),
        };
        let mode = self.row(
            "dns.mode",
            None,
            "Select Private DNS Mode",
            Some(said),
            (true, false),
        );
        let mode = self.live(mode, live, cx, |this, _, cx| this.choose_dns(cx));
        let vpn = self
            .row(
                "dns.vpn",
                None,
                "Disable for VPN",
                Some(
                    "Disable the private DNS when connected to a VPN\n\
                     Will restore upon disconnecting"
                        .into(),
                ),
                (false, true),
            )
            .child(self.toggle(kept.vpn_off));
        let on = !kept.vpn_off;
        let vpn = self.live(vpn, live, cx, move |this, _, cx| {
            let value = if on { "on" } else { "off" };
            this.send_dns(None, vec!["dns-vpn".into(), value.into()], cx)
        });
        vec![
            self.cards().child(mode).child(vpn),
            self.footer(
                "Android apps have their own Private DNS, in Android (LarksDroid) > Android \
                 settings.",
            ),
        ]
    }

    fn choose_dns(&mut self, cx: &mut Context<Self>) {
        let Some(kept) = &self.dns.kept else { return };
        let picked = kept.mode.option();
        let mut options: Vec<SharedString> = vec!["Off".into()];
        options.extend(PROVIDERS.iter().map(|(name, _)| SharedString::from(*name)));
        options.push("Automatic".into());
        options.push("Private DNS provider hostname".into());
        self.show(
            Dialog::Pick {
                title: "Select Private DNS Mode".into(),
                options,
                picked,
                pick: Rc::new(|this, option, window, cx| {
                    let mode = match option {
                        0 => Mode::Off,
                        ix if ix <= PROVIDERS.len() => Mode::Host(PROVIDERS[ix - 1].1.to_owned()),
                        ix if ix == PROVIDERS.len() + 1 => Mode::Automatic,
                        _ => return this.ask_dns_host(window, cx),
                    };
                    this.set_dns(mode, cx)
                }),
            },
            cx,
        );
    }

    fn ask_dns_host(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = match self.dns.kept.as_ref().map(|kept| &kept.mode) {
            Some(Mode::Host(host)) => host.clone(),
            _ => String::new(),
        };
        self.text_field
            .update(cx, |input, cx| input.set_text(current, cx));
        self.show(Dialog::DnsHost, cx);
        window.focus(&self.text_field.focus_handle(cx), cx);
    }

    pub(super) fn submit_dns_host(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = self.text_field.read(cx).text().trim().to_lowercase();
        if host.is_empty() {
            return;
        }
        self.dismiss(window, cx);
        self.set_dns(Mode::Host(host), cx);
    }

    fn set_dns(&mut self, mode: Mode, cx: &mut Context<Self>) {
        let arguments = mode.arguments();
        self.send_dns(Some(mode), arguments, cx);
    }

    pub(super) fn send_dns(
        &mut self,
        mode: Option<Mode>,
        arguments: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        self.dns.wanted = mode;
        self.dns.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let sent = cx
                .background_executor()
                .spawn(async move { ask_helper(&arguments) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.dns.wanted = None;
                view.dns.kept = Kept::read();
                view.dns.error = sent.err().map(SharedString::from);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_has_its_own_option() {
        assert_eq!(Mode::Off.option(), 0);
        for (ix, (name, host)) in PROVIDERS.iter().enumerate() {
            let mode = Mode::Host((*host).to_owned());
            assert_eq!(mode.option(), ix + 1);
            assert_eq!(mode.shown(), *name);
        }
        assert_eq!(Mode::Automatic.option(), 11);
        assert_eq!(Mode::Host("dns.example.com".into()).option(), 12);
    }

    #[test]
    fn a_broken_state_is_off() {
        assert_eq!(Kept::of("{"), Kept::default());
        assert_eq!(Kept::of(r#"{"mode":"host","host":""}"#).mode, Mode::Off);
        let kept = Kept::of(r#"{"mode":"host","host":"a.b","vpnOff":true,"hotspotIdle":600}"#);
        assert_eq!(kept.mode, Mode::Host("a.b".into()));
        assert!(kept.vpn_off);
        assert_eq!(kept.hotspot_idle, 600);
    }
}
