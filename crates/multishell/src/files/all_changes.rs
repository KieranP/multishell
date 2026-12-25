//! The All changes tab: every changed file of a worktree in the Changes list's
//! order, each read as a file tab reads it. See docs/design/files/all-changes-tab.md.

mod bar_menu;
pub(super) mod cards;
#[cfg(test)]
mod covered_window_tests;
pub(super) mod empty_reason;
pub(super) mod file_box;
pub(super) mod file_header;
#[cfg(test)]
mod file_header_tests;
mod find;
mod folds;
mod gutter;
mod items;
mod kept_place;
#[cfg(test)]
mod kept_reading_tests;
mod layout_switch;
mod listing;
#[cfg(test)]
mod order_change_tests;
mod placement;
mod read_queue;
mod reads;
mod selection;
mod sideways;
mod stepping;
mod text_keys;
mod top_file;

use std::collections::{HashMap, HashSet};
use std::ops::{Range, RangeInclusive};
use std::sync::Arc;

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, ListAlignment, ListOffset, ListState,
    Pixels, Subscription, Task, px,
};
use multishell_core::model::tabs::AllChangesScroll;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{DiffLine, FileContent, FileRead, FileReadOrder, opens_as_image};
use multishell_git::FileListingOrder;

use super::diff::change_anchor::ChangeAnchor;
use super::diff::change_steps::{BarRefusal, runs};
use super::diff::diff_rows::FileRows;
use super::diff::find_matches::FindState;
use super::drag_selecting::SelectionPointer;
use super::file_changes::{FilesChanged, file_changes};
use super::file_reads::{is_split_chosen, read_order, read_rows};
use super::live_views::LiveViews;
use super::notice::Notice;
use super::read_pace::ReadPace;
use super::review::{PlacedCard, ReviewComposer};
use super::sideways_scroll::{MeasuredColumns, TextToShow};
use super::text_keys::Caret;
use super::text_menu::TextMenu;
use super::wheel_axis::WheelAxisLock;
use crate::files_panel::{ListedChange, changes_listing_order};
use crate::find::OpenFindField;
use crate::git_state::{self, GitState};
use crate::review_comments::ReviewComments;
use crate::words::t;
use crate::workspace_state::WorkspaceState;
use bar_menu::OpenBarMenu;
use cards::holds_open;
use find::{FileMatches, FoundPlace};
use folds::stretches;
use gutter::FileGutter;
pub(super) use items::Item;
use items::{Body, FileLayout, ItemIndex, items};
pub(crate) use kept_place::all_changes_scrolls;
pub(super) use layout_switch::found_across;
use listing::Listing;
use placement::{AwaitedPlace, Place};
use read_queue::ReadQueue;
use selection::{FileSelection, file_items};
pub(super) use top_file::StickyHeader;
use top_file::{next_file_start, sticky_header};

/// The pixels the list draws past the clip, so a scroll finds rows laid out.
const OVERDRAW: f32 = 400.0;

/// What one changed file shows in its box.
#[derive(Clone)]
pub(super) enum Content {
    Unread,
    Rows(Arc<FileRows>),
    Notice(Notice),
    /// The files before it hold as many rows as the tab keeps.
    PastRowCap,
}

#[derive(Clone)]
pub(super) struct ChangedFile {
    pub(super) change: ListedChange,
    pub(super) content: Content,
    /// The content's read found the file gone.
    pub(super) is_file_gone: bool,
}

impl ChangedFile {
    /// The rows a layout draws: the split's pairs where it offers them.
    fn drawn_is_change(&self, shows_split: bool) -> Vec<bool> {
        let Content::Rows(rows) = &self.content else {
            return Vec::new();
        };
        match (&rows.split, shows_split && rows.offers_split()) {
            (Some(split), true) => split
                .committed
                .iter()
                .zip(split.on_disk.iter())
                .map(|(left, right)| left.kind.is_change() || right.kind.is_change())
                .collect(),
            _ => rows
                .unified
                .iter()
                .map(|row| row.kind.is_change())
                .collect(),
        }
    }

    fn drawn_changes(&self, shows_split: bool) -> Vec<Range<usize>> {
        runs(self.drawn_is_change(shows_split).into_iter())
    }

    /// A drawn row's line in the file on disk, else in the committed file.
    pub(super) fn line_number(&self, row: usize, shows_split: bool) -> Option<u32> {
        let Content::Rows(rows) = &self.content else {
            return None;
        };
        match (&rows.split, shows_split && rows.offers_split()) {
            (Some(split), true) => split
                .on_disk
                .get(row)
                .and_then(|right| right.new_number)
                .or_else(|| split.committed.get(row).and_then(|left| left.old_number)),
            _ => rows
                .unified
                .get(row)
                .and_then(|drawn| drawn.new_number.or(drawn.old_number)),
        }
    }
}

/// An item's place within its file, which outlives a re-list's renumbering.
#[derive(Clone, Debug, PartialEq)]
enum ItemKey {
    TopGap,
    Header,
    Row(usize),
    Cards(usize),
    Fold(usize),
    Notice,
    Bottom,
}

/// What a rebuild keeps in place, taken before the files or items move.
struct HeldPlaces {
    top: Option<(String, ItemKey, Pixels)>,
    found: Option<FoundPlace>,
    stepped: Option<(String, ItemKey)>,
    awaited: Option<((String, ItemKey), Place)>,
}

/// The file the Changes panel lights moved, or went.
pub(crate) struct LitFileMoved;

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

pub(crate) struct AllChangesTab {
    pub(super) worktree: WorktreeId,
    is_in_front: bool,
    /// What the files shown were listed with, `None` while the tab is hidden.
    listed_with: Option<FileListingOrder>,
    read_with: Option<FileReadOrder>,
    listing: Option<Listing>,
    pub(super) has_listed: bool,
    /// The last listing failed for want of git.
    is_git_missing: bool,
    /// The Changes list shows changes, each a nested repository the tab leaves out.
    pub(super) lists_only_nested_repositories: bool,
    /// The Branch listing that failed, said while it is still the one asked for.
    failed_branch_read: Option<FileListingOrder>,
    pub(super) bar_menu: Option<OpenBarMenu>,
    is_list_owed: bool,
    list_pace: ReadPace,
    pub(super) files: Vec<ChangedFile>,
    collapsed: HashSet<String>,
    /// The lines of each fold the reader opened, by its file.
    opened_folds: HashMap<String, Vec<RangeInclusive<u32>>>,
    read_queue: ReadQueue,
    reads: HashMap<String, Task<()>>,
    near: HashSet<String>,
    offsets_x: HashMap<String, f32>,
    /// By its file's path.
    text_to_show: Option<(String, TextToShow)>,
    wheel_axis: WheelAxisLock,
    pub(super) shows_split: bool,
    /// As its group gave it at its last draw.
    pub(super) width: f32,
    pub(super) items: Arc<Vec<Item>>,
    stops: Vec<Range<usize>>,
    pub(super) list: ListState,
    /// The stop the arrows last stepped to, by item.
    pub(super) stepped: Option<usize>,
    /// That change and its file's path while the file's rows are away.
    unread_change: Option<(String, ChangeAnchor)>,
    reveal: Option<String>,
    /// The line the tab was left at, saved or hidden, until its file's rows land.
    kept_place: Option<AllChangesScroll>,
    awaited_place: Option<AwaitedPlace>,
    /// A Changes click's file, lit until a scroll: one near the end cannot
    /// reach the top.
    lit_by_click: Option<String>,
    lit_file: Option<String>,
    pub(super) column_cache: HashMap<String, MeasuredColumns>,
    pub(super) find: FindState<ItemIndex>,
    find_field: Option<OpenFindField>,
    file_matches: HashMap<String, FileMatches>,
    selection: Option<FileSelection>,
    pointer: SelectionPointer,
    /// Where the last Shift and arrow left the selection's caret.
    last_caret: Option<Caret>,
    text_menu: Option<TextMenu>,
    gutter: FileGutter,
    /// Each file's review cards, as the items were built with.
    cards: Vec<Vec<PlacedCard>>,
    composer: Option<ReviewComposer>,
    composer_item: Option<usize>,
    revealed_card: Option<cards::RevealedCard>,
    /// The selection Cmd+F last put in the field.
    taken_find_text: Option<String>,
    pub(super) focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl AllChangesTab {
    pub(crate) fn new(worktree: WorktreeId, cx: &mut Context<AllChangesTab>) -> AllChangesTab {
        LiveViews::note(cx.weak_entity(), cx);
        let hub = file_changes(cx);
        let subscriptions = vec![
            cx.subscribe(&hub, |view, _, change: &FilesChanged, cx| {
                if change.worktree == view.worktree {
                    view.hear_change(change, cx);
                }
            }),
            cx.observe_global::<WorkspaceState>(AllChangesTab::follow_settings),
            cx.observe_global::<GitState>(|view, cx| {
                view.follow_settings(cx);
                view.read_if_owed(cx);
            }),
            cx.observe_global::<ReviewComments>(AllChangesTab::rebuild),
        ];
        AllChangesTab {
            worktree,
            is_in_front: false,
            listed_with: None,
            read_with: None,
            listing: None,
            has_listed: false,
            is_git_missing: false,
            lists_only_nested_repositories: false,
            failed_branch_read: None,
            bar_menu: None,
            is_list_owed: true,
            list_pace: ReadPace::default(),
            files: Vec::new(),
            collapsed: HashSet::new(),
            opened_folds: HashMap::new(),
            read_queue: ReadQueue::default(),
            reads: HashMap::new(),
            near: HashSet::new(),
            offsets_x: HashMap::new(),
            text_to_show: None,
            wheel_axis: WheelAxisLock::default(),
            shows_split: false,
            width: 0.0,
            items: Arc::default(),
            stops: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(OVERDRAW)),
            stepped: None,
            unread_change: None,
            reveal: None,
            kept_place: None,
            awaited_place: None,
            lit_by_click: None,
            lit_file: None,
            column_cache: HashMap::new(),
            find: FindState::default(),
            find_field: None,
            file_matches: HashMap::new(),
            selection: None,
            pointer: SelectionPointer::default(),
            last_caret: None,
            text_menu: None,
            gutter: FileGutter::default(),
            cards: Vec::new(),
            composer: None,
            composer_item: None,
            revealed_card: None,
            taken_find_text: None,
            focus_handle: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// A hidden tab lets go of its rows and is owed its list; in front again
    /// it lists at once.
    pub(crate) fn set_in_front(&mut self, is_in_front: bool, cx: &mut Context<AllChangesTab>) {
        if self.is_in_front == is_in_front {
            return;
        }
        self.is_in_front = is_in_front;
        self.bar_menu = None;
        self.text_menu = None;
        if is_in_front {
            self.list_now(cx);
            return;
        }
        self.listing = None;
        self.reads.clear();
        self.read_queue.clear();
        self.near.clear();
        self.is_list_owed = true;
        self.listed_with = None;
        self.keep_stepped_change();
        self.keep_place(cx);
        for file in &mut self.files {
            file.content = Content::Unread;
        }
        self.column_cache.clear();
        self.file_matches.clear();
        self.drop_unread_selection();
        self.rebuild(cx);
    }

    /// In front of its group, in a window that is not covered or minimized.
    fn is_on_screen(&self, cx: &App) -> bool {
        self.is_in_front && git_state::reads_shown_tabs(cx)
    }

    /// On screen again after changes it only heard of.
    fn read_if_owed(&mut self, cx: &mut Context<AllChangesTab>) {
        if !self.is_on_screen(cx) {
            return;
        }
        if self.is_list_owed && self.listing.is_none() {
            self.list_now(cx);
        }
        self.pump_reads(cx);
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    /// The tab at `path`'s header, expanded, once the list has it.
    pub(crate) fn reveal(&mut self, path: &str, cx: &mut Context<AllChangesTab>) {
        self.collapsed.remove(path);
        self.reveal = Some(path.to_owned());
        self.revealed_card = None;
        self.awaited_place = None;
        self.kept_place = None;
        self.rebuild(cx);
    }

    fn hear_change(&mut self, change: &FilesChanged, cx: &mut Context<AllChangesTab>) {
        for file in &self.files {
            let path = &file.change.path;
            if change.touches(&self.worktree, path) && !opens_as_image(path) {
                self.read_queue.push_once_listed(path);
            }
        }
        self.list_soon(cx);
    }

    /// A move of the scope, base, algorithm or layout lists or draws again.
    fn follow_settings(&mut self, cx: &mut Context<AllChangesTab>) {
        let shows_split = is_split_chosen(cx);
        if shows_split != self.shows_split {
            self.switch_layout(shows_split, cx);
        }
        let listed_with = changes_listing_order(&self.worktree, cx);
        let read_with = read_order(&self.worktree, cx);
        let has_moved = self
            .last_asked_with()
            .is_some_and(|asked| Some(asked) != listed_with.as_ref().zip(read_with.as_ref()));
        if has_moved {
            self.listing = None;
            self.list_now(cx);
        }
    }

    pub(crate) fn content_memory(&self) -> u64 {
        self.files
            .iter()
            .map(|file| match &file.content {
                Content::Rows(rows) => rows.text_memory(),
                Content::Unread | Content::Notice(_) | Content::PastRowCap => 0,
            })
            .sum()
    }

    /// The files the list laid out in its last frame, bar collapsed ones: the
    /// only files read, as `near`.
    pub(super) fn note_laid_out(&mut self, files: &[usize], cx: &mut Context<AllChangesTab>) {
        self.note_lit_file(cx);
        let near: HashSet<String> = files
            .iter()
            .filter_map(|file| self.files.get(*file))
            .map(|file| &file.change.path)
            .filter(|path| !self.collapsed.contains(*path))
            .cloned()
            .collect();
        if near != self.near {
            self.near = near;
            self.pump_reads(cx);
        }
    }

    /// The items again, the list kept on the item that was at its top.
    pub(super) fn rebuild(&mut self, cx: &mut Context<AllChangesTab>) {
        let held = self.held_places();
        self.lay_out(held, cx);
    }

    fn held_places(&self) -> HeldPlaces {
        let place_of = |index: usize| {
            let item = self.items.get(index)?;
            let path = self.files.get(item.file())?.change.path.clone();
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

    /// The item at `key` in `path`'s file, and whether it is that key's own: a row hidden in a fold
    /// gives the fold, an opened fold its row, gone cards what follows.
    fn item_of(&self, path: &str, key: &ItemKey) -> Option<(usize, bool)> {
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

    fn lay_out(&mut self, held: HeldPlaces, cx: &mut Context<AllChangesTab>) {
        self.cards = (0..self.files.len())
            .map(|file| self.placed_cards_of(file, cx))
            .collect();
        let layouts: Vec<FileLayout> = self
            .files
            .iter()
            .zip(&self.cards)
            .map(|(file, cards)| {
                let is_change = file.drawn_is_change(self.shows_split);
                let opened = self.opened_folds.get(&file.change.path);
                let is_opened = |row| {
                    opened.is_some_and(|opened| {
                        let line = file.line_number(row, self.shows_split);
                        line.is_some_and(|line| opened.iter().any(|lines| lines.contains(&line)))
                    })
                };
                let body = match &file.content {
                    Content::Rows(_) => Body::Stretches(stretches(&is_change, |row| {
                        cards.iter().any(|card| holds_open(card, row)) || is_opened(row)
                    })),
                    Content::Unread | Content::Notice(_) | Content::PastRowCap => Body::Notice,
                };
                FileLayout {
                    is_collapsed: self.collapsed.contains(&file.change.path),
                    body,
                    is_change,
                    rows_with_cards: cards.iter().map(|it| it.placement.after_row).collect(),
                    is_unread: matches!(file.content, Content::Unread),
                }
            })
            .collect();
        let (built, stops) = items(&layouts);
        self.items = Arc::new(built);
        self.stops = stops;
        self.list.reset(self.items.len());
        self.awaited_place = None;
        self.note_composer_item(cx);
        if let Some(path) = self.reveal.clone()
            && let Some(header) = self.header_of(&path)
        {
            self.list.scroll_to(ListOffset {
                item_ix: header,
                offset_in_item: px(0.0),
            });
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
        self.note_lit_file(cx);
        cx.notify();
    }

    /// The file the Changes panel lights: a Changes click's, else the one at the top.
    pub(crate) fn lit_file(&self) -> Option<&str> {
        self.lit_file.as_deref()
    }

    fn note_lit_file(&mut self, cx: &mut Context<AllChangesTab>) {
        let at_top = self
            .items
            .get(self.list.logical_scroll_top().item_ix)
            .and_then(|item| self.files.get(item.file()))
            .map(|file| &file.change.path);
        let lit = self.lit_by_click.as_ref().or(at_top);
        if lit != self.lit_file.as_ref() {
            self.lit_file = lit.cloned();
            cx.emit(LitFileMoved);
        }
    }

    /// A scroll the user made: a Changes click's file is lit no longer, nor is
    /// the list still on its way anywhere.
    pub(super) fn note_scrolled(&mut self) {
        self.lit_by_click = None;
        self.awaited_place = None;
        self.kept_place = None;
    }

    /// The user's, or find's: one off the stepped change lets go of its box,
    /// as the next step counts from here.
    fn select(&mut self, held: FileSelection) {
        let row = held.selection.range.start.row;
        let is_in_the_box = self.stepped_box().is_some_and(|(file, rows)| {
            rows.contains(&row) && self.file_of(&held.path) == Some(file)
        });
        if !is_in_the_box {
            self.stepped = None;
            self.unread_change = None;
        }
        self.selection = Some(held);
    }

    /// The top file's header held over its rows, placed by the list's last layout.
    pub(super) fn sticky_header(&self, header_height: f32) -> Option<StickyHeader> {
        let top = self.list.logical_scroll_top();
        let list_top = self.list.viewport_bounds().top();
        let next_header_top = next_file_start(&self.items, top.item_ix)
            .and_then(|next| self.list.bounds_for_item(next))
            .map(|bounds| f32::from(bounds.top() - list_top));
        sticky_header(
            &self.items,
            top.item_ix,
            f32::from(top.offset_in_item),
            next_header_top,
            header_height,
        )
    }

    fn header_of(&self, path: &str) -> Option<usize> {
        self.items.iter().position(|item| {
            matches!(item, Item::Header { .. })
                && self
                    .files
                    .get(item.file())
                    .is_some_and(|file| file.change.path == path)
        })
    }

    pub(super) fn is_collapsed(&self, path: &str) -> bool {
        self.collapsed.contains(path)
    }

    pub(super) fn toggle_collapsed(&mut self, file: usize, cx: &mut Context<AllChangesTab>) {
        let Some(path) = self.files.get(file).map(|file| file.change.path.clone()) else {
            return;
        };
        if !self.collapsed.remove(&path) {
            self.kept_place.take_if(|kept| kept.path == path);
            self.collapsed.insert(path);
        }
        self.stepped = None;
        self.rebuild(cx);
    }

    pub(super) fn open_fold(
        &mut self,
        file: usize,
        rows: &Range<usize>,
        cx: &mut Context<AllChangesTab>,
    ) {
        let Some(changed) = self.files.get(file) else {
            return;
        };
        let line_of = |row| changed.line_number(row, self.shows_split);
        if let (Some(first), Some(last)) = (line_of(rows.start), line_of(rows.end - 1)) {
            let opened = self.opened_folds.entry(changed.change.path.clone());
            opened.or_default().push(first..=last);
        }
        self.stepped = None;
        self.rebuild(cx);
    }

    pub(super) fn refusal_to_act_on_rows(&self) -> Option<BarRefusal> {
        match (self.has_listed, self.is_git_missing) {
            (true, _) => None,
            (false, true) => Some(BarRefusal::GitNotFound),
            (false, false) => Some(BarRefusal::NotRead),
        }
    }

    /// What a file's header counts: its rows', or the Changes list's where it
    /// has none or a change since has outdated them.
    pub(super) fn line_counts(&self, file: &ChangedFile) -> Option<(usize, usize)> {
        let path = &file.change.path;
        let is_outdated = self.read_queue.holds(path) || self.reads.contains_key(path);
        match &file.content {
            Content::Rows(rows) if !is_outdated => Some((rows.counts.added, rows.counts.removed)),
            _ => file.change.lines,
        }
    }

    pub(super) fn counts(&self) -> (usize, usize) {
        self.files
            .iter()
            .filter_map(|file| self.line_counts(file))
            .fold((0, 0), |(added, removed), (insertions, deletions)| {
                (added + insertions, removed + deletions)
            })
    }
}

impl EventEmitter<LitFileMoved> for AllChangesTab {}

impl Focusable for AllChangesTab {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn image_notice() -> Content {
    Content::Notice(Notice::opening_a_tab(t!("all-changes-image")))
}

/// A read made into what the file's box shows, `None` where git or the disk
/// could not answer, and the lines to colour it from after. Blocking.
fn content_of(
    read: FileRead,
    path: &str,
    waits_for_colours: bool,
    is_for_split: bool,
) -> (Option<Content>, Option<Vec<DiffLine>>) {
    let content = match read.content {
        FileContent::Text { lines, .. } if lines.is_empty() => {
            Content::Notice(Notice::without_action(t!("all-changes-empty-file")))
        }
        FileContent::Text {
            lines,
            marks_staging,
            has_mode_change,
        } => {
            let (rows, lines_to_colour) = read_rows(
                lines,
                marks_staging,
                has_mode_change,
                path,
                waits_for_colours,
                is_for_split,
            );
            return (Some(Content::Rows(Arc::new(rows))), lines_to_colour);
        }
        FileContent::Image { .. } => image_notice(),
        FileContent::Binary { bytes } => Content::Notice(Notice::binary(bytes)),
        FileContent::Missing => Content::Notice(Notice::missing()),
        FileContent::TooLarge { bytes } => Content::Notice(Notice::too_large(bytes)),
        FileContent::Unreadable => return (None, None),
    };
    (Some(content), None)
}

#[cfg(test)]
mod tests {
    use multishell_ui::appearance::set_default_appearance_for_test;
    use multishell_ui::components::scroll_bar::drag_thumb_for_test;
    use multishell_ui::nodes_for_test::SpokenNodes;
    use multishell_ui::theme::InterfaceSection;

    use super::*;
    use crate::find::{FindBarReport, HasFindBar};
    use crate::themes::test_support::assert_focused_field_takes_a_chosen_theme;
    use multishell_git::ChangeKind;

    use super::super::all_changes_view::{SCROLL_BAR, rows_across};
    use super::super::bar_menu::{MENU_BUTTON_SIDE, menu_right_inset};
    use super::super::bar_parts::BAR_HEIGHT;
    use super::super::diff_view::row_height;
    use super::super::file_tab::tests::clipboard_text;
    use super::super::review::test_support::{WORKTREE, list_the_worktree};
    use super::super::wheel_axis::tests::swipe;
    use super::file_header::HEADER_HEIGHT;
    use crate::workspace_state::change;

    pub(super) fn path(index: usize) -> String {
        format!("f{index:03}.rs")
    }

    fn unread_files(count: usize) -> Vec<ChangedFile> {
        (0..count)
            .map(|index| ChangedFile {
                change: ListedChange {
                    path: path(index),
                    kind: ChangeKind::Modified,
                    lines: Some((1, 1)),
                },
                content: Content::Unread,
                is_file_gone: false,
            })
            .collect()
    }

    fn wide_files(count: usize) -> Vec<ChangedFile> {
        let text = "x".repeat(400);
        let lines: Vec<multishell_daemon::DiffLine> = (1..=60)
            .map(|line| {
                multishell_daemon::DiffLine::new(
                    multishell_daemon::LineKind::Added,
                    None,
                    Some(line),
                    &text,
                )
            })
            .collect();
        let rows = Arc::new(FileRows::build(&lines, false, false));
        unread_files(count)
            .into_iter()
            .map(|file| ChangedFile {
                content: Content::Rows(rows.clone()),
                ..file
            })
            .collect()
    }

    pub(super) fn swipe_rows(moves: &[(f32, f32)], cx: &mut gpui::VisualTestContext) {
        swipe(gpui::point(px(300.0), px(150.0)), moves, cx);
    }

    pub(super) fn wide_tab(
        cx: &mut gpui::TestAppContext,
    ) -> (gpui::Entity<AllChangesTab>, &mut gpui::VisualTestContext) {
        cx.update(set_default_appearance_for_test);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::new("/repo"), cx));
        view.update(cx, |view, cx| {
            view.files = wide_files(2);
            view.rebuild(cx);
        });
        cx.run_until_parked();
        (view, cx)
    }

    #[gpui::test]
    fn only_the_files_the_list_lays_out_are_near_enough_to_read(cx: &mut gpui::TestAppContext) {
        cx.update(set_default_appearance_for_test);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::new("/repo"), cx));
        view.update(cx, |view, cx| {
            view.files = unread_files(200);
            view.rebuild(cx);
        });
        cx.run_until_parked();

        let near = view.read_with(cx, |view, _| view.near.clone());
        assert!(near.contains(&path(0)));
        assert!(!near.contains(&path(199)));

        view.update(cx, |view, cx| {
            view.list.scroll_to(ListOffset {
                item_ix: view.items.len() - 1,
                offset_in_item: px(0.0),
            });
            cx.notify();
        });
        cx.run_until_parked();

        let near = view.read_with(cx, |view, _| view.near.clone());
        assert!(near.contains(&path(199)));
        assert!(!near.contains(&path(0)));
    }

    pub(super) fn held_after_scrolling_to(
        item_ix: usize,
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<StickyHeader> {
        view.update(cx, |view, cx| {
            view.list.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.0),
            });
            cx.notify();
        });
        cx.run_until_parked();
        view.read_with(cx, |view, _| view.sticky_header(HEADER_HEIGHT))
    }

    #[gpui::test]
    fn a_files_header_is_held_over_its_rows_until_the_next_header_pushes_it_up(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(set_default_appearance_for_test);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::new("/repo"), cx));
        view.update(cx, |view, cx| {
            view.files = unread_files(30);
            view.rebuild(cx);
        });
        cx.run_until_parked();

        assert_eq!(held_after_scrolling_to(0, &view, cx), None);
        assert_eq!(held_after_scrolling_to(1, &view, cx), None);

        let over_notice = held_after_scrolling_to(2, &view, cx);
        assert_eq!(over_notice.map(|held| held.file), Some(0));
        assert!(over_notice.is_some_and(|held| held.takes_clicks()));

        let over_bottom = held_after_scrolling_to(3, &view, cx);
        assert_eq!(over_bottom.map(|held| held.file), Some(0));
        assert!(over_bottom.is_some_and(|held| !held.takes_clicks()));
    }

    #[gpui::test]
    fn a_pushed_up_header_stays_pushed_up_when_the_list_is_built_again(
        cx: &mut gpui::TestAppContext,
    ) {
        use super::super::all_changes_view::STICKY_HEADER_SELECTOR;

        cx.update(set_default_appearance_for_test);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::new("/repo"), cx));
        view.update(cx, |view, cx| {
            view.files = unread_files(30);
            view.rebuild(cx);
        });
        cx.run_until_parked();
        held_after_scrolling_to(3, &view, cx);
        let pushed_top = cx
            .debug_bounds(STICKY_HEADER_SELECTOR)
            .map(|bounds| bounds.top());

        view.update(cx, |view, cx| view.rebuild(cx));
        cx.run_until_parked();

        assert!(pushed_top.is_some());
        assert_eq!(
            cx.debug_bounds(STICKY_HEADER_SELECTOR)
                .map(|bounds| bounds.top()),
            pushed_top
        );
    }

    pub(super) fn added_rows(texts: &[&str]) -> Content {
        let lines: Vec<multishell_daemon::DiffLine> = (1..)
            .zip(texts)
            .map(|(line, text)| {
                multishell_daemon::DiffLine::new(
                    multishell_daemon::LineKind::Added,
                    None,
                    Some(line),
                    text,
                )
            })
            .collect();
        Content::Rows(Arc::new(FileRows::build(&lines, false, false)))
    }

    fn finding_tab<'a>(
        files: &[&[&str]],
        cx: &'a mut gpui::TestAppContext,
    ) -> (gpui::Entity<AllChangesTab>, &'a mut gpui::VisualTestContext) {
        tab_of(files.iter().map(|texts| added_rows(texts)).collect(), cx)
    }

    fn bind_tab_keys(cx: &mut gpui::TestAppContext) {
        use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
        use multishell_ui::components::text_field;
        cx.update(|cx| {
            let bind = multishell_ui::key_binding::bind_keys_in;
            let defaults = ShortcutOverrides::on(ShortcutPlatform::Mac);
            let shortcuts = super::super::shortcuts(&defaults);
            multishell_ui::key_binding::bind_keys_in(super::super::KEY_CONTEXT, shortcuts, cx);
            bind(text_field::KEY_CONTEXT, text_field::shortcuts(), cx);
            bind(
                super::super::FIND_FIELD_KEY_CONTEXT,
                crate::find::field_shortcuts(),
                cx,
            );
        });
    }

    pub(super) fn tab_of(
        contents: Vec<Content>,
        cx: &mut gpui::TestAppContext,
    ) -> (gpui::Entity<AllChangesTab>, &mut gpui::VisualTestContext) {
        cx.update(set_default_appearance_for_test);
        bind_tab_keys(cx);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::new("/repo"), cx));
        view.update(cx, |view, cx| {
            view.files = unread_files(contents.len())
                .into_iter()
                .zip(contents)
                .map(|(file, content)| ChangedFile { content, ..file })
                .collect();
            view.rebuild(cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.focus(&view.read(cx).focus_handle.clone(), cx));
        (view, cx)
    }

    #[gpui::test]
    fn a_worktrees_name_keeps_to_one_line_of_the_empty_page_where_it_fits(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(Vec::new(), cx);
        let _folder = list_the_worktree(cx);
        cx.update(|_, cx| {
            change(cx, |store| {
                store.set_custom_name(&WorktreeId::new(WORKTREE), Some("fix/login-v2"));
            });
        });
        let mut title_at = |width| {
            view.update(cx, |view, cx| {
                view.has_listed = true;
                view.set_width(width);
                cx.notify();
            });
            cx.run_until_parked();
            let spoken = SpokenNodes::of(cx);
            let read = spoken.values("Label");
            let title = read.iter().find(|it| it.starts_with("No uncommitted"));
            (*title.unwrap()).to_owned()
        };

        assert_eq!(
            title_at(900.0),
            "No uncommitted changes in fix/\u{2060}login-\u{2060}v2"
        );
        assert_eq!(title_at(60.0), "No uncommitted changes in fix/login-v2");
    }

    fn selected_place(
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<(String, usize)> {
        view.read_with(cx, |view, _| {
            view.found_place().map(|place| (place.path, place.row))
        })
    }

    #[gpui::test]
    fn find_counts_the_matches_across_files_and_steps_from_one_file_to_the_next(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = finding_tab(&[&["a marker", "none"], &["no", "marker", "Marker"]], cx);

        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("marker");
        cx.run_until_parked();

        let count = view.read_with(cx, |view, _| view.find.shown_count().map(|it| it.label()));
        assert_eq!(count.as_deref(), Some("1/3"));
        assert_eq!(selected_place(&view, cx), Some((path(0), 0)));

        cx.simulate_keystrokes("cmd-g");
        assert_eq!(selected_place(&view, cx), Some((path(1), 1)));
        cx.simulate_keystrokes("cmd-shift-g cmd-shift-g");
        assert_eq!(selected_place(&view, cx), Some((path(1), 2)));
    }

    #[gpui::test]
    fn a_step_to_a_match_off_screen_scrolls_the_list_to_it(cx: &mut gpui::TestAppContext) {
        let filler: Vec<&str> = vec!["filler"; 80];
        let mut far = filler.clone();
        far.push("marker");
        let (view, cx) = finding_tab(&[&["marker"], &far, &filler], cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("marker");
        cx.run_until_parked();

        cx.simulate_keystrokes("cmd-g");
        cx.run_until_parked();

        view.read_with(cx, |view, _| {
            let item = view.find.selected_match().unwrap().at;
            let found = view.list.bounds_for_item(item.0).unwrap();
            let shown = view.list.viewport_bounds();
            assert!(found.top() > shown.top() && found.bottom() < shown.bottom());
        });
    }

    #[gpui::test]
    fn a_collapsed_files_lines_are_not_searched(cx: &mut gpui::TestAppContext) {
        let (view, cx) = finding_tab(&[&["marker"], &["marker", "marker"]], cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("marker");
        cx.run_until_parked();

        view.update(cx, |view, cx| view.toggle_collapsed(1, cx));

        let count = view.read_with(cx, |view, _| view.find.shown_count().map(|it| it.label()));
        assert_eq!(count.as_deref(), Some("1/1"));
    }

    #[gpui::test]
    fn the_selected_match_stays_on_its_line_when_a_file_above_it_gains_rows(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = finding_tab(&[&["marker"], &["a marker"]], cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("marker");
        cx.simulate_keystrokes("cmd-g");
        cx.run_until_parked();

        view.update(cx, |view, cx| {
            view.land_file(
                &path(0),
                added_rows(&["marker", "marker", "marker"]),
                false,
                cx,
            );
        });

        assert_eq!(selected_place(&view, cx), Some((path(1), 0)));
        let count = view.read_with(cx, |view, _| view.find.shown_count().map(|it| it.label()));
        assert_eq!(count.as_deref(), Some("4/4"));
    }

    #[gpui::test]
    fn an_open_find_field_takes_a_theme_chosen_over_it(cx: &mut gpui::TestAppContext) {
        let (view, cx) = finding_tab(&[&["marker"]], cx);
        view.update_in(cx, |view, window, cx| {
            view.show_find_text("absent", window, cx);
            view.open_find(window, cx);
        });

        assert_focused_field_takes_a_chosen_theme(InterfaceSection::FindBar, cx);
    }

    #[gpui::test]
    fn closing_find_clears_its_matches(cx: &mut gpui::TestAppContext) {
        let (view, cx) = finding_tab(&[&["marker"]], cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("marker");
        cx.run_until_parked();

        cx.simulate_keystrokes("escape");
        cx.run_until_parked();

        view.read_with(cx, |view, _| {
            assert!(view.find_field.is_none());
            assert!(view.find.matches.is_empty());
            assert!(view.drawn_matches(0).is_none());
        });
    }

    #[gpui::test]
    fn a_closed_finds_text_finds_nothing_until_cmd_f_brings_it_back_selected(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = finding_tab(&[&["marker"], &["marker"]], cx);
        let count = |cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |view, _| view.find.matches.len())
        };
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("marker");
        cx.simulate_keystrokes("cmd-g escape");
        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&["marker", "marker"]), false, cx);
            view.selection = None;
        });
        assert_eq!(count(cx), 0);

        cx.simulate_keystrokes("cmd-f");
        assert_eq!(count(cx), 3);
        assert_eq!(selected_place(&view, cx), Some((path(0), 0)));
        cx.simulate_input("other");
        assert_eq!(
            view.read_with(cx, |view, _| view.find.text.clone()),
            "other"
        );
    }

    #[gpui::test]
    fn a_helpers_find_is_counted_only_once_the_tab_in_front_has_listed(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = finding_tab(&[&["a marker"], &["marker"]], cx);
        let report =
            |cx: &mut gpui::VisualTestContext| view.read_with(cx, |view, _| view.find_bar_report());
        let refusal =
            |cx: &mut gpui::VisualTestContext| view.read_with(cx, |view, _| view.refusal_to_find());

        assert_eq!(refusal(cx), Some(BarRefusal::NotRead));
        view.update_in(cx, |view, window, cx| {
            view.show_find_text("marker", window, cx);
        });
        cx.run_until_parked();
        let uncounted = FindBarReport {
            text: "marker".to_owned(),
            total: None,
            selected: None,
        };
        assert_eq!(report(cx), Some(uncounted.clone()));

        view.update(cx, |view, _| {
            view.is_in_front = true;
            view.has_listed = true;
        });
        let counted = FindBarReport {
            total: Some(2),
            selected: Some(0),
            ..uncounted
        };
        assert_eq!(report(cx), Some(counted));
        assert_eq!(refusal(cx), None);
        let is_tab_focused = cx.update(|window, cx| view.read(cx).focus_handle.is_focused(window));
        assert!(is_tab_focused);
    }

    pub(super) type WindowPoint = gpui::Point<gpui::Pixels>;

    /// On the line number of `file`'s `row`, right of the +, in the window.
    pub(super) fn in_gutter(
        view: &gpui::Entity<AllChangesTab>,
        file: usize,
        row: usize,
        cx: &mut gpui::VisualTestContext,
    ) -> WindowPoint {
        view.read_with(cx, |view, _| {
            let item = view
                .items
                .iter()
                .position(|item| *item == Item::Row { file, row })
                .unwrap_or_default();
            let bounds = view.list.bounds_for_item(item).unwrap_or_default();
            let (left, _) = rows_across(view.list.viewport_bounds());
            gpui::point(px(left + row_height(12.0) + 2.0), bounds.center().y)
        })
    }

    pub(super) fn drag(from: WindowPoint, to: WindowPoint, cx: &mut gpui::VisualTestContext) {
        cx.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(to, gpui::MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(to, gpui::MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_drag_down_a_files_rows_then_copy_takes_the_lines_it_crossed(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = finding_tab(&[&["alpha", "beta", "gamma"]], cx);
        let (from, to) = (in_gutter(&view, 0, 0, cx), in_gutter(&view, 0, 2, cx));

        drag(from, to, cx);
        cx.simulate_keystrokes("cmd-c");

        assert_eq!(clipboard_text(cx).as_deref(), Some("alpha\nbeta\n"));
    }

    #[gpui::test]
    fn a_drag_into_the_next_file_stops_at_the_end_of_the_file_it_began_in(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = finding_tab(&[&["alpha", "beta"], &["other"]], cx);
        let (from, to) = (in_gutter(&view, 0, 0, cx), in_gutter(&view, 1, 0, cx));

        drag(from, to, cx);
        cx.simulate_keystrokes("cmd-c");

        assert_eq!(clipboard_text(cx).as_deref(), Some("alpha\nbeta"));
    }

    #[gpui::test]
    fn select_all_then_copy_takes_the_whole_of_the_file_at_the_top(cx: &mut gpui::TestAppContext) {
        let (_view, cx) = finding_tab(&[&["alpha", "beta"], &["other"]], cx);

        cx.simulate_keystrokes("cmd-a cmd-c");

        assert_eq!(clipboard_text(cx).as_deref(), Some("alpha\nbeta"));
    }

    #[gpui::test]
    fn select_all_takes_the_file_a_click_chose(cx: &mut gpui::TestAppContext) {
        let (view, cx) = finding_tab(&[&["alpha", "beta"], &["other", "more"]], cx);
        let on_other = in_gutter(&view, 1, 0, cx);

        drag(on_other, on_other, cx);
        cx.simulate_keystrokes("cmd-a cmd-c");

        assert_eq!(clipboard_text(cx).as_deref(), Some("other\nmore"));
    }

    #[gpui::test]
    fn the_match_find_chose_is_what_copy_takes(cx: &mut gpui::TestAppContext) {
        let (_view, cx) = finding_tab(&[&["alpha"], &["a beta"]], cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("eta");
        cx.run_until_parked();

        cx.simulate_keystrokes("escape cmd-c");

        assert_eq!(clipboard_text(cx).as_deref(), Some("eta"));
    }

    #[gpui::test]
    fn shift_and_the_keys_grow_a_selection_to_its_own_files_end_and_no_further(
        cx: &mut gpui::TestAppContext,
    ) {
        let (_view, cx) = finding_tab(&[&["alpha", "beta"], &["other"]], cx);

        cx.simulate_keystrokes("shift-down cmd-c");
        assert_eq!(clipboard_text(cx).as_deref(), Some("alpha\n"));
        cx.simulate_keystrokes("shift-end cmd-c");
        assert_eq!(clipboard_text(cx).as_deref(), Some("alpha\nbeta"));
    }

    #[gpui::test]
    fn shift_grows_a_selection_by_a_word_and_a_paragraph_and_no_further_than_its_file(
        cx: &mut gpui::TestAppContext,
    ) {
        let (_view, cx) = finding_tab(&[&["alpha one", "beta"], &["other"]], cx);

        cx.simulate_keystrokes("alt-shift-right cmd-c");
        assert_eq!(clipboard_text(cx).as_deref(), Some("alpha"));
        cx.simulate_keystrokes("cmd-shift-right cmd-c");
        assert_eq!(clipboard_text(cx).as_deref(), Some("alpha one"));
        cx.simulate_keystrokes("alt-shift-down alt-shift-down cmd-c");
        assert_eq!(clipboard_text(cx).as_deref(), Some("alpha one\nbeta"));
    }

    #[gpui::test]
    fn dragging_the_scroll_bar_reaches_the_end_and_unlights_a_clicked_file(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = wide_tab(cx);
        cx.simulate_resize(gpui::size(px(800.0), px(420.0)));
        cx.run_until_parked();
        view.update(cx, |view, _| view.lit_by_click = Some(path(0)));

        drag_thumb_for_test(SCROLL_BAR, 5000.0, cx);

        view.read_with(cx, |view, _| {
            let last = view.items.len() - 1;
            let bottom = view.list.bounds_for_item(last).map(|it| it.bottom());
            assert_eq!(bottom, Some(view.list.viewport_bounds().bottom()));
            assert_eq!(view.lit_by_click, None);
        });
    }

    #[gpui::test]
    fn the_keys_scroll_the_list_by_a_page_and_to_either_end_and_back(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = wide_tab(cx);
        bind_tab_keys(cx);
        cx.update(|window, cx| window.focus(&view.read(cx).focus_handle.clone(), cx));
        cx.simulate_resize(gpui::size(px(800.0), px(420.0)));
        cx.run_until_parked();
        let mut top = |keys: &str| {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            view.read_with(cx, |view, _| view.list.logical_scroll_top().item_ix)
        };

        let after_a_page = top("pagedown");
        assert!(after_a_page > 10);
        let after_two = top("pagedown");
        assert!(top("pageup").abs_diff(after_a_page) <= 1);
        let at_the_end = top("end");
        assert!(at_the_end > after_two);
        let page = after_two - after_a_page;
        assert!((at_the_end - top("pageup")).abs_diff(page) <= 2);
        assert_eq!(top("home"), 0);
    }

    #[gpui::test]
    fn the_keys_reckon_by_the_rows_in_sight_below_the_held_header(cx: &mut gpui::TestAppContext) {
        let (view, cx) = wide_tab(cx);
        bind_tab_keys(cx);
        cx.update(|window, cx| window.focus(&view.read(cx).focus_handle.clone(), cx));
        cx.simulate_resize(gpui::size(px(800.0), px(420.0)));
        held_after_scrolling_to(10, &view, cx);
        let in_sight = |cx: &mut gpui::VisualTestContext| -> Vec<usize> {
            view.read_with(cx, |view, _| {
                let list = view.list.viewport_bounds();
                (0..view.items.len())
                    .filter(|item| {
                        view.list.bounds_for_item(*item).is_some_and(|it| {
                            it.top() >= list.top() + px(HEADER_HEIGHT)
                                && it.bottom() <= list.bottom()
                        })
                    })
                    .collect()
            })
        };
        let before = in_sight(cx);

        cx.simulate_keystrokes("pagedown");
        cx.run_until_parked();
        let after = in_sight(cx);
        let last = before.last().unwrap();
        assert!(
            (last - 1..=last + 1).contains(&after[0]),
            "{before:?} {after:?}"
        );

        cx.simulate_keystrokes("shift-down");
        cx.run_until_parked();
        let first = view.read_with(cx, |view, _| {
            let (file, selection) = view.drawn_selection().unwrap();
            let row = selection.range.start.row;
            let is_first = |item: &Item| *item == Item::Row { file, row };
            view.items.iter().position(is_first)
        });
        assert_eq!(first, Some(after[0]));
    }

    #[gpui::test]
    fn a_right_click_opens_a_menu_on_the_word_it_fell_on(cx: &mut gpui::TestAppContext) {
        let (view, cx) = finding_tab(&[&["alpha beta"]], cx);
        let on_row = in_gutter(&view, 0, 0, cx);
        let right = gpui::MouseButton::Right;

        cx.simulate_mouse_down(on_row, right, gpui::Modifiers::none());
        cx.simulate_mouse_up(on_row, right, gpui::Modifiers::none());

        assert!(view.read_with(cx, |view, _| view.text_menu.is_some()));
        cx.simulate_keystrokes("c o p enter");
        assert_eq!(clipboard_text(cx).as_deref(), Some("alpha"));
    }

    #[gpui::test]
    fn find_takes_the_selected_text_and_shift_return_steps_back_across_files(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = finding_tab(&[&["alpha"], &["alpha"]], cx);
        cx.simulate_keystrokes("shift-end cmd-f");
        assert_eq!(selected_place(&view, cx), Some((path(0), 0)));
        assert!(view.read_with(cx, |view, _| view.find.text == "alpha"));

        cx.simulate_keystrokes("shift-enter");

        assert_eq!(selected_place(&view, cx), Some((path(1), 0)));
    }

    #[gpui::test]
    fn find_asked_again_from_the_tab_selects_the_bars_text(cx: &mut gpui::TestAppContext) {
        let (view, cx) = finding_tab(&[&["alpha"]], cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("oth");
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("er");
        assert_eq!(
            view.read_with(cx, |view, _| view.find.text.clone()),
            "other"
        );

        view.update_in(cx, |view, window, cx| window.focus(&view.focus_handle, cx));
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("poi");

        assert_eq!(view.read_with(cx, |view, _| view.find.text.clone()), "poi");
    }

    #[gpui::test]
    fn find_takes_the_selected_text_with_the_keyboard_elsewhere_and_its_close_gives_it_the_tab(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = finding_tab(&[&["alpha"]], cx);
        cx.simulate_keystrokes("shift-end");

        view.update_in(cx, |view, window, cx| {
            window.blur(cx);
            view.open_find(window, cx);
        });
        assert_eq!(
            view.read_with(cx, |view, _| view.find.text.clone()),
            "alpha"
        );

        view.update_in(cx, |view, window, cx| {
            window.blur(cx);
            view.close_find(window, cx);
        });
        assert!(cx.update(|window, cx| view.read(cx).focus_handle.is_focused(window)));
    }

    #[gpui::test]
    fn copy_with_nothing_selected_leaves_the_clipboard_alone(cx: &mut gpui::TestAppContext) {
        let (_view, cx) = finding_tab(&[&["alpha"]], cx);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("kept".to_owned()));

        cx.simulate_keystrokes("cmd-c");

        assert_eq!(clipboard_text(cx).as_deref(), Some("kept"));
    }

    #[gpui::test]
    fn a_selection_stays_on_its_lines_when_its_file_is_read_again_with_a_line_above(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = finding_tab(&[&["alpha", "beta"]], cx);
        let on_beta = in_gutter(&view, 0, 1, cx);
        cx.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: on_beta,
            modifiers: gpui::Modifiers::none(),
            click_count: 3,
            first_mouse: false,
        });
        cx.simulate_mouse_up(on_beta, gpui::MouseButton::Left, gpui::Modifiers::none());

        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&["new", "alpha", "beta"]), false, cx);
        });
        cx.simulate_keystrokes("cmd-c");

        assert_eq!(clipboard_text(cx).as_deref(), Some("beta"));
    }

    #[gpui::test]
    fn a_hidden_tab_lets_its_selection_go_with_its_rows(cx: &mut gpui::TestAppContext) {
        let (view, cx) = finding_tab(&[&["alpha"]], cx);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        cx.simulate_keystrokes("cmd-a");

        view.update(cx, |view, cx| view.set_in_front(false, cx));

        assert!(view.read_with(cx, |view, _| view.selection.is_none()));
    }

    pub(super) fn land(
        paths: &[String],
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) {
        land_by(paths, multishell_git::ChangesSince::Head, view, cx);
    }

    pub(super) fn listing_order(since: multishell_git::ChangesSince) -> FileListingOrder {
        FileListingOrder {
            since,
            counting: multishell_git::StatusCounting::default(),
            lists_ignored: false,
        }
    }

    pub(super) fn reading_order() -> FileReadOrder {
        FileReadOrder {
            since: multishell_git::ChangesSince::Head,
            algorithm: Default::default(),
        }
    }

    pub(super) fn since_branch(name: &str) -> multishell_git::ChangesSince {
        multishell_git::ChangesSince::BranchedFrom(name.to_owned())
    }

    pub(super) fn land_by(
        paths: &[String],
        since: multishell_git::ChangesSince,
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) {
        let order = listing_order(since);
        view.update(cx, |view, cx| {
            view.land_list(listed(paths), order, reading_order(), cx);
        });
        cx.run_until_parked();
    }

    pub(super) fn listed(paths: &[String]) -> Vec<ListedChange> {
        paths
            .iter()
            .map(|path| ListedChange {
                path: path.clone(),
                kind: ChangeKind::Modified,
                lines: Some((1, 1)),
            })
            .collect()
    }

    #[gpui::test]
    fn a_collapsed_file_on_screen_is_not_near_enough_to_read(cx: &mut gpui::TestAppContext) {
        cx.update(set_default_appearance_for_test);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::new("/repo"), cx));
        view.update(cx, |view, cx| {
            view.files = unread_files(3);
            view.toggle_collapsed(1, cx);
        });
        cx.run_until_parked();

        let near = view.read_with(cx, |view, _| view.near.clone());
        assert!(near.contains(&path(0)));
        assert!(!near.contains(&path(1)));
        assert!(near.contains(&path(2)));
    }

    /// Lines 1 to `count` replaced: Unified draws each twice over, Split once.
    pub(super) fn replaced_lines(count: u32) -> Content {
        use multishell_daemon::{DiffLine, LineKind};
        let removed = (1..=count)
            .map(|line| DiffLine::new(LineKind::Removed, Some(line), None, &format!("old {line}")));
        let added = (1..=count)
            .map(|line| DiffLine::new(LineKind::Added, None, Some(line), &format!("new {line}")));
        let lines: Vec<DiffLine> = removed.chain(added).collect();
        Content::Rows(Arc::new(FileRows::build(&lines, false, false)))
    }

    #[gpui::test]
    fn a_file_read_counts_its_own_rows_until_a_later_change_outdates_them(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![added_rows(&["a", "b", "c"])], cx);
        assert_eq!(view.read_with(cx, |view, _| view.counts()), (3, 0));

        view.update(cx, |view, cx| {
            view.files[0].change.lines = None;
            view.read_with = Some(reading_order());
            view.rebuild(cx);
        });
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.counts()), (3, 0));
        assert!(cx.debug_bounds("all-changes-counts 0").is_some());

        land(&[path(0)], &view, cx);
        assert_eq!(view.read_with(cx, |view, _| view.counts()), (1, 1));
    }

    #[gpui::test]
    fn a_tab_is_found_by_a_tab_and_not_by_the_spaces_it_is_drawn_as(cx: &mut gpui::TestAppContext) {
        let (view, cx) = finding_tab(&[&["\tlet\tx", "    let"]], cx);
        let found = |text: &str, cx: &mut gpui::VisualTestContext| {
            view.update_in(cx, |view, window, cx| view.show_find_text(text, window, cx));
            let drawn = view.read_with(cx, |view, _| view.drawn_matches(0));
            let (matches, _) = drawn.unwrap();
            let places = matches.iter().map(|it| (it.at, it.range.clone()));
            places.collect::<Vec<_>>()
        };

        assert_eq!(found("\tlet", cx), [(0, 0..7)]);
        assert_eq!(found("    let", cx), [(1, 0..7)]);
    }

    pub(super) fn unread_tab(
        count: usize,
        cx: &mut gpui::TestAppContext,
    ) -> (gpui::Entity<AllChangesTab>, &mut gpui::VisualTestContext) {
        cx.update(set_default_appearance_for_test);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::new("/repo"), cx));
        view.update(cx, |view, cx| {
            view.files = unread_files(count);
            view.rebuild(cx);
        });
        cx.run_until_parked();
        (view, cx)
    }

    fn lit_file(
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<String> {
        view.read_with(cx, |view, _| view.lit_file().map(str::to_owned))
    }

    #[gpui::test]
    fn the_lit_file_is_the_one_at_the_top_and_its_move_is_told(cx: &mut gpui::TestAppContext) {
        let (view, cx) = unread_tab(30, cx);
        let moves = std::rc::Rc::new(std::cell::Cell::new(0));
        let counting = moves.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, _: &LitFileMoved, _| {
                counting.set(counting.get() + 1)
            })
            .detach();
        });
        assert_eq!(lit_file(&view, cx), Some(path(0)));

        let fifth = view.read_with(cx, |view, _| view.header_of(&path(5)).unwrap_or_default());
        held_after_scrolling_to(fifth, &view, cx);
        assert_eq!(lit_file(&view, cx), Some(path(5)));

        held_after_scrolling_to(fifth - 1, &view, cx);
        assert_eq!(lit_file(&view, cx), Some(path(4)));
        assert_eq!(moves.get(), 2);
    }

    #[gpui::test]
    fn a_revealed_file_too_near_the_end_to_reach_the_top_stays_lit_until_a_scroll(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = unread_tab(30, cx);

        view.update(cx, |view, cx| view.reveal(&path(29), cx));
        cx.run_until_parked();
        let top_file = |view: &AllChangesTab| {
            view.items
                .get(view.list.logical_scroll_top().item_ix)
                .and_then(|item| view.files.get(item.file()))
                .map(|file| file.change.path.clone())
        };
        assert_ne!(view.read_with(cx, |view, _| top_file(view)), Some(path(29)));
        assert_eq!(lit_file(&view, cx), Some(path(29)));

        swipe_rows(&[(0.0, 60.0)], cx);

        let at_top = view.read_with(cx, |view, _| top_file(view));
        assert_ne!(at_top, Some(path(29)));
        assert_eq!(lit_file(&view, cx), at_top);
    }

    pub(super) fn item_at_top(
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<Item> {
        view.read_with(cx, |view, _| {
            view.items
                .get(view.list.logical_scroll_top().item_ix)
                .cloned()
        })
    }

    pub(super) fn switch_layout(
        shows_split: bool,
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) {
        view.update(cx, |view, cx| view.switch_layout(shows_split, cx));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_switch_keeps_the_line_at_the_top_and_back_from_split_takes_the_left_sides(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(
            vec![replaced_lines(40), replaced_lines(40), replaced_lines(40)],
            cx,
        );
        let new_eleven = Item::Row { file: 0, row: 50 };
        let item = view.read_with(cx, |view, _| {
            view.items.iter().position(|item| *item == new_eleven)
        });
        held_after_scrolling_to(item.unwrap_or_default(), &view, cx);

        switch_layout(true, &view, cx);
        assert_eq!(item_at_top(&view, cx), Some(Item::Row { file: 0, row: 10 }));

        switch_layout(false, &view, cx);
        let old_eleven = Item::Row { file: 0, row: 10 };
        assert_eq!(item_at_top(&view, cx), Some(old_eleven));
    }

    #[gpui::test]
    fn a_selection_keeps_its_line_across_a_switch_to_split(cx: &mut gpui::TestAppContext) {
        use super::super::diff::text_selection::{SelectedColumn, TextPoint, TextSelection};
        let (view, cx) = tab_of(vec![replaced_lines(4)], cx);
        let at = |row, offset| TextPoint { row, offset };
        view.update(cx, |view, _| {
            view.selection = Some(FileSelection {
                path: path(0),
                selection: TextSelection::of(SelectedColumn::Unified, at(5, 0)..at(5, 3)),
            });
        });

        switch_layout(true, &view, cx);

        let drawn = view.read_with(cx, |view, _| {
            view.drawn_selection()
                .map(|(file, selection)| (file, selection.clone()))
        });
        assert_eq!(
            drawn,
            Some((
                0,
                TextSelection::of(SelectedColumn::OnDisk, at(1, 0)..at(1, 3))
            ))
        );
    }

    #[gpui::test]
    fn finds_chosen_match_stays_on_its_line_across_a_switch_to_split(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![replaced_lines(30)], cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("new 2");
        cx.simulate_keystrokes("cmd-g cmd-g cmd-g cmd-g cmd-g cmd-g");
        cx.run_until_parked();
        assert_eq!(selected_place(&view, cx), Some((path(0), 54)));

        switch_layout(true, &view, cx);

        assert_eq!(selected_place(&view, cx), Some((path(0), 24)));
    }

    #[gpui::test]
    fn collapse_all_then_expand_all_from_the_bar_menu(cx: &mut gpui::TestAppContext) {
        let (view, cx) = unread_tab(3, cx);
        view.update(cx, |view, cx| view.toggle_collapsed(1, cx));

        view.update(cx, |view, cx| view.toggle_every_file_collapsed(cx));
        let collapsed = view.read_with(cx, |view, _| {
            (0..3)
                .filter(|file| view.is_collapsed(&path(*file)))
                .count()
        });
        assert_eq!(collapsed, 3);
        assert!(view.read_with(cx, |view, _| view.expands_all()));

        view.update(cx, |view, cx| view.toggle_every_file_collapsed(cx));
        let collapsed = view.read_with(cx, |view, _| {
            (0..3)
                .filter(|file| view.is_collapsed(&path(*file)))
                .count()
        });
        assert_eq!(collapsed, 0);
    }

    #[gpui::test]
    fn a_second_press_on_the_bars_menu_button_closes_its_menu(cx: &mut gpui::TestAppContext) {
        let (view, cx) = unread_tab(3, cx);
        let width = cx.update(|window, _| window.viewport_size().width);
        let button = gpui::point(
            width - gpui::px(menu_right_inset(0) - MENU_BUTTON_SIDE / 2.0),
            gpui::px(BAR_HEIGHT / 2.0),
        );
        let is_open = |cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |view, _| view.bar_menu.is_some())
        };

        cx.simulate_click(button, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(is_open(cx));

        cx.simulate_click(button, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(!is_open(cx));
    }
}
