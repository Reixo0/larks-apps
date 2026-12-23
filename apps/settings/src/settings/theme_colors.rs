//! Android's Colours page: the wallpaper's colours and Android's own list
//! under a picture of home. A choice only tints this page until Apply. The
//! rest of EvolutionX's Monet settings is a page of The Evolver's (Themes).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, Div, FontWeight, ObjectFit, PathBuilder, Stateful, div, img, point,
    prelude::*, px,
};
use larks_look_gpui::{Icon, dp, icon, say, solid};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{GUTTER, INSET, Layer, Look, Settings, bar};
use crate::larks;
use crate::wallpaper::{self, Placement, Target};

/// Evolver Monet theme styles (matches SDK `ShellPaletteStyle`), as the
/// "Theme Style" choice lists them.
pub const STYLES: [&str; 8] = [
    "tonalSpot",
    "vibrant",
    "expressive",
    "spritz",
    "rainbow",
    "fruitSalad",
    "content",
    "monochromatic",
];
pub const STYLE_NAMES: [&str; 8] = [
    "Tonal Spot (Default)",
    "Vibrant",
    "Expressive",
    "Spritz",
    "Rainbow",
    "Fruit Salad",
    "Content",
    "Monochromatic",
];

/// The page's parts, dp: Android's, measured.
const SWATCH: f32 = 54.0;
const DISC: f32 = 41.0;
const PREVIEW_HEIGHT: f32 = 502.5;
const PREVIEW_CORNER: f32 = 8.0;
const SHEET_HEIGHT: f32 = 186.0;
const TABS_HEIGHT: f32 = 63.6;
/// How long the page waits for home's picture, asking again meanwhile.
const PICTURE_WAIT: Duration = Duration::from_millis(100);
const PICTURE_TRIES: usize = 20;
/// How long an applied look stays while the shell works out its palette.
const APPLYING: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum ColorTab {
    #[default]
    Wallpaper,
    Other,
}

/// What the shell offers (`publishWallpaperSeedsState`).
#[derive(Default, Deserialize)]
#[serde(default)]
struct Choices {
    home: Vec<Choice>,
    lock: Vec<Choice>,
    other: Vec<Choice>,
}

#[derive(Clone, Deserialize)]
struct Choice {
    #[serde(default)]
    name: Option<String>,
    seed: u32,
    style: String,
    /// The disc: its top half, bottom left and bottom right.
    dark: [u32; 3],
    light: [u32; 3],
    roles: Value,
}

/// What Apply writes.
#[derive(Clone, Debug, PartialEq)]
struct Pick {
    source: &'static str,
    /// A colour of its own; the wallpaper's main one has none.
    seed: Option<u32>,
    style: String,
}

#[derive(Default)]
pub(super) struct ThemeColors {
    tab: ColorTab,
    choices: Choices,
    /// The palette in use, for the other mode's preview.
    current: Value,
    /// Chosen but not applied, with its colours.
    picked: Option<(Pick, Value)>,
    dark: Option<bool>,
    /// The accent just applied, until the shell's palette has it.
    applied: Option<(u32, Instant)>,
    wall: Option<(PathBuf, (u32, u32))>,
    placement: Placement,
    /// Home as the shell last drew it, with its size.
    home: Option<(PathBuf, (u32, u32))>,
}

impl ThemeColors {
    /// The names of the colours, for the row that leads here.
    pub(super) fn read() -> Self {
        ThemeColors {
            choices: read_choices(),
            ..Default::default()
        }
    }
}

fn choices_path() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .map(|state| state.join("larks/wallpaper-seeds-v1.json"))
}

fn read_choices() -> Choices {
    choices_path()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// What tapping `choice` of `list` picks: the wallpaper's main colour stays
/// with the wallpaper, any other is a colour of its own.
fn pick(choice: &Choice, list: &[Choice], source: Option<&'static str>) -> Pick {
    let follows = source.filter(|_| list.first().is_some_and(|main| main.seed == choice.seed));
    Pick {
        source: follows.unwrap_or("custom"),
        seed: follows.is_none().then_some(choice.seed),
        style: choice.style.clone(),
    }
}

/// The pick `document` has; None when it is none the page could make.
fn kept_pick(document: &Value) -> Option<Pick> {
    let appearance = &document["appearance"];
    if appearance["paletteFidelity"].as_bool() == Some(true) {
        return None;
    }
    let source = match appearance["accentSource"].as_str() {
        None | Some("wallpaper") => "wallpaper",
        Some("lockWallpaper") => "lockWallpaper",
        Some("custom") => "custom",
        Some(_) => return None,
    };
    Some(Pick {
        source,
        seed: (source == "custom")
            .then(|| appearance["customAccentColor"].as_u64())
            .flatten()
            .map(|argb| argb as u32),
        style: appearance["paletteStyle"]
            .as_str()
            .unwrap_or("tonalSpot")
            .to_owned(),
    })
}

fn put_pick(document: &mut Value, pick: &Pick) {
    larks::put(document, "appearance.accentSource", json!(pick.source));
    if let Some(argb) = pick.seed {
        larks::put(document, "appearance.customAccentColor", json!(argb as i64));
    }
    larks::put(document, "appearance.paletteStyle", json!(pick.style));
    larks::put(document, "appearance.paletteFidelity", json!(false));
}

/// Three colours in a disc: a half over two quarters.
fn disc(colors: [u32; 3]) -> gpui::Canvas<()> {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let radius = bounds.size.width / 2.0;
            let radii = point(radius, radius);
            let middle = bounds.center();
            let west = point(middle.x - radius, middle.y);
            let south = point(middle.x, middle.y + radius);
            let east = point(middle.x + radius, middle.y);
            // Clockwise from the left end, a colour each.
            for (color, from, to) in [
                (colors[0], west, east),
                (colors[2], east, south),
                (colors[1], south, west),
            ] {
                let mut part = PathBuilder::fill();
                part.move_to(middle);
                part.line_to(from);
                part.arc_to(radii, px(0.), false, true, to);
                part.close();
                if let Ok(part) = part.build() {
                    window.paint_path(part, solid(color & 0x00ff_ffff));
                }
            }
        },
    )
}

fn picture_folder() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(|runtime| PathBuf::from(runtime).join("larks/home-picture"))
}

impl Settings {
    /// Fills the page as it opens: what the shell offers, nothing chosen.
    pub(super) fn read_theme_colors(&mut self, cx: &mut Context<Self>) {
        let kept = self.kept_colors();
        let state = &mut self.theme_colors;
        state.choices = read_choices();
        // It opens on the tab the colour in use is from.
        let other = &state.choices.other;
        let from_other = kept.is_some_and(|kept| {
            other.iter().any(|choice| pick(choice, other, None) == kept)
        });
        state.tab = if from_other {
            ColorTab::Other
        } else {
            ColorTab::Wallpaper
        };
        state.current = Look::material_colors();
        state.picked = None;
        state.dark = None;
        state.home = None;
        state.placement = wallpaper::placement(&Target::Home);
        cx.spawn(async move |this, cx| {
            let wall = cx
                .background_spawn(async {
                    let current = wallpaper::current(&Target::Home)?;
                    let file = wallpaper::choices()
                        .into_iter()
                        .find(|choice| choice.resource == current)
                        .and_then(|choice| choice.file)
                        .or_else(|| current.strip_prefix("file:").map(PathBuf::from))?;
                    wallpaper::preview(&file)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.theme_colors.wall = wall;
                cx.notify();
            });
        })
        .detach();
        self.ask_home_picture(cx);
    }

    /// Asks the shell to draw home, and takes the picture once it is there.
    /// Each has a name of its own: GPUI keeps pictures by their path.
    fn ask_home_picture(&self, cx: &mut Context<Self>) {
        let Some(folder) = picture_folder() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let drawn = folder.join("home.png");
            let _ = std::fs::remove_file(&drawn);
            if std::fs::write(folder.join("request"), b"1").is_err() {
                return;
            }
            for _ in 0..PICTURE_TRIES {
                cx.background_executor().timer(PICTURE_WAIT).await;
                if !drawn.exists() {
                    continue;
                }
                for old in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                    if old.file_name().to_string_lossy().starts_with("shown-") {
                        let _ = std::fs::remove_file(old.path());
                    }
                }
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_millis());
                let shown = folder.join(format!("shown-{stamp}.png"));
                let size = image::image_dimensions(&drawn);
                if let (Ok(size), Ok(())) = (size, std::fs::rename(&drawn, &shown)) {
                    let _ = this.update(cx, |view, cx| {
                        view.theme_colors.home = Some((shown, size));
                        cx.notify();
                    });
                }
                return;
            }
        })
        .detach();
    }

    fn kept_dark(&self) -> bool {
        self.larks.prefs().is_none_or(|prefs| prefs.dark)
    }

    fn kept_colors(&self) -> Option<Pick> {
        self.larks.document.as_ref().and_then(kept_pick)
    }

    /// Whether Apply has something to do.
    fn colors_changed(&self) -> bool {
        let state = &self.theme_colors;
        state
            .picked
            .as_ref()
            .is_some_and(|(pick, _)| Some(pick) != self.kept_colors().as_ref())
            || state.dark.is_some_and(|dark| dark != self.kept_dark())
    }

    /// The look of what is chosen, while it is not applied.
    pub(super) fn colors_preview(&self) -> Option<Look> {
        if !self.colors_changed() {
            return None;
        }
        let state = &self.theme_colors;
        let colors = state
            .picked
            .as_ref()
            .map_or(&state.current, |(_, roles)| roles);
        let dark = state.dark.unwrap_or_else(|| self.kept_dark());
        Some(Look::preview(
            self.larks.document.as_ref()?,
            colors,
            dark,
        ))
    }

    /// Whether `look` is still the one from before Apply: Larks's settings
    /// change first, the palette the shell makes from them a moment later.
    pub(super) fn colors_outdated(&mut self, look: &Look) -> bool {
        match self.theme_colors.applied {
            Some((accent, at)) if accent != look.accent && at.elapsed() < APPLYING => true,
            _ => {
                self.theme_colors.applied = None;
                false
            }
        }
    }

    fn apply_colors(&mut self, cx: &mut Context<Self>) {
        let Some(look) = self.colors_preview() else {
            return;
        };
        let picked = self.theme_colors.picked.take();
        let dark = self.theme_colors.dark.take();
        let accent = look.accent;
        if let Some((_, roles)) = &picked {
            self.theme_colors.current = roles.clone();
        }
        self.take_look(look, cx);
        self.theme_colors.applied = Some((accent, Instant::now()));
        self.change(
            "Colors",
            move |document| {
                if let Some((pick, _)) = &picked {
                    put_pick(document, pick);
                }
                if let Some(dark) = dark {
                    let word = if dark { "preferDark" } else { "preferLight" };
                    larks::put(document, "appearance.colorSchemePreference", json!(word));
                }
            },
            cx,
        );
    }

    /// Summary shown under "Colors" on the pages that lead here.
    pub(super) fn colors_summary(&self) -> gpui::SharedString {
        let Some(kept) = self.kept_colors() else {
            return "Fidelity".into();
        };
        let style = STYLES
            .iter()
            .position(|&style| style == kept.style)
            .map_or("Tonal Spot", |ix| {
                STYLE_NAMES[ix].trim_end_matches(" (Default)")
            });
        match kept.source {
            "wallpaper" => format!("Wallpaper colors · {style}").into(),
            "lockWallpaper" => format!("Lock wallpaper · {style}").into(),
            _ => self
                .theme_colors
                .choices
                .other
                .iter()
                .find(|choice| Some(choice.seed) == kept.seed && choice.style == kept.style)
                .and_then(|choice| choice.name.clone())
                .unwrap_or_else(|| format!("Custom · {style}"))
                .into(),
        }
    }

    /// The bar: X leaves things as they are, Apply keeps what is chosen.
    pub(super) fn colors_top(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let ready = self.colors_changed();
        let palette = &self.look.palette;
        let (fill, text) = if ready {
            (solid(self.look.accent), solid(self.look.on_accent))
        } else {
            (
                solid(palette.foreground).opacity(0.1),
                solid(palette.foreground).opacity(0.38),
            )
        };
        let pill = div()
            .id("colors.apply")
            .flex_none()
            .h(dp(48.))
            .px(dp(16.))
            .flex()
            .items_center()
            .rounded_full()
            .bg(fill)
            .text_color(text)
            .text_size(dp(14.))
            .font_weight(FontWeight::MEDIUM)
            .child(say("Apply"));
        self.top_row()
            .child(self.round_button("back", Icon::Close, layer, cx))
            .child(self.title("Colors"))
            .child(self.live(pill, layer.live() && ready, cx, |this, _, cx| {
                this.apply_colors(cx)
            }))
    }

    /// The whole page, `width` by `height`: it does not scroll.
    pub(super) fn colors_screen(
        &self,
        (width, height): (f32, f32),
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let gutter = f32::from(dp(GUTTER));
        let gap = f32::from(dp(8.));
        let top = bar(&self.screen).content - INSET + f32::from(dp(14.));
        let foot = f32::from(dp(8.4));
        let controls = f32::from(dp(SHEET_HEIGHT)) + gap + f32::from(dp(TABS_HEIGHT));
        // Turned on its side the picture goes beside the rest.
        let wide = width > height;
        let room = if wide {
            height - INSET - top - foot
        } else {
            height - INSET - top - controls - foot - f32::from(dp(12.))
        };
        let tall = room.clamp(0.0, f32::from(dp(PREVIEW_HEIGHT)));
        // The window is a little shorter than the screen home fills.
        let shape = self
            .theme_colors
            .home
            .as_ref()
            .map_or(width / height, |(_, (w, h))| *w as f32 / *h as f32);
        let picture = self.home_preview(tall, shape);
        let below = div()
            .flex()
            .flex_col()
            .gap(px(gap))
            .child(self.colors_sheet(layer, cx))
            .child(self.colors_tabs(layer, cx));
        let page = div()
            .size_full()
            .px(px(gutter))
            .pt(px(top))
            .pb(px(foot))
            .flex()
            .justify_between();
        if wide {
            page.gap(px(gutter))
                .items_center()
                .child(div().flex_none().child(picture))
                .child(below.flex_1().min_w_0())
        } else {
            page.flex_col()
                .child(div().flex().justify_center().child(picture))
                .child(below)
        }
        .into_any_element()
    }

    /// Home over its wallpaper, `height` tall, in the screen's shape.
    fn home_preview(&self, height: f32, shape: f32) -> Div {
        let state = &self.theme_colors;
        let width = height * shape;
        let corner = f32::from(dp(PREVIEW_CORNER));
        let wall = state.wall.as_ref().map(|(file, size)| {
            let [left, top, w, h] = state.placement.frame((width, height), *size);
            img(file.clone())
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(w))
                .h(px(h))
                .object_fit(ObjectFit::Fill)
        });
        let home = state.home.as_ref().map(|(file, _)| {
            img(file.clone())
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .object_fit(ObjectFit::Fill)
        });
        // Pictures are cut square: a frame in the page's colour rounds them.
        let frame = div()
            .absolute()
            .top(px(-corner))
            .left(px(-corner))
            .right(px(-corner))
            .bottom(px(-corner))
            .rounded(px(2.0 * corner))
            .border(px(corner))
            .border_color(larks_look_gpui::backing(&self.look));
        div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .overflow_hidden()
                    .bg(solid(self.look.palette.raised))
                    .children(wall)
                    .children(home),
            )
            .child(frame)
    }

    fn colors_sheet(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let live = layer.live();
        let state = &self.theme_colors;
        let kept = self.kept_colors();
        let dark = state.dark.unwrap_or_else(|| self.kept_dark());
        let own_lock = kept
            .as_ref()
            .is_some_and(|pick| pick.source == "lockWallpaper")
            && !state.choices.lock.is_empty();
        let (caption, list, source) = match state.tab {
            ColorTab::Wallpaper => (
                "Icons, text and more match colors in your wallpaper",
                if own_lock {
                    &state.choices.lock
                } else {
                    &state.choices.home
                },
                Some(if own_lock { "lockWallpaper" } else { "wallpaper" }),
            ),
            ColorTab::Other => (
                "Choose any color for your icons, clock and more",
                &state.choices.other,
                None,
            ),
        };
        let shown = state.picked.as_ref().map(|(pick, _)| pick).or(kept.as_ref());
        let swatches = list.iter().enumerate().map(|(ix, choice)| {
            let pick = pick(choice, list, source);
            let selected = shown == Some(&pick);
            let disc = if dark { choice.dark } else { choice.light };
            let swatch = self.swatch(("colors.swatch", ix), disc, selected);
            let roles = choice.roles.clone();
            self.live(swatch, live, cx, move |this, _, cx| {
                this.theme_colors.picked = Some((pick.clone(), roles.clone()));
                cx.notify();
            })
        });
        let row = div()
            .id(match state.tab {
                ColorTab::Wallpaper => "colors.wallpaper-row",
                ColorTab::Other => "colors.other-row",
            })
            .h(dp(SWATCH))
            .w_full()
            .overflow_x_scroll()
            .flex()
            .px(dp(20.))
            .children(swatches);
        let switch = div()
            .id("colors.dark")
            .h(dp(48.))
            .px(dp(20.))
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .text_size(dp(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(say("Dark theme")),
            )
            .child(self.toggle(dark));
        div()
            .h(dp(SHEET_HEIGHT))
            .rounded(dp(28.))
            .overflow_hidden()
            .bg(solid(self.look.palette.raised))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(dp(52.))
                    .pt(dp(18.))
                    .px(dp(16.))
                    .text_center()
                    .truncate()
                    .text_size(dp(12.))
                    .child(say(caption)),
            )
            .child(row)
            .child(
                div()
                    .pt(dp(12.))
                    .child(self.live(switch, live, cx, move |this, _, cx| {
                        this.theme_colors.dark = Some(!dark);
                        cx.notify();
                    })),
            )
    }

    /// One colour: its disc, in a rounded ring once it is the chosen one.
    fn swatch(
        &self,
        id: impl Into<gpui::ElementId>,
        [top, left, right]: [u32; 3],
        selected: bool,
    ) -> Stateful<Div> {
        let ring = if selected {
            solid(self.look.accent)
        } else {
            gpui::transparent_black()
        };
        div()
            .id(id)
            .flex_none()
            .size(dp(SWATCH))
            .rounded(dp(20.))
            .border(dp(3.))
            .border_color(ring)
            .flex()
            .items_center()
            .justify_center()
            .child(disc([top, left, right]).size(dp(DISC)))
    }

    fn colors_tabs(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let palette = &self.look.palette;
        let tab = |id: &'static str, label: &'static str, glyph: Icon, to: ColorTab| {
            let on = self.theme_colors.tab == to;
            let color = solid(if on {
                palette.foreground
            } else {
                palette.secondary
            });
            div()
                .id(id)
                .h(dp(40.))
                .flex_auto()
                .flex()
                .items_center()
                .justify_center()
                .gap(dp(9.))
                .rounded_full()
                .when(on, |tab| {
                    tab.bg(solid(palette.track))
                        .child(icon(glyph, dp(18.), color))
                })
                .text_color(color)
                .text_size(dp(15.))
                .font_weight(FontWeight::MEDIUM)
                .child(say(label))
        };
        let mut tabs = Vec::new();
        for (id, label, glyph, to) in [
            (
                "colors.tab.wallpaper",
                "Wallpaper colors",
                Icon::Frame,
                ColorTab::Wallpaper,
            ),
            (
                "colors.tab.other",
                "Other colors",
                Icon::Bucket,
                ColorTab::Other,
            ),
        ] {
            let tab = tab(id, label, glyph, to);
            tabs.push(self.live(tab, layer.live(), cx, move |this, _, cx| {
                this.theme_colors.tab = to;
                cx.notify();
            }));
        }
        div()
            .mx(dp(17.5))
            .h(dp(TABS_HEIGHT))
            .px(dp(11.6))
            .rounded_full()
            .bg(solid(palette.control))
            .flex()
            .items_center()
            .children(tabs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(seed: u32, style: &str) -> Choice {
        Choice {
            name: None,
            seed,
            style: style.to_owned(),
            dark: [0; 3],
            light: [0; 3],
            roles: Value::Null,
        }
    }

    #[test]
    fn the_main_color_stays_with_the_wallpaper() {
        let list = [
            choice(1, "tonalSpot"),
            choice(1, "vibrant"),
            choice(2, "tonalSpot"),
        ];
        let main = pick(&list[1], &list, Some("lockWallpaper"));
        assert_eq!((main.source, main.seed), ("lockWallpaper", None));
        let second = pick(&list[2], &list, Some("wallpaper"));
        assert_eq!((second.source, second.seed), ("custom", Some(2)));
        assert_eq!(pick(&list[0], &list, None).seed, Some(1));
    }

    #[test]
    fn what_apply_writes_is_what_is_read_back() {
        for pick in [
            Pick {
                source: "lockWallpaper",
                seed: None,
                style: "vibrant".into(),
            },
            Pick {
                source: "custom",
                seed: Some(0xfff9_b7a3),
                style: "tonalSpot".into(),
            },
        ] {
            let mut document = json!({"appearance": {"paletteFidelity": true}});
            assert_eq!(kept_pick(&document), None);
            put_pick(&mut document, &pick);
            assert_eq!(kept_pick(&document), Some(pick));
        }
    }

    #[test]
    fn the_shells_file_is_read() {
        let file = json!({
            "home": [{"seed": 4_278_190_081_u32, "style": "tonalSpot", "dark": [1, 2, 3],
                "light": [4, 5, 6], "roles": {"system_primary_dark": 1}}],
            "lock": [],
            "other": [{"name": "Dune", "seed": 7, "style": "tonalSpot", "dark": [1, 2, 3],
                "light": [4, 5, 6], "roles": {}}],
        });
        let choices: Choices = serde_json::from_value(file).unwrap();
        assert_eq!(choices.home[0].light, [4, 5, 6]);
        assert_eq!(choices.other[0].name.as_deref(), Some("Dune"));
    }
}
