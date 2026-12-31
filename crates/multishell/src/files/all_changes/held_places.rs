//! What the All changes list keeps in place as its files or items are built
//! again: the item at its top, find's match, the change stepped to.

use std::collections::HashSet;

use gpui::{Context, ListOffset, Pixels, px};

use super::find::FoundPlace;
use super::item_geometry::{at_top, file_items};
use super::placement::Place;
use super::{AllChangesTab, Item};
use crate::files_panel::ListedChange;

/// An item's place within its file, which outlives a re-list's renumbering.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ItemKey {
    TopGap,
    Header,
    Row(usize),
    Cards(usize),
    Fold(usize),
    Notice,
    Bottom,
}

/// What a rebuild keeps in place, taken before the files or items move.
pub(super) struct HeldPlaces {
    pub(super) top: Option<(String, ItemKey, Pixels)>,
    pub(super) found: Option<FoundPlace>,
    pub(super) stepped: Option<(String, ItemKey)>,
    awaited: Option<((String, ItemKey), Place)>,
}

fn key_of(item: &Item) -> ItemKey {
    match item {
        Item::TopGap => ItemKey::TopGap,
        Item::Header { .. } => ItemKey::Header,
        Item::Row { row, .. } => ItemKey::Row(*row),
        Item::Cards { after_row, .. } => ItemKey::Cards(*after_row),
        Item::Fold { rows, .. } => ItemKey::Fold(rows.start),
        Item::Notice { .. } => ItemKey::Notice,
        Item::Bottom { .. } => ItemKey::Bottom,
    }
}

impl AllChangesTab {
    pub(super) fn held_places(&self) -> HeldPlaces {
        let place_of = |index: usize| {
            let item = self.items.get(index)?;
            let path = self.path_of(item.file())?.to_owned();
            Some((path, key_of(item)))
        };
        let top = self.list.logical_scroll_top();
        HeldPlaces {
            top: place_of(top.item_ix).map(|(path, key)| (path, key, top.offset_in_item)),
            found: self.found_place(),
            stepped: self.stepped.and_then(place_of),
            awaited: self
                .awaited_place
                .as_ref()
                .and_then(|awaited| Some((place_of(awaited.item)?, awaited.place))),
        }
    }

    /// Where the file at the top is not `listed` again, the nearest one below that is
    /// takes its place, else the nearest above. The list's own start is no file's.
    pub(super) fn held_places_among(&self, listed: &[ListedChange]) -> HeldPlaces {
        let mut held = self.held_places();
        let file_at_top = match &held.top {
            Some((path, key, _)) if *key != ItemKey::TopGap => self.file_of(path),
            _ => None,
        };
        if let Some(file) = file_at_top {
            let listed: HashSet<&str> = listed.iter().map(|it| it.path.as_str()).collect();
            let (above, from_top) = self.files.split_at(file);
            let nearest = from_top
                .iter()
                .chain(above.iter().rev())
                .map(|it| &it.change.path)
                .find(|path| listed.contains(path.as_str()));
            held.top = held.top.map(|top| match nearest {
                Some(path) if *path != top.0 => (path.clone(), ItemKey::Header, px(0.0)),
                _ => top,
            });
        }
        held
    }

    /// The item at `key` in `path`'s file, and whether it is that key's own: a row hidden in a fold
    /// gives the fold, an opened fold its row, gone cards what follows.
    pub(super) fn item_of(&self, path: &str, key: &ItemKey) -> Option<(usize, bool)> {
        let own = file_items(&self.items, self.file_of(path)?);
        let items = self.items.get(own.clone())?;
        if let Some(at) = items.iter().position(|item| key_of(item) == *key) {
            return Some((own.start + at, true));
        }
        let shows = |item: &Item, sought: usize| match item {
            Item::Row { row, .. } => *row == sought,
            Item::Fold { rows, .. } => rows.contains(&sought),
            _ => false,
        };
        let at = match key {
            ItemKey::Row(row) | ItemKey::Fold(row) => {
                items.iter().position(|item| shows(item, *row))?
            }
            ItemKey::Cards(row) => {
                let under = items.iter().position(|item| shows(item, *row))?;
                let is_folded = matches!(items.get(under), Some(Item::Fold { .. }));
                under + usize::from(!is_folded)
            }
            ItemKey::TopGap | ItemKey::Header | ItemKey::Notice | ItemKey::Bottom => return None,
        };
        Some((own.start + at, false))
    }

    /// Over the items just built. A file the Changes panel asked for goes to
    /// the top before what was there.
    pub(super) fn put_places_back(&mut self, held: HeldPlaces, cx: &mut Context<AllChangesTab>) {
        if let Some(path) = self.reveal.clone()
            && let Some(header) = self.header_of(&path)
        {
            self.list.scroll_to(at_top(header));
            self.reveal = None;
            self.lit_by_click = Some(path);
        } else if let Some((path, key, offset)) = held.top {
            let found = self.item_of(&path, &key);
            let item_ix = found
                .map(|(index, _)| index)
                .or_else(|| self.header_of(&path))
                .unwrap_or(0);
            let is_own = found.is_some_and(|(_, is_own)| is_own);
            self.list.scroll_to(ListOffset {
                item_ix,
                offset_in_item: if is_own { offset } else { px(0.0) },
            });
        }
        if let Some(((path, key), place)) = held.awaited
            && let Some((item, true)) = self.item_of(&path, &key)
        {
            self.go_to_item(item, place, cx);
        }
        self.stepped = held
            .stepped
            .and_then(|(path, key)| self.item_of(&path, &key))
            .and_then(|(index, is_own)| is_own.then_some(index));
        self.find_again(held.found);
    }
}
