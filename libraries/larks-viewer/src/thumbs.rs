//! The thumbnails of a page: made on threads of their own, those asked for
//! last first, and let go once many newer ones were drawn.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Instant, SystemTime};

use async_channel::Receiver;
use gpui::{App, RenderImage};
use larks_look::{Look, Tween};

use crate::entries::Entry;
use crate::{moves, pictures};

/// Thumbnails kept, how many are made at once, and the most that wait for
/// it: after a fast scroll the first of them are far off.
const KEPT: usize = 400;
const MAKERS: usize = 4;
const WAITING: usize = 120;

enum Thumb {
    Making,
    /// When it was last drawn, and how it fades in.
    Made(Arc<RenderImage>, u64, Tween),
    Failed,
}

#[derive(Default)]
struct Wanted {
    entries: Mutex<(Vec<Entry>, bool)>,
    more: Condvar,
}

/// One that was made, or could not be.
pub type Made = (Entry, Option<Arc<RenderImage>>);

pub struct Thumbs {
    all: HashMap<PathBuf, (SystemTime, Thumb)>,
    wanted: Arc<Wanted>,
    drawn: u64,
    fade: Option<Tween>,
}

impl Thumbs {
    /// The thumbnails, and where they come from; to be handed to `came`.
    pub fn new() -> (Self, Receiver<Made>) {
        let wanted = Arc::new(Wanted::default());
        let (made, came) = async_channel::unbounded();
        for _ in 0..MAKERS {
            let (wanted, made) = (wanted.clone(), made.clone());
            std::thread::spawn(move || {
                while let Some(entry) = wanted.next() {
                    let picture = pictures::thumbnail(&entry);
                    if made.send_blocking((entry, picture)).is_err() {
                        return;
                    }
                }
            });
        }
        (Self { all: HashMap::new(), wanted, drawn: 0, fade: None }, came)
    }

    /// The one of `entry` and how much of it is there; asked for if there is
    /// none yet.
    pub fn get(&mut self, entry: &Entry, now: Instant) -> Option<(Arc<RenderImage>, f32)> {
        if !pictures::pictured(entry) {
            return None;
        }
        self.drawn += 1;
        if let Some((modified, thumb)) = self.all.get_mut(&entry.path)
            && *modified == entry.modified
        {
            return match thumb {
                Thumb::Made(image, drawn, fade) => {
                    *drawn = self.drawn;
                    Some((image.clone(), fade.progress(now)))
                }
                _ => None,
            };
        }
        self.all.insert(entry.path.clone(), (entry.modified, Thumb::Making));
        // One given up is asked for again when it is next drawn.
        if let Some(left) = self.wanted.add(entry.clone()) {
            self.all.remove(&left.path);
        }
        None
    }

    pub fn came(&mut self, (entry, picture): Made, look: &Look, cx: &mut App) {
        self.drawn += 1;
        let thumb = match picture {
            Some(image) => {
                let fade = look.tween(moves::GO);
                self.fade = Some(fade);
                Thumb::Made(image, self.drawn, fade)
            }
            None => Thumb::Failed,
        };
        let old = self.all.insert(entry.path, (entry.modified, thumb));
        if let Some((_, Thumb::Made(image, ..))) = old {
            cx.drop_image(image, None);
        }
        if self.all.len() <= KEPT + KEPT / 4 {
            return;
        }
        let mut drawn: Vec<(u64, PathBuf)> = self
            .all
            .iter()
            .filter_map(|(path, (_, thumb))| match thumb {
                Thumb::Made(_, drawn, _) => Some((*drawn, path.clone())),
                _ => None,
            })
            .collect();
        drawn.sort();
        let extra = drawn.len().saturating_sub(KEPT);
        for (_, path) in drawn.into_iter().take(extra) {
            if let Some((_, Thumb::Made(image, ..))) = self.all.remove(&path) {
                cx.drop_image(image, None);
            }
        }
    }

    /// Whether one still fades in.
    pub fn fading(&self, now: Instant) -> bool {
        self.fade.is_some_and(|fade| fade.running(now))
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.wanted.entries.lock().unwrap_or_else(PoisonError::into_inner).1 = true;
        self.wanted.more.notify_all();
    }
}

impl Wanted {
    /// Asks for `entry`; the one given up for it, if too many wait.
    fn add(&self, entry: Entry) -> Option<Entry> {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        entries.0.push(entry);
        let left = (entries.0.len() > WAITING).then(|| entries.0.remove(0));
        drop(entries);
        self.more.notify_one();
        left
    }

    /// Waits for the next to make; none once nobody wants any.
    fn next(&self) -> Option<Entry> {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if entries.1 {
                return None;
            }
            if let Some(entry) = entries.0.pop() {
                return Some(entry);
            }
            entries = self.more.wait(entries).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entries::Kind;

    #[test]
    fn the_last_asked_for_comes_first_and_the_oldest_is_given_up() {
        let entry = |index: usize| Entry {
            path: format!("/{index}").into(),
            name: index.to_string(),
            kind: Kind::Image,
            size: 1,
            modified: SystemTime::UNIX_EPOCH,
            hidden: false,
            link: false,
        };
        let wanted = Wanted::default();
        for index in 0..WAITING {
            assert!(wanted.add(entry(index)).is_none());
        }
        assert_eq!(wanted.add(entry(WAITING)).map(|left| left.name), Some("0".into()));
        assert_eq!(wanted.next().map(|next| next.name), Some(WAITING.to_string()));
        wanted.entries.lock().unwrap().1 = true;
        assert!(wanted.next().is_none());
    }
}
