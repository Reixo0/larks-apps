//! One saved Wi-Fi network, as Android's Network details: how it stands,
//! Forget, Disconnect or Connect and Share, what the connection is and how
//! the network is joined. Its Privacy page, the code that shares it, and the
//! dialog behind the pencil, for its password and its address.

use std::net::Ipv4Addr;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    ClipboardItem, Context, Div, Focusable, FontWeight, SharedString,
    Stateful, Window, bounds, div, point, prelude::*, px, size,
};
use larks_look::words::fill;
use larks_look_gpui::{Icon, dp, icon, on_long_press, say, solid, sp, weight};

use super::networks::refused;
use super::{Behind, Dialog, Layer, Screen, Settings};
use crate::wifi::{self, Address, Change, Fixed, Metered, Phase};
use crate::{lock, qr};

const METERED: [(Metered, &str); 3] = [
    (Metered::Auto, "Detect automatically"),
    (Metered::Yes, "Treat as metered"),
    (Metered::No, "Treat as unmetered"),
];

/// Android's three, in its order. Its default is the first; this phone's is
/// its own address, which NetworkManager is set to (60-nx809j-wifi-mac.conf).
const ADDRESSES: [(Address, &str); 3] = [
    (Address::Fresh, "Use per-connection randomized MAC"),
    (Address::Random, "Use per-network randomized MAC"),
    (Address::Default, "Use device MAC (default)"),
];

/// The code's side on the Share page, dp (qrcode_size).
const CODE: f32 = 264.0;
/// Light modules a reader needs around a code.
const QUIET: usize = 4;

/// The network on the Share page, there only while it is open.
pub(super) struct Shared {
    code: qr::Code,
    /// The page's line over the code.
    said: SharedString,
    password: Option<SharedString>,
}

/// The edit dialog's address fields: what is over each, and the example in
/// it.
pub(super) const IP_FIELDS: [(&str, &str); 5] = [
    ("IP address", "192.168.1.128"),
    ("Gateway", "192.168.1.1"),
    ("Network prefix length", "24"),
    ("DNS 1 (unless overridden by Private DNS)", "192.168.1.1"),
    ("DNS 2 (unless overridden by Private DNS)", "192.168.1.2"),
];

fn address_option(address: Address) -> usize {
    match address {
        Address::Fresh => 0,
        Address::Random => 1,
        Address::Default | Address::Device => 2,
    }
}

impl Settings {
    /// One of a page's round actions over its name (ActionButtonsPreference).
    fn action(
        &self,
        id: &'static str,
        (glyph, label): (Icon, &'static str),
        ready: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Div {
        let look = &self.look;
        let (fill, ink) = if ready {
            (solid(look.container), solid(look.on_container))
        } else {
            (
                solid(look.palette.foreground).opacity(0.06),
                solid(look.palette.foreground).opacity(0.38),
            )
        };
        let pill = div()
            .id(id)
            .w(dp(72.))
            .h(dp(56.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(fill)
            .child(icon(glyph, dp(24.), ink));
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(dp(6.))
            .child(self.live(pill, ready, cx, action))
            .child(
                div()
                    .text_size(sp(14.))
                    .font_weight(weight(FontWeight::MEDIUM))
                    .child(say(label)),
            )
    }

    pub(super) fn network(
        &self,
        id: &SharedString,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let state = &self.wifi.state;
        let Some(saved) = state.saved(id) else {
            return vec![self.chip_row("This network is no longer saved")];
        };
        let live = layer.live();
        let on = self.on_network(id);
        let near = state.in_range(id).cloned();
        let (glyph, status) = self.standing(id);
        let edits = self.wifi.link.as_ref().is_some_and(wifi::Link::edits);

        let header = div()
            .flex()
            .flex_col()
            .items_center()
            .pt(dp(8.))
            .child(self.tile(glyph, 72.))
            .child(
                div()
                    .pt(dp(16.))
                    .max_w_full()
                    .truncate()
                    .text_size(sp(24.))
                    .child(saved.name.clone()),
            )
            .child(
                div()
                    .pt(dp(2.))
                    .text_size(sp(14.))
                    .text_color(solid(self.look.palette.secondary))
                    .child(say(status)),
            );
        let forget = {
            let saved = saved.clone();
            self.action(
                "forget",
                (Icon::Delete, "Forget"),
                live,
                cx,
                move |this, _, cx| this.ask_forget(saved.clone(), cx),
            )
        };
        let connect = if on.is_some() {
            self.action(
                "disconnect",
                (Icon::Close, "Disconnect"),
                live,
                cx,
                |this, _, cx| this.disconnect(cx),
            )
        } else {
            let join = near.clone().filter(|_| state.enabled);
            let ready = live && join.is_some();
            self.action(
                "connect",
                (Icon::Wifi, "Connect"),
                ready,
                cx,
                move |this, window, cx| {
                    if let Some(network) = join.clone() {
                        this.join(network, None, window, cx)
                    }
                },
            )
        };
        let share = {
            let ready = live && edits && saved.security != wifi::Security::Enterprise;
            let id = id.clone();
            self.action(
                "share",
                (Icon::QrCode, "Share"),
                ready,
                cx,
                move |this, window, cx| this.ask_share(id.clone(), window, cx),
            )
        };
        let actions = div()
            .flex()
            .pt(dp(24.))
            .pb(dp(24.))
            .child(forget)
            .child(connect)
            .child(share);
        let mut parts = vec![div().child(header).child(actions)];

        let connected = on.filter(|on| on.phase == Some(Phase::Connected));
        let mut rows: Vec<Row> = Vec::new();
        let strength = connected
            .and_then(|on| on.strength)
            .or(near.as_ref().map(|near| near.strength));
        if let Some(strength) = strength {
            rows.push(Row::says(
                "signal",
                super::networks::signal(strength),
                "Signal strength",
                wifi::quality(strength),
            ));
        }
        if let Some(frequency) = connected.and_then(|on| on.frequency) {
            rows.push(Row::says(
                "frequency",
                Icon::Frequency,
                "Frequency",
                wifi::band(frequency),
            ));
        }
        let security = connected
            .and_then(|on| on.security)
            .or(near.as_ref().map(|near| near.security))
            .unwrap_or(saved.security);
        rows.push(Row::says(
            "security",
            Icon::NetworkLock,
            "Security",
            security.full(),
        ));
        if let Some(metered) = saved.metered {
            let picked = METERED.iter().position(|(m, _)| *m == metered).unwrap_or(0);
            let id = saved.id.clone();
            rows.push(Row {
                does: Some(Rc::new(move |this, _, cx| {
                    this.ask_metered(id.clone(), picked, cx)
                })),
                ..Row::says("metered", Icon::Money, "Network usage", METERED[picked].1)
            });
        }
        if let Some(address) = saved.address {
            let said = ADDRESSES[address_option(address)].1;
            let id = id.clone();
            rows.push(Row {
                does: Some(Rc::new(move |this, window, cx| {
                    this.open(Screen::NetworkPrivacy { id: id.clone() }, window, cx)
                })),
                ..Row::says("privacy", Icon::WifiPrivacy, "Privacy", said)
            });
        }
        parts.push(self.rows_island(rows.into_iter(), |row, ends| {
            let shown = self.row(row.id, Some(row.glyph), row.title, Some(row.said), ends);
            match row.does {
                Some(does) => self.live(shown, live, cx, move |this, window, cx| {
                    does(this, window, cx)
                }),
                None => shown,
            }
        }));

        let autoconnect = saved.autoconnect;
        let saved_id = saved.id.clone();
        let auto = self
            .row(
                "autoconnect",
                None,
                "Auto-connect",
                Some("Allow connection to this network when in range".into()),
                (true, false),
            )
            .child(self.toggle(autoconnect));
        let auto = self.live(auto, live, cx, move |this, _, cx| {
            this.set_autoconnect(&saved_id, !autoconnect, cx)
        });
        let ends = (false, true);
        // Wi-Fi Easy Connect; nothing here speaks it yet.
        let add = self.faint(
            "add-device",
            self.row(
                "add-device-row",
                None,
                "Add device",
                Some("Use a QR code to add a device to this network".into()),
                ends,
            ),
            ends,
        );
        parts.push(
            self.cards()
                .pt(dp(super::parts::RUN_GAP))
                .child(auto)
                .child(add),
        );

        parts.push(self.chip_row("Network details"));
        parts.push(self.rows_island(
            self.details(saved, connected).into_iter(),
            |(title, value), ends| {
                let row = self.row(title, None, title, Some(value.clone().into()), ends);
                if !live {
                    return row;
                }
                let view = cx.weak_entity();
                on_long_press(row, move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                    let _ = view.update(cx, |this, cx| {
                        this.note(fill("{name} copied", &[("name", &say(title))]), cx)
                    });
                })
            },
        ));
        parts
    }

    /// The rows of Network details, as far as they are known.
    fn details(
        &self,
        saved: &wifi::Saved,
        connected: Option<&wifi::Current>,
    ) -> Vec<(&'static str, String)> {
        let speeds = connected.map(|_| &self.wifi.speeds);
        let mut rows = vec![
            (
                "Type",
                speeds
                    .and_then(|speeds| speeds.generation)
                    .unwrap_or("Wi‑Fi")
                    .to_owned(),
            ),
            ("SSID", String::from_utf8_lossy(&saved.ssid).into_owned()),
        ];
        let Some(on) = connected else {
            return rows;
        };
        if let Some(device) = &self.wifi.state.device {
            let title = match saved.address {
                Some(Address::Fresh | Address::Random) => "Randomized MAC address",
                _ => "Device MAC address",
            };
            rows.push((title, device.address.clone()));
        }
        let ipv4 = on
            .ipv4
            .as_deref()
            .map(|ip| ip.split_once('/').unwrap_or((ip, "")));
        if let Some((address, _)) = ipv4 {
            rows.push(("IP address", address.to_owned()));
        }
        if let Some(gateway) = &on.gateway {
            rows.push(("Gateway", gateway.clone()));
        }
        if let Some(prefix) = ipv4.and_then(|(_, prefix)| prefix.parse().ok()) {
            rows.push(("Subnet mask", wifi::mask(prefix)));
        }
        if !on.dns.is_empty() {
            rows.push(("DNS", on.dns.join("\n")));
        }
        let speed = |speed: u32| format!("{speed} Mbps");
        if let Some(send) = speeds.and_then(|speeds| speeds.send).or(on.bitrate) {
            rows.push(("Transmit link speed", speed(send)));
        }
        if let Some(receive) = speeds.and_then(|speeds| speeds.receive) {
            rows.push(("Receive link speed", speed(receive)));
        }
        if !on.ipv6.is_empty() {
            let bare = on.ipv6.iter().map(|ip| ip.split('/').next().unwrap_or(ip));
            rows.push(("IPv6 addresses", bare.collect::<Vec<_>>().join("\n")));
        }
        rows
    }

    /// The pencil at the end of the page's bar.
    pub(super) fn network_top_action(
        &self,
        id: &SharedString,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        self.wifi.link.as_ref().filter(|link| link.edits())?;
        self.wifi.state.saved(id)?;
        let id = id.clone();
        Some(self.icon_button(
            "modify",
            Icon::Edit,
            layer.live(),
            cx,
            move |this, window, cx| this.ask_modify(id.clone(), window, cx),
        ))
    }

    fn ask_metered(&mut self, id: String, picked: usize, cx: &mut Context<Self>) {
        self.show(
            Dialog::Pick {
                title: "Network usage".into(),
                options: METERED.iter().map(|(_, label)| (*label).into()).collect(),
                picked,
                pick: Rc::new(move |this, option, _, cx| {
                    this.set_metered(&id, METERED[option].0, cx)
                }),
            },
            cx,
        )
    }

    /// The network's Privacy page: the address it sees, and whether it
    /// hears the phone's name.
    pub(super) fn network_privacy(
        &self,
        id: &SharedString,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let Some(saved) = self.wifi.state.saved(id) else {
            return vec![self.chip_row("This network is no longer saved")];
        };
        let live = layer.live();
        let mut parts = Vec::new();
        if let Some(address) = saved.address {
            let picked = address_option(address);
            parts.push(self.first_title("MAC"));
            parts.push(self.rows_island(
                ADDRESSES.iter().enumerate(),
                |(ix, (address, label)), ends| {
                    let id = saved.id.clone();
                    let row = div()
                        .id(("mac", ix))
                        .flex()
                        .items_center()
                        .gap(dp(16.))
                        .px(dp(super::parts::ROW_PAD))
                        .min_h(dp(64.))
                        .child(self.radio(ix == picked))
                        .child(self.text_column(*label, None));
                    self.live(self.card(row, ends), live, cx, move |this, _, cx| {
                        if ix != picked {
                            this.set_address(&id, *address, cx)
                        }
                    })
                },
            ));
        }
        if let Some(sends) = saved.sends_name {
            parts.push(self.chip_row("Device name"));
            let row = self
                .row(
                    "sends-name",
                    None,
                    "Send device name",
                    Some("Share this device's name with the network".into()),
                    (true, true),
                )
                .child(self.toggle(sends));
            let id = saved.id.clone();
            parts.push(
                self.cards()
                    .child(self.live(row, live, cx, move |this, _, cx| {
                        this.set_sends_name(&id, !sends, cx)
                    })),
            );
        }
        parts
    }

    /// Opens the Share page for saved network `id`, behind the lock PIN as
    /// Android has it, since the page shows the password.
    fn ask_share(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let length = cx.background_spawn(async { lock::pin_length() }).await;
            let _ = this.update_in(cx, |view, window, cx| match length {
                Some(0) => view.note("Set a PIN for the lock screen first", cx),
                Some(_) => view.ask_verify(Behind::Share(id), window, cx),
                None => view.note("The screen lock does not answer", cx),
            });
        })
        .detach();
    }

    /// The PIN was right: gets the password and shows the code.
    pub(super) fn share_network(
        &mut self,
        id: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let wifi = &self.wifi;
        let Some((link, saved)) = wifi.link.clone().zip(wifi.state.saved(&id).cloned()) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let password = link.password(&saved).await;
            let _ = this.update_in(cx, |view, window, cx| {
                let password = match password {
                    Ok(password) => password,
                    Err(error) => {
                        let why = say(refused(&error));
                        return view.note(fill("Could not share it: {why}", &[("why", &why)]), cx);
                    }
                };
                let code =
                    wifi::shared(&saved, password.as_deref()).and_then(|said| qr::encode(&said));
                let Some(code) = code else {
                    return view.note("The phone does not have this network's password", cx);
                };
                let said = if password.is_some() {
                    "Scan this QR code with another device to join “{name}”"
                } else {
                    "Scan this QR code to connect to “{name}”"
                };
                view.shared = Some(Shared {
                    code,
                    said: fill(said, &[("name", &saved.name)]).into(),
                    password: password.map(Into::into),
                });
                view.open(Screen::ShareNetwork { id }, window, cx);
            });
        })
        .detach();
    }

    /// Drops the shared password once its page is gone from the screen.
    pub(super) fn follow_shared(&mut self, cx: &mut Context<Self>) {
        if self.shared.is_none() || matches!(self.screen, Screen::ShareNetwork { .. }) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(600))
                .await;
            let _ = this.update(cx, |view, _| {
                if !matches!(view.screen, Screen::ShareNetwork { .. }) {
                    view.shared = None;
                }
            });
        })
        .detach();
    }

    pub(super) fn share_screen(&self) -> Vec<Div> {
        let Some(shared) = &self.shared else {
            return Vec::new();
        };
        let code = shared.code.clone();
        let scale = self.scale;
        let drawn = gpui::canvas(
            |_, _, _| (),
            move |area, (), window, _| {
                // Whole pixels each, so no line shows between modules.
                let modules = code.size + 2 * QUIET;
                let module = (f32::from(area.size.width) * scale / modules as f32).floor() / scale;
                let side = module * code.size as f32;
                let start = area.center() - point(px(side / 2.), px(side / 2.));
                let snap = |at: gpui::Pixels| px((f32::from(at) * scale).round() / scale);
                let start = point(snap(start.x), snap(start.y));
                for y in 0..code.size {
                    let mut x = 0;
                    while x < code.size {
                        let run = (x..code.size).take_while(|x| code.dark(*x, y)).count();
                        if run > 0 {
                            let from = start + point(px(module * x as f32), px(module * y as f32));
                            let bar = size(px(module * run as f32), px(module));
                            window.paint_quad(gpui::fill(bounds(from, bar), gpui::black()));
                        }
                        x += run.max(1);
                    }
                }
            },
        );
        vec![
            div()
                .flex()
                .flex_col()
                .items_center()
                .pt(dp(16.))
                .child(icon(Icon::QrCode, dp(32.), solid(self.look.accent_text)))
                .child(
                    div()
                        .pt(dp(16.))
                        .px(dp(16.))
                        .text_center()
                        .child(shared.said.clone()),
                )
                .child(
                    div()
                        .mt(dp(40.))
                        .size(dp(CODE))
                        .rounded(dp(16.))
                        .bg(gpui::white())
                        .child(drawn.size_full()),
                )
                .children(shared.password.as_ref().map(|password| {
                    div()
                        .pt(dp(24.))
                        .px(dp(16.))
                        .text_center()
                        .text_color(solid(self.look.palette.secondary))
                        .child(SharedString::from(fill(
                            "Wi‑Fi password: {password}",
                            &[("password", password)],
                        )))
                })),
        ]
    }

    /// The pencil's dialog, holding what is set now.
    fn ask_modify(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let Some(saved) = self.wifi.state.saved(&id) else {
            return;
        };
        let fixed = saved.fixed.clone();
        let on = |ip: Option<Ipv4Addr>| ip.map(|ip| ip.to_string()).unwrap_or_default();
        // Without an address of its own yet, the one the network gave is
        // where the fields start.
        let start = fixed.clone().or_else(|| {
            let on = self.on_network(&id)?;
            let (address, prefix) = on.ipv4.as_deref()?.split_once('/')?;
            Some(Fixed {
                address: address.parse().ok()?,
                prefix: prefix.parse().ok()?,
                gateway: on.gateway.as_ref().and_then(|ip| ip.parse().ok()),
                dns: on.dns.iter().filter_map(|ip| ip.parse().ok()).collect(),
            })
        });
        let texts: [String; 5] = start.map_or_else(Default::default, |ip| {
            [
                ip.address.to_string(),
                on(ip.gateway),
                ip.prefix.to_string(),
                on(ip.dns.first().copied()),
                on(ip.dns.get(1).copied()),
            ]
        });
        self.clear_secrets(cx);
        for (field, text) in self.ip_fields.iter().zip(texts) {
            field.update(cx, |input, cx| input.set_text(text, cx));
        }
        self.form_scroll.set_offset(gpui::Point::default());
        window.focus(&self.focus_handle, cx);
        self.show(
            Dialog::Modify {
                id,
                by_hand: fixed.is_some(),
                error: None,
            },
            cx,
        );
    }

    /// Marks how the address is given; nothing changes before Save.
    pub(super) fn point_ip(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((Dialog::Modify { by_hand, error, .. }, _)) = &mut self.dialog {
            (*by_hand, *error) = (on, None);
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    /// Saves what the dialog changed, and joins again when the phone is on
    /// the network, as Android does.
    pub(super) fn submit_modify(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((Dialog::Modify { id, by_hand, .. }, _)) = self.dialog.clone() else {
            return;
        };
        let Some((link, saved)) = self
            .wifi
            .link
            .clone()
            .zip(self.wifi.state.saved(&id).cloned())
        else {
            return self.dismiss(window, cx);
        };
        let ip = if by_hand {
            let texts = self
                .ip_fields
                .each_ref()
                .map(|field| field.read(cx).text().to_owned());
            match Fixed::typed(texts.each_ref().map(String::as_str)) {
                Ok(fixed) => Some(fixed),
                Err(wrong) => {
                    if let Some((Dialog::Modify { error, .. }, _)) = &mut self.dialog {
                        *error = Some(wrong);
                    }
                    self.form_scroll.scroll_to_item(0);
                    return cx.notify();
                }
            }
        } else {
            None
        };
        let password = self.password.read(cx).text().to_owned();
        if !super::dialogs::long_enough(&password, saved.security) {
            return;
        }
        let change = Change {
            password: (!password.is_empty()).then_some(password),
            ip: (ip != saved.fixed).then_some(ip),
        };
        self.dismiss(window, cx);
        self.clear_secrets(cx);
        if change.password.is_none() && change.ip.is_none() {
            return;
        }
        let device = self.on_network(&id).and(self.wifi.state.device.clone());
        cx.spawn(async move |this, cx| {
            let mut done = link.edit(&saved, change).await;
            if let (Ok(()), Some(device)) = (&done, device) {
                done = link.rejoin(&device, &saved).await;
            }
            if let Err(failure) = done {
                let _ = this.update(cx, |view, cx| {
                    view.note(format!("{}: {}", saved.name, say(failure.label())), cx)
                });
            }
        })
        .detach();
    }

    pub(super) fn modify_card(
        &self,
        island: Stateful<Div>,
        id: &str,
        by_hand: bool,
        error: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Some(saved) = self.wifi.state.saved(id) else {
            return island;
        };
        let secret = saved.security.password();
        let label = |label: &'static str| {
            div()
                .pt(dp(16.))
                .text_size(sp(12.))
                .text_color(solid(self.look.accent_text))
                .child(say(label))
        };
        // Each a child of the list of its own, for scrolling to it.
        let mut items: Vec<gpui::AnyElement> = Vec::new();
        items.push(
            div()
                .children(error.map(|error| self.said(error, true)))
                .into_any_element(),
        );
        let mut focused = None;
        if secret {
            if self
                .password
                .focus_handle(cx)
                .eq(self.focused.as_ref().unwrap_or(&self.focus_handle))
            {
                focused = Some(items.len());
            }
            items.push(
                div()
                    .child(label("Password"))
                    .child(self.dialog_field(&self.password, true, cx))
                    .child(self.said("Leave it empty to keep the saved one", false))
                    .into_any_element(),
            );
        }
        items.push(label("IP settings").pb(dp(4.)).into_any_element());
        for (ix, (title, hand)) in [("DHCP", false), ("Static", true)].into_iter().enumerate() {
            items.push(
                div()
                    .id(("ip-settings", ix))
                    .min_h(dp(48.))
                    .flex()
                    .items_center()
                    .gap(dp(16.))
                    .child(self.radio(hand == by_hand))
                    .child(say(title))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.point_ip(hand, window, cx)
                    }))
                    .into_any_element(),
            );
        }
        if by_hand {
            for (field, (title, _)) in self.ip_fields.iter().zip(IP_FIELDS) {
                if self.focused.as_ref() == Some(&field.focus_handle(cx)) {
                    focused = Some(items.len());
                }
                items.push(
                    div()
                        .child(label(title))
                        .child(self.dialog_field(field, false, cx))
                        .into_any_element(),
                );
            }
        }
        // While the keyboard comes, the field typed into stays in sight.
        if let Some(focused) = focused
            && self.keyboard.motion.running(Instant::now())
        {
            self.form_scroll.scroll_to_item(focused);
        }
        let typed = self.password.read(cx).text().to_owned();
        let ready = !secret || super::dialogs::long_enough(&typed, saved.security);
        self.form(island)
            .child(self.dialog_title(saved.name.clone()))
            .child(
                div()
                    .id("modify-fields")
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.form_scroll)
                    .children(items),
            )
            .child(self.answers("Save", ready, cx))
    }
}

type Does = Rc<dyn Fn(&mut Settings, &mut Window, &mut Context<Settings>)>;

/// A row of the first card run: what it says, and what a tap does.
struct Row {
    id: &'static str,
    glyph: Icon,
    title: &'static str,
    said: SharedString,
    does: Option<Does>,
}

impl Row {
    fn says(id: &'static str, glyph: Icon, title: &'static str, said: &'static str) -> Self {
        Self {
            id,
            glyph,
            title,
            said: said.into(),
            does: None,
        }
    }
}
