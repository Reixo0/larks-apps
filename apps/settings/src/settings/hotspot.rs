//! The Hotspot page: shares the phone's connection over Wi-Fi AP mode via
//! NetworkManager (`ipv4.method=shared`, backed by dnsmasq). Lets the user
//! toggle the hotspot, set its SSID, security, password, whether it shows and
//! when it goes off by itself, and lists connected clients.

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use gpui::{
    AsyncApp, Context, Div, Focusable, SharedString, Stateful, Task, WeakEntity, Window, prelude::*,
};
use larks_look_gpui::dp;

use super::page::FAINT;
use super::parts::{ROW_FOOT, ROW_GAP, ROW_HEIGHT, ROW_PAD, RUN_GAP};
use super::{Dialog, Layer, Screen, Settings};

/// Between two looks at who has joined.
const FOLLOW: std::time::Duration = std::time::Duration::from_secs(5);
const CONN_NAME: &str = "Hotspot";
const DEFAULT_SSID: &str = "RedMagic 11 Pro";
/// Channel 6 (2437 MHz) is allowed in every regulatory domain, including
/// ath12k's self-managed world regdomain (channel 13 is disabled, and 5 GHz
/// channels are marked No-IR).
const CHANNEL_24: &str = "6";

#[derive(Clone, Debug)]
struct HotspotClient {
    mac: String,
    ip: String,
    name: String,
}

/// Android's order; WPA2/WPA3 in one is not known to work here yet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Security {
    Wpa3,
    Wpa2,
    Open,
}

impl Security {
    fn name(self) -> &'static str {
        match self {
            Self::Wpa3 => "WPA3-Personal",
            Self::Wpa2 => "WPA2-Personal",
            Self::Open => "None",
        }
    }

    /// From NetworkManager's key-mgmt; a profile without one is open.
    fn of(key_mgmt: &str) -> Self {
        match key_mgmt.trim() {
            "" => Self::Open,
            "sae" => Self::Wpa3,
            _ => Self::Wpa2,
        }
    }
}

/// What the hotspot's profile says.
#[derive(Clone, Debug)]
struct Config {
    ssid: String,
    password: String,
    security: Security,
    hidden: bool,
}

impl Config {
    /// nmcli's properties for it, past the ones that never change.
    fn properties(&self) -> Vec<&str> {
        let mut words = vec![
            "802-11-wireless.ssid",
            &self.ssid,
            "802-11-wireless.hidden",
            if self.hidden { "yes" } else { "no" },
        ];
        let (key_mgmt, pmf) = match self.security {
            // WPA3 needs protected management frames; WPA2 goes without, as
            // older devices ask.
            Security::Wpa3 => ("sae", "3"),
            Security::Wpa2 => ("wpa-psk", "1"),
            Security::Open => return words,
        };
        words.extend([
            "wifi-sec.key-mgmt",
            key_mgmt,
            "wifi-sec.proto",
            "rsn",
            "wifi-sec.pairwise",
            "ccmp",
            "wifi-sec.group",
            "ccmp",
            "wifi-sec.pmf",
            pmf,
            "wifi-sec.psk",
            &self.password,
        ]);
        words
    }
}

/// EvolutionX's times for an empty hotspot, in seconds; 0 for ever.
const IDLE: &[(u32, &str)] = &[
    (0, "Never"),
    (15, "15 seconds"),
    (30, "30 seconds"),
    (60, "1 minute"),
    (120, "2 minutes"),
    (300, "5 minutes"),
    (600, "10 minutes"),
    (1800, "30 minutes"),
    (3600, "1 hour"),
    (7200, "2 hours"),
    (14400, "4 hours"),
    (28800, "8 hours"),
];

#[derive(Clone, Debug)]
struct Snapshot {
    active: bool,
    config: Config,
    clients: Vec<HotspotClient>,
}

pub(super) struct State {
    active: bool,
    config: Config,
    clients: Vec<HotspotClient>,
    loaded: bool,
    busy: bool,
    error: Option<String>,
    task: Option<Task<()>>,
}

impl State {
    pub(super) fn new() -> Self {
        Self {
            active: false,
            config: Config {
                ssid: DEFAULT_SSID.to_owned(),
                password: load_cached_password().unwrap_or_else(default_password),
                security: Security::Wpa2,
                hidden: false,
            },
            clients: Vec::new(),
            loaded: false,
            busy: false,
            error: None,
            task: None,
        }
    }
}

impl Settings {
    /// Reads the hotspot, then again every few seconds while a page about it
    /// is open and it is on, for who joins.
    pub(super) fn refresh_hotspot(&mut self, cx: &mut Context<Self>) {
        self.hotspot.task = Some(cx.spawn(async move |this, cx| {
            Self::follow_hotspot(&this, true, cx).await;
        }));
    }

    async fn follow_hotspot(this: &WeakEntity<Self>, opened: bool, cx: &mut AsyncApp) {
        let mut first = opened;
        loop {
            if !first {
                cx.background_executor().timer(FOLLOW).await;
            }
            let Ok(Some(config)) = this.update(cx, |view, _| {
                let open = matches!(&view.screen, Screen::Page(page)
                    if page.id.starts_with("hotspot") || page.id == "tethering");
                (first || (open && view.hotspot.active)).then(|| view.hotspot.config.clone())
            }) else {
                return;
            };
            let result = cx
                .background_executor()
                .spawn(async move { read_snapshot(config) })
                .await;
            let taken = this.update(cx, |view, cx| {
                view.hotspot.loaded = true;
                view.hotspot.busy = false;
                match result {
                    Ok(snap) => {
                        view.hotspot.active = snap.active;
                        view.hotspot.config = snap.config;
                        view.hotspot.clients = snap.clients;
                        // What went wrong when it was last changed stays said
                        // until the page opens again.
                        if first {
                            view.hotspot.error = None;
                        }
                    }
                    Err(err) => view.hotspot.error = Some(err),
                }
                cx.notify();
            });
            if taken.is_err() {
                return;
            }
            first = false;
        }
    }

    /// Turns the hotspot on or off.
    fn flip_hotspot(&mut self, cx: &mut Context<Self>) {
        if self.hotspot.busy || !self.hotspot.loaded {
            return;
        }
        let on = !self.hotspot.active;
        let config = self.hotspot.config.clone();
        let note = if on {
            "Hotspot turned on"
        } else {
            "Hotspot turned off"
        };
        self.hotspot_action(Some(note), cx, move || {
            if on {
                start_hotspot(&config)
            } else {
                stop_hotspot()
            }
        });
    }

    /// The hotspot's row on Hotspot and tethering: its page, and its switch.
    pub(super) fn hotspot_link(
        &self,
        key: &'static str,
        text: Div,
        ends: (bool, bool),
        live: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.switch_link(
            key,
            text,
            false,
            self.hotspot.active,
            ends,
            live,
            cx,
            |this, window, cx| {
                if let Some(page) = crate::catalog::page("hotspot") {
                    this.open(Screen::Page(page), window, cx)
                }
            },
            |this, _, cx| this.flip_hotspot(cx),
        )
    }

    /// Under the hotspot's name on Hotspot and tethering.
    pub(super) fn hotspot_sharing(&self) -> SharedString {
        let hotspot = &self.hotspot;
        match (&hotspot.error, hotspot.busy, hotspot.active) {
            (Some(error), ..) => error.clone().into(),
            (_, true, true) => "Turning off…".into(),
            (_, true, false) => "Starting hotspot…".into(),
            (_, _, true) => self.hotspot_summary().unwrap_or_default(),
            _ => "Not sharing internet or content with other devices".into(),
        }
    }

    fn hotspot_action(
        &mut self,
        ok_note: Option<&'static str>,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        self.hotspot.busy = true;
        self.hotspot.error = None;
        let fallback = self.hotspot.config.clone();
        cx.notify();
        self.hotspot.task = Some(cx.spawn(async move |this, cx| {
            let (res, snap) = cx
                .background_executor()
                .spawn(async move {
                    let res = work();
                    let snap = read_snapshot(fallback);
                    (res, snap)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.hotspot.busy = false;
                view.hotspot.loaded = true;
                if let Ok(snap) = snap {
                    view.hotspot.active = snap.active;
                    view.hotspot.config = snap.config;
                    view.hotspot.clients = snap.clients;
                }
                match res {
                    Ok(()) => {
                        view.hotspot.error = None;
                        if let Some(note) = ok_note {
                            view.note(note, cx);
                        }
                    }
                    Err(err) => view.hotspot.error = Some(err),
                }
                cx.notify();
            });
            Self::follow_hotspot(&this, false, cx).await;
        }));
    }

    pub(super) fn ask_hotspot_ssid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.hotspot.config.ssid.clone();
        self.text_field
            .update(cx, |input, cx| input.set_text(current, cx));
        self.show(Dialog::HotspotSsid, cx);
        window.focus(&self.text_field.focus_handle(cx), cx);
    }

    pub(super) fn ask_hotspot_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.hotspot.config.password.clone();
        self.text_field
            .update(cx, |input, cx| input.set_text(current, cx));
        self.show(Dialog::HotspotPassword, cx);
        window.focus(&self.text_field.focus_handle(cx), cx);
    }

    pub(super) fn submit_hotspot_ssid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ssid = self.text_field.read(cx).text().trim().to_owned();
        if ssid.is_empty() || ssid.len() > 32 {
            return;
        }
        self.dismiss(window, cx);
        let config = Config {
            ssid,
            ..self.hotspot.config.clone()
        };
        self.keep_hotspot(config, "Hotspot name saved", cx);
    }

    pub(super) fn submit_hotspot_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let password = self.text_field.read(cx).text().trim().to_owned();
        if password.len() < 8 || password.len() > 63 {
            return;
        }
        self.dismiss(window, cx);
        let config = Config {
            password,
            ..self.hotspot.config.clone()
        };
        self.keep_hotspot(config, "Hotspot password saved", cx);
    }

    /// Saves the profile, and starts the hotspot again if it is on.
    fn keep_hotspot(&mut self, config: Config, note: &'static str, cx: &mut Context<Self>) {
        let restart = self.hotspot.active;
        self.hotspot.config = config.clone();
        self.hotspot_action(Some(note), cx, move || save_config(&config, restart));
    }

    pub(super) fn hotspot_security_shown(&self) -> SharedString {
        self.hotspot.config.security.name().into()
    }

    /// A card with a radio mark, `said` under its name.
    fn hotspot_choice(
        &self,
        id: &'static str,
        name: &'static str,
        said: Option<&'static str>,
        on: bool,
        ends: (bool, bool),
    ) -> Stateful<Div> {
        let row = gpui::div()
            .id(id)
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .min_h(dp(ROW_HEIGHT))
            .px(dp(ROW_PAD))
            .py(dp(ROW_FOOT))
            .child(
                gpui::div()
                    .flex_none()
                    .w(dp(40.))
                    .flex()
                    .justify_center()
                    .child(self.radio(on)),
            )
            .child(self.text_column(name, said.map(Into::into)));
        self.card(row, ends)
    }

    pub(super) fn hotspot_security_form(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let live = layer.live() && self.hotspot.loaded && !self.hotspot.busy;
        let now = self.hotspot.config.security;
        let mut choice = |security: Security, ends| {
            let row = self.hotspot_choice(
                security.name(),
                security.name(),
                None,
                now == security,
                ends,
            );
            self.live(row, live && now != security, cx, move |this, _, cx| {
                let config = Config {
                    security,
                    ..this.hotspot.config.clone()
                };
                this.keep_hotspot(config, "Hotspot security saved", cx)
            })
        };
        let wpa3 = choice(Security::Wpa3, (true, false));
        let wpa2 = choice(Security::Wpa2, (false, false));
        let open = choice(Security::Open, (false, true));
        let mixed = self
            .hotspot_choice(
                "WPA2/WPA3",
                "WPA2/WPA3-Personal",
                None,
                false,
                (false, false),
            )
            .opacity(FAINT);
        let mut parts = Vec::new();
        if let Some(error) = &self.hotspot.error {
            parts.push(self.note_line(error.clone()));
        }
        parts.push(
            self.cards()
                .child(wpa3)
                .child(mixed)
                .child(wpa2)
                .child(open),
        );
        parts.push(self.footer("Older devices may not find or join a WPA3 hotspot"));
        parts
    }

    /// The radio only listens on 5 and 6 GHz until it hears a country there,
    /// so those cannot be offered.
    pub(super) fn hotspot_speed_form(&self, _: &mut Context<Self>) -> Vec<Div> {
        let faster = "Fast speeds. This dual-band hotspot is compatible with most devices.";
        let fastest = "Fastest speeds. This dual-band hotspot is compatible with most devices.";
        vec![
            self.intro(
                "Choose a frequency for your hotspot. The frequency affects the connection speed \
                 and what types of devices can find your hotspot.",
            ),
            self.chip_row("Preferred frequency"),
            self.cards()
                .child(self.hotspot_choice(
                    "2.4",
                    "2.4 GHz",
                    Some("Slower speeds. Compatible with most devices."),
                    true,
                    (true, false),
                ))
                .child(
                    self.hotspot_choice("5", "2.4 and 5 GHz", Some(faster), false, (false, false))
                        .opacity(FAINT),
                )
                .child(
                    self.hotspot_choice("6", "2.4 and 6 GHz", Some(fastest), false, (false, true))
                        .opacity(FAINT),
                ),
            self.footer("This phone cannot start a hotspot on 5 or 6 GHz yet."),
        ]
    }

    /// Who is connected, over the page's own rows.
    pub(super) fn hotspot_devices_form(&self, parts: &mut Vec<Div>) {
        if self.hotspot.clients.is_empty() {
            parts.push(self.footer(
                "No clients are currently available. Connected devices will be listed here when \
                 available.",
            ));
            return;
        }
        let clients = self.hotspot.clients.clone();
        parts.push(self.chip_row("Connected devices"));
        parts.push(self.rows_island(clients.into_iter(), |client, ends| {
            let title = if client.name.is_empty() || client.name == "*" {
                client.mac.clone()
            } else {
                client.name
            };
            let detail = if client.ip.is_empty() {
                client.mac.clone()
            } else {
                format!("{} · {}", client.ip, client.mac)
            };
            self.row(
                SharedString::from(format!("hotspot-client-{}", client.mac)),
                None,
                title,
                Some(detail.into()),
                ends,
            )
        }));
    }

    fn idle_shown(&self) -> SharedString {
        match self.dns.kept.as_ref().map(|kept| kept.hotspot_idle) {
            None => "Not available".into(),
            Some(0) => "Never".into(),
            Some(_) => "When no devices are connected".into(),
        }
    }

    fn choose_idle(&mut self, cx: &mut Context<Self>) {
        let Some(kept) = &self.dns.kept else { return };
        let seconds = kept.hotspot_idle;
        let picked = IDLE
            .iter()
            .position(|(time, _)| *time == seconds)
            .unwrap_or(0);
        self.show(
            Dialog::Pick {
                title: "Turn off hotspot automatically".into(),
                options: IDLE.iter().map(|(_, name)| (*name).into()).collect(),
                picked,
                pick: Rc::new(|this, option, _, cx| {
                    let seconds = IDLE[option].0.to_string();
                    this.send_dns(None, vec!["hotspot-idle".into(), seconds], cx)
                }),
            },
            cx,
        );
    }

    pub(super) fn hotspot_summary(&self) -> Option<SharedString> {
        if !self.hotspot.loaded {
            return None;
        }
        if !self.hotspot.active {
            return Some("Off".into());
        }
        let n = self.hotspot.clients.len();
        Some(if n == 0 {
            format!("On · {}", self.hotspot.config.ssid).into()
        } else if n == 1 {
            format!("On · {} · 1 device", self.hotspot.config.ssid).into()
        } else {
            format!("On · {} · {n} devices", self.hotspot.config.ssid).into()
        })
    }

    pub(super) fn hotspot_page(
        &self,
        sections: &'static [crate::catalog::Section],
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let live = layer.live() && !self.hotspot.busy;
        let mut parts = Vec::new();

        if let Some(err) = &self.hotspot.error {
            parts.push(self.note_line(err.clone()));
        }

        if !self.hotspot.loaded {
            parts.push(self.note_line("Checking hotspot status…"));
            return parts;
        }

        // Android's pill says nothing under its title; ours says it is at work.
        let said = self.hotspot.busy.then(|| {
            if self.hotspot.active {
                "Turning off…"
            } else {
                "Starting hotspot…"
            }
            .into()
        });
        let switch = self.main_switch(
            "hotspot-toggle",
            "Use Wi-Fi hotspot",
            said,
            self.hotspot.active,
        );
        let switch = self.live(switch, live, cx, |this, _, cx| this.flip_hotspot(cx));

        let ssid_row = self.row(
            "hotspot-ssid",
            None,
            "Hotspot name",
            Some(self.hotspot.config.ssid.clone().into()),
            (true, false),
        );
        let ssid_row = self.live(ssid_row, live, cx, |this, window, cx| {
            this.ask_hotspot_ssid(window, cx);
        });

        let pw_row = self.row(
            "hotspot-password",
            None,
            "Hotspot password",
            // Never in the clear on the page.
            Some("\u{2022}".repeat(8).into()),
            (false, false),
        );
        let pw_row = self.live(pw_row, live, cx, |this, window, cx| {
            this.ask_hotspot_password(window, cx);
        });

        let idle_row = self.row(
            "hotspot-idle",
            None,
            "Turn off hotspot automatically",
            Some(self.idle_shown()),
            (false, false),
        );
        let idle_row = self.live(
            idle_row,
            live && self.dns.kept.is_some(),
            cx,
            |this, _, cx| this.choose_idle(cx),
        );
        let hidden = self.hotspot.config.hidden;
        let hidden_row = self
            .row(
                "hotspot-hidden",
                None,
                "Hidden network",
                Some(
                    "Your mobile hotspot's name won't appear in the list of available networks."
                        .into(),
                ),
                (false, true),
            )
            .child(self.toggle(hidden));
        let hidden_row = self.live(hidden_row, live, cx, move |this, _, cx| {
            let config = Config {
                hidden: !hidden,
                ..this.hotspot.config.clone()
            };
            this.keep_hotspot(config, "Hotspot settings saved", cx)
        });

        // Android's order, with what the phone cannot do yet among the rest.
        let listed = |name: &str, cx: &mut Context<Self>| {
            sections
                .iter()
                .flat_map(|section| section.items)
                .find(|item| item.key == name)
                .map(|item| self.setting(item, false, false, layer, cx))
        };
        let locked = self.hotspot.config.security != Security::Open;
        let cards = self
            .cards()
            .child(ssid_row)
            .children(listed("hotspot.security", cx))
            .children(locked.then_some(pw_row))
            .child(idle_row)
            .children(listed("hotspot.speed", cx))
            .children(listed("hotspot.instant", cx))
            .children(listed("hotspot.devices", cx))
            .child(hidden_row);
        parts.push(gpui::div().child(switch).child(cards.pt(dp(RUN_GAP))));
        parts
    }
}

fn psk_cache_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".config/larks/hotspot.psk"))
}

fn load_cached_password() -> Option<String> {
    let path = psk_cache_path()?;
    let text = fs::read_to_string(path).ok()?;
    let pw = text.trim().to_owned();
    if pw.len() >= 8 && pw.len() <= 63 {
        Some(pw)
    } else {
        None
    }
}

fn save_cached_password(password: &str) {
    let Some(path) = psk_cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::write(&path, format!("{password}\n")).is_ok() {
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
}

fn default_password() -> String {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(12345678, |d| d.as_nanos() as u64);
    const CHARS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut x = seed ^ 0x9e37_79b9_7f4a_7c15;
    let mut out = String::with_capacity(10);
    for _ in 0..10 {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        out.push(CHARS[((x >> 32) as usize) % CHARS.len()] as char);
    }
    out
}

fn nmcli(args: &[&str]) -> Result<String, String> {
    let out = Command::new("nmcli")
        .args(args)
        .output()
        .map_err(|err| format!("nmcli failed to start: {err}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        Err(if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("nmcli exited with {}", out.status)
        })
    }
}

fn hotspot_exists() -> bool {
    nmcli(&["-g", "connection.id", "connection", "show", CONN_NAME]).is_ok()
}

/// The profile as it is, `config` for what it does not say.
fn read_snapshot(mut config: Config) -> Result<Snapshot, String> {
    let active_out = nmcli(&["-t", "-f", "NAME,STATE", "connection", "show", "--active"])?;
    let active = active_out.lines().any(|line| {
        let Some((name, state)) = line.rsplit_once(':') else {
            return false;
        };
        name == CONN_NAME && (state == "activated" || state == "activating")
    });

    let read = |property: &str| {
        nmcli(&["-s", "-g", property, "connection", "show", CONN_NAME])
            .ok()
            .map(|value| value.trim().to_owned())
    };
    if let Some(ssid) = read("802-11-wireless.ssid").filter(|ssid| !ssid.is_empty()) {
        config.ssid = ssid;
        config.hidden = read("802-11-wireless.hidden").is_some_and(|value| value == "yes");
        // An open profile has no security at all, and nmcli says nothing.
        config.security =
            Security::of(&read("802-11-wireless-security.key-mgmt").unwrap_or_default());
    }
    if let Some(password) = read("802-11-wireless-security.psk").filter(|psk| !psk.is_empty()) {
        config.password = password;
        save_cached_password(&config.password);
    } else if let Some(cached) = load_cached_password() {
        config.password = cached;
    }

    let clients = if active { read_clients() } else { Vec::new() };
    Ok(Snapshot {
        active,
        config,
        clients,
    })
}

fn ensure_profile(config: &Config) -> Result<(), String> {
    save_cached_password(&config.password);
    let fixed = [
        "802-11-wireless.mode",
        "ap",
        "802-11-wireless.band",
        "bg",
        "802-11-wireless.channel",
        CHANNEL_24,
        "ipv4.method",
        "shared",
        "ipv6.method",
        "disabled",
        "connection.autoconnect",
        "no",
    ];
    let mut args = if hotspot_exists() {
        if config.security == Security::Open {
            let secured = nmcli(&[
                "-g",
                "802-11-wireless-security.key-mgmt",
                "connection",
                "show",
                CONN_NAME,
            ]);
            if secured.is_ok_and(|key_mgmt| !key_mgmt.trim().is_empty()) {
                nmcli(&[
                    "connection",
                    "modify",
                    CONN_NAME,
                    "remove",
                    "802-11-wireless-security",
                ])?;
            }
        }
        vec!["connection", "modify", CONN_NAME]
    } else {
        // nmcli asks for the network's name when adding.
        vec![
            "connection",
            "add",
            "type",
            "wifi",
            "ifname",
            "wlan0",
            "con-name",
            CONN_NAME,
            "ssid",
            &config.ssid,
        ]
    };
    args.extend(fixed);
    args.extend(config.properties());
    nmcli(&args).map(|_| ())
}

fn save_config(config: &Config, restart: bool) -> Result<(), String> {
    ensure_profile(config)?;
    if restart {
        let _ = nmcli(&["connection", "down", CONN_NAME]);
        nmcli(&["connection", "up", CONN_NAME])?;
    }
    Ok(())
}

fn start_hotspot(config: &Config) -> Result<(), String> {
    ensure_profile(config)?;
    nmcli(&["connection", "up", CONN_NAME])?;
    Ok(())
}

fn stop_hotspot() -> Result<(), String> {
    nmcli(&["connection", "down", CONN_NAME])?;
    Ok(())
}

fn read_clients() -> Vec<HotspotClient> {
    let mut leases: HashMap<String, (String, String)> = HashMap::new();
    if let Ok(text) = fs::read_to_string("/var/lib/NetworkManager/dnsmasq-wlan0.leases") {
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 4 {
                let mac = parts[1].to_ascii_lowercase();
                let ip = parts[2].to_owned();
                let name = parts[3].to_owned();
                leases.insert(mac, (ip, name));
            }
        }
    }

    let mut clients = Vec::new();
    if let Ok(out) = Command::new("iw")
        .args(["dev", "wlan0", "station", "dump"])
        .output()
    {
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("Station ") {
                if let Some(mac) = rest.split_whitespace().next() {
                    let key = mac.to_ascii_lowercase();
                    let (ip, name) = leases.remove(&key).unwrap_or_default();
                    clients.push(HotspotClient { mac: key, ip, name });
                }
            }
        }
    }

    // Fallback to lease entries if `iw` returned nothing (e.g. permission)
    if clients.is_empty() {
        for (mac, (ip, name)) in leases {
            clients.push(HotspotClient { mac, ip, name });
        }
    }
    clients
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn security_survives_the_profile() {
        let config = |security| Config {
            ssid: "Phone".into(),
            password: "12345678".into(),
            security,
            hidden: true,
        };
        for security in [Security::Wpa3, Security::Wpa2] {
            let config = config(security);
            let words = config.properties();
            let at = words
                .iter()
                .position(|word| *word == "wifi-sec.key-mgmt")
                .unwrap();
            assert_eq!(Security::of(words[at + 1]), security);
            assert_eq!(words.len() % 2, 0);
        }
        // An open one never carries the password along.
        let open = config(Security::Open);
        assert!(!open.properties().contains(&"12345678"));
        assert_eq!(Security::of("\n"), Security::Open);
    }
}
