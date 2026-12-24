//! Android's App notifications: the apps by when or how often they post,
//! each with a switch; and one app's own page. larksd keeps a blocked app's
//! notifications from showing.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{Context, Div, FontWeight, SharedString, Window, deferred, div, prelude::*};
use larks_look::words::{fill, tr};
use larks_look_gpui::{Icon, dp, icon, say, solid, sp, weight};
use serde_json::Value;

use super::page::FAINT;
use super::parts::{ROW_GAP, ROW_PAD};
use super::system::{APP_ICON, app_list, set_listed};
use super::{Layer, Screen, Settings};
use crate::posts::{self, Filter};
use crate::recents;

const BLOCKED: &str = "notifications.blocked";
/// SettingsSpinner's, and its menu's rows.
const FILTER_HEIGHT: f32 = 56.;
const MENU_ROW: f32 = 48.;

/// The icon of a sender that is not in the drawer.
fn sender_icon(key: &str) -> Icon {
    match key {
        "LarksDroid" => Icon::Android,
        _ => Icon::Apps,
    }
}

impl Settings {
    /// Whether `key`'s notifications can't be turned off: an incoming call
    /// shows by its notification, and Larks's own tell of the battery.
    fn always_notifies(&self, key: &str) -> bool {
        let calls = match self.kept("lockScreen.callsApp") {
            Some(Value::String(app)) if !app.is_empty() => app.trim_end_matches(".desktop"),
            _ => "org.larks.Calls",
        };
        key == calls || key == "larks"
    }

    fn block_app(&mut self, key: &str, blocked: bool, cx: &mut Context<Self>) {
        let key = key.to_owned();
        self.change(
            "App notifications",
            move |document| set_listed(document, BLOCKED, &key, blocked),
            cx,
        )
    }

    pub(super) fn app_notifications_page(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let blocked = app_list(self.kept(BLOCKED));
        let filter = self.app_filter;
        let wanted = self.app_search.read(cx).text().to_owned();
        let rows = posts::rows(
            &self.installed.apps,
            &self.app_posts,
            &blocked,
            filter,
            &wanted,
        );
        let mut parts = vec![
            self.filter_menu(layer, cx),
            div().w_full().flex().pb(dp(8.)).child(self.field(
                icon(Icon::Search, dp(22.), solid(self.look.palette.secondary)),
                &self.app_search,
            )),
        ];
        // Not read yet: names and icons would change under the finger.
        if self.installed.apps.is_empty() {
            return parts;
        }
        if rows.is_empty() {
            let none = match filter {
                _ if !wanted.trim().is_empty() => "No apps",
                Filter::Recent | Filter::Frequent => "No recent notifications",
                _ => "No apps",
            };
            parts.push(self.note_line(tr(none)));
            return parts;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        parts.push(self.rows_island(rows.into_iter(), |row, ends| {
            let said = row.posted.as_ref().and_then(|posted| {
                let (count, said) = match filter {
                    Filter::Recent => recents::ago(posted.last, now),
                    Filter::Frequent => posts::often(posted.week),
                    Filter::All | Filter::Off => return None,
                };
                Some(SharedString::from(fill(said, &[("count", &count.to_string())])))
            });
            let picture = match row.app {
                Some(app) => self.app_picture(app, APP_ICON),
                None => self.tile(sender_icon(&row.key), APP_ICON),
            };
            let text = div()
                .flex()
                .items_center()
                .gap(dp(ROW_GAP))
                .child(picture)
                .child(self.text_column(row.name.clone(), said));
            let on = !blocked.contains(&row.key);
            let fixed = self.always_notifies(&row.key);
            let switch = div()
                .when(fixed, |switch| switch.opacity(FAINT))
                .child(self.toggle(on || fixed));
            let (page, key) = (SharedString::from(row.key.clone()), row.key.clone());
            self.split_row(
                row.key,
                text,
                false,
                switch,
                ends,
                layer.live(),
                cx,
                move |this, window, cx| {
                    this.open_aside(Screen::AppNotifications { key: page.clone() }, window, cx)
                },
                move |this, _, cx| {
                    if !fixed {
                        this.block_app(&key, on, cx)
                    }
                },
            )
        }));
        parts
    }

    /// The list's order, as a pill that opens a menu under it.
    fn filter_menu(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let ink = solid(self.look.on_container);
        let pill = div()
            .id("app-filter")
            .h(dp(FILTER_HEIGHT))
            .px(dp(24.))
            .flex()
            .items_center()
            .gap(dp(12.))
            .rounded_full()
            .bg(solid(self.look.container))
            .text_color(ink)
            .font_weight(weight(FontWeight::SEMIBOLD))
            .child(say(tr(self.app_filter.title())))
            .child(
                icon(Icon::Chevron, dp(24.), ink).with_transformation(gpui::Transformation::rotate(
                    gpui::radians((90.0f32).to_radians()),
                )),
            );
        let pill = self.live(pill, layer.live(), cx, |this, _, cx| {
            this.app_filter_open = !this.app_filter_open;
            cx.notify();
        });
        let menu = (self.app_filter_open && layer.live()).then(|| {
            let mut rows = Vec::new();
            for filter in Filter::EACH {
                let picked = filter == self.app_filter;
                let row = div()
                    .id(filter.title())
                    .min_h(dp(MENU_ROW))
                    .px(dp(20.))
                    .flex()
                    .items_center()
                    .rounded(dp(16.))
                    .when(picked, |row| row.bg(solid(self.look.container)).text_color(ink))
                    .child(say(tr(filter.title())));
                rows.push(self.live(row, true, cx, move |this, _, cx| {
                    this.app_filter = filter;
                    this.app_filter_open = false;
                    cx.notify();
                }));
            }
            deferred(
                div()
                    .id("app-filter-menu")
                    .occlude()
                    .absolute()
                    .top(dp(FILTER_HEIGHT + 4.))
                    .left_0()
                    .min_w(dp(200.))
                    .p(dp(4.))
                    .flex()
                    .flex_col()
                    .rounded(dp(20.))
                    .shadow_lg()
                    .bg(solid(self.look.palette.raised))
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.app_filter_open = false;
                        cx.notify();
                    }))
                    .children(rows),
            )
        });
        div()
            .relative()
            .flex()
            .pb(dp(8.))
            .child(pill)
            .children(menu)
    }

    /// One app's notifications: its switch, how often it posts, and the way
    /// to its app info.
    pub(super) fn app_notifications_screen(
        &self,
        key: &SharedString,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let blocked = app_list(self.kept(BLOCKED));
        let rows = posts::rows(
            &self.installed.apps,
            &self.app_posts,
            &blocked,
            Filter::All,
            "",
        );
        let Some(row) = rows.into_iter().find(|row| row.key == key.as_ref()) else {
            return vec![self.chip_row("This app is no longer installed")];
        };
        let picture = match row.app {
            Some(app) => self.app_picture(app, 56.),
            None => self.tile(sender_icon(&row.key), 56.),
        };
        let hero = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(dp(10.))
            .pt(dp(8.))
            .pb(dp(16.))
            .child(picture)
            .child(
                div()
                    .text_size(sp(20.))
                    .font_weight(weight(FontWeight::SEMIBOLD))
                    .child(row.name.clone()),
            );
        let fixed = self.always_notifies(key);
        let on = fixed || !blocked.contains(&row.key);
        let switch = self.main_switch(
            "app-notifications",
            fill("All {name} notifications", &[("name", &row.name)]),
            None,
            on,
        );
        let switch = if fixed {
            switch.opacity(FAINT)
        } else {
            let key = key.clone();
            self.live(switch, layer.live(), cx, move |this, _, cx| {
                this.block_app(&key, on, cx)
            })
        };
        let mut parts = vec![hero, div().pb(dp(8.)).child(switch)];
        if let Some(posted) = &row.posted {
            let (count, said) = posts::often(posted.week);
            parts.push(
                div()
                    .px(dp(ROW_PAD))
                    .text_color(solid(self.look.palette.secondary))
                    .child(say(fill(said, &[("count", &count.to_string())]))),
            );
        }
        if let Some(android) = row.app.and_then(|app| app.android.as_ref()) {
            let package = SharedString::from(android.package.clone());
            let info = self.row("app-info", None, tr("App info"), None, (true, true));
            parts.push(self.cards().child(self.live(
                info,
                layer.live(),
                cx,
                move |this: &mut Self, window: &mut Window, cx| {
                    this.open_aside(
                        Screen::AndroidApp {
                            package: package.clone(),
                        },
                        window,
                        cx,
                    )
                },
            )));
        }
        if fixed {
            parts.push(self.footer(tr("This app's notifications can't be turned off")));
        } else if !on {
            parts.push(self.footer(tr("You haven't allowed notifications from this app")));
        }
        parts
    }
}
