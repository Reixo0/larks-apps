//! The form a contact is made or changed in: a name, a company, numbers and
//! addresses each with what they are for, and a note.

use std::time::Instant;

use gpui::{
    AnyElement, App, Context, Div, Entity, Focusable, FontWeight, ScrollHandle, Subscription,
    Window, div, point, prelude::*, px,
};
use larks_contacts::{Contact, Draft, Kind};
use larks_look::mobile::{TOUCH, content_top, dp as dp_lp};
use larks_look::words::tr;
use larks_look::{INSET, Look};
use larks_look_gpui::input::{Submitted, TextInput};
use larks_look_gpui::{Icon, control_radius, dp, icon, solid, sp, weight};

use super::parts::{Face, Fill, ICON, ROW_PAD, SMALL_ICON, Segment, place};
use super::{Calls, Confirm, Layer, Overlay, Screen, Who};

/// Room kept between the field typed in and the keyboard, dp.
const CLEAR: f32 = 16.0;
/// A field's row, dp.
const FIELD: f32 = 60.0;

/// The two lists of a form.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Group {
    Phones,
    Emails,
}

/// A number or an address in the form.
struct Line {
    input: Entity<TextInput>,
    kind: Kind,
}

pub(super) struct Edit {
    /// The contact changed; none for a new one.
    contact: Option<Contact>,
    /// What the form held at first.
    start: Draft,
    first: Entity<TextInput>,
    last: Entity<TextInput>,
    company: Entity<TextInput>,
    note: Entity<TextInput>,
    phones: Vec<Line>,
    emails: Vec<Line>,
    /// The line whose kind is being chosen.
    choosing: Option<(Group, usize)>,
    scroll: ScrollHandle,
    /// The field last brought into view, how tall its row was, and over
    /// which keyboard.
    revealed: Option<(gpui::EntityId, gpui::Pixels, f32)>,
    /// On its way to the folder.
    saving: bool,
}

impl Edit {
    fn lines(&self, group: Group) -> &Vec<Line> {
        match group {
            Group::Phones => &self.phones,
            Group::Emails => &self.emails,
        }
    }

    fn lines_mut(&mut self, group: Group) -> &mut Vec<Line> {
        match group {
            Group::Phones => &mut self.phones,
            Group::Emails => &mut self.emails,
        }
    }

    /// Every field, top to bottom.
    fn fields(&self) -> impl Iterator<Item = &Entity<TextInput>> {
        [&self.first, &self.last, &self.company]
            .into_iter()
            .chain(self.phones.iter().chain(&self.emails).map(|line| &line.input))
            .chain([&self.note])
    }

    /// What the form says now; lines left empty say nothing.
    fn draft(&self, cx: &App) -> Draft {
        let text = |input: &Entity<TextInput>| input.read(cx).text().trim().to_owned();
        let all = |lines: &[Line]| {
            lines
                .iter()
                .map(|line| (text(&line.input), line.kind))
                .filter(|(text, _)| !text.is_empty())
                .collect()
        };
        Draft {
            first: text(&self.first),
            last: text(&self.last),
            company: text(&self.company),
            phones: all(&self.phones),
            emails: all(&self.emails),
            note: text(&self.note),
        }
    }

    pub(super) fn restyle(&self, look: &Look, cx: &mut App) {
        for field in self.fields() {
            field.update(cx, |field, cx| field.restyle(look, cx));
        }
    }
}

impl Calls {
    /// Opens the form on a new contact, with `number` in it, if any.
    pub(super) fn new_contact(
        &mut self,
        number: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start = Draft {
            phones: number.map(|number| (number, Kind::Mobile)).into_iter().collect(),
            ..Default::default()
        };
        self.open_form(None, start, window, cx);
        // Nothing to look at yet: straight to the name.
        if let Some(edit) = &self.edit {
            window.focus(&edit.first.focus_handle(cx), cx);
        }
    }

    /// Opens the form on the contact with `key`.
    pub(super) fn edit_contact(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.people.by_key(key) else {
            return self.note(tr("This contact is gone"), cx);
        };
        let contact = self.people.all()[index].clone();
        let start = contact.draft.clone();
        self.open_form(Some(contact), start, window, cx);
    }

    fn open_form(
        &mut self,
        contact: Option<Contact>,
        start: Draft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let first = self.field("First name", &start.first, 1, window, cx);
        let last = self.field("Last name", &start.last, 1, window, cx);
        let company = self.field("Company", &start.company, 1, window, cx);
        let note = self.field("Note", &start.note, 5, window, cx);
        let mut group = |all: &[(String, Kind)], name, kind| {
            let mut lines: Vec<Line> = all
                .iter()
                .map(|(text, kind)| Line {
                    input: self.field(name, text, 1, window, cx),
                    kind: *kind,
                })
                .collect();
            if lines.is_empty() {
                lines.push(Line { input: self.field(name, "", 1, window, cx), kind });
            }
            lines
        };
        let phones = group(&start.phones, "Phone", Kind::Mobile);
        let emails = group(&start.emails, "Email", Kind::Home);
        self.edit = Some(Edit {
            contact,
            start,
            first,
            last,
            company,
            note,
            phones,
            emails,
            choosing: None,
            scroll: ScrollHandle::new(),
            revealed: None,
            saving: false,
        });
        self.open(Screen::Edit, window, cx);
    }

    fn field(
        &self,
        name: &'static str,
        text: &str,
        lines: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextInput> {
        let look = &self.look;
        let field = cx.new(|cx| {
            let mut field = TextInput::new(tr(name), look, lines, cx);
            match name {
                "Phone" => field.set_phone(),
                "First name" | "Last name" | "Company" => field.set_name(),
                _ => {}
            }
            field.set_text(text.to_owned(), cx);
            field
        });
        let changed: Subscription = cx.observe(&field, |_, _, cx| cx.notify());
        changed.detach();
        // Enter goes on to the next field, and puts the keyboard away after
        // the last.
        cx.subscribe_in(&field, window, |this, field, _: &Submitted, window, cx| {
            let Some(edit) = &this.edit else {
                return;
            };
            let next = edit.fields().skip_while(|other| *other != field).nth(1);
            match next {
                Some(next) => window.focus(&next.focus_handle(cx), cx),
                None => window.focus(&this.focus_handle, cx),
            }
            cx.notify();
        })
        .detach();
        field
    }

    /// Whether the form shows something not saved.
    pub(super) fn unsaved(&self, cx: &App) -> bool {
        self.screen == Screen::Edit
            && self
                .edit
                .as_ref()
                .is_some_and(|edit| !edit.saving && edit.draft(cx) != edit.start)
    }

    fn save_contact(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.edit.as_mut().filter(|edit| !edit.saving) else {
            return;
        };
        let draft = edit.draft(cx);
        if draft.is_empty() {
            return self.note(tr("Enter a name or a number"), cx);
        }
        if edit.contact.is_some() && draft == edit.start {
            return self.go_back(window, cx);
        }
        let Some(folder) = self.folder.clone() else {
            return self.note(tr("The contact could not be saved"), cx);
        };
        edit.saving = true;
        let contact = edit.contact.clone();
        let old = contact
            .as_ref()
            .map(|contact| contact.uid.clone().unwrap_or_else(|| contact.name.clone()));
        let saved = cx.background_spawn(async move {
            match contact {
                Some(contact) => larks_contacts::update(&contact, &draft),
                None => larks_contacts::create(&folder, &draft),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let saved = saved.await;
            let _ = this.update_in(cx, |this, window, cx| match saved {
                Ok(uid) => this.contact_saved(old, uid, window, cx),
                Err(error) => {
                    eprintln!("calls: saving a contact: {error}");
                    if let Some(edit) = &mut this.edit {
                        edit.saving = false;
                    }
                    this.note(tr("The contact could not be saved"), cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Shows the contact as it was saved, in place of the form.
    fn contact_saved(
        &mut self,
        old: Option<String>,
        uid: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(old) = old.filter(|old| *old != uid && self.favourites.contains(old)) {
            self.favourites.set(&old, false);
            self.favourites.set(&uid, true);
        }
        self.reread_people(cx);
        self.note(tr("Contact saved"), cx);
        if self.screen != Screen::Edit {
            // A call came in meanwhile.
            return self.trail.retain(|screen| *screen != Screen::Edit);
        }
        let parent = self.trail.pop();
        let details = matches!(parent, Some(Screen::Person(_)));
        if !details {
            self.trail.extend(parent);
        }
        self.switch(Screen::Person(Who::Contact(uid)), details, window, cx);
    }

    pub(super) fn delete_contact(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(folder), Some(index)) = (self.folder.clone(), self.people.by_key(key)) else {
            return;
        };
        if let Err(error) = larks_contacts::remove(&folder, &self.people.all()[index]) {
            eprintln!("calls: deleting a contact: {error}");
            return self.note(tr("The contact could not be deleted"), cx);
        }
        self.favourites.set(key, false);
        self.reread_people(cx);
        let gone = Screen::Person(Who::Contact(key.to_owned()));
        self.trail.retain(|screen| *screen != gone);
        if self.screen == gone {
            self.go_back(window, cx);
        }
        self.note(tr("Contact deleted"), cx);
    }

    /// The form's top group: Back, what it is, and Save.
    pub(super) fn edit_top(&self, layer: Layer, cx: &mut Context<Self>) -> Div {
        let title = match self.edit.as_ref().is_some_and(|edit| edit.contact.is_some()) {
            true => tr("Edit contact"),
            false => tr("New contact"),
        };
        self.titled_top(title, layer, cx).child(self.button(
            "save",
            Face::Label(tr("Save")),
            Fill::Accent,
            layer.live(),
            cx,
            |this, window, cx| this.save_contact(window, cx),
        ))
    }

    /// The form: a row per field, so that the one typed in can be brought
    /// over the keyboard.
    pub(super) fn edit_screen(
        &self,
        layer: Layer,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(edit) = &self.edit else {
            return div().into_any_element();
        };
        let mut rows: Vec<(usize, Div)> = Vec::new();
        let names = [
            (&edit.first, "First name"),
            (&edit.last, "Last name"),
            (&edit.company, "Company"),
        ];
        for (at, (field, name)) in names.into_iter().enumerate() {
            let segment = Segment { first: at == 0, last: at == 2 };
            let row = self.field_row(name, name, field, layer, cx);
            rows.push((0, self.segment(segment, None, None, None, row)));
        }
        for (island, group, title, add) in [
            (1, Group::Phones, "Phone", "Add phone"),
            (2, Group::Emails, "Email", "Add email"),
        ] {
            for (at, line) in edit.lines(group).iter().enumerate() {
                let row = self.line_row(group, title, at, line, layer, cx);
                let label = (at == 0).then(|| tr(title).to_owned());
                let segment = Segment { first: at == 0, last: false };
                rows.push((island, self.segment(segment, label, None, None, row)));
            }
            let id = match group {
                Group::Phones => "add-phone",
                Group::Emails => "add-email",
            };
            let ink = solid(self.look.accent_text);
            let mut more = self
                .segment_row(id, Segment { first: false, last: true })
                .min_h(dp(TOUCH))
                .text_color(ink)
                .font_weight(weight(FontWeight::SEMIBOLD))
                .child(icon(Icon::Add, dp(ICON), ink))
                .child(tr(add));
            if layer.live() {
                more = more.on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.add_line(group, title, window, cx);
                }));
            }
            let segment = Segment { first: false, last: true };
            rows.push((island, self.segment(segment, None, None, None, more)));
        }
        let note = self.field_row("note", "Note", &edit.note, layer, cx);
        rows.push((3, self.segment(Segment::ALONE, None, None, None, note)));
        div()
            .id("edit")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&edit.scroll)
            .px(px(INSET))
            .pt(px(content_top() - INSET))
            .pb(px(self.bottom_padding(&Screen::Edit, now)))
            .flex()
            .flex_col()
            .children(rows.into_iter().map(|(island, row)| {
                place(row, self.item_motion(layer, island, false, now)).flex_none()
            }))
            .into_any_element()
    }

    /// A field with its name over it. A tap anywhere on the row types in it.
    fn field_row(
        &self,
        id: &'static str,
        name: &'static str,
        field: &Entity<TextInput>,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let row = div()
            .id(id)
            .px(dp(ROW_PAD))
            .py(dp(9.))
            // As tall without its name as with it.
            .min_h(dp(FIELD))
            .flex()
            .flex_col()
            .justify_center()
            .gap(dp(2.))
            .children((!field.read(cx).text().is_empty()).then(|| {
                div()
                    .text_size(sp(12.))
                    .text_color(solid(self.look.palette.secondary))
                    .child(tr(name))
            }))
            .child(field.clone());
        self.typing_row(row, field, layer, cx)
    }

    fn typing_row(
        &self,
        row: gpui::Stateful<Div>,
        field: &Entity<TextInput>,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        if !layer.live() {
            return row;
        }
        let field = field.clone();
        row.cursor_text().on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            if this.overlay.is_some() {
                return this.dismiss(cx);
            }
            window.focus(&field.focus_handle(cx), cx);
        }))
    }

    /// A number or address, with its kind to choose and a button that takes
    /// it out; the kinds under it while one is chosen.
    fn line_row(
        &self,
        group: Group,
        name: &'static str,
        at: usize,
        line: &Line,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Div {
        let ids = match group {
            Group::Phones => ["phone", "phone-kind", "phone-remove", "phone-kinds"],
            Group::Emails => ["email", "email-kind", "email-remove", "email-kinds"],
        };
        let live = layer.live();
        let secondary = solid(self.look.palette.secondary);
        let choosing = self
            .edit
            .as_ref()
            .is_some_and(|edit| edit.choosing == Some((group, at)));
        let mut kind = div()
            .id((ids[1], at))
            .flex_none()
            .h(dp(TOUCH))
            .px(dp(10.))
            .flex()
            .items_center()
            .gap(dp(4.))
            .rounded(control_radius(&self.look))
            .text_size(sp(14.))
            .text_color(secondary)
            .child(tr(line.kind.label()))
            .child(icon(Icon::Chevron, dp(SMALL_ICON), secondary));
        if live {
            kind = self.press(kind, Fill::Clear).on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if let Some(edit) = &mut this.edit {
                    edit.choosing = (!choosing).then_some((group, at));
                }
                cx.notify();
            }));
        }
        let field = div()
            .id((ids[0], at))
            .flex_1()
            .min_w_0()
            .min_h(dp(TOUCH))
            .flex()
            .flex_col()
            .justify_center()
            .child(line.input.clone());
        let row = div()
            .flex()
            .items_center()
            .pl(dp(ROW_PAD))
            .pr(dp(6.))
            .py(dp(3.))
            .child(self.typing_row(field, &line.input, layer, cx))
            .child(kind)
            .child(self.button(
                (ids[2], at),
                Face::Icon(Icon::Close),
                Fill::Clear,
                live,
                cx,
                move |this, window, cx| this.remove_line(group, name, at, window, cx),
            ));
        let kinds = choosing.then(|| {
            // What an address can be for is less.
            let kinds: &[Kind] = match group {
                Group::Phones => &Kind::ALL,
                Group::Emails => &[Kind::Home, Kind::Work, Kind::Other],
            };
            div()
                .flex()
                .flex_wrap()
                .gap(dp(6.))
                .px(dp(ROW_PAD))
                .pb(dp(10.))
                .children(kinds.iter().enumerate().map(|(ix, &kind)| {
                    let fill = match kind == line.kind {
                        true => Fill::Accent,
                        false => Fill::Control,
                    };
                    self.button(
                        (ids[3], ix),
                        Face::Label(tr(kind.label())),
                        fill,
                        live,
                        cx,
                        move |this, _, cx| {
                            if let Some(edit) = &mut this.edit {
                                edit.choosing = None;
                                if let Some(line) = edit.lines_mut(group).get_mut(at) {
                                    line.kind = kind;
                                }
                            }
                            cx.notify();
                        },
                    )
                }))
        });
        div().child(row).children(kinds)
    }

    fn add_line(
        &mut self,
        group: Group,
        name: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = self.field(name, "", 1, window, cx);
        window.focus(&input.focus_handle(cx), cx);
        if let Some(edit) = &mut self.edit {
            let lines = edit.lines_mut(group);
            // The first kind not used yet.
            let kind = [Kind::Mobile, Kind::Home, Kind::Work]
                .into_iter()
                .filter(|kind| group == Group::Phones || *kind != Kind::Mobile)
                .find(|kind| lines.iter().all(|line| line.kind != *kind))
                .unwrap_or(Kind::Other);
            lines.push(Line { input, kind });
            edit.choosing = None;
        }
        cx.notify();
    }

    /// Takes a line out; the last one is only emptied.
    fn remove_line(
        &mut self,
        group: Group,
        name: &'static str,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let empty = self.field(name, "", 1, window, cx);
        let Some(edit) = &mut self.edit else {
            return;
        };
        edit.choosing = None;
        let lines = edit.lines_mut(group);
        if at >= lines.len() {
            return;
        }
        let typing = lines[at].input.focus_handle(cx).is_focused(window);
        if lines.len() > 1 {
            lines.remove(at);
        } else {
            lines[0].input = empty;
        }
        if typing {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    /// Keeps the field typed in clear of the keyboard and the top group, once
    /// for each field, its height and the keyboard's.
    pub(super) fn reveal_field(&mut self, window: &Window, cx: &App) {
        if self.screen != Screen::Edit {
            return;
        }
        let keyboard = self.keyboard.to;
        let moving = self.keyboard.motion.running(Instant::now());
        let Some(edit) = &mut self.edit else {
            return;
        };
        // Rows as `edit_screen` lays them out: names, phones, Add, emails,
        // Add, note.
        let phones = edit.phones.len();
        let emails = edit.emails.len();
        let found = edit
            .fields()
            .enumerate()
            .find(|(_, field)| field.focus_handle(cx).is_focused(window))
            .map(|(at, field)| (at, field.entity_id()));
        let Some((at, id)) = found.filter(|_| keyboard > 0.0) else {
            edit.revealed = None;
            return;
        };
        let row = at + usize::from(at >= 3 + phones) + usize::from(at >= 3 + phones + emails);
        let Some(bounds) = edit.scroll.bounds_for_item(row) else {
            return;
        };
        // A note grows as it is typed.
        let shown = Some((id, bounds.size.height, keyboard));
        if edit.revealed == shown {
            return;
        }
        let offset = edit.scroll.offset();
        let clear = px(keyboard + dp_lp(CLEAR));
        let lowest = window.viewport_size().height - clear;
        let highest = px(INSET + content_top());
        let (top, bottom) = (bounds.top() + offset.y, bounds.bottom() + offset.y);
        let by = if bottom > lowest {
            lowest - bottom
        } else if top < highest {
            highest - top
        } else {
            px(0.)
        };
        if by != px(0.) {
            edit.scroll.set_offset(point(offset.x, (offset.y + by).min(px(0.))));
        }
        // While the keyboard rises the list does not reach that far yet.
        if !moving {
            edit.revealed = shown;
        }
    }

    /// Asks before what was typed is lost.
    pub(super) fn ask_discard(&mut self, cx: &mut Context<Self>) {
        self.show(Overlay::Confirm(Confirm::Discard), cx);
    }
}
