//! The Files window: a stack of screens (home, folders, kinds of files, the
//! bin), what is selected and copied, and what lies over them: a menu, a
//! dialog, a picture or a text.
//!
//! Every way out goes through `back`: what is in front goes first, then the
//! search, the selection, and the screen. Whatever changes the screen drops
//! the selection and the menu, so neither outlives what it is about.

mod dialogs;
mod drawer;
mod listen;
mod draw;
mod pages;
mod pick;
mod viewer;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime};

use gpui::{
    App, AsyncApp, Bounds, Context, Entity, FocusHandle, Focusable, Font, Pixels, RenderImage, ScrollHandle,
    Subscription, Task, UniformListScrollHandle, WeakEntity, Window, actions, prelude::*,
};
use larks_look::words::fill;
use larks_look::{Look, SettingsWatch, Tween, mobile};
use larks_look_gpui::Toast;
use larks_look_gpui::input::{Submitted, TextInput};

use crate::entries::{self, Entry, Kind};
use crate::jobs::{Done, Job, Work};
use crate::media::{self, Playback};
use crate::moves::{self, Change, Shown, Shuffle, Way};
use crate::ops::{Bin, Binned};
use crate::places::{self, Place};
use crate::prefs::Prefs;
use crate::picker::Ask;
use crate::{archive, jobs, open, ops, pictures};
use dialogs::Dialog;
use pick::Picker;
use viewer::Viewer;

actions!(files, [Back]);

/// Thumbnails kept, and how many are made at once.
const KEPT: usize = 400;
const MAKERS: usize = 4;
/// The most files a kind's screen or a search lists.
const MOST: usize = 1000;
const RECENT: usize = 8;

/// What a screen shows.
#[derive(Clone, Debug, PartialEq)]
pub enum At {
    Home,
    Folder(PathBuf),
    Kind(Kind),
    Recent,
    Bin,
}

pub struct Screen {
    at: At,
    /// Tells loads of this screen from those of others.
    id: u64,
    all: Vec<Entry>,
    /// What of `all` shows, in order.
    shown: Rc<Vec<Entry>>,
    loading: bool,
    /// Whether it was read at least once.
    read: bool,
    failed: Option<String>,
    /// When its folder last changed, as of the last load.
    stamp: Option<SystemTime>,
    scroll: UniformListScrollHandle,
    crumbs: ScrollHandle,
}

/// Files waiting to be put somewhere.
pub struct Clip {
    paths: Vec<PathBuf>,
    cut: bool,
}

struct Search {
    input: Entity<TextInput>,
    found: Rc<Vec<Entry>>,
    /// Set while a look through the folders runs.
    looking: Option<Task<()>>,
    scroll: UniformListScrollHandle,
    _changes: Vec<Subscription>,
}

enum Thumbnail {
    Making,
    /// When it was last drawn, and how it fades in.
    Made(Arc<RenderImage>, u64, Tween),
    Failed,
}

/// The menus, by what opens them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Menu {
    More,
    Selection,
    New,
    Sort,
    /// The kinds of file an app takes, and what else it asks.
    Filter,
}

/// What the row at the bottom holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dock {
    Tools,
    Selection,
    Binned,
}

/// What lies over that row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Snack {
    Job,
    Undo,
    Clip,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Top {
    Plain,
    Selecting,
    Searching,
}

/// The page on its way out, and what it looked like.
struct Page {
    clock: Tween,
    back: bool,
    /// None is the one right under the page that shows.
    left: Option<Screen>,
    search: Option<Search>,
}

/// What is moving. All of it follows the state once for each drawing.
struct Moves {
    page: Option<Page>,
    menu: Shown<Menu>,
    drawer: Shown<()>,
    /// The finger that drags the drawer: where it came down, and how far to
    /// the left it is since it began to drag.
    drag: Option<(gpui::TouchId, gpui::Point<Pixels>, Option<f32>)>,
    dialog: Shown<()>,
    closing: Option<Dialog>,
    dock: Change<Dock>,
    docked: Shown<Dock>,
    snack: Shown<Snack>,
    /// What the snack said last, for while it leaves.
    said: String,
    top: Change<Top>,
    grid: Change<bool>,
    marks: HashMap<PathBuf, Way>,
    shuffle: Option<Shuffle>,
    spin: Option<Tween>,
    thumbnails: Option<Tween>,
    viewer: Way,
    gone_viewer: Option<Viewer>,
    bars: Shown<()>,
    /// The bar of the song that plays.
    player: Shown<()>,
    /// The button that was pressed last, and its pulse.
    pulse: Option<(&'static str, Tween)>,
    /// Where the pictures of the page are, for one to grow out of.
    faces: Rc<RefCell<HashMap<PathBuf, Bounds<Pixels>>>>,
}

pub struct Files {
    look: Look,
    font: Font,
    focus_handle: FocusHandle,
    prefs: Prefs,
    screens: Vec<Screen>,
    places: Vec<Place>,
    space: Option<(u64, u64)>,
    home_scroll: ScrollHandle,
    selected: BTreeSet<PathBuf>,
    clip: Option<Clip>,
    job: Option<Job>,
    search: Option<Search>,
    menu: Option<Menu>,
    drawer: bool,
    moves: Moves,
    dialog: Option<Dialog>,
    field: Entity<TextInput>,
    viewer: Option<Viewer>,
    playback: Entity<Playback>,
    /// The window: its size, and pixels to one of it.
    extent: ((f32, f32), f32),
    /// Whether it was made to cover the status bar.
    full: bool,
    /// Its size when it does not, and how high the status bar is.
    bare: (f32, f32),
    status: f32,
    toast: Option<(Toast, Task<()>)>,
    /// Put in the bin last, to bring back while its notice shows.
    undo: Option<(Vec<Binned>, Instant)>,
    keyboard: f32,
    serial: u64,
    thumbnails: HashMap<PathBuf, (SystemTime, Thumbnail)>,
    wanted: async_channel::Sender<Entry>,
    /// The bin's things by where they are in it.
    binned: HashMap<PathBuf, Binned>,
    /// Set in a window an app opened to choose files.
    picker: Option<Picker>,
    _tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Files {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// How long the notice of what went to the bin offers to undo it.
const UNDO: Duration = Duration::from_secs(6);

impl Files {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let look = Look::load().material();
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        let field = cx.new(|cx| TextInput::new("", &look, 1, cx));
        let playback = media::playback(cx);
        let mut subscriptions = vec![
            cx.observe(&playback, |_, _, cx| cx.notify()),
            cx.subscribe_in(&field, window, |this, _, _: &Submitted, window, cx| {
                this.submit(window, cx)
            }),
            cx.observe_window_visibility(window, |this, visibility, _, cx| {
                if visibility.is_visible() {
                    this.refresh(cx);
                } else {
                    this.look_away(cx);
                }
            }),
        ];
        // Larks reports the keyboard instead of lifting the window.
        if window.handle_keyboard_inset() {
            subscriptions.push(cx.observe_keyboard_inset(window, |this, window, cx| {
                this.keyboard = f32::from(window.keyboard_inset().height);
                cx.notify();
            }));
        }
        let (wanted, asked) = async_channel::unbounded::<Entry>();
        let (made, came) = async_channel::unbounded();
        for _ in 0..MAKERS {
            let (asked, made) = (asked.clone(), made.clone());
            std::thread::spawn(move || {
                while let Ok(entry) = asked.recv_blocking() {
                    let picture = pictures::thumbnail(&entry);
                    if made.send_blocking((entry, picture)).is_err() {
                        return;
                    }
                }
            });
        }
        let mut this = Self {
            look,
            font,
            focus_handle: cx.focus_handle(),
            prefs: Prefs::load(),
            screens: Vec::new(),
            places: places::standard(&places::home()),
            space: places::space(&places::home()),
            home_scroll: ScrollHandle::new(),
            selected: BTreeSet::new(),
            clip: None,
            job: None,
            search: None,
            menu: None,
            drawer: false,
            moves: Moves {
                page: None,
                menu: Shown::new(),
                drawer: Shown::new(),
                drag: None,
                dialog: Shown::new(),
                closing: None,
                dock: Change::new(),
                docked: Shown::new(),
                snack: Shown::new(),
                said: String::new(),
                top: Change::new(),
                grid: Change::new(),
                marks: HashMap::new(),
                shuffle: None,
                spin: None,
                thumbnails: None,
                viewer: Way::at(0.0),
                gone_viewer: None,
                bars: Shown::new(),
                player: Shown::new(),
                pulse: None,
                faces: Rc::default(),
            },
            dialog: None,
            field,
            viewer: None,
            playback: playback.clone(),
            extent: ((0.0, 0.0), 1.0),
            full: false,
            bare: (0.0, 0.0),
            status: 0.0,
            toast: None,
            undo: None,
            keyboard: 0.0,
            serial: 0,
            thumbnails: HashMap::new(),
            wanted,
            binned: HashMap::new(),
            picker: None,
            _tasks: vec![
                cx.spawn(async move |this, cx| Self::follow_settings(this, cx).await),
                cx.spawn(async move |this, cx| Self::follow_folder(this, cx).await),
                cx.spawn(async move |this, cx| {
                    while let Ok((entry, picture)) = came.recv().await {
                        if this.update(cx, |this, cx| this.pictured(entry, picture, cx)).is_err() {
                            return;
                        }
                    }
                }),
            ],
            _subscriptions: subscriptions,
        };
        this.go(At::Home, cx);
        this
    }

    async fn follow_settings(this: WeakEntity<Self>, cx: &mut AsyncApp) {
        let mut watch = match SettingsWatch::new() {
            Ok(watch) => watch,
            Err(error) => return eprintln!("files: following Larks's settings: {error}"),
        };
        loop {
            if let Err(error) = watch.changed().await {
                return eprintln!("files: following Larks's settings: {error}");
            }
            let look = cx.background_spawn(async { Look::load().material() }).await;
            let taken = this.update(cx, |this, cx| {
                this.font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
                this.field.update(cx, |field, cx| field.restyle(&look, cx));
                if let Some(search) = &this.search {
                    search.input.update(cx, |field, cx| field.restyle(&look, cx));
                }
                if let Some(picker) = &this.picker {
                    picker.name.update(cx, |field, cx| field.restyle(&look, cx));
                }
                this.look = look;
                cx.notify();
            });
            if taken.is_err() {
                return;
            }
        }
    }

    /// Loads the folder again when something else changes it.
    async fn follow_folder(this: WeakEntity<Self>, cx: &mut AsyncApp) {
        loop {
            cx.background_executor().timer(Duration::from_millis(1500)).await;
            let Ok(watched) = this.update(cx, |this, _| {
                let screen = this.screen();
                match &screen.at {
                    At::Folder(path) if !screen.loading => Some((screen.id, path.clone(), screen.stamp)),
                    _ => None,
                }
            }) else {
                return;
            };
            let Some((id, path, stamp)) = watched else {
                continue;
            };
            let now = cx.background_spawn(async move { stamp_of(&path) }).await;
            if now != stamp {
                let _ = this.update(cx, |this, cx| {
                    if this.screen().id == id {
                        this.load(cx);
                    }
                });
            }
        }
    }

    fn screen(&self) -> &Screen {
        self.screens.last().expect("home is always there")
    }

    fn screen_mut(&mut self) -> &mut Screen {
        self.screens.last_mut().expect("home is always there")
    }

    /// The folder on the screen, where new things go.
    fn folder(&self) -> Option<&Path> {
        match &self.screen().at {
            At::Folder(path) => Some(path),
            _ => None,
        }
    }

    /// Opens a screen over this one.
    fn go(&mut self, at: At, cx: &mut Context<Self>) {
        self.serial += 1;
        self.settle();
        let search = self.search.take();
        if !self.screens.is_empty() {
            self.slide(false, None, search);
        }
        self.screens.push(Screen {
            at,
            id: self.serial,
            all: Vec::new(),
            shown: Rc::default(),
            loading: false,
            read: false,
            failed: None,
            stamp: None,
            scroll: UniformListScrollHandle::default(),
            crumbs: ScrollHandle::new(),
        });
        if let Some(path) = self.folder() {
            self.screen().crumbs.scroll_to_item(draw::steps(path, &places::home()).len() - 1);
        }
        self.load(cx);
    }

    fn slide(&mut self, back: bool, left: Option<Screen>, search: Option<Search>) {
        let clock = self.look.tween(moves::SLIDE);
        self.moves.page = Some(Page { clock, back, left, search });
    }

    /// Goes to a place of its own, as from the drawer: only home is under it.
    fn jump(&mut self, at: At, cx: &mut Context<Self>) {
        self.drawer = false;
        cx.notify();
        if self.screen().at == at && self.search.is_none() {
            return self.settle();
        }
        let search = self.search.take();
        let left = (self.screens.len() > 1).then(|| self.screens.pop()).flatten();
        self.screens.truncate(1);
        if at == At::Home {
            self.settle();
            // Home's own search closes with no page to leave.
            if left.is_some() {
                self.slide(true, left, search);
            }
            self.load(cx);
        } else {
            self.go(at, cx);
            if let Some(page) = &mut self.moves.page {
                (page.left, page.search) = (left, search);
            }
        }
    }

    /// Drops what belongs to the screen as it is.
    fn settle(&mut self) {
        self.selected.clear();
        self.menu = None;
    }

    /// Shows `path`: a folder, or a file in its folder and then the file.
    pub fn show(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.close_over(window, cx);
        self.screens.truncate(1);
        if path.is_dir() {
            self.go(At::Folder(path), cx);
        } else if let (Some(folder), Ok(entry)) = (path.parent(), Entry::read(path.clone())) {
            self.go(At::Folder(folder.to_owned()), cx);
            self.open(entry, window, cx);
        } else {
            self.say(larks_look::words::tr("This file isn't there anymore"), cx);
        }
        // Another app asked: it is there as the window comes.
        self.moves.page = None;
    }

    /// Shows the folder `path` is in, with `path` selected.
    pub fn show_in_folder(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = path.parent().filter(|_| ops::exists(&path)).map(Path::to_owned) else {
            return self.show(path, window, cx);
        };
        self.close_over(window, cx);
        self.screens.truncate(1);
        self.go(At::Folder(folder), cx);
        self.moves.page = None;
        self.selected.insert(path.clone());
        let id = self.screen().id;
        self.reveal(id, vec![path], cx);
    }

    /// Closes everything that lies over the screen.
    fn close_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle();
        self.drawer = false;
        self.close_dialog(window, cx);
        self.close_viewer();
        if self.search.take().is_some() {
            window.focus(&self.focus_handle, cx);
        }
    }

    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            self.menu = None;
        } else if self.dialog.is_some() {
            self.close_dialog(window, cx);
        } else if self.drawer {
            self.drawer = false;
        } else if self.viewer.is_some() {
            self.close_viewer();
        } else if !self.selected.is_empty() {
            self.selected.clear();
        } else if self.search.take().is_some() {
            window.focus(&self.focus_handle, cx);
        } else if self.screens.len() > 1 {
            let left = self.screens.pop();
            self.slide(true, left, None);
            self.settle();
            self.load(cx);
        } else {
            self.leave(window, cx);
        }
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.load(cx);
        self.look_again(cx);
    }

    /// Reads what the screen shows afresh; what it shows stays meanwhile.
    fn load(&mut self, cx: &mut Context<Self>) {
        let folders: Vec<PathBuf> = self.places.iter().map(|place| place.path.clone()).collect();
        let screen = self.screen_mut();
        screen.loading = true;
        let (id, at) = (screen.id, screen.at.clone());
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_spawn(async move {
                    let mut binned = None;
                    let mut stamp = None;
                    let entries = match &at {
                        // Which of them show is for later: an app may take only some.
                        At::Home => Ok(places::recent(&folders, None, 200)),
                        At::Recent => Ok(places::recent(&folders, None, 200)),
                        At::Kind(kind) => Ok(places::recent(&folders, Some(*kind), MOST)),
                        At::Folder(path) => {
                            // Before the look, so a change during it is seen.
                            stamp = stamp_of(path);
                            entries::list(path)
                        }
                        At::Bin => {
                            let all = Bin::home().list();
                            let entries = all
                                .iter()
                                .filter_map(|each| {
                                    let mut entry = Entry::read(each.path.clone()).ok()?;
                                    if let Some(name) = each.origin.file_name() {
                                        entry.name = name.to_string_lossy().into_owned();
                                    }
                                    entry.hidden = false;
                                    Some(entry)
                                })
                                .collect();
                            binned = Some(all.into_iter().map(|each| (each.path.clone(), each)).collect());
                            Ok(entries)
                        }
                    };
                    (entries, stamp, binned, places::space(&places::home()))
                })
                .await;
            let _ = this.update(cx, |this, cx| this.loaded(id, loaded, cx));
        })
        .detach();
    }

    #[allow(clippy::type_complexity)]
    fn loaded(
        &mut self,
        id: u64,
        (entries, stamp, binned, space): (
            std::io::Result<Vec<Entry>>,
            Option<SystemTime>,
            Option<HashMap<PathBuf, Binned>>,
            Option<(u64, u64)>,
        ),
        cx: &mut Context<Self>,
    ) {
        self.space = space.or(self.space);
        if let Some(binned) = binned {
            self.binned = binned;
        }
        let prefs = self.prefs;
        let ask = self.picker.as_ref().map(|picker| &picker.ask);
        let top = self.screen().id;
        let Some(screen) = self.screens.iter_mut().find(|screen| screen.id == id) else {
            return;
        };
        screen.loading = false;
        screen.stamp = stamp;
        match entries {
            Ok(entries) => {
                screen.all = entries;
                screen.failed = None;
            }
            Err(error) => {
                screen.all.clear();
                screen.failed = Some(reason(&error));
            }
        }
        let old = screen.shown.clone();
        screen.arrange(&prefs, ask);
        let first = !std::mem::replace(&mut screen.read, true);
        // A page that is read as it slides in just has its entries.
        if id == top && !(first && self.moves.page.is_some()) {
            self.shuffle(&old);
        }
        if self.screen().id == id && self.search.is_none() {
            // What is gone is no longer selected.
            let there: HashSet<&PathBuf> = self.screen().shown.iter().map(|entry| &entry.path).collect();
            let kept = self.selected.iter().filter(|path| there.contains(path)).cloned().collect();
            self.selected = kept;
        }
        cx.notify();
    }

    /// Lets the screen's entries go from where they were in `old`.
    fn shuffle(&mut self, old: &[Entry]) {
        let screen = self.screen();
        let same = old.len() == screen.shown.len()
            && old.iter().zip(screen.shown.iter()).all(|(old, new)| old.path == new.path);
        if !same {
            let tween = self.look.tween(moves::SHUFFLE);
            self.moves.shuffle = Some(Shuffle::new(screen.id, old, tween));
        }
    }

    fn set_prefs(&mut self, prefs: Prefs, cx: &mut Context<Self>) {
        self.prefs = prefs;
        self.arrange_all(cx);
        cx.background_spawn(async move { prefs.save() }).detach();
    }

    /// Lists what is there again, by other rules.
    fn arrange_all(&mut self, cx: &mut Context<Self>) {
        let old = self.screen().shown.clone();
        let ask = self.picker.as_ref().map(|picker| &picker.ask);
        for screen in &mut self.screens {
            screen.arrange(&self.prefs, ask);
        }
        self.shuffle(&old);
        let shown: HashSet<PathBuf> = self.shown().iter().map(|entry| entry.path.clone()).collect();
        self.selected.retain(|path| shown.contains(path));
        cx.notify();
    }

    /// The entries on the screen: a search's, or the screen's own.
    fn shown(&self) -> Rc<Vec<Entry>> {
        match &self.search {
            Some(search) => search.found.clone(),
            None => self.screen().shown.clone(),
        }
    }

    fn start_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle();
        let look = &self.look;
        let input = cx.new(|cx| TextInput::new(larks_look::words::tr("Search files"), look, 1, cx));
        window.focus(&input.focus_handle(cx), cx);
        let mut last = String::new();
        let changes = vec![cx.observe(&input, move |this, input, cx| {
            let text = input.read(cx).text().trim().to_owned();
            if text != last {
                last = text;
                this.look_again(cx);
            }
        })];
        self.search = Some(Search {
            input,
            found: Rc::default(),
            looking: None,
            scroll: UniformListScrollHandle::default(),
            _changes: changes,
        });
        cx.notify();
    }

    /// Runs the search for the words there now. The look before it is
    /// dropped, so its answer never lands on this one's.
    fn look_again(&mut self, cx: &mut Context<Self>) {
        let folder = self.folder().map_or_else(places::home, Path::to_owned);
        let hidden = self.prefs.hidden;
        let Some(search) = &mut self.search else {
            return;
        };
        let words = search.input.read(cx).text().trim().to_owned();
        if words.is_empty() {
            search.looking = None;
            search.found = Rc::default();
            return cx.notify();
        }
        search.looking = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(150)).await;
            let found = cx
                .background_spawn(async move {
                    let mut found = places::search(&folder, &words, hidden, MOST);
                    entries::arrange(&mut found, entries::Sort::Name, false);
                    found
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(search) = &mut this.search {
                    let mut found = found;
                    if let Some(picker) = &this.picker {
                        found.retain(|entry| picker.ask.lists(entry));
                    }
                    search.found = Rc::new(found);
                    search.looking = None;
                    let there: HashSet<&PathBuf> = search.found.iter().map(|entry| &entry.path).collect();
                    this.selected.retain(|path| there.contains(path));
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn toggle(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.selected.remove(path) {
            self.selected.insert(path.to_owned());
        }
        self.menu = None;
        cx.notify();
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selected =
            self.shown().iter().filter(|entry| self.selectable(entry)).map(|entry| entry.path.clone()).collect();
        self.menu = None;
        cx.notify();
    }

    fn chosen(&self) -> Vec<Entry> {
        self.shown()
            .iter()
            .filter(|entry| self.selected.contains(&entry.path))
            .cloned()
            .collect()
    }

    /// A tap on `entry`.
    fn tap(&mut self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected.is_empty() {
            if self.selectable(&entry) {
                self.toggle(&entry.path, cx);
            }
            return;
        }
        if self.picker.is_some() && !entry.is_folder() {
            return self.picked(entry, window, cx);
        }
        // What is in the bin is put back before it is used.
        if self.screen().at == At::Bin && self.search.is_none() {
            return self.toggle(&entry.path, cx);
        }
        self.open(entry, window, cx);
    }

    fn open(&mut self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_some() {
            // The keyboard goes; the search stays to come back to.
            window.focus(&self.focus_handle, cx);
        }
        match entry.kind {
            Kind::Folder => self.go(At::Folder(entry.path), cx),
            Kind::Image => self.view_picture(entry, cx),
            Kind::Text => self.view_text(entry, cx),
            Kind::Video | Kind::Audio => self.listen(entry, cx),
            Kind::Document if entry.name.to_lowercase().ends_with(".pdf") => self.view_pages(entry, cx),
            Kind::Archive if archive::stem(&entry.name).is_some() => {
                let path = entry.path.clone();
                self.ask(Dialog::Extract { entry, names: None }, "", window, cx);
                cx.spawn(async move |this, cx| {
                    let read = path.clone();
                    let names = cx.background_spawn(async move { archive::contents(&read) }).await;
                    let _ = this.update(cx, |this, cx| {
                        if let Some(Dialog::Extract { entry, names: into }) = &mut this.dialog
                            && entry.path == path
                        {
                            *into = Some(names.map_err(|error| error.to_string()));
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            Kind::App if entry.name.to_lowercase().ends_with(".apk") => {
                self.ask(Dialog::Install(entry), "", window, cx)
            }
            _ => self.open_with(entry, cx),
        }
    }

    /// Asks which app opens `entry`; the only one just does.
    fn open_with(&mut self, entry: Entry, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let path = entry.path.clone();
            let apps = cx.background_spawn(async move { open::apps(&path) }).await;
            let _ = this.update(cx, |this, cx| {
                match apps.len() {
                    0 => this.say(larks_look::words::tr("No app on this phone opens this yet"), cx),
                    1 => this.launch(apps[0].clone(), entry.path, cx),
                    _ if this.dialog.is_none() => {
                        this.dialog = Some(Dialog::OpenWith(entry, apps));
                        cx.notify();
                    }
                    _ => {}
                }
            });
        })
        .detach();
    }

    fn launch(&mut self, app: open::App, path: PathBuf, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let started = cx.background_spawn(async move { open::launch(&app, &path) }).await;
            if started.is_err() {
                let _ = this.update(cx, |this, cx| {
                    this.say(larks_look::words::tr("The app did not start"), cx)
                });
            }
        })
        .detach();
    }

    fn say(&mut self, text: impl Into<gpui::SharedString>, cx: &mut Context<Self>) {
        let toast = Toast::new(&self.look, text, "Files");
        let wake = toast.wake(cx);
        self.toast = Some((toast, wake));
        cx.notify();
    }

    /// Whether moving, renaming or deleting `path` would break the phone's
    /// own folders, which Android is given by where they are.
    fn kept(&self, path: &Path) -> bool {
        places::home().starts_with(path) || self.places.iter().any(|place| place.path.starts_with(path))
    }

    /// Whether all of `paths` may go; says why if not.
    fn may_go(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) -> bool {
        if paths.iter().any(|path| self.kept(path)) {
            self.say(larks_look::words::tr("The phone needs this folder where it is"), cx);
            return false;
        }
        true
    }

    fn hold(&mut self, cut: bool, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self.chosen().into_iter().map(|entry| entry.path).collect();
        if paths.is_empty() || (cut && !self.may_go(&paths, cx)) {
            return;
        }
        self.clip = Some(Clip { paths, cut });
        self.settle();
        cx.notify();
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if self.busy(cx) {
            return;
        }
        let Some(folder) = self.folder().map(Path::to_owned) else {
            return;
        };
        if let Some(clip) = self.clip.take() {
            let work = if clip.cut {
                Work::Move(clip.paths, folder)
            } else {
                Work::Copy(clip.paths, folder)
            };
            self.work(work, cx);
        }
    }

    /// Whether a job still runs; says so.
    fn busy(&mut self, cx: &mut Context<Self>) -> bool {
        if self.job.is_some() {
            self.say(larks_look::words::tr("Wait for the work that's running to finish"), cx);
        }
        self.job.is_some()
    }

    fn work(&mut self, work: Work, cx: &mut Context<Self>) {
        if self.busy(cx) {
            return;
        }
        self.settle();
        self.undo = None;
        let job = jobs::start(work);
        let done = job.done.clone();
        self.job = Some(job);
        cx.spawn(async move |this, cx| {
            let result = done.recv().await;
            let _ = this.update(cx, |this, cx| this.worked(result.ok(), cx));
        })
        .detach();
        // Its bar moves on while it runs.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(120)).await;
                let running = this.update(cx, |this, cx| {
                    cx.notify();
                    this.job.is_some()
                });
                if !running.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn worked(&mut self, result: Option<std::io::Result<Done>>, cx: &mut Context<Self>) {
        self.job = None;
        match result {
            Some(Ok(done)) => {
                if done.binned.is_empty() {
                    self.say(done.said, cx);
                } else {
                    self.undo = Some((done.binned, Instant::now()));
                    self.wake_after(UNDO, cx);
                }
                let shown = self.screen().id;
                self.reveal(shown, done.made, cx);
            }
            Some(Err(error)) if ops::cancelled(&error) => {
                self.say(larks_look::words::tr("Cancelled"), cx)
            }
            Some(Err(error)) => self.say(reason(&error), cx),
            None => {}
        }
        self.refresh(cx);
    }

    /// Scrolls to what was made, once the folder is read again.
    fn reveal(&mut self, id: u64, made: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(first) = made.into_iter().next() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            for _ in 0..20 {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let there = this.update(cx, |this, cx| {
                    let screen = this.screen();
                    if screen.id != id || this.search.is_some() {
                        return true;
                    }
                    let at = screen.shown.iter().position(|entry| entry.path == first);
                    if let Some(at) = at {
                        let row = if this.prefs.grid { at / draw::COLUMNS } else { at };
                        screen.scroll.scroll_to_item(row, gpui::ScrollStrategy::Nearest);
                        cx.notify();
                    }
                    at.is_some()
                });
                if there.unwrap_or(true) {
                    return;
                }
            }
        })
        .detach();
    }

    fn wake_after(&self, time: Duration, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn stop_job(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = &self.job {
            job.progress.stop.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    fn take_back(&mut self, cx: &mut Context<Self>) {
        if self.busy(cx) {
            return;
        }
        if let Some((binned, _)) = self.undo.take() {
            self.work(Work::Restore(binned), cx);
        }
    }

    /// The chosen things of the bin.
    fn chosen_binned(&self) -> Vec<Binned> {
        self.selected.iter().filter_map(|path| self.binned.get(path).cloned()).collect()
    }

    fn share(&mut self, cx: &mut Context<Self>) {
        let chosen = self.chosen();
        let [entry] = chosen.as_slice() else {
            return;
        };
        let path = entry.path.clone();
        self.settle();
        self.share_picture(path, cx);
    }

    /// Android's share sheet reads only the folders it shares.
    fn shareable(&self, entry: &Entry) -> bool {
        entry.kind == Kind::Image
            && self.places.iter().any(|place| place.shared && entry.path.starts_with(&place.path))
    }

    fn share_picture(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let shared = cx.background_spawn(async move { open::share_picture(&path) }).await;
            if shared.is_err() {
                let _ = this.update(cx, |this, cx| {
                    this.say(larks_look::words::tr("Android isn't ready to share this"), cx)
                });
            }
        })
        .detach();
        cx.notify();
    }

    /// The thumbnail of `entry`, asked for if there is none yet.
    fn thumbnail(&mut self, entry: &Entry, now: Instant) -> Option<(Arc<RenderImage>, f32)> {
        if !pictures::pictured(entry) {
            return None;
        }
        self.serial += 1;
        let serial = self.serial;
        if let Some((modified, thumbnail)) = self.thumbnails.get_mut(&entry.path)
            && *modified == entry.modified
        {
            return match thumbnail {
                Thumbnail::Made(image, used, fade) => {
                    *used = serial;
                    Some((image.clone(), fade.progress(now)))
                }
                _ => None,
            };
        }
        self.thumbnails.insert(entry.path.clone(), (entry.modified, Thumbnail::Making));
        let _ = self.wanted.try_send(entry.clone());
        None
    }

    fn pictured(&mut self, entry: Entry, picture: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        self.serial += 1;
        let thumbnail = match picture {
            Some(image) => {
                let fade = self.look.tween(moves::GO);
                self.moves.thumbnails = Some(fade);
                Thumbnail::Made(image, self.serial, fade)
            }
            None => Thumbnail::Failed,
        };
        let old = self.thumbnails.insert(entry.path, (entry.modified, thumbnail));
        if let Some((_, Thumbnail::Made(image, ..))) = old {
            cx.drop_image(image, None);
        }
        // The ones not drawn for longest go.
        if self.thumbnails.len() > KEPT + KEPT / 4 {
            let mut used: Vec<(u64, PathBuf)> = self
                .thumbnails
                .iter()
                .filter_map(|(path, (_, thumbnail))| match thumbnail {
                    Thumbnail::Made(_, used, _) => Some((*used, path.clone())),
                    _ => None,
                })
                .collect();
            used.sort();
            let extra = used.len().saturating_sub(KEPT);
            for (_, path) in used.into_iter().take(extra) {
                if let Some((_, Thumbnail::Made(image, ..))) = self.thumbnails.remove(&path) {
                    cx.drop_image(image, None);
                }
            }
        }
        cx.notify();
    }

    /// The selected paths' folder names, for a title.
    fn title(&self) -> String {
        use larks_look::words::tr;
        match &self.screen().at {
            At::Home => tr("Files").to_owned(),
            At::Folder(path) => self.name_of(path),
            At::Kind(kind) => tr(kind_name(*kind)).to_owned(),
            At::Recent => tr("Recent").to_owned(),
            At::Bin => tr("Bin").to_owned(),
        }
    }

    fn name_of(&self, path: &Path) -> String {
        use larks_look::words::tr;
        if path == places::home() {
            return tr("Internal storage").to_owned();
        }
        if let Some(place) = self.places.iter().find(|place| place.path == path) {
            return tr(place.name).to_owned();
        }
        path.file_name()
            .map_or_else(|| tr("System").to_owned(), |name| name.to_string_lossy().into_owned())
    }

    fn subtitle(&self) -> String {
        let shown = self.shown();
        if self.search.is_none() && self.screen().loading && shown.is_empty() {
            return String::new();
        }
        let folders = shown.iter().filter(|entry| entry.is_folder()).count();
        let files = shown.len() - folders;
        let words = [
            (folders > 0).then(|| jobs::count(folders, "1 folder", "{count} folders")),
            (files > 0).then(|| jobs::count(files, "1 file", "{count} files")),
        ];
        words.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}

/// Following the state, once for each drawing.
impl Files {
    fn docked(&self) -> Option<Dock> {
        if self.keyboard > 0.0 {
            return None;
        }
        match (self.selected.is_empty(), &self.search, &self.screen().at) {
            (false, None, At::Bin) => Some(Dock::Binned),
            (false, None, _) if self.picker.is_some() => Some(Dock::Tools),
            (false, ..) if self.picker.is_some() => None,
            (false, ..) => Some(Dock::Selection),
            (true, None, _) => Some(Dock::Tools),
            (true, Some(_), _) => None,
        }
    }

    fn snack(&self, now: Instant) -> Option<Snack> {
        if self.job.as_ref().is_some_and(|job| job.since.elapsed().as_millis() > 300) {
            Some(Snack::Job)
        } else if self.undo.as_ref().is_some_and(|(_, at)| now.duration_since(*at) < UNDO) {
            Some(Snack::Undo)
        } else {
            self.clip.is_some().then_some(Snack::Clip)
        }
    }

    fn follow(&mut self, now: Instant, cx: &mut Context<Self>) {
        self.follow_media(now, cx);
        self.follow_pages(now, cx);
        let (docked, snack) = (self.docked(), self.snack(now));
        let player = self.playing(cx).then_some(());
        let top = if !self.selected.is_empty() {
            Top::Selecting
        } else if self.search.is_some() {
            Top::Searching
        } else {
            Top::Plain
        };
        let look = &self.look;
        let moves = &mut self.moves;
        let small = (moves::COME, moves::GO);
        moves.page.take_if(|page| !page.clock.running(now));
        moves.menu.follow(self.menu, look, small, now);
        moves.drawer.follow(self.drawer.then_some(()), look, (moves::SLIDE, moves::COME), now);
        if !self.drawer {
            moves.drag = None;
        }
        moves.dialog.follow(self.dialog.is_some().then_some(()), look, small, now);
        if moves.dialog.get(now).is_none() {
            moves.closing = None;
        }
        // One row gives way to another in place; only none slides out.
        if let Some(dock) = docked {
            moves.dock.follow(dock, look, now);
        }
        if docked.is_some() && moves.docked.get(now).is_some() {
            moves.docked.replace(docked);
        }
        moves.docked.follow(docked, look, small, now);
        moves.snack.follow(snack, look, small, now);
        moves.top.follow(top, look, now);
        moves.grid.follow(self.prefs.grid, look, now);
        moves.shuffle.take_if(|shuffle| !shuffle.running(now));
        moves.spin.take_if(|spin| !spin.running(now));
        moves.thumbnails.take_if(|fade| !fade.running(now));
        for path in &self.selected {
            let mark = moves.marks.entry(path.clone()).or_insert(Way::at(0.0));
            mark.go(1.0, look.tween(moves::COME), now);
        }
        moves.marks.retain(|path, mark| {
            if !self.selected.contains(path) {
                mark.go(0.0, look.tween(moves::GO), now);
            }
            mark.running(now) || mark.value(now) > 0.0
        });
        let bars = matches!(self.viewer, Some(Viewer::Picture { bars: true, .. } | Viewer::Media { bars: true, .. }));
        moves.bars.follow(bars.then_some(()), look, small, now);
        moves.player.follow(player, look, small, now);
        if moves.gone_viewer.is_some() && !moves.viewer.running(now) {
            let gone = moves.gone_viewer.take();
            self.unwatch(gone.as_ref(), cx);
            viewer::drop_pictures(gone, cx);
        }
    }

    fn animating(&self, now: Instant) -> bool {
        let moves = &self.moves;
        moves.page.is_some()
            || moves.menu.way.running(now)
            || moves.drawer.way.running(now)
            || moves.dialog.way.running(now)
            || moves.dock.running(now)
            || moves.docked.way.running(now)
            || moves.snack.way.running(now)
            || moves.top.running(now)
            || moves.grid.running(now)
            || moves.shuffle.is_some()
            || moves.spin.is_some()
            || moves.thumbnails.is_some()
            || moves.marks.values().any(|mark| mark.running(now))
            || moves.viewer.running(now)
            || moves.bars.way.running(now)
            || moves.player.way.running(now)
            || moves.pulse.as_ref().is_some_and(|(_, tween)| tween.running(now))
            || matches!(&self.viewer, Some(Viewer::Media { taps, .. }) if taps.running(now))
            || matches!(&self.viewer, Some(Viewer::Pages(pages)) if pages.moves(now))
            || matches!(&self.viewer, Some(Viewer::Picture { offset, .. }) if offset.running(now))
            || self.picker.as_ref().is_some_and(|picker| picker.risen.running(now))
            || self.toast.as_ref().is_some_and(|(toast, _)| toast.animating(now))
    }

    /// How high what stays at the bottom is, for what lies over it.
    fn floor(&self) -> f32 {
        let player = if self.moves.player.get(Instant::now()).is_some() { mobile::dp(listen::BAR) } else { 0.0 };
        self.base() + player + if self.picker.is_some() { mobile::dp(pick::BAR) } else { 0.0 }
    }

    /// How high the row or the keyboard is.
    fn base(&self) -> f32 {
        if self.docked().is_some() {
            mobile::GESTURE_INSET + mobile::dp(draw::DOCK)
        } else {
            mobile::bottom_inset(self.keyboard)
        }
    }
}

impl Screen {
    fn arrange(&mut self, prefs: &Prefs, ask: Option<&Ask>) {
        let mut shown: Vec<Entry> = self
            .all
            .iter()
            .filter(|entry| prefs.hidden || !entry.hidden)
            .filter(|entry| ask.is_none_or(|ask| ask.lists(entry)))
            .cloned()
            .collect();
        // The others come in an order of their own: the newest first.
        if matches!(self.at, At::Folder(_)) {
            entries::arrange(&mut shown, prefs.sort, prefs.reversed);
        }
        if self.at == At::Home {
            shown.truncate(RECENT);
        }
        self.shown = Rc::new(shown);
    }
}

fn stamp_of(folder: &Path) -> Option<SystemTime> {
    std::fs::metadata(folder).and_then(|data| data.modified()).ok()
}

pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Folder => "Folder",
        Kind::Image => "Images",
        Kind::Video => "Videos",
        Kind::Audio => "Audio",
        Kind::Document => "Documents",
        Kind::Text => "Text",
        Kind::Archive => "Archives",
        Kind::App => "Apps",
        Kind::Other => "Other",
    }
}

/// `error` in words for the user.
fn reason(error: &std::io::Error) -> String {
    use larks_look::words::tr;
    match error.raw_os_error() {
        Some(libc::EACCES | libc::EPERM) => tr("You don't have access to this").to_owned(),
        Some(libc::ENOSPC) => tr("There isn't enough space").to_owned(),
        Some(libc::ENOENT) => tr("This isn't there anymore").to_owned(),
        Some(libc::EROFS) => tr("This can only be read").to_owned(),
        Some(libc::EEXIST) => tr("That name is taken").to_owned(),
        Some(_) => fill("That didn't work: {error}", &[("error", &error.to_string())]),
        None => error.to_string(),
    }
}
