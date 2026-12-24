//! The Gallery window: the photos by day and the albums behind two tabs, an
//! album over them, and over that the viewer, a notice and a dialog.
//!
//! Every way out goes through `back`, what is in front first. Whatever
//! changes the page drops the selection.

mod draw;
mod page;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use gpui::{
    App, AsyncApp, Context, Entity, FocusHandle, Focusable, Font, Subscription, Task, UniformListScrollHandle,
    WeakEntity, Window, actions, prelude::*,
};
use larks_look::words::tr;
use larks_look::{Look, SettingsWatch};
use larks_look_gpui::Toast;
use larks_viewer::entries::{Entry, Kind};
use larks_viewer::moves::{self, Change, Shown, Way};
use larks_viewer::ops::{Bin, Binned};
use larks_viewer::places::{self, Place};
use larks_viewer::thumbs::Thumbs;
use larks_viewer::{Event, Faces, Pulse, Tools, Viewer, open};

use crate::library::{self, Album, Library};
use page::Page;

actions!(gallery, [Back]);

/// How long the notice of what went to the bin offers to undo it.
const UNDO: Duration = Duration::from_secs(6);
/// How often the folders are looked at for what changed in them.
const LOOK: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tab {
    Photos,
    Albums,
}

struct Opened {
    folder: PathBuf,
    name: String,
    page: Page,
}

enum Dialog {
    OpenWith(Entry, Vec<open::App>),
    /// What is known of a picture: words and what they are about.
    Details(Entry, Vec<(&'static str, String)>),
}

pub struct Gallery {
    look: Look,
    font: Font,
    focus_handle: FocusHandle,
    folders: Vec<PathBuf>,
    places: Vec<Place>,
    photos: Page,
    albums: Rc<Vec<Album>>,
    stamps: Vec<(PathBuf, Option<SystemTime>)>,
    /// Whether the folders were read at all, are being read, and are to be
    /// read once more after that.
    read: bool,
    reading: bool,
    again: bool,
    tab: Tab,
    tabs: Change<Tab>,
    albums_scroll: UniformListScrollHandle,
    album: Option<Opened>,
    /// On its way out.
    gone_album: Option<Opened>,
    slide: Way,
    selected: BTreeSet<PathBuf>,
    selecting: Shown<()>,
    marks: HashMap<PathBuf, Way>,
    thumbs: Thumbs,
    show: Entity<Viewer>,
    faces: Rc<RefCell<Faces>>,
    /// What the viewer showed last, for the page to follow.
    showed: Option<PathBuf>,
    /// The window is there for one picture that was opened from elsewhere:
    /// going back leaves it.
    alone: bool,
    dialog: Option<Dialog>,
    closing: Option<Dialog>,
    dialogs: Shown<()>,
    undo: Option<(Vec<Binned>, Instant)>,
    notice: Shown<()>,
    /// What the notice said last, for while it leaves.
    said: String,
    toast: Option<(Toast, Task<()>)>,
    pulse: Pulse,
    visible: bool,
    _tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Gallery {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// Android's share sheet reads only the folders it shares.
fn shareable(places: &[Place], entry: &Entry) -> bool {
    entry.kind == Kind::Image && places.iter().any(|place| place.shared && entry.path.starts_with(&place.path))
}

impl Gallery {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let look = Look::load().material();
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        let places = places::standard(&places::home());
        let shared = places.clone();
        let tools = Tools { share: Rc::new(move |entry| shareable(&shared, entry)), row: true };
        let show = cx.new(|cx| Viewer::new(look.clone(), tools, cx));
        let (thumbs, came) = Thumbs::new();
        let subscriptions = vec![
            cx.subscribe_in(&show, window, |this, _, event, window, cx| this.asked(event, window, cx)),
            cx.observe_window_visibility(window, |this, visibility, _, cx| {
                this.visible = visibility.is_visible();
                if this.visible {
                    this.scan(cx);
                } else {
                    this.show.update(cx, |show, cx| show.look_away(cx));
                }
            }),
        ];
        let mut this = Self {
            look,
            font,
            focus_handle: cx.focus_handle(),
            folders: library::folders(),
            places,
            photos: Page::default(),
            albums: Rc::default(),
            stamps: Vec::new(),
            read: false,
            reading: false,
            again: false,
            tab: Tab::Photos,
            tabs: Change::new(),
            albums_scroll: UniformListScrollHandle::default(),
            album: None,
            gone_album: None,
            slide: Way::at(0.0),
            selected: BTreeSet::new(),
            selecting: Shown::new(),
            marks: HashMap::new(),
            thumbs,
            faces: show.read(cx).faces(),
            show,
            showed: None,
            alone: false,
            dialog: None,
            closing: None,
            dialogs: Shown::new(),
            undo: None,
            notice: Shown::new(),
            said: String::new(),
            toast: None,
            pulse: Pulse::default(),
            visible: true,
            _tasks: vec![
                cx.spawn(async move |this, cx| Self::follow_settings(this, cx).await),
                cx.spawn(async move |this, cx| Self::follow_folders(this, cx).await),
                cx.spawn(async move |this, cx| {
                    while let Ok(made) = came.recv().await {
                        let taken = this.update(cx, |this, cx| {
                            this.thumbs.came(made, &this.look, cx);
                            cx.notify();
                        });
                        if taken.is_err() {
                            return;
                        }
                    }
                }),
            ],
            _subscriptions: subscriptions,
        };
        this.scan(cx);
        this
    }

    async fn follow_settings(this: WeakEntity<Self>, cx: &mut AsyncApp) {
        let mut watch = match SettingsWatch::new() {
            Ok(watch) => watch,
            Err(error) => return eprintln!("gallery: following Larks's settings: {error}"),
        };
        loop {
            if let Err(error) = watch.changed().await {
                return eprintln!("gallery: following Larks's settings: {error}");
            }
            let look = cx.background_spawn(async { Look::load().material() }).await;
            let taken = this.update(cx, |this, cx| {
                this.font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
                this.show.update(cx, |show, cx| show.set_look(look.clone(), cx));
                this.look = look;
                cx.notify();
            });
            if taken.is_err() {
                return;
            }
        }
    }

    /// Reads the folders again when something changes in them.
    async fn follow_folders(this: WeakEntity<Self>, cx: &mut AsyncApp) {
        loop {
            cx.background_executor().timer(LOOK).await;
            let Ok(stamps) = this.update(cx, |this, _| {
                (this.visible && this.read && !this.reading).then(|| this.stamps.clone())
            }) else {
                return;
            };
            let Some(stamps) = stamps else {
                continue;
            };
            let changed = cx
                .background_spawn(async move { stamps.iter().any(|(folder, stamp)| library::stamp(folder) != *stamp) })
                .await;
            if changed && this.update(cx, |this, cx| this.scan(cx)).is_err() {
                return;
            }
        }
    }

    fn scan(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.reading, true) {
            self.again = true;
            return;
        }
        let folders = self.folders.clone();
        cx.spawn(async move |this, cx| {
            let library = cx.background_spawn(async move { Library::read(&folders) }).await;
            let _ = this.update(cx, |this, cx| this.found(library, cx));
        })
        .detach();
    }

    fn found(&mut self, library: Library, cx: &mut Context<Self>) {
        let Library { shots, albums, stamps } = library;
        self.read = true;
        self.reading = false;
        self.stamps = stamps;
        self.albums = Rc::new(albums);
        if let Some(album) = &mut self.album {
            let own: Vec<_> =
                shots.iter().filter(|shot| shot.entry.path.parent() == Some(&album.folder)).cloned().collect();
            if own.is_empty() {
                self.leave_album();
            } else {
                album.page.fill(own);
            }
        }
        self.photos.fill(shots);
        // What went away is not selected anymore.
        let there: BTreeSet<&PathBuf> = self.photos.shots.iter().map(|shot| &shot.entry.path).collect();
        self.selected.retain(|path| there.contains(path));
        if std::mem::take(&mut self.again) {
            self.scan(cx);
        }
        cx.notify();
    }

    /// The page in front.
    fn page(&self) -> &Page {
        self.album.as_ref().map_or(&self.photos, |album| &album.page)
    }

    fn open_album(&mut self, album: &Album, cx: &mut Context<Self>) {
        let own = self.photos.shots.iter().filter(|shot| shot.entry.path.parent() == Some(&album.folder));
        let mut page = Page::default();
        page.fill(own.cloned().collect());
        self.selected.clear();
        self.gone_album = None;
        self.album = Some(Opened { folder: album.folder.clone(), name: album.name.clone(), page });
        self.slide = Way::at(0.0);
        self.slide.go(1.0, self.look.tween(moves::SLIDE), Instant::now());
        cx.notify();
    }

    fn leave_album(&mut self) {
        self.selected.clear();
        self.gone_album = self.album.take();
        self.slide.go(0.0, self.look.tween(moves::SLIDE), Instant::now());
    }

    fn go(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab == tab {
            // A tap on the tab that shows goes back to its top.
            match tab {
                Tab::Photos => self.photos.to_top(),
                Tab::Albums => self.albums_scroll.scroll_to_item(0, gpui::ScrollStrategy::Top),
            }
        }
        self.tab = tab;
        self.selected.clear();
        cx.notify();
    }

    /// Shows the picture at `path` over the pages; in a window opened for
    /// it, `alone`, going back leaves that.
    pub fn show(&mut self, path: PathBuf, alone: bool, cx: &mut Context<Self>) {
        self.alone = alone;
        self.dialog = None;
        self.selected.clear();
        cx.spawn(async move |this, cx| {
            let found = cx.background_spawn(async move { library::beside(&path) }).await;
            let _ = this.update(cx, |this, cx| {
                match found {
                    Some((list, at)) => this.show.update(cx, |show, cx| show.open(list, at, cx)),
                    None => {
                        this.alone = false;
                        this.say(tr("This file isn't there anymore"), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn tap(&mut self, index: usize, cx: &mut Context<Self>) {
        let shots = self.page().shots.clone();
        let Some(shot) = shots.get(index) else {
            return;
        };
        if !self.selected.is_empty() {
            return self.toggle(&shot.entry.path, cx);
        }
        let list = shots.iter().map(|shot| shot.entry.clone()).collect();
        self.show.update(cx, |show, cx| show.open(list, index, cx));
        cx.notify();
    }

    fn toggle(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.selected.remove(path) {
            self.selected.insert(path.to_owned());
        }
        cx.notify();
    }

    /// Selects all of the page's shots in `range`, or none if all were.
    fn toggle_all(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let shots = self.page().shots.clone();
        let paths = || shots[range.clone()].iter().map(|shot| &shot.entry.path);
        if paths().all(|path| self.selected.contains(path)) {
            for path in paths() {
                self.selected.remove(path);
            }
        } else {
            self.selected.extend(paths().cloned());
        }
        cx.notify();
    }

    /// The one that is selected, if it is only one.
    fn single(&self) -> Option<&Entry> {
        let path = self.selected.first().filter(|_| self.selected.len() == 1)?;
        self.page().shots.iter().map(|shot| &shot.entry).find(|entry| entry.path == *path)
    }

    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            self.close_dialog(cx);
        } else if self.show.read(cx).is_open() || self.alone {
            if self.alone {
                return window.remove_window();
            }
            self.show.update(cx, |show, cx| show.close(cx));
        } else if !self.selected.is_empty() {
            self.selected.clear();
        } else if self.album.is_some() {
            self.leave_album();
        } else if self.tab != Tab::Photos {
            self.tab = Tab::Photos;
        } else {
            return window.remove_window();
        }
        cx.notify();
    }

    fn close_dialog(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog.take() {
            self.closing = Some(dialog);
            cx.notify();
        }
    }

    /// What the viewer asks.
    fn asked(&mut self, event: &Event, window: &mut Window, cx: &mut Context<Self>) {
        match event.clone() {
            Event::Back => self.back(&Back, window, cx),
            Event::Share(entry) => self.share(entry, cx),
            Event::OpenWith(entry) => self.open_with(entry, cx),
            Event::Details(entry) => self.details(entry, cx),
            Event::Delete(entry) => self.delete(vec![entry.path], cx),
        }
    }

    fn share(&mut self, entry: Entry, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let shared = cx.background_spawn(async move { open::share_picture(&entry.path) }).await;
            if shared.is_err() {
                let _ = this.update(cx, |this, cx| this.say(tr("Android isn't ready to share this"), cx));
            }
        })
        .detach();
    }

    fn open_with(&mut self, entry: Entry, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let path = entry.path.clone();
            let apps = cx.background_spawn(async move { open::apps(&path) }).await;
            let _ = this.update(cx, |this, cx| {
                if apps.is_empty() {
                    this.say(tr("No app on this phone opens this yet"), cx);
                } else if this.dialog.is_none() {
                    this.dialog = Some(Dialog::OpenWith(entry, apps));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn launch(&mut self, app: open::App, path: PathBuf, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let started = cx.background_spawn(async move { open::launch(&app, &path) }).await;
            if started.is_err() {
                let _ = this.update(cx, |this, cx| this.say(tr("The app did not start"), cx));
            }
        })
        .detach();
    }

    fn details(&mut self, entry: Entry, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let read = entry.clone();
            let facts = cx.background_spawn(async move { library::facts(&read) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.dialog.is_none() {
                    this.dialog = Some(Dialog::Details(entry, facts));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Puts `paths` in the bin; the notice offers to bring them back.
    fn delete(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.selected.clear();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let binned = cx
                .background_spawn(async move {
                    let (bin, now) = (Bin::home(), library::now());
                    paths.iter().map(|path| bin.put(path, &now)).collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let failed = binned.iter().any(Result::is_err);
                for error in binned.iter().filter_map(|binned| binned.as_ref().err()) {
                    eprintln!("gallery: deleting: {error}");
                }
                let binned: Vec<Binned> = binned.into_iter().flatten().collect();
                if failed {
                    this.say(tr("Not everything could go to the bin"), cx);
                }
                this.binned(binned, cx);
            });
        })
        .detach();
    }

    fn binned(&mut self, binned: Vec<Binned>, cx: &mut Context<Self>) {
        if self.show.read(cx).is_open() {
            let left = self.show.update(cx, |show, cx| binned.iter().all(|one| show.remove(&one.origin, cx)));
            if !left {
                self.alone = false;
                self.show.update(cx, |show, cx| show.close(cx));
            }
        }
        if !binned.is_empty() {
            self.undo = Some((binned, Instant::now()));
            // The notice goes by itself.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(UNDO).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        self.scan(cx);
        cx.notify();
    }

    fn take_back(&mut self, cx: &mut Context<Self>) {
        let Some((binned, _)) = self.undo.take() else {
            return;
        };
        cx.notify();
        cx.spawn(async move |this, cx| {
            let failed = cx
                .background_spawn(async move {
                    let bin = Bin::home();
                    binned.iter().filter_map(|one| bin.restore(one).err()).next()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(error) = failed {
                    eprintln!("gallery: bringing back: {error}");
                    this.say(tr("Not everything could be brought back"), cx);
                }
                this.scan(cx);
            });
        })
        .detach();
    }

    fn say(&mut self, text: impl Into<gpui::SharedString>, cx: &mut Context<Self>) {
        let toast = Toast::new(&self.look, text, "Gallery");
        let wake = toast.wake(cx);
        self.toast = Some((toast, wake));
        cx.notify();
    }

    /// Follows the state, once for each drawing.
    fn follow(&mut self, now: Instant, cx: &mut Context<Self>) {
        let small = (moves::COME, moves::GO);
        let look = &self.look;
        self.tabs.follow(self.tab, look, now);
        self.selecting.follow((!self.selected.is_empty()).then_some(()), look, small, now);
        self.dialogs.follow(self.dialog.is_some().then_some(()), look, small, now);
        if self.dialogs.get(now).is_none() {
            self.closing = None;
        }
        let undo = self.undo.as_ref().is_some_and(|(_, at)| now.saturating_duration_since(*at) < UNDO);
        self.notice.follow(undo.then_some(()), look, small, now);
        if self.gone_album.is_some() && !self.slide.running(now) {
            self.gone_album = None;
        }
        for path in &self.selected {
            let mark = self.marks.entry(path.clone()).or_insert(Way::at(0.0));
            mark.go(1.0, look.tween(moves::COME), now);
        }
        self.marks.retain(|path, mark| {
            if !self.selected.contains(path) {
                mark.go(0.0, look.tween(moves::GO), now);
            }
            mark.running(now) || mark.value(now) > 0.0
        });
        // The page keeps up with the viewer, for its picture to go back to
        // its place.
        let showing = self.show.read(cx).showing().map(|entry| entry.path.clone());
        if showing.is_some() && showing != self.showed {
            let page = self.album.as_ref().map_or(&self.photos, |album| &album.page);
            page.reveal(showing.as_deref().unwrap_or(Path::new("")));
        }
        self.showed = showing;
        let blocked = self.dialog.is_some();
        self.show.update(cx, |show, _| show.block(blocked));
    }

    fn animating(&self, now: Instant) -> bool {
        self.tabs.running(now)
            || self.selecting.way.running(now)
            || self.dialogs.way.running(now)
            || self.notice.way.running(now)
            || self.slide.running(now)
            || self.marks.values().any(|mark| mark.running(now))
            || self.thumbs.fading(now)
            || self.pulse.running(now)
            || self.toast.as_ref().is_some_and(|(toast, _)| toast.animating(now))
    }
}
