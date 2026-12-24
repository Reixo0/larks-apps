//! The home screen: the pages as cards on their coloured circles, in runs,
//! as Android's Settings has them; the pages that hold pages; and search
//! over the pages and the settings on them.

use gpui::{Context, Div, SharedString, div, prelude::*};
use larks_look::words::fill;
use larks_look_gpui::{Icon, dp, say, solid};

use super::parts::Lead;
use super::{Layer, Screen, Settings};
use crate::catalog::{self, Content, GROUPS, Page};

impl Settings {
    /// The home screen's islands, top to bottom: the groups, or what search
    /// finds.
    pub(super) fn home(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let query = self.search.read(cx).text().trim().to_lowercase();
        if self.searching && !query.is_empty() {
            return self.found(&query, layer, cx);
        }
        GROUPS
            .iter()
            .map(|pages| self.pages(pages, layer, cx))
            // Wider apart than a title and its cards.
            .enumerate()
            .map(|(ix, run)| run.when(ix > 0, |run| run.pt(dp(16.) - gpui::px(larks_look::INSET))))
            .collect()
    }

    /// `pages` as a run of cards, each saying how it stands.
    pub(super) fn pages(
        &self,
        pages: &'static [Page],
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Div {
        // The radios' switch, after the ways to connect and before sharing
        // them, as Android has it.
        let mut rows: Vec<Option<&'static Page>> = pages
            .iter()
            .filter(|page| catalog::shown(page))
            .map(Some)
            .collect();
        if let Some(mobile) = pages.iter().position(|page| page.id == "mobile")
            && self.has_airplane()
        {
            rows.insert(mobile + 1, None);
        }
        self.rows_island(rows.into_iter(), |page, ends| {
            let Some(page) = page else {
                return self.airplane_row(ends, layer, cx);
            };
            let summary = match page.content {
                Content::Wifi => self.wifi_summary(),
                Content::Mobile => self.mobile_summary(),
                Content::Bluetooth => self.bluetooth_summary(),
                Content::Hotspot(_) => self.hotspot_summary(),
                Content::Vpn => self.vpn_summary(),
                Content::Dns => Some(self.dns_summary()),
                Content::Battery(_) => self.battery_summary(),
                Content::About => self.about_summary(),
                Content::Storage => self.storage_summary(),
                Content::AppSizes { .. } | Content::SavedDevices | Content::FullScreen | Content::AppNotifications => None,
                Content::Android(_) => Some(self.android_summary()),
                Content::Monitor(_) => self.monitor_summary(),
                Content::Gaming => self.gaming_summary(),
                Content::Settings(_) if page.id == "tethering" => self.hotspot_summary(),
                Content::Pages(_)
                | Content::Settings(_)
                | Content::Privacy(_)
                | Content::Drawer(_)
                | Content::Apps(_)
                | Content::History(_)
                | Content::Display(_)
                | Content::Lights
                | Content::Slider
                | Content::KeyboardLanguages
                | Content::BatteryInfo
                | Content::Permissions
                | Content::Location
                | Content::Unavailable => None,
            };
            let summary = summary.unwrap_or(page.summary.into());
            self.page_row(page, summary, ends, layer, cx)
        })
    }

    /// The card that opens `page`, saying `detail` under its title; faint and
    /// still when the page is not on the phone yet.
    fn page_row(
        &self,
        page: &'static Page,
        detail: SharedString,
        ends: (bool, bool),
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let row = self.nav_row(
            page.id,
            (page.icon, Lead::of(page.id)),
            page.title,
            detail,
            ends,
        );
        if matches!(page.content, Content::Unavailable) {
            self.faint((page.id, 0usize), row, ends)
        } else if layer.live() {
            self.tappable(row, cx, move |this, window, cx| {
                this.open(Screen::Page(page), window, cx)
            })
        } else {
            row
        }
    }

    /// What `query` finds: the pages whose name or summary has it, then the
    /// settings whose name or detail has it, each opening its page.
    fn found(&self, query: &str, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        // In English, and in the language shown.
        let has = |text: &str| {
            text.to_lowercase().contains(query)
                || larks_look::words::translate(text).is_some_and(|shown| shown.contains(query))
        };
        let pages: Vec<&'static Page> = catalog::listed()
            .filter(|page| !matches!(page.content, Content::Unavailable))
            .filter(|page| has(page.title) || has(page.summary))
            .collect();
        let settings: Vec<_> = catalog::items()
            // What the phone does not have yet is not found.
            .filter(|(_, _, item)| !matches!(item.source, catalog::Source::Fixed))
            .filter(|(_, _, item)| has(item.title) || item.detail.is_some_and(has))
            .collect();
        // Rows that are not settings of the catalog.
        let airplane = self.has_airplane() && has("Airplane mode");
        let android = self.android_ready() && has("Android settings");
        let rows: Vec<bool> = [(airplane, true), (android, false)]
            .into_iter()
            .filter_map(|(found, row)| found.then_some(row))
            .collect();
        if pages.is_empty() && settings.is_empty() && rows.is_empty() {
            return vec![self.chip_row("Nothing found")];
        }
        let mut islands = Vec::new();
        if !rows.is_empty() {
            islands.push(self.rows_island(rows.into_iter(), |airplane, ends| {
                if airplane {
                    self.airplane_row(ends, layer, cx)
                } else {
                    self.android_settings_row(ends, layer, cx)
                }
            }));
        }
        if !pages.is_empty() {
            let count = pages.len().to_string();
            islands.push(self.chip_row(fill("Pages · {count}", &[("count", &count)])));
            islands.push(self.rows_island(pages.into_iter(), |page, ends| {
                self.page_row(page, page.summary.into(), ends, layer, cx)
            }));
        }
        if !settings.is_empty() {
            let count = settings.len().to_string();
            islands.push(self.chip_row(fill("Settings · {count}", &[("count", &count)])));
            islands.push(
                self.rows_island(settings.into_iter(), |(page, section, item), ends| {
                    let place = match section.title {
                        Some(section) => format!("{} · {}", say(page.title), say(section)),
                        None => say(page.title).to_string(),
                    };
                    let glyph = (page.icon, Lead::of(page.id));
                    let row = self.nav_row(item.key, glyph, item.title, place, ends);
                    self.live(row, layer.live(), cx, move |this, window, cx| {
                        this.open(Screen::Page(page), window, cx);
                        this.highlight_row(page, item.key, cx);
                    })
                }),
            );
        }
        islands
    }

    /// The home screen's search bar; while searching, its field and a button
    /// that ends it.
    pub(super) fn home_top(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let live = layer.live();
        if self.searching {
            let field = div()
                .flex_1()
                .min_w_0()
                .text_color(solid(self.look.palette.foreground))
                .child(self.search.clone());
            let end = self.icon_button("end-search", Icon::Close, live, cx, |this, window, cx| {
                this.end_search(window, cx)
            });
            return self.search_pill().child(field).child(end);
        }
        let pill = self
            .search_pill()
            .id("search")
            .text_color(solid(self.look.palette.secondary))
            .child(say("Search settings"));
        div()
            .size_full()
            .child(self.live(pill, live, cx, |this, window, cx| {
                this.start_search(window, cx)
            }))
    }
}
