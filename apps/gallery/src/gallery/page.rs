//! A page of shots by day: its rows for as many columns as fit, and how far
//! it is scrolled, which stays with the shot at the top.

use std::path::Path;
use std::rc::Rc;

use gpui::{ListAlignment, ListOffset, ListState, px};
use larks_look_gpui::dp;

use crate::library::{self, Row, Shot};

pub struct Page {
    pub shots: Rc<Vec<Shot>>,
    pub rows: Rc<Vec<Row>>,
    pub columns: usize,
    /// One more than the rows: the last is the room at the end.
    pub list: ListState,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            shots: Rc::default(),
            rows: Rc::default(),
            columns: 4,
            list: ListState::new(1, ListAlignment::Top, dp(400.)),
        }
    }
}

/// The row in `rows` that the shot at `index` is in.
fn row_of(rows: &[Row], index: usize) -> Option<usize> {
    rows.iter().position(|row| matches!(row, Row::Shots(range) if range.contains(&index)))
}

impl Page {
    pub fn fill(&mut self, shots: Vec<Shot>) {
        let same = self.shots.len() == shots.len()
            && self.shots.iter().zip(&shots).all(|(a, b)| a.entry == b.entry && a.taken == b.taken);
        if !same {
            self.arrange(Rc::new(shots), self.columns);
        }
    }

    pub fn fit(&mut self, columns: usize) {
        if columns != self.columns {
            self.arrange(self.shots.clone(), columns);
        }
    }

    fn arrange(&mut self, shots: Rc<Vec<Shot>>, columns: usize) {
        let top = self.list.logical_scroll_top();
        let heading = matches!(self.rows.get(top.item_ix), Some(Row::Day(_)));
        let first = self.rows[top.item_ix.min(self.rows.len())..].iter().find_map(|row| match row {
            Row::Shots(range) => Some(self.shots[range.start].entry.path.clone()),
            Row::Day(_) => None,
        });
        let rows = library::rows(&shots, columns);
        self.list.reset(rows.len() + 1);
        // At the very top it stays there, and what is new comes into view.
        if top.item_ix > 0 || top.offset_in_item > px(0.) {
            let index = first.and_then(|path| shots.iter().position(|shot| shot.entry.path == path));
            let item_ix = match index.and_then(|index| row_of(&rows, index)) {
                Some(row) => row.saturating_sub(usize::from(heading)),
                None => top.item_ix.min(rows.len()),
            };
            self.list.scroll_to(ListOffset { item_ix, offset_in_item: top.offset_in_item });
        }
        self.shots = shots;
        self.rows = Rc::new(rows);
        self.columns = columns;
    }

    pub fn to_top(&self) {
        self.list.scroll_to(ListOffset { item_ix: 0, offset_in_item: px(0.) });
    }

    pub fn reveal(&self, path: &Path) {
        let index = self.shots.iter().position(|shot| shot.entry.path == path);
        if let Some(row) = index.and_then(|index| row_of(&self.rows, index)) {
            self.list.scroll_to_reveal_item(row);
        }
    }

    /// The shots of the day whose heading is the row at `row`.
    pub fn day(&self, row: usize) -> std::ops::Range<usize> {
        let shots = self.rows[row + 1..].iter().map_while(|row| match row {
            Row::Shots(range) => Some(range.clone()),
            Row::Day(_) => None,
        });
        shots.reduce(|all, next| all.start..next.end).unwrap_or(0..0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use larks_viewer::entries::{Entry, Kind};

    fn shot(name: &str, day: i8) -> Shot {
        Shot {
            entry: Entry {
                path: format!("/{name}").into(),
                name: name.into(),
                kind: Kind::Image,
                size: 1,
                modified: std::time::SystemTime::UNIX_EPOCH,
                hidden: false,
                link: false,
            },
            taken: date(2026, 12, day).at(1, 0, 0, 0),
        }
    }

    #[test]
    fn the_shot_at_the_top_stays_there() {
        let mut page = Page::default();
        let old: Vec<Shot> =
            ["a", "b", "c", "d", "e", "f"].iter().zip([5, 5, 5, 3, 3, 3]).map(|(name, day)| shot(name, day)).collect();
        page.fill(old.clone());
        assert_eq!(page.rows.len(), 4);
        assert_eq!((page.day(0), page.day(2)), (0..3, 3..6));
        page.list.scroll_to(ListOffset { item_ix: 3, offset_in_item: px(7.) });
        // A new one at the beginning is a day and a row more.
        let mut new = vec![shot("n", 9)];
        new.extend(old);
        page.fill(new);
        let top = page.list.logical_scroll_top();
        assert_eq!((top.item_ix, top.offset_in_item), (5, px(7.)));
        // On its side it has another number of rows, and the same at the top.
        page.fit(2);
        let row = page.rows[page.list.logical_scroll_top().item_ix].clone();
        assert_eq!(row, Row::Shots(4..6));
    }
}
