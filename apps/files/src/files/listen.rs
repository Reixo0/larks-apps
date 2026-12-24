//! Photos, videos and songs, which `larks_viewer` shows, and the bar of the
//! song that plays while the files show. What plays is `Playback`'s.

use std::time::Instant;

use gpui::{Context, SharedString, Stateful, Div, div, prelude::*, px, relative};
use larks_look::mobile;
use larks_look_gpui::{Icon, dp, solid, sp};
use larks_viewer::Event;

use super::Files;
use crate::entries::{Entry, Kind};

/// How high the bar of the song that plays is, dp.
pub const BAR: f32 = 64.0;

impl Files {
    /// The files on the screen that are looked at together with `entry`, and
    /// which of them it is.
    fn beside(&self, entry: &Entry, kinds: &[Kind]) -> (Vec<Entry>, usize) {
        let list: Vec<Entry> = self.shown().iter().filter(|each| kinds.contains(&each.kind)).cloned().collect();
        match list.iter().position(|each| each.path == entry.path) {
            Some(at) => (list, at),
            None => (vec![entry.clone()], 0),
        }
    }

    pub(super) fn look_at(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let (list, at) = self.beside(&entry, &[Kind::Image, Kind::Video]);
        self.show.update(cx, |show, cx| show.open(list, at, cx));
        cx.notify();
    }

    pub(super) fn listen(&mut self, entry: Entry, cx: &mut Context<Self>) {
        if self.playback.read(cx).song().is_none_or(|song| song.path != entry.path) {
            let (list, at) = self.beside(&entry, &[Kind::Audio]);
            self.playback.update(cx, |playback, cx| playback.play(list, at, cx));
        }
        self.show.update(cx, |show, cx| show.open_song(entry, cx));
        cx.notify();
    }

    /// What the viewer asks.
    pub(super) fn asked(&mut self, event: &Event, cx: &mut Context<Self>) {
        match event.clone() {
            Event::Back => self.show.update(cx, |show, cx| show.close(cx)),
            Event::Share(entry) => self.share_picture(entry.path, cx),
            Event::OpenWith(entry) => self.open_with(entry, cx),
            // Its row of tools is not there.
            Event::Details(_) | Event::Delete(_) => {}
        }
        cx.notify();
    }

    /// Whether the bar of a song shows.
    pub(super) fn playing(&self, cx: &Context<Self>) -> bool {
        self.picker.is_none() && self.keyboard == 0.0 && self.playback.read(cx).song().is_some()
    }

    /// The song that plays, over the row at the bottom.
    pub(super) fn player_bar(&self, now: Instant, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let (_, there) = self.moves.player.get(now)?;
        let playback = self.playback.read(cx);
        let (held, length) = (playback.held(), playback.length());
        let part = if length > 0.0 { (playback.at() / length) as f32 } else { 0.0 };
        let artist = playback.artist();
        let title = SharedString::from(playback.title());
        let ink = self.ink();
        let height = mobile::dp(BAR);
        let cover = larks_viewer::cover(&self.look, playback, mobile::dp(44.), mobile::dp(10.));
        Some(
            div()
                .id("player")
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(self.base() - height * (1. - there)))
                .h(px(height))
                .opacity(there)
                .occlude()
                .bg(solid(self.look.palette.control))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    let song = this.playback.read(cx).song().cloned();
                    if let Some(song) = song {
                        this.show.update(cx, |show, cx| show.open_song(song, cx));
                    }
                }))
                .child(
                    div()
                        .size_full()
                        .pl(dp(16.))
                        .pr(dp(4.))
                        .flex()
                        .items_center()
                        .gap(dp(12.))
                        .child(cover)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().text_size(sp(15.)).child(title))
                                .children(artist.map(|artist| {
                                    div().truncate().text_size(sp(13.)).text_color(self.faint()).child(artist)
                                })),
                        )
                        .child(self.button("bar-play", if held { Icon::Play } else { Icon::Pause }, ink, cx, |this, _, cx| {
                            this.playback.update(cx, |playback, cx| playback.hold(!playback.held(), cx))
                        }))
                        .child(self.button("bar-close", Icon::Close, ink, cx, |this, _, cx| {
                            this.playback.update(cx, |playback, cx| playback.close(cx))
                        })),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .bottom_0()
                        .h(dp(2.))
                        .w(relative(part))
                        .bg(solid(self.look.accent)),
                ),
        )
    }
}
