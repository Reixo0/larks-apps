//! Lawnchair's previews on the Home pages: home on a grid tried out, its
//! dock, its menu and At a Glance, and the menu's rows to put in order.

use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyElement, Context, Div, FontWeight, ObjectFit, div, img, prelude::*, px};
use larks_look_gpui::{Icon, control_fill, dp, icon, say, solid, sp, weight};
use serde_json::{Value, json};

use super::dragging::{DragList, Dragged};
use super::page::FAINT;
use super::parts::{CARD_GAP, ROW_GAP, ROW_HEIGHT, ROW_PAD};
use super::style::{PICTURE_TRIES, PICTURE_WAIT, Picture, decoded, folder};
use super::{Dialog, GUTTER, Layer, Settings};
use crate::catalog::{self, Item};
use crate::larks;

/// How tall the dock's preview is, and how wide home is on the grid's:
/// Lawnchair's has 195 dp, and rows that scroll under it. Ours leaves room
/// for Apply.
const DOCK_HEIGHT: f32 = 253.0;
const GRID_WIDTH: f32 = 164.0;
const PREVIEW_CORNER: f32 = 20.0;
/// The menu in its preview: its rows' width and height, and the wallpapers'.
const MENU_WIDTH: f32 = 240.0;
const MENU_ROW: f32 = 56.0;
const MENU_CORNER: f32 = 16.0;
/// How long home gets to take a setting that has just changed.
const SETTLE: Duration = Duration::from_millis(250);
/// How long it gets to clear itself.
const CLEARED: Duration = Duration::from_millis(600);

/// The pictures of home the pages show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HomeShot {
    /// All of it, for Colors and Wallpaper and style.
    Whole,
    /// Its lower part, sharp enough for the page's width.
    Dock,
    /// On the grid the sliders show.
    Grid,
}

const SHOTS: [HomeShot; 3] = [HomeShot::Whole, HomeShot::Dock, HomeShot::Grid];

#[derive(Default)]
pub(super) struct HomePictures {
    shown: [Option<Picture>; 3],
    wanted: [bool; 3],
    asking: bool,
    asks: u64,
    /// The page the pictures were last asked for, and home's settings then.
    seen: Option<(HomeShot, Value)>,
}

impl HomePictures {
    pub(super) fn shown(&self, shot: HomeShot) -> Option<&Picture> {
        self.shown[shot as usize].as_ref()
    }
}

/// The menu's rows, in Lawnchair's order: the name each is kept under, its
/// setting and its icon.
const MENU: [(&str, &str, Icon); 8] = [
    ("lock", "homescreen.popup.optlock", Icon::Lock),
    ("edit", "homescreen.popup.edit", Icon::Wand),
    ("wallpaper", "homescreen.popup.style", Icon::Palette),
    ("widgets", "homescreen.popup.widgets", Icon::Widgets),
    ("apps", "homescreen.popup.apps", Icon::Apps),
    ("home", "homescreen.popup.home", Icon::Home),
    ("system", "homescreen.popup.optsystem", Icon::Settings),
    ("page", "homescreen.popup.page", Icon::Pin),
];

/// Every row of the menu once: those `kept` first and in its order, the rest
/// each behind the row it follows by default, as home reads it.
fn menu_order(kept: Option<&Value>) -> Vec<usize> {
    let mut rows = Vec::new();
    let names = kept.and_then(Value::as_array).into_iter().flatten();
    for name in names.filter_map(Value::as_str) {
        if let Some(row) = MENU.iter().position(|(known, ..)| *known == name)
            && !rows.contains(&row)
        {
            rows.push(row);
        }
    }
    for row in 0..MENU.len() {
        if !rows.contains(&row) {
            let before = row
                .checked_sub(1)
                .and_then(|before| rows.iter().position(|&at| at == before));
            rows.insert(before.map_or(0, |before| before + 1), row);
        }
    }
    rows
}

impl Settings {
    /// Lawnchair's Clear home screen: the pages' items go, the dock stays.
    pub(super) fn ask_clear_home(&mut self, cx: &mut Context<Self>) {
        self.show(
            Dialog::Confirm {
                title: "Clear home screen".into(),
                consequence: "Home screen will be cleared. Do you want to continue?".into(),
                action: "Clear",
                confirm: Rc::new(|this, _, cx| this.clear_home(cx)),
            },
            cx,
        );
    }

    /// Asks the shell, which takes the file away as it clears home.
    fn clear_home(&mut self, cx: &mut Context<Self>) {
        let Some(request) = folder().map(|folder| folder.join("clear")) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let asked = std::fs::write(&request, "").is_ok();
            cx.background_executor().timer(CLEARED).await;
            // Not taken, it must not clear home at some later time.
            let taken = asked && std::fs::remove_file(&request).is_err();
            let _ = this.update(cx, |view, cx| {
                let said = if taken {
                    "Home screen cleared"
                } else {
                    "Could not clear the home screen"
                };
                view.note(said, cx);
            });
        })
        .detach();
    }

    /// Asks for home's picture when a page that shows it opens, and again
    /// once home's settings change under it.
    pub(super) fn follow_home(&mut self, cx: &mut Context<Self>) {
        let shot = if self.screen.is_page("dock") {
            HomeShot::Dock
        } else if self.screen.is_page("homescreen.grid") {
            HomeShot::Grid
        } else {
            self.home_pictures.seen = None;
            return;
        };
        let now = (shot, self.kept("home").cloned().unwrap_or_default());
        if self.home_pictures.seen.as_ref() == Some(&now) {
            return;
        }
        let opened = self.home_pictures.seen.as_ref().map(|(shot, _)| *shot) != Some(shot);
        self.home_pictures.seen = Some(now);
        if opened {
            self.read_home_wallpaper(cx);
            return self.ask_home(shot, cx);
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let _ = this.update(cx, |view, cx| view.ask_home(shot, cx));
        })
        .detach();
    }

    /// Asks the shell to draw home for `shot`.
    pub(super) fn ask_home(&mut self, shot: HomeShot, cx: &mut Context<Self>) {
        self.home_pictures.wanted[shot as usize] = true;
        self.next_home(cx);
    }

    fn home_request(&self, shot: HomeShot) -> Value {
        let count = |key| {
            let item = catalog::find(key)?;
            catalog::counts(item)?
                .get(self.count_picked(item)?)?
                .parse::<u32>()
                .ok()
        };
        match shot {
            HomeShot::Whole => json!({}),
            HomeShot::Dock => json!({"scale": 0.95, "from": 0.6}),
            HomeShot::Grid => json!({
                "scale": 0.55,
                "columns": count("homescreen.grid.columns"),
                "rows": count("homescreen.grid.rows"),
            }),
        }
    }

    /// One request at a time: a slider moves faster than the shell draws.
    fn next_home(&mut self, cx: &mut Context<Self>) {
        if self.home_pictures.asking {
            return;
        }
        let wanted = SHOTS
            .into_iter()
            .find(|&shot| self.home_pictures.wanted[shot as usize]);
        let (Some(folder), Some(shot)) = (folder(), wanted) else {
            return;
        };
        let mut request = self.home_request(shot);
        let pictures = &mut self.home_pictures;
        pictures.wanted[shot as usize] = false;
        pictures.asking = true;
        pictures.asks += 1;
        // New since Settings began, too: the shell answers a request once.
        let ask = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64)
            + pictures.asks;
        request["ask"] = json!(ask);
        cx.spawn(async move |this, cx| {
            let answer = folder.join(format!("home-{ask}.png"));
            let mut picture = None;
            if std::fs::write(folder.join("request"), request.to_string()).is_ok() {
                for _ in 0..PICTURE_TRIES {
                    cx.background_executor().timer(PICTURE_WAIT).await;
                    if answer.exists() {
                        let file = answer.clone();
                        picture = cx
                            .background_spawn(async move {
                                let picture = decoded(&file);
                                let _ = std::fs::remove_file(&file);
                                picture
                            })
                            .await;
                        break;
                    }
                }
            }
            let _ = this.update(cx, |view, cx| {
                view.home_pictures.asking = false;
                if picture.is_some() {
                    let kept = &mut view.home_pictures.shown[shot as usize];
                    if let Some((old, _)) = std::mem::replace(kept, picture) {
                        cx.drop_image(old, None);
                    }
                    cx.notify();
                }
                view.next_home(cx);
            });
        })
        .detach();
    }

    /// `shot`'s picture, `width` by `height` and `top` down its card.
    fn home_shot(
        &self,
        shot: HomeShot,
        top: f32,
        (width, height): (f32, f32),
    ) -> Option<AnyElement> {
        let (picture, _) = self.home_pictures.shown(shot)?;
        Some(
            img(picture.clone())
                .absolute()
                .left_0()
                .top(px(top))
                .w(px(width))
                .h(px(height))
                .object_fit(ObjectFit::Fill)
                .into_any_element(),
        )
    }

    /// The bottom of home, as wide as the page's cards.
    pub(super) fn dock_preview(&self, width: f32) -> Option<Div> {
        let dock = catalog::find("dock.show")?;
        if !self.on(dock) {
            return None;
        }
        let wide = width - 2.0 * f32::from(dp(GUTTER));
        let height = f32::from(dp(DOCK_HEIGHT));
        let mut layers = Vec::new();
        if let Some(&(_, (w, h))) = self.home_pictures.shown(HomeShot::Dock) {
            let tall = wide * h as f32 / w as f32;
            // The picture is the last two fifths of home.
            let whole = tall / (1.0 - 0.6);
            layers.extend(self.home_wallpaper((wide, whole), height - whole));
            layers.extend(self.home_shot(HomeShot::Dock, height - tall, (wide, tall)));
        }
        Some(self.screen_card((wide, height), f32::from(dp(PREVIEW_CORNER)), layers))
    }

    /// Home on the grid the sliders show.
    pub(super) fn grid_preview(&self, width: f32) -> Div {
        let shape = match self.home_pictures.shown(HomeShot::Grid) {
            Some(&(_, (w, h))) => w as f32 / h as f32,
            None => 1216.0 / 2688.0,
        };
        let wide = f32::from(dp(GRID_WIDTH)).min(width);
        let size = (wide, wide / shape);
        let layers = self
            .home_wallpaper(size, 0.0)
            .into_iter()
            .chain(self.home_shot(HomeShot::Grid, 0.0, size))
            .collect();
        div()
            .flex()
            .justify_center()
            .pb(dp(12.))
            .child(self.screen_card(size, f32::from(dp(PREVIEW_CORNER)), layers))
    }

    /// The date line At a Glance has with these settings.
    pub(super) fn glance_preview(&self) -> Option<Div> {
        if !self.on(catalog::find("glance.show")?) {
            return None;
        }
        let time = self.on(catalog::find("glance.time")?);
        let twenty_four = self.on(catalog::find("time.24")?);
        Some(
            div()
                .h(dp(130.))
                .rounded(px(self.look.group_radius()))
                .bg(solid(self.look.palette.raised))
                .px(dp(24.))
                .pt(dp(26.))
                .text_size(sp(18.))
                .font_weight(weight(FontWeight::MEDIUM))
                .child(super::texts::glance_date(time, twenty_four)),
        )
    }

    /// The menu page: the menu as it will be, and its rows to switch and to
    /// put in order.
    pub(super) fn menu_form(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let order = menu_order(self.kept("home.optionOrder"));
        vec![
            self.first_title("Preview"),
            self.menu_preview(&order),
            self.chip_row("Pop-up menu items"),
            self.menu_rows(&order, layer, cx),
        ]
    }

    fn menu_preview(&self, order: &[usize]) -> Div {
        let found = |key: &str| catalog::find(key).filter(|item| self.on(item));
        let carousel = found("homescreen.popup.optwallpapers").is_some();
        let rows: Vec<(&'static str, Icon)> = order
            .iter()
            .filter_map(|&row| {
                let (_, key, glyph) = MENU[row];
                Some((found(key)?.title, glyph))
            })
            .collect();
        let fill = control_fill(&self.look);
        let count = rows.len() + usize::from(carousel);
        let part = |ix: usize| {
            let corner = |end: bool| dp(if end { MENU_CORNER } else { CARD_CORNER_SMALL });
            div()
                .w_full()
                .bg(fill)
                .rounded_t(corner(ix == 0))
                .rounded_b(corner(ix + 1 == count))
        };
        let pictures = carousel.then(|| {
            let picture = |wide: f32| {
                div()
                    .flex_none()
                    .w(dp(wide))
                    .h(dp(100.))
                    .rounded(dp(12.))
                    .bg(fill)
            };
            part(0).p(dp(16.)).flex().gap(dp(8.)).children([
                picture(100.),
                picture(50.),
                picture(42.),
            ])
        });
        let rows = rows.into_iter().enumerate().map(|(ix, (title, glyph))| {
            part(ix + usize::from(carousel))
                .h(dp(MENU_ROW))
                .px(dp(16.))
                .flex()
                .items_center()
                .gap(dp(16.))
                .child(icon(glyph, dp(24.), solid(self.look.palette.foreground)))
                .child(say(title))
        });
        div()
            .rounded(px(self.look.group_radius()))
            .bg(solid(self.look.palette.raised))
            .px(dp(32.))
            .py(dp(16.))
            .child(
                div()
                    .w(dp(MENU_WIDTH))
                    .flex()
                    .flex_col()
                    .gap(dp(CARD_GAP))
                    .children(pictures)
                    .children(rows),
            )
    }

    fn menu_rows(&self, order: &[usize], layer: Layer, cx: &mut Context<Self>) -> Div {
        let live = layer.live();
        let count = order.len();
        let step = f32::from(dp(ROW_HEIGHT + CARD_GAP));
        let dragged = self.dragged(DragList::HomeMenu, count, step);
        // The wallpapers stay above the rows.
        let first = catalog::find("homescreen.popup.optwallpapers").map(|item| {
            let handle = self
                .drag_handle(DragList::HomeMenu, (count, count), step, false, cx)
                .opacity(FAINT);
            self.menu_row(item, handle, (true, false), live, cx)
        });
        let rows = order.iter().enumerate().filter_map(|(ix, &row)| {
            let item = catalog::find(MENU[row].1)?;
            let handle = self.drag_handle(DragList::HomeMenu, (ix, count), step, live, cx);
            let lifted = dragged.is_some_and(|dragged| dragged.from == ix);
            let ends = (lifted, lifted || ix + 1 == count);
            Some(
                self.menu_row(item, handle, ends, live, cx)
                    .relative()
                    .top(px(Dragged::shift(dragged, ix, step)))
                    .when(lifted, |row| row.bg(solid(self.look.palette.control))),
            )
        });
        let rows: Vec<_> = rows.collect();
        self.cards().children(first).children(rows)
    }

    fn menu_row(
        &self,
        item: &'static Item,
        handle: gpui::Stateful<Div>,
        ends: (bool, bool),
        live: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        // Home settings is always there, as in Lawnchair.
        let live = live && item.source.changes();
        let said = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .when(!item.source.changes(), |said| said.opacity(FAINT))
            .child(self.text_column(item.title, None))
            .child(self.toggle(self.on(item)));
        let row = div()
            .id(item.key)
            .h(dp(ROW_HEIGHT))
            .flex()
            .items_center()
            .gap(dp(4.))
            .pl(dp(ROW_PAD - 8.))
            .pr(dp(ROW_PAD))
            .child(handle)
            .child(said);
        let row = self.card(row, ends);
        self.live(row, live, cx, move |this, _, cx| this.flip(item, cx))
    }

    /// Puts the menu's row at `from` at `to`.
    pub(super) fn move_menu_row(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let mut order = menu_order(self.kept("home.optionOrder"));
        if from >= order.len() || to >= order.len() {
            return;
        }
        let row = order.remove(from);
        order.insert(to, row);
        let names: Vec<_> = order.into_iter().map(|row| MENU[row].0).collect();
        self.change(
            "Pop-up menu",
            move |document| larks::put(document, "home.optionOrder", json!(names)),
            cx,
        );
    }
}

/// The corners between two rows of the menu.
const CARD_CORNER_SMALL: f32 = 4.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_keeps_its_order_and_gains_what_is_missing() {
        let all: Vec<usize> = (0..MENU.len()).collect();
        assert_eq!(menu_order(None), all);
        let kept = json!(["apps", "nonsense", "apps", "lock"]);
        assert_eq!(menu_order(Some(&kept)), [4, 5, 6, 7, 0, 1, 2, 3]);
        let turned: Vec<_> = MENU.iter().rev().map(|(name, ..)| *name).collect();
        let back: Vec<usize> = all.into_iter().rev().collect();
        assert_eq!(menu_order(Some(&json!(turned))), back);
    }

    #[test]
    fn every_menu_row_has_its_setting() {
        for (_, key, _) in MENU {
            assert!(catalog::find(key).is_some(), "{key}");
        }
    }
}
