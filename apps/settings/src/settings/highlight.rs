//! Settings opened at one section, as home's Customize opens At a Glance's,
//! or at one setting that search found: the page scrolls to it and it
//! flashes, as Android's HighlightablePreferenceGroupAdapter does with a
//! preference.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Stateful, canvas};
use larks_look_gpui::{color, dp};

use super::*;
use crate::catalog::Section;

/// The page scrolls once it has come in.
const SCROLL_DELAY: u64 = 300;
const SCROLL: u64 = 400;
/// DELAY_HIGHLIGHT_DURATION_MILLIS, after the scroll starts.
const FLASH_DELAY: u64 = SCROLL_DELAY + 600;
/// HIGHLIGHT_FADE_IN_DURATION, run forwards and back and forwards again.
const FADE_IN: u64 = 200;
const FADES: u64 = 5;
/// How long it is lit, the flashes included. Android's HIGHLIGHT_DURATION
/// is 15 s, which the owner found too long.
const HOLD: u64 = 2_000;
/// HIGHLIGHT_FADE_OUT_DURATION.
const FADE_OUT: u64 = 500;
const ALPHA: f32 = 0.28;

pub(super) struct Highlight {
    page: &'static str,
    /// The key of a row in the section.
    key: &'static str,
    place: Place,
    clock: Tween,
    /// The scroll offsets it moves between, and the one it set last.
    scroll: Option<(f32, f32, f32)>,
    scrolled: bool,
    _end: Task<()>,
}

enum Place {
    /// The part of the page that is the section.
    Section(usize),
    /// The setting's row alone, and its top in the window as last drawn.
    Row(Rc<Cell<Option<f32>>>),
}

impl Highlight {
    pub(super) fn animating(&self, now: Instant) -> bool {
        self.clock
            .segment(0, FLASH_DELAY + FADES * FADE_IN)
            .running(now)
            || (!self.clock.segment(0, FLASH_DELAY + HOLD).running(now)
                && self
                    .clock
                    .segment(FLASH_DELAY + HOLD, FADE_OUT)
                    .running(now))
    }

    /// How strongly the section is lit, 0 to 1.
    fn strength(&self, now: Instant) -> f32 {
        let run = self
            .clock
            .segment(FLASH_DELAY, FADES * FADE_IN)
            .progress(now)
            * FADES as f32;
        let out = self
            .clock
            .segment(FLASH_DELAY + HOLD, FADE_OUT)
            .progress(now);
        flash(run) * (1.0 - out)
    }
}

/// The light after `run` fades, every other one backwards.
fn flash(run: f32) -> f32 {
    let into = run % 2.0;
    if into <= 1.0 { into } else { 2.0 - into }
}

/// The page and the row key of a `<page>:<row key>` argument, when that page
/// has the row.
pub(super) fn target(arg: &str) -> Option<(&'static str, &'static str)> {
    let (page, key) = arg.split_once(':')?;
    let page = catalog::page(page)?;
    find(page, key).map(|(key, _)| (page.id, key))
}

/// The row with `key` on `page`, and which part of the page its section is:
/// the section's title when it has one.
fn find(page: &'static catalog::Page, key: &str) -> Option<(&'static str, usize)> {
    let Content::Settings(sections) = page.content else {
        return None;
    };
    let mut part = 0;
    for section in sections {
        if let Some(item) = section.items.iter().find(|item| item.key == key) {
            return Some((item.key, part));
        }
        part += 1 + usize::from(section.title.is_some());
    }
    None
}

impl Settings {
    /// Starts the highlight an argument asks for.
    pub(super) fn highlight_from(&mut self, arg: &str, cx: &mut Context<Self>) {
        self.highlight = None;
        if let Some((page, key)) = target(arg)
            && let Some((key, part)) = catalog::page(page).and_then(|page| find(page, key))
        {
            self.highlight(page, key, Place::Section(part), cx);
        }
        cx.notify();
    }

    /// Starts the highlight of the setting `key` on `page`, which search
    /// found.
    pub(super) fn highlight_row(
        &mut self,
        page: &'static catalog::Page,
        key: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.highlight(page.id, key, Place::Row(Rc::default()), cx);
    }

    fn highlight(
        &mut self,
        page: &'static str,
        key: &'static str,
        place: Place,
        cx: &mut Context<Self>,
    ) {
        // Nothing redraws while it stays lit.
        let end = cx.spawn(async move |this, cx| {
            let lit = Duration::from_millis(FLASH_DELAY + HOLD);
            cx.background_executor().timer(lit).await;
            let _ = this.update(cx, |_, cx| cx.notify());
            let fade = Duration::from_millis(FADE_OUT + 100);
            cx.background_executor().timer(fade).await;
            let _ = this.update(cx, |this, cx| {
                this.highlight = None;
                cx.notify();
            });
        });
        self.highlight = Some(Highlight {
            page,
            key,
            place,
            clock: self.look.tween(0),
            scroll: None,
            scrolled: false,
            _end: end,
        });
        cx.notify();
    }

    /// Moves the shown page towards the section, until a finger scrolls it.
    pub(super) fn follow_highlight(&mut self, scroll: &ScrollHandle, now: Instant) {
        let Some(highlight) = &mut self.highlight else {
            return;
        };
        if !matches!(&self.screen, Screen::Page(page) if page.id == highlight.page) {
            self.highlight = None;
            return;
        }
        if highlight.scrolled || highlight.clock.segment(0, SCROLL_DELAY).running(now) {
            return;
        }
        let offset = scroll.offset();
        let at = f32::from(offset.y);
        let (from, to, last) = match highlight.scroll {
            Some(scroll) => scroll,
            None => {
                let view = scroll.bounds();
                let top = match &highlight.place {
                    Place::Section(part) => {
                        let Some(bounds) = scroll.bounds_for_item(*part) else {
                            return;
                        };
                        f32::from(bounds.top() - view.top())
                            - (bar(&self.screen).content - INSET)
                    }
                    Place::Row(drawn) => {
                        let Some(row) = drawn.get() else {
                            return;
                        };
                        // Drawn where the page is scrolled to; it goes a
                        // third down the screen.
                        row - f32::from(view.top()) - at - f32::from(view.size.height) / 3.0
                    }
                };
                (at, -top.clamp(0.0, f32::from(scroll.max_offset().y)), at)
            }
        };
        if (at - last).abs() > 1.0 {
            highlight.scrolled = true;
            return;
        }
        let progress = highlight.clock.segment(SCROLL_DELAY, SCROLL).progress(now);
        let next = larks_look::lerp(from, to, larks_look::ease_out_cubic(progress));
        scroll.set_offset(gpui::point(offset.x, px(next)));
        highlight.scroll = Some((from, to, next));
        highlight.scrolled = progress >= 1.0;
    }

    /// The light over `section`'s rows while it is the one asked for.
    pub(super) fn highlight_fill(&self, section: &'static Section) -> Option<Div> {
        let highlight = self.highlight.as_ref()?;
        if !matches!(highlight.place, Place::Section(_))
            || !section.items.iter().any(|item| item.key == highlight.key)
        {
            return None;
        }
        let strength = highlight.strength(Instant::now());
        (strength > 0.0).then(|| {
            div()
                .absolute()
                .inset_0()
                .rounded(px(self.look.group_radius()))
                .bg(color(self.look.accent, ALPHA * strength))
        })
    }

    /// `row`, the setting `key`'s, with the light over it while search leads
    /// to it. `ends` as its card's; None for a main switch.
    pub(super) fn highlighted(
        &self,
        key: &str,
        row: Stateful<Div>,
        ends: Option<(bool, bool)>,
        layer: Layer,
    ) -> Stateful<Div> {
        let Some(highlight) = self
            .highlight
            .as_ref()
            .filter(|each| each.key == key && layer.live())
        else {
            return row;
        };
        let Place::Row(drawn) = &highlight.place else {
            return row;
        };
        let drawn = drawn.clone();
        let strength = highlight.strength(Instant::now());
        let light = (strength > 0.0).then(|| {
            let light = div()
                .absolute()
                .inset_0()
                .bg(color(self.look.accent, ALPHA * strength));
            match ends {
                Some((first, last)) => light
                    .rounded_t(self.card_corner(first))
                    .rounded_b(self.card_corner(last)),
                None => light.rounded(dp(super::parts::ROW_HEIGHT / 2.)),
            }
        });
        row.relative()
            .child(
                canvas(
                    move |bounds, _, _| drawn.set(Some(f32::from(bounds.top()))),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .children(light)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_argument_may_name_a_row() {
        let arg = "glance:glance.time";
        assert_eq!(target(arg), Some(("glance", "glance.time")));
        assert!(matches!(
            start_screen(arg),
            Some(Screen::Page(page)) if page.id == "glance"
        ));
        for arg in ["glance", "glance:", "glance:nope", "nope:x"] {
            assert_eq!(target(arg), None, "{arg}");
        }
    }

    #[test]
    fn the_part_is_the_sections_title() {
        let page = catalog::page("display.rotation").unwrap();
        let Content::Settings(sections) = page.content else {
            panic!("the page is a list");
        };
        let (_, part) = find(page, "display.rotation.r90").unwrap();
        let titles: Vec<Option<&str>> = sections
            .iter()
            .flat_map(|section| section.title.map(Some).into_iter().chain([None]))
            .collect();
        assert_eq!(titles[part], Some("Rotation modes"));
    }

    #[test]
    fn it_flashes_and_stays_lit() {
        for (run, light) in [(0.0, 0.0), (1.0, 1.0), (2.0, 0.0), (3.0, 1.0), (5.0, 1.0)] {
            assert_eq!(flash(run), light);
        }
    }
}
