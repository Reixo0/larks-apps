//! Taking in the contacts of a file: which one, what it would change, and
//! then doing it.

use std::path::PathBuf;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, FontWeight, ListAlignment, ListState, PathPromptOptions, Window, div,
    list, prelude::*, px,
};
use larks_contacts::{Contacts, Import};
use larks_look::INSET;
use larks_look::mobile::content_top;
use larks_look::words::{fill, tr};
use larks_look_gpui::{Icon, control_fill, control_radius, dp, icon, island, solid, sp, weight};

use super::parts::{Face, Fill, ICON, ROW_AVATAR, ROW_GAP, ROW_PAD, Segment, place};
use super::{Calls, Layer, Screen};

/// Larger than any list of contacts, photos and all.
const LARGEST: u64 = 256 << 20;

pub(super) struct Importing {
    /// The file's name.
    file: String,
    /// What it would change; none once that is under way.
    plan: Option<Import>,
    /// The names it brings, new ones first, and how many of them are new.
    names: Vec<String>,
    new: usize,
    known: usize,
    list: ListState,
}

impl Calls {
    /// Asks which file to take contacts from.
    pub(super) fn choose_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay = None;
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Import").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update_in(cx, |this, window, cx| match chosen {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.import(path, window, cx);
                    }
                }
                Ok(Ok(None)) | Err(_) => {}
                Ok(Err(error)) => {
                    eprintln!("calls: choosing a file: {error}");
                    this.note(tr("Files could not be opened"), cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Reads the contacts in the file at `path`, and shows what taking them
    /// in would change.
    pub fn import(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.folder.clone();
        let file = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let read = cx.background_spawn(async move {
            if std::fs::metadata(&path)?.len() > LARGEST {
                return Err(std::io::ErrorKind::FileTooLarge.into());
            }
            let bytes = std::fs::read(&path)?;
            let here = folder.as_deref().map(Contacts::load).unwrap_or_default();
            std::io::Result::Ok(Import::plan(&here, &bytes))
        });
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| match read {
                Ok(plan) if plan.is_empty() => {
                    this.note(tr("There are no contacts in this file"), cx)
                }
                Ok(plan) => {
                    let new = plan.new_names().len();
                    let names: Vec<String> =
                        plan.new_names().chain(plan.more_names()).map(str::to_owned).collect();
                    // The summary first, then a row for each name.
                    let list = ListState::new(names.len() + 1, ListAlignment::Top, dp(600.));
                    this.importing =
                        Some(Importing { file, known: plan.known(), plan: Some(plan), names, new, list });
                    this.open(Screen::Import, window, cx);
                    cx.notify();
                }
                Err(error) => {
                    eprintln!("calls: reading contacts: {error}");
                    this.note(tr("This file could not be read"), cx);
                }
            });
        })
        .detach();
    }

    fn take_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(importing), Some(folder)) = (&mut self.importing, self.folder.clone()) else {
            return;
        };
        let Some(plan) = importing.plan.take() else {
            return;
        };
        let count = importing.names.len();
        let applied = cx.background_spawn(async move { plan.apply(&folder) });
        cx.spawn_in(window, async move |this, cx| {
            let applied = applied.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.reread_people(cx);
                match applied {
                    Ok(()) => this.note(
                        match count {
                            1 => tr("1 contact imported").to_owned(),
                            _ => fill("{count} contacts imported", &[("count", &count.to_string())]),
                        },
                        cx,
                    ),
                    Err(error) => {
                        eprintln!("calls: importing contacts: {error}");
                        this.note(tr("The contacts could not be imported"), cx);
                    }
                }
                // A call may have come in meanwhile.
                if this.screen == Screen::Import {
                    this.open(Screen::Contacts, window, cx);
                } else {
                    this.trail.retain(|screen| *screen != Screen::Import);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// What the file would change, then whom it brings.
    pub(super) fn import_screen(&self, layer: Layer, cx: &mut Context<Self>) -> AnyElement {
        let Some(importing) = &self.importing else {
            return div().into_any_element();
        };
        list(
            importing.list.clone(),
            cx.processor(move |this, ix: usize, _, cx| {
                let now = Instant::now();
                let bottom = this.bottom_padding(&Screen::Import, now);
                let Some(importing) = &this.importing else {
                    return div().into_any_element();
                };
                let count = importing.names.len();
                let item = match ix.checked_sub(1) {
                    None => this.import_summary(importing, layer, cx),
                    Some(at) => match importing.names.get(at) {
                        Some(name) => this.import_row(importing, at, name),
                        None => div(),
                    },
                };
                place(
                    div()
                        .px(px(INSET))
                        .when(ix == 0, |item| item.pt(px(content_top())))
                        .when(ix == count, |item| item.pb(px(bottom)))
                        .child(item),
                    this.item_motion(layer, ix, false, now),
                )
                .into_any_element()
            }),
        )
        .size_full()
        .into_any_element()
    }

    fn import_summary(&self, importing: &Importing, layer: Layer, cx: &mut Context<Self>) -> Div {
        let look = &self.look;
        let more = importing.names.len() - importing.new;
        let count = |count: usize, one: &'static str, many: &'static str| match count {
            0 => None,
            1 => Some(tr(one).to_owned()),
            count => Some(fill(many, &[("count", &count.to_string())])),
        };
        let lines = [
            count(importing.new, "1 new contact", "{count} new contacts"),
            count(more, "1 contact gets more details", "{count} contacts get more details"),
            count(importing.known, "1 you already have", "{count} you already have"),
        ];
        let button = (!importing.names.is_empty()).then(|| {
            let ready = importing.plan.is_some();
            div().pt(dp(8.)).flex().child(self.button(
                "import",
                Face::Label(if ready { tr("Import") } else { tr("Importing…") }),
                if ready { Fill::Accent } else { Fill::Control },
                layer.live() && ready,
                cx,
                |this, window, cx| this.take_in(window, cx),
            ))
        });
        island(look)
            .flex()
            .flex_col()
            .items_start()
            .gap(dp(7.))
            .px(dp(21.))
            .pt(dp(22.))
            .pb(dp(20.))
            .child(
                div()
                    .size(dp(46.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(control_radius(look))
                    .bg(control_fill(look))
                    .child(icon(Icon::Person, dp(ICON), solid(look.palette.foreground))),
            )
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_size(sp(20.))
                    .font_weight(weight(FontWeight::SEMIBOLD))
                    .child(importing.file.clone()),
            )
            .children(lines.into_iter().flatten().map(|line| {
                div().text_color(solid(look.palette.secondary)).child(line)
            }))
            .children(button)
    }

    fn import_row(&self, importing: &Importing, at: usize, name: &str) -> Div {
        let new = |at: usize| at < importing.new;
        let segment = Segment::of(at, importing.names.len(), new);
        let label = segment.first.then(|| match new(at) {
            true => tr("New").to_owned(),
            false => tr("More details").to_owned(),
        });
        // Not in the contacts yet: its initials, as they will be.
        let avatar = self.avatar(None, name, ROW_AVATAR);
        let row = div()
            .flex()
            .items_center()
            .gap(dp(ROW_GAP))
            .px(dp(ROW_PAD))
            .py(dp(8.))
            .child(avatar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(weight(FontWeight::SEMIBOLD))
                    .child(name.to_owned()),
            );
        self.segment(segment, label, None, None, row)
    }
}
