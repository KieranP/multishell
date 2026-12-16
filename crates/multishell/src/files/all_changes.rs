//! The All changes tab: every changed file of a worktree in the Changes list's
//! order, each read as a file tab reads it. See Docs/design/files/all-changes-tab.md.

mod bar_menu;
pub(super) mod cards;
pub(super) mod file_box;
#[cfg(test)]
mod file_header_tests;
mod find;
mod folds;
mod gutter;
mod items;
#[cfg(test)]
mod kept_reading_tests;
mod layout_switch;
mod placement;
mod read_queue;
mod selection;
mod text_keys;
mod top_file;

use std::collections::{HashMap, HashSet};
use std::ops::{Range, RangeInclusive};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, ListAlignment,
    ListOffset, ListState, Pixels, ScrollEvent, Subscription, Task, Window, px,
};
use multishell_core::model::settings::FileTabLayout;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::{
    ChangesSince, DiffLine, FileContent, FileListingOrder, FileRead, FileReadOrder, opens_as_image,
};

use super::change_anchor::ChangeAnchor;
use super::change_steps::{
    BarRefusal, StepOrigin, change_at, refusal_past_the_ends, runs, step, step_origin,
};
use super::diff_rows::FileRows;
use super::file_changes::{FilesChanged, file_changes};
use super::file_tab::{client_of, coloured_rows, read_order, read_rows};
use super::file_tab_selection::SelectionPointer;
use super::find_matches::FindState;
use super::notice::Notice;
use super::review::{PlacedCard, ReviewComposer};
use super::sideways_scroll::{MeasuredColumns, TextToShow};
use super::text_keys::Caret;
use super::text_menu::TextMenu;
use super::wheel_axis::WheelAxisLock;
use crate::app::log_error;
use crate::components::text_field::TextField;
use crate::files_panel::{ListedChange, changes_in_list_order, changes_listing_order};
use crate::git_state::GitState;
use crate::review_comments::ReviewComments;
use crate::words::t;
use crate::workspace_state::{WorkspaceState, saved_workspace};
use bar_menu::OpenBarMenu;
use cards::holds_open;
use find::{FileMatches, FoundPlace};
use folds::stretches;
use gutter::FileGutter;
pub(super) use items::Item;
use items::{Body, FileLayout, items};
use placement::{AwaitedPlace, Place};
use read_queue::ReadQueue;
use selection::{FileSelection, file_items};
use top_file::{StickyHeader, next_file_start, sticky_header};

/// The rows the tab holds across its files before a file shows a notice.
const ROW_CAP: usize = 200_000;
/// Files read at once, so the first fill neither waits on one nor floods git.
const READS_AT_ONCE: usize = 4;
/// A status change shows in about a quarter second, the list waiting this long
/// for the rest of a burst.
const SETTLE: Duration = Duration::from_millis(75);
/// A worktree changing in bursts costs at most a tenth of a core.
const PACE_FACTOR: u32 = 10;
/// The pixels the list draws past the clip, so a scroll finds rows laid out.
const OVERDRAW: f32 = 400.0;

/// What one changed file shows in its box.
#[derive(Clone)]
pub(super) enum Content {
    Unread,
    Rows(Arc<FileRows>),
    Notice(Notice),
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
                .zip(&split.on_disk)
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
    listed_with: Option<FileListingOrder>,
    read_with: Option<FileReadOrder>,
    listing: Option<Task<()>>,
    pub(super) has_listed: bool,
    /// The Changes list shows changes, each a nested repository the tab leaves out.
    pub(super) lists_only_nested_repositories: bool,
    /// The Branch listing that failed, said while it is still the one asked for.
    failed_branch_read: Option<FileListingOrder>,
    pub(super) bar_menu: Option<OpenBarMenu>,
    is_list_owed: bool,
    last_list_cost: Duration,
    last_list_end: Option<Instant>,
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
    pub(super) items: Arc<Vec<Item>>,
    stops: Vec<Range<usize>>,
    pub(super) list: ListState,
    /// The stop the arrows last stepped to, by item.
    pub(super) stepped: Option<usize>,
    /// That change and its file's path while the file's rows are away.
    unread_change: Option<(String, ChangeAnchor)>,
    reveal: Option<String>,
    awaited_place: Option<AwaitedPlace>,
    /// A Changes click's file, lit until a scroll: one near the end cannot
    /// reach the top.
    lit_by_click: Option<String>,
    lit_file: Option<String>,
    pub(super) column_cache: HashMap<String, MeasuredColumns>,
    /// Matches by item, `row` being the item's index.
    pub(super) find: FindState,
    pub(super) find_field: Option<Entity<TextField>>,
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
        let hub = file_changes(cx);
        let subscriptions = vec![
            cx.subscribe(&hub, |view, _, change: &FilesChanged, cx| {
                if change.worktree == view.worktree {
                    view.hear_change(change, cx);
                }
            }),
            cx.observe_global::<WorkspaceState>(AllChangesTab::follow_settings),
            cx.observe_global::<GitState>(AllChangesTab::follow_settings),
            cx.observe_global::<ReviewComments>(AllChangesTab::rebuild),
        ];
        AllChangesTab {
            worktree,
            is_in_front: false,
            listed_with: None,
            read_with: None,
            listing: None,
            has_listed: false,
            lists_only_nested_repositories: false,
            failed_branch_read: None,
            bar_menu: None,
            is_list_owed: true,
            last_list_cost: Duration::ZERO,
            last_list_end: None,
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
            items: Arc::default(),
            stops: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(OVERDRAW)),
            stepped: None,
            unread_change: None,
            reveal: None,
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
        for file in &mut self.files {
            file.content = Content::Unread;
        }
        self.column_cache.clear();
        self.file_matches.clear();
        self.drop_unread_selection();
        self.rebuild(cx);
    }

    /// The tab at `path`'s header, expanded, once the list has it.
    pub(crate) fn reveal(&mut self, path: &str, cx: &mut Context<AllChangesTab>) {
        self.collapsed.remove(path);
        self.reveal = Some(path.to_owned());
        self.revealed_card = None;
        self.awaited_place = None;
        self.rebuild(cx);
    }

    fn hear_change(&mut self, change: &FilesChanged, cx: &mut Context<AllChangesTab>) {
        for file in &self.files {
            let path = &file.change.path;
            if change.touches(&self.worktree, path) && !opens_as_image(path) {
                self.read_queue.push(path);
            }
        }
        self.list_soon(cx);
        self.pump_reads(cx);
    }

    /// A move of the scope, base, algorithm or layout lists or draws again.
    fn follow_settings(&mut self, cx: &mut Context<AllChangesTab>) {
        let shows_split = saved_workspace(cx)
            .is_some_and(|workspace| workspace.file_tab_layout == FileTabLayout::Split);
        if shows_split != self.shows_split {
            self.switch_layout(shows_split, cx);
        }
        let listed_with = changes_listing_order(&self.worktree, cx);
        let read_with = read_order(&self.worktree, cx);
        if self.listed_with.is_some()
            && (listed_with != self.listed_with || read_with != self.read_with)
        {
            self.listing = None;
            self.list_now(cx);
        }
    }

    fn list_soon(&mut self, cx: &mut Context<AllChangesTab>) {
        self.is_list_owed = true;
        if !self.is_in_front || self.listing.is_some() {
            return;
        }
        let since_last = self
            .last_list_end
            .map_or(Duration::MAX, |end| end.elapsed());
        let paced = (self.last_list_cost * PACE_FACTOR).saturating_sub(since_last);
        let wait = paced.max(SETTLE);
        self.listing = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(wait).await;
            let _gone = view.update(cx, |view, cx| {
                view.listing = None;
                view.list_now(cx);
            });
        }));
    }

    fn list_now(&mut self, cx: &mut Context<AllChangesTab>) {
        self.is_list_owed = true;
        if !self.is_in_front {
            return;
        }
        let (Some(order), Some(read_with), Some(client)) = (
            changes_listing_order(&self.worktree, cx),
            read_order(&self.worktree, cx),
            client_of(&self.worktree, cx),
        ) else {
            return;
        };
        self.is_list_owed = false;
        self.shows_split = saved_workspace(cx)
            .is_some_and(|workspace| workspace.file_tab_layout == FileTabLayout::Split);
        let listing = client.list_files(self.worktree.clone(), order.clone());
        let started = Instant::now();
        self.listing = Some(cx.spawn(async move |view, cx| {
            let listed = listing.await;
            let _gone = view.update(cx, |view, cx| {
                view.listing = None;
                view.last_list_cost = started.elapsed();
                view.last_list_end = Some(Instant::now());
                match listed {
                    Ok(listing) => {
                        let listed = changes_in_list_order(&listing);
                        view.lists_only_nested_repositories =
                            listed.is_empty() && !listing.changes.is_empty();
                        view.land_list(listed, order, read_with, cx);
                    }
                    Err(error) => {
                        log_error("listing a worktree's changes", &error);
                        view.note_list_failed(order, read_with, cx);
                    }
                }
                if view.is_list_owed {
                    view.list_soon(cx);
                }
            });
        }));
    }

    /// A failed Branch read is said in place of the list; files another order
    /// listed go, not being the changes since this base.
    fn note_list_failed(
        &mut self,
        order: FileListingOrder,
        read_with: FileReadOrder,
        cx: &mut Context<AllChangesTab>,
    ) {
        if !matches!(order.since, ChangesSince::BranchedFrom(_)) {
            return;
        }
        if self.listed_with.as_ref() != Some(&order) {
            self.lists_only_nested_repositories = false;
            self.land_list(Vec::new(), order.clone(), read_with, cx);
        }
        self.failed_branch_read = Some(order);
        cx.notify();
    }

    /// The last Branch read failed, and `current` still asks for it.
    pub(super) fn has_failed_read(&self, current: Option<&FileListingOrder>) -> bool {
        self.failed_branch_read.is_some() && self.failed_branch_read.as_ref() == current
    }

    /// The new list, each file keeping its rows where its change and the read
    /// order are as they were.
    fn land_list(
        &mut self,
        listed: Vec<ListedChange>,
        listed_with: FileListingOrder,
        read_with: FileReadOrder,
        cx: &mut Context<AllChangesTab>,
    ) {
        let held = self.held_places();
        let is_same_read = self.read_with.as_ref() == Some(&read_with);
        if !is_same_read {
            self.keep_stepped_change();
        }
        let mut kept: HashMap<String, ChangedFile> = self
            .files
            .drain(..)
            .map(|file| (file.change.path.clone(), file))
            .collect();
        let mut owed = Vec::new();
        self.files = listed
            .into_iter()
            .map(|change| {
                let old = kept.remove(&change.path);
                let is_file_gone = old.as_ref().is_some_and(|old| old.is_file_gone);
                let (content, owes_read) = match old {
                    // Up to 32 MiB a side, and its notice says nothing of them.
                    _ if opens_as_image(&change.path) => (image_notice(), false),
                    Some(old) => relisted(old.content, old.change == change, is_same_read),
                    None => (Content::Unread, true),
                };
                if owes_read {
                    owed.push(change.path.clone());
                }
                ChangedFile {
                    change,
                    content,
                    is_file_gone,
                }
            })
            .collect();
        let listed_paths: HashSet<&str> = self
            .files
            .iter()
            .map(|file| file.change.path.as_str())
            .collect();
        self.read_queue.retain(|path| listed_paths.contains(path));
        self.reads
            .retain(|path, _| listed_paths.contains(path.as_str()));
        self.column_cache
            .retain(|path, _| listed_paths.contains(path.as_str()));
        self.offsets_x
            .retain(|path, _| listed_paths.contains(path.as_str()));
        for path in owed {
            self.read_queue.push(&path);
        }
        self.unread_change
            .take_if(|(path, _)| !listed_paths.contains(path.as_str()));
        self.lit_by_click
            .take_if(|path| !listed_paths.contains(path.as_str()));
        self.listed_with = Some(listed_with);
        self.read_with = Some(read_with);
        self.has_listed = true;
        self.failed_branch_read = None;
        self.drop_unread_selection();
        self.lay_out(held, cx);
        self.reveal = None;
        self.pump_reads(cx);
    }

    pub(crate) fn content_memory(&self) -> u64 {
        self.files
            .iter()
            .map(|file| match &file.content {
                Content::Rows(rows) => rows.text_memory(),
                Content::Unread | Content::Notice(_) => 0,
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

    fn pump_reads(&mut self, cx: &mut Context<AllChangesTab>) {
        if !self.is_in_front {
            return;
        }
        let (Some(order), Some(client)) = (self.read_with.clone(), client_of(&self.worktree, cx))
        else {
            return;
        };
        let room = READS_AT_ONCE.saturating_sub(self.reads.len());
        let (reads, near) = (&self.reads, &self.near);
        let starting = self.read_queue.next_reads(
            |path| near.contains(path),
            |path| reads.contains_key(path),
            room,
        );
        for path in starting {
            let reading = client.read_file(self.worktree.clone(), path.clone(), order.clone());
            let for_build = path.clone();
            let for_landing = path.clone();
            let shows_text = self
                .file_of(&path)
                .is_some_and(|file| self.file_rows(file).is_some());
            let task = cx.spawn(async move |view, cx| {
                let read = reading.await;
                let content = match read {
                    Ok(read) => {
                        let is_file_gone = read.is_file_gone;
                        let built = cx
                            .background_spawn(
                                async move { content_of(read, &for_build, shows_text) },
                            )
                            .await;
                        Some((built, is_file_gone))
                    }
                    Err(error) => {
                        log_error("reading a file for All changes", &error);
                        None
                    }
                };
                let _gone = view.update(cx, |view, cx| {
                    view.reads.remove(&for_landing);
                    if let Some(((content, lines_to_colour), is_file_gone)) = content {
                        view.land_read(&for_landing, content, is_file_gone, cx);
                        if let Some(lines) = lines_to_colour {
                            view.colour_rows(for_landing, lines, cx);
                        }
                    }
                    view.pump_reads(cx);
                });
            });
            self.reads.insert(path, task);
        }
    }

    /// `content` is `None` where git or the disk could not answer, which leaves
    /// the rows last read.
    fn land_read(
        &mut self,
        path: &str,
        content: Option<Content>,
        is_file_gone: bool,
        cx: &mut Context<AllChangesTab>,
    ) {
        let keeps_rows = self.files.iter().any(|file| {
            file.change.path == path
                && file.is_file_gone == is_file_gone
                && matches!(file.content, Content::Rows(_))
        });
        if content.is_none() && keeps_rows {
            return;
        }
        let content = content.unwrap_or_else(|| Content::Notice(Notice::unreadable()));
        self.land_file(path, content, is_file_gone, cx);
    }

    /// As a file tab's: the rows `path`'s box shows, coloured once parsed.
    fn colour_rows(&self, path: String, lines: Vec<DiffLine>, cx: &Context<AllChangesTab>) {
        let Some(rows) = self.file_of(&path).and_then(|file| self.file_rows(file)) else {
            return;
        };
        let rows = rows.clone();
        let (to_colour, of_path) = (rows.as_ref().clone(), path.clone());
        let colouring =
            cx.background_spawn(async move { coloured_rows(to_colour, &lines, &of_path) });
        cx.spawn(async move |view, cx| {
            let coloured = colouring.await;
            let _gone = view.update(cx, |view, cx| view.land_colours(&path, &rows, coloured, cx));
        })
        .detach();
    }

    fn land_colours(
        &mut self,
        path: &str,
        uncoloured: &Arc<FileRows>,
        coloured: FileRows,
        cx: &mut Context<AllChangesTab>,
    ) {
        let file = self.files.iter_mut().find(|it| it.change.path == path);
        let Some(Content::Rows(shown)) = file.map(|file| &mut file.content) else {
            return;
        };
        if !Arc::ptr_eq(shown, uncoloured) {
            return;
        }
        *shown = Arc::new(coloured);
        if let Some(measured) = self.column_cache.get_mut(path) {
            measured.take_colours(uncoloured, shown);
        }
        cx.notify();
    }

    fn land_file(
        &mut self,
        path: &str,
        content: Content,
        is_file_gone: bool,
        cx: &mut Context<AllChangesTab>,
    ) {
        let held: usize = self
            .files
            .iter()
            .filter(|file| file.change.path != path)
            .map(|file| match &file.content {
                Content::Rows(rows) => rows.unified.len(),
                Content::Unread | Content::Notice(_) => 0,
            })
            .sum();
        let Some(file) = self.file_of(path) else {
            return;
        };
        let last_text = self
            .file_rows(file)
            .filter(|_| is_file_gone)
            .and_then(FileRows::kept_once_gone);
        let landed = match last_text.map_or(content, Content::Rows) {
            Content::Rows(_) if held >= ROW_CAP => {
                Content::Notice(Notice::opening_a_tab(t!("all-changes-past-row-cap")))
            }
            content => content,
        };
        let stepped = self.stepped_change_in(path).or_else(|| {
            let (_, change) = self.unread_change.take_if(|(unread, _)| unread == path)?;
            Some(change)
        });
        let Some(file) = self.files.iter_mut().find(|file| file.change.path == path) else {
            return;
        };
        file.is_file_gone = is_file_gone;
        let previous = std::mem::replace(&mut file.content, landed);
        let previous_rows = match &previous {
            Content::Rows(rows) => Some(rows.as_ref()),
            Content::Unread | Content::Notice(_) => None,
        };
        self.carry_selection(path, previous_rows);
        self.forget_gutter_of(path);
        self.follow_quotes(path, previous_rows, is_file_gone, cx);
        let is_stepped_file = self
            .stepped_file()
            .is_some_and(|file| file.change.path == path);
        if is_stepped_file {
            self.stepped = None;
        }
        self.rebuild(cx);
        if let Some(change) = stepped {
            self.stepped = self.item_of_change(path, &change);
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

    /// The item at `key` in `path`'s file, and whether it is that key's own: a
    /// row's key finds the fold hiding the row, a fold's the row a comment or
    /// the reader opened it at, and gone cards' what follows their row.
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
                    Content::Unread | Content::Notice(_) => Body::Notice,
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
    }

    fn stepped_file(&self) -> Option<&ChangedFile> {
        let item = self.items.get(self.stepped?)?;
        self.files.get(item.file())
    }

    /// The change last stepped to where it lies in `path`'s rows, to find it
    /// again in the rows its next read brings.
    fn stepped_change_in(&self, path: &str) -> Option<ChangeAnchor> {
        let (file, boxed) = self.stepped_box()?;
        let file = self
            .files
            .get(file)
            .filter(|file| file.change.path == path)?;
        let Content::Rows(rows) = &file.content else {
            return None;
        };
        let place = file
            .drawn_changes(self.shows_split)
            .iter()
            .position(|change| change.start == boxed.start)?;
        ChangeAnchor::of(&rows.unified, place)
    }

    /// Before files lose their rows to a hide or another scope.
    fn keep_stepped_change(&mut self) {
        let Some(path) = self.stepped_file().map(|file| file.change.path.clone()) else {
            return;
        };
        if let Some(change) = self.stepped_change_in(&path) {
            self.unread_change = Some((path, change));
        }
    }

    fn item_of_change(&self, path: &str, change: &ChangeAnchor) -> Option<usize> {
        let file = self.files.get(self.file_of(path)?)?;
        let Content::Rows(rows) = &file.content else {
            return None;
        };
        let place = change.place_in(&rows.unified)?;
        let row = file.drawn_changes(self.shows_split).get(place)?.start;
        let (item, is_own) = self.item_of(path, &ItemKey::Row(row))?;
        is_own.then_some(item)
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

    /// The file and rows of the change the arrows last stepped to, which the view boxes.
    pub(super) fn stepped_box(&self) -> Option<(usize, Range<usize>)> {
        let stop = change_at(&self.stops, self.stepped?)?;
        let first = self.items.get(stop.start)?;
        let last = self.items.get(stop.end.checked_sub(1)?)?;
        match (first, last) {
            (Item::Row { file, row: start }, Item::Row { row: end, .. }) => {
                Some((*file, *start..*end + 1))
            }
            _ => None,
        }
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

    /// How far `file`'s text scrolls sideways in a box `box_width` wide.
    fn sideways_limit(&self, file: usize, box_width: f32) -> f32 {
        self.files
            .get(file)
            .and_then(|file| self.column_cache.get(&file.change.path))
            .map_or(0.0, |measured| measured.furthest_offset_x(box_width))
    }

    /// `file`'s text scrolled sideways, held within its text where Unified
    /// narrowed it since.
    pub(super) fn offset_x(&self, file: usize, box_width: f32) -> f32 {
        let offset = self
            .files
            .get(file)
            .and_then(|file| self.offsets_x.get(&file.change.path))
            .copied()
            .unwrap_or(0.0);
        offset.min(self.sideways_limit(file, box_width))
    }

    /// A wheel event over `file`, true where its gesture moves sideways: the
    /// file's text moves, and the list must not.
    pub(super) fn wheel(
        &mut self,
        file: usize,
        event: &ScrollEvent,
        box_width: f32,
        row_height: f32,
        cx: &mut Context<AllChangesTab>,
    ) -> bool {
        let now = cx.background_executor().now();
        let Some(sideways) = self.wheel_axis.sideways_movement(event, row_height, now) else {
            self.note_scrolled();
            return false;
        };
        if self.scroll_sideways_by(-sideways, file, box_width) {
            cx.notify();
        }
        true
    }

    /// `file`'s text, right for a positive distance, stopping at either end;
    /// whether it moved.
    fn scroll_sideways_by(&mut self, distance: f32, file: usize, box_width: f32) -> bool {
        let Some(path) = self.files.get(file).map(|file| file.change.path.clone()) else {
            return false;
        };
        let was = self.offset_x(file, box_width);
        let offset = (was + distance).clamp(0.0, self.sideways_limit(file, box_width));
        if offset != was {
            self.offsets_x.insert(path, offset);
        }
        offset != was
    }

    /// Once the file's columns are measured, its text moved only as far as
    /// shows what was asked for.
    pub(super) fn show_text_sideways(&mut self, box_width: f32, window: &Window) {
        let Some((path, text)) = self.text_to_show.take() else {
            return;
        };
        let (Some(file), Some(measured)) = (self.file_of(&path), self.column_cache.get(&path))
        else {
            return;
        };
        let was = self.offset_x(file, box_width);
        let offset = measured.offset_x_showing(&text, was, box_width, window);
        self.scroll_sideways_by(offset - was, file, box_width);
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

    /// A step the list has not drawn since, its change not laid out, so a step
    /// from the top of the view would undo it.
    fn is_step_untaken(&self) -> bool {
        self.stepped.is_some_and(|stepped| {
            let awaited = self.awaited_place.as_ref();
            awaited.is_some_and(|awaited| awaited.item == stepped)
                && self.list.bounds_for_item(stepped).is_none()
        })
    }

    fn step_origin(&self) -> StepOrigin {
        if let Some(stepped) = self.stepped
            && self.is_step_untaken()
        {
            return StepOrigin::At(stepped);
        }
        let selected = self.drawn_selection().and_then(|(file, selection)| {
            let path = &self.files.get(file)?.change.path;
            let row = selection.row_to_step_from()?;
            let (item, is_own) = self.item_of(path, &ItemKey::Row(row))?;
            is_own.then_some(item)
        });
        step_origin(self.stepped, selected, &self.items_starting_in_view())
    }

    /// The items whose tops are in view.
    fn items_starting_in_view(&self) -> Range<usize> {
        let top = self.list.logical_scroll_top();
        let first = top.item_ix + usize::from(top.offset_in_item > px(0.0));
        let bottom = self.list.viewport_bounds().bottom();
        let count = (first..self.items.len())
            .map_while(|item| self.list.bounds_for_item(item))
            .take_while(|bounds| bounds.top() < bottom)
            .count();
        first..first + count
    }

    pub(super) fn step_ends(&self) -> (bool, bool) {
        let origin = self.step_origin();
        (
            step(&self.stops, origin, CycleDirection::Previous).is_some(),
            step(&self.stops, origin, CycleDirection::Next).is_some(),
        )
    }

    /// The arrows count from a stop only once it is laid out, so a step
    /// asked again before the list draws is refused rather than undone.
    pub(crate) fn refusal_to_step(&self, direction: CycleDirection) -> Option<BarRefusal> {
        if !self.has_listed {
            return Some(BarRefusal::NotRead);
        }
        if self.is_step_untaken() {
            return Some(BarRefusal::NotYetTaken);
        }
        refusal_past_the_ends(self.step_ends(), direction)
    }

    pub(crate) fn step_change(
        &mut self,
        direction: CycleDirection,
        cx: &mut Context<AllChangesTab>,
    ) {
        let Some(target) = step(&self.stops, self.step_origin(), direction) else {
            return;
        };
        self.stepped = Some(target);
        self.unread_change = None;
        self.go_to_item(target, Place::UnderContextRows, cx);
        cx.notify();
    }

    pub(super) fn has_change_to_step_to(&self) -> bool {
        !self.stops.is_empty()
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

/// What a file listed again shows, and whether it is owed a read. Rows a change
/// outdated stay until the new ones land, as the file may be away from the screen.
fn relisted(old: Content, is_same_change: bool, is_same_read: bool) -> (Content, bool) {
    match old {
        Content::Rows(rows) if is_same_read => (Content::Rows(rows), !is_same_change),
        Content::Notice(notice) if is_same_read && is_same_change => {
            (Content::Notice(notice), false)
        }
        Content::Unread | Content::Rows(_) | Content::Notice(_) => (Content::Unread, true),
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
    use super::*;
    use crate::find::FindBarReport;
    use multishell_daemon::ChangeKind;

    use super::super::all_changes_view::{HEADER_HEIGHT, SCROLL_BAR, rows_across};
    use super::super::bar_menu::{MENU_BUTTON_SIDE, menu_right_inset};
    use super::super::diff_view::row_height;
    use super::super::file_tab_view::BAR_HEIGHT;
    use super::super::wheel_axis::tests::swipe;
    use crate::components::scroll_bar::drag_thumb_for_test;

    fn appearance(cx: &mut App) {
        cx.set_global(crate::appearance::Appearance {
            theme: crate::theme::default_theme(),
            metrics: crate::metrics::Metrics::new(crate::metrics::DEFAULT_UI_FONT_SIZE),
            ui_font_family: crate::appearance::ui_font_family(cx),
        });
    }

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

    fn rows() -> Content {
        Content::Rows(Arc::new(FileRows::build(&[], false, false)))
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

    fn swipe_rows(moves: &[(f32, f32)], cx: &mut gpui::VisualTestContext) {
        swipe(gpui::point(px(300.0), px(150.0)), moves, cx);
    }

    fn wide_tab(
        cx: &mut gpui::TestAppContext,
    ) -> (gpui::Entity<AllChangesTab>, &mut gpui::VisualTestContext) {
        cx.update(appearance);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::from("/repo"), cx));
        view.update(cx, |view, cx| {
            view.files = wide_files(2);
            view.rebuild(cx);
        });
        cx.run_until_parked();
        (view, cx)
    }

    #[gpui::test]
    fn a_sideways_swipe_moves_only_that_files_text_and_not_the_list(cx: &mut gpui::TestAppContext) {
        let (view, cx) = wide_tab(cx);

        swipe_rows(&[(-40.0, -3.0), (-2.0, -9.0)], cx);

        view.read_with(cx, |view, _| {
            assert!(
                view.offsets_x
                    .get(&path(0))
                    .is_some_and(|offset| *offset > 0.0)
            );
            assert_eq!(view.offsets_x.get(&path(1)), None);
            assert_eq!(view.list.logical_scroll_top().item_ix, 0);
            assert_eq!(view.list.logical_scroll_top().offset_in_item, px(0.0));
        });
    }

    #[gpui::test]
    fn a_vertical_swipe_leaning_sideways_for_a_moment_moves_the_list_and_not_the_text(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = wide_tab(cx);

        swipe_rows(&[(-3.0, -40.0), (-9.0, -2.0)], cx);

        view.read_with(cx, |view, _| {
            assert_eq!(view.offsets_x.get(&path(0)), None);
            let top = view.list.logical_scroll_top();
            assert!(top.item_ix > 0 || top.offset_in_item > px(0.0));
        });
    }

    #[test]
    fn a_file_whose_change_moved_keeps_its_rows_until_its_owed_read_lands() {
        let (content, owes_read) = relisted(rows(), false, true);

        assert!(matches!(content, Content::Rows(_)));
        assert!(owes_read);
    }

    #[test]
    fn a_file_listed_unchanged_keeps_what_it_shows_and_owes_no_read() {
        let (content, owes_read) = relisted(Content::Notice(Notice::missing()), true, true);

        assert!(matches!(content, Content::Notice(_)));
        assert!(!owes_read);
    }

    #[test]
    fn a_file_listed_under_another_scope_or_base_is_read_again_from_nothing() {
        let (content, owes_read) = relisted(rows(), true, false);

        assert!(matches!(content, Content::Unread));
        assert!(owes_read);
    }

    #[gpui::test]
    fn only_the_files_the_list_lays_out_are_near_enough_to_read(cx: &mut gpui::TestAppContext) {
        cx.update(appearance);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::from("/repo"), cx));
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
        cx.update(appearance);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::from("/repo"), cx));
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

        cx.update(appearance);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::from("/repo"), cx));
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
        use crate::components::text_field;
        use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
        cx.update(|cx| {
            let bind = crate::app::bind_keys_in;
            let defaults = ShortcutOverrides::on(ShortcutPlatform::Mac);
            let shortcuts = super::super::shortcuts(&defaults);
            crate::app::bind_keys_in(super::super::KEY_CONTEXT, shortcuts, cx);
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
        cx.update(appearance);
        bind_tab_keys(cx);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::from("/repo"), cx));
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
        let (view, cx) = finding_tab(&[&["a needle", "none"], &["no", "needle", "Needle"]], cx);

        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("needle");
        cx.run_until_parked();

        let count = view.read_with(cx, |view, _| view.find.count().map(|it| it.label()));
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
        far.push("needle");
        let (view, cx) = finding_tab(&[&["needle"], &far, &filler], cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("needle");
        cx.run_until_parked();

        cx.simulate_keystrokes("cmd-g");
        cx.run_until_parked();

        view.read_with(cx, |view, _| {
            let item = view.find.selected_match().unwrap().row;
            let found = view.list.bounds_for_item(item).unwrap();
            let shown = view.list.viewport_bounds();
            assert!(found.top() > shown.top() && found.bottom() < shown.bottom());
        });
    }

    #[gpui::test]
    fn a_collapsed_files_lines_are_not_searched(cx: &mut gpui::TestAppContext) {
        let (view, cx) = finding_tab(&[&["needle"], &["needle", "needle"]], cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("needle");
        cx.run_until_parked();

        view.update(cx, |view, cx| view.toggle_collapsed(1, cx));

        let count = view.read_with(cx, |view, _| view.find.count().map(|it| it.label()));
        assert_eq!(count.as_deref(), Some("1/1"));
    }

    #[gpui::test]
    fn the_selected_match_stays_on_its_line_when_a_file_above_it_gains_rows(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = finding_tab(&[&["needle"], &["a needle"]], cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("needle");
        cx.simulate_keystrokes("cmd-g");
        cx.run_until_parked();

        view.update(cx, |view, cx| {
            view.land_file(
                &path(0),
                added_rows(&["needle", "needle", "needle"]),
                false,
                cx,
            );
        });

        assert_eq!(selected_place(&view, cx), Some((path(1), 0)));
        let count = view.read_with(cx, |view, _| view.find.count().map(|it| it.label()));
        assert_eq!(count.as_deref(), Some("4/4"));
    }

    #[gpui::test]
    fn closing_find_clears_its_matches(cx: &mut gpui::TestAppContext) {
        let (view, cx) = finding_tab(&[&["needle"]], cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("needle");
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
    fn a_helpers_find_is_counted_only_once_the_tab_in_front_has_listed(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = finding_tab(&[&["a needle"], &["needle"]], cx);
        let report =
            |cx: &mut gpui::VisualTestContext| view.read_with(cx, |view, _| view.find_bar_report());
        let refusal =
            |cx: &mut gpui::VisualTestContext| view.read_with(cx, |view, _| view.refusal_to_find());

        assert_eq!(refusal(cx), Some(BarRefusal::NotRead));
        view.update_in(cx, |view, window, cx| {
            view.show_find_text("needle", window, cx);
        });
        cx.run_until_parked();
        let uncounted = FindBarReport {
            text: "needle".to_owned(),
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

    fn clipboard_text(cx: &mut gpui::VisualTestContext) -> Option<String> {
        cx.read_from_clipboard().and_then(|item| item.text())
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
        land_by(paths, multishell_daemon::ChangesSince::Head, view, cx);
    }

    fn listing_order(since: multishell_daemon::ChangesSince) -> FileListingOrder {
        FileListingOrder {
            since,
            counting: multishell_daemon::StatusCounting::default(),
            lists_ignored: false,
        }
    }

    fn reading_order() -> FileReadOrder {
        FileReadOrder {
            since: multishell_daemon::ChangesSince::Head,
            algorithm: Default::default(),
        }
    }

    pub(super) fn since_branch(name: &str) -> multishell_daemon::ChangesSince {
        multishell_daemon::ChangesSince::BranchedFrom(name.to_owned())
    }

    pub(super) fn land_by(
        paths: &[String],
        since: multishell_daemon::ChangesSince,
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) {
        let listed = paths
            .iter()
            .map(|path| ListedChange {
                path: path.clone(),
                kind: ChangeKind::Modified,
                lines: Some((1, 1)),
            })
            .collect();
        let order = listing_order(since);
        view.update(cx, |view, cx| {
            view.land_list(listed, order, reading_order(), cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn the_file_at_the_top_stays_there_when_a_file_is_listed_above_it(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(appearance);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::from("/repo"), cx));
        let paths: Vec<String> = (1..30).map(path).collect();
        land(&paths, &view, cx);
        let second_header = view.read_with(cx, |view, _| view.header_of(&path(2)));
        view.update(cx, |view, cx| {
            view.list.scroll_to(ListOffset {
                item_ix: second_header.unwrap_or_default(),
                offset_in_item: px(0.0),
            });
            cx.notify();
        });
        cx.run_until_parked();

        land(&[vec![path(0)], paths].concat(), &view, cx);

        let top = view.read_with(cx, |view, _| view.list.logical_scroll_top().item_ix);
        let at_top = view.read_with(cx, |view, _| {
            view.items
                .get(top)
                .and_then(|item| view.files.get(item.file()))
                .map(|file| file.change.path.clone())
        });
        assert_eq!(at_top, Some(path(2)));
    }

    #[gpui::test]
    fn a_collapsed_file_on_screen_is_not_near_enough_to_read(cx: &mut gpui::TestAppContext) {
        cx.update(appearance);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::from("/repo"), cx));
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
    fn replaced_lines(count: u32) -> Content {
        use multishell_daemon::{DiffLine, LineKind};
        let removed = (1..=count)
            .map(|line| DiffLine::new(LineKind::Removed, Some(line), None, &format!("old {line}")));
        let added = (1..=count)
            .map(|line| DiffLine::new(LineKind::Added, None, Some(line), &format!("new {line}")));
        let lines: Vec<DiffLine> = removed.chain(added).collect();
        Content::Rows(Arc::new(FileRows::build(&lines, false, false)))
    }

    fn stepped_box(
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<(usize, Range<usize>)> {
        view.read_with(cx, |view, _| view.stepped_box())
    }

    fn step_down(view: &gpui::Entity<AllChangesTab>, cx: &mut gpui::VisualTestContext) {
        view.update(cx, |view, cx| view.step_change(CycleDirection::Next, cx));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_step_boxes_the_whole_change_it_lands_on(cx: &mut gpui::TestAppContext) {
        let (view, cx) = tab_of(vec![added_rows(&["a", "b"]), added_rows(&["c"])], cx);

        step_down(&view, cx);

        assert_eq!(stepped_box(&view, cx), Some((0, 0..2)));
    }

    #[gpui::test]
    fn the_box_stays_on_its_change_when_a_file_above_is_read_with_more_rows(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![added_rows(&["a"]), added_rows(&["c", "d"])], cx);
        step_down(&view, cx);
        step_down(&view, cx);

        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&["a", "b", "c"]), false, cx);
        });

        assert_eq!(stepped_box(&view, cx), Some((1, 0..2)));
    }

    #[gpui::test]
    fn the_box_stays_on_its_change_when_its_own_file_is_read_again_until_it_has_gone(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![added_rows(&["a"]), added_rows(&["c"])], cx);
        step_down(&view, cx);
        let land = |content, cx: &mut gpui::VisualTestContext| {
            view.update(cx, |view, cx| view.land_file(&path(0), content, false, cx));
            cx.run_until_parked();
            stepped_box(&view, cx)
        };

        assert_eq!(land(added_rows(&["a", "b"]), cx), Some((0, 0..2)));
        assert_eq!(land(Content::Notice(Notice::binary(3)), cx), None);
    }

    #[gpui::test]
    fn a_click_off_the_box_lets_it_go_and_the_next_step_counts_from_the_click(
        cx: &mut gpui::TestAppContext,
    ) {
        let contents = [&["a"][..], &["b"], &["c"]].map(added_rows).to_vec();
        let (view, cx) = tab_of(contents, cx);
        step_down(&view, cx);
        let (inside, outside) = (in_gutter(&view, 0, 0, cx), in_gutter(&view, 1, 0, cx));

        cx.simulate_click(inside, gpui::Modifiers::none());
        assert_eq!(stepped_box(&view, cx), Some((0, 0..1)));
        drag(outside, in_row_end(&view, 1, 0, cx), cx);
        assert_eq!(stepped_box(&view, cx), None);

        step_down(&view, cx);
        assert_eq!(stepped_box(&view, cx), Some((2, 0..1)));
    }

    fn in_row_end(
        view: &gpui::Entity<AllChangesTab>,
        file: usize,
        row: usize,
        cx: &mut gpui::VisualTestContext,
    ) -> WindowPoint {
        in_gutter(view, file, row, cx) + gpui::point(px(300.0), px(0.0))
    }

    #[gpui::test]
    fn a_step_lands_on_a_change_at_the_top_of_the_view_after_a_scroll_by_hand(
        cx: &mut gpui::TestAppContext,
    ) {
        let contents = (0..60).map(|_| added_rows(&["a"])).collect();
        let (view, cx) = tab_of(contents, cx);
        step_down(&view, cx);
        view.update(cx, |view, cx| {
            let item_ix = view.item_of(&path(30), &ItemKey::Row(0)).unwrap().0;
            view.list.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.0),
            });
            cx.notify();
        });
        cx.run_until_parked();

        step_down(&view, cx);

        assert_eq!(stepped_box(&view, cx), Some((30, 0..1)));
    }

    #[gpui::test]
    fn two_steps_before_a_draw_go_two_changes_on(cx: &mut gpui::TestAppContext) {
        let contents = (0..60).map(|_| added_rows(&["a"])).collect();
        let (view, cx) = tab_of(contents, cx);

        view.update(cx, |view, cx| {
            let item_ix = view.item_of(&path(30), &ItemKey::Row(0)).unwrap().0;
            view.list.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.0),
            });
            view.step_change(CycleDirection::Next, cx);
            view.step_change(CycleDirection::Next, cx);
        });

        assert_eq!(stepped_box(&view, cx), Some((31, 0..1)));
    }

    #[gpui::test]
    fn the_box_comes_back_with_its_rows_after_a_hide_or_another_scope(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![added_rows(&["a"]), added_rows(&["c"])], cx);
        step_down(&view, cx);
        step_down(&view, cx);
        assert_eq!(stepped_box(&view, cx), Some((1, 0..1)));

        view.update(cx, |view, cx| {
            view.is_in_front = true;
            view.set_in_front(false, cx);
            view.set_in_front(true, cx);
            view.set_in_front(false, cx);
            view.set_in_front(true, cx);
        });
        assert_eq!(stepped_box(&view, cx), None);
        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&["a"]), false, cx);
            view.land_file(&path(1), added_rows(&["c"]), false, cx);
        });
        assert_eq!(stepped_box(&view, cx), Some((1, 0..1)));

        land_by(&[path(0), path(1)], since_branch("main"), &view, cx);
        view.update(cx, |view, cx| {
            view.land_file(&path(1), added_rows(&["c"]), false, cx);
        });
        assert_eq!(stepped_box(&view, cx), Some((1, 0..1)));
    }

    #[gpui::test]
    fn the_bar_has_its_step_arrows_only_where_there_is_a_change_to_step_to(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![Content::Notice(Notice::binary(3))], cx);
        assert!(cx.debug_bounds("next-change").is_none());

        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&["a"]), false, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("next-change").is_some());

        view.update(cx, |view, cx| view.toggle_collapsed(0, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("next-change").is_none());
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
    fn a_file_past_the_row_cap_by_itself_shows_and_the_next_one_read_does_not(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![Content::Unread, Content::Unread], cx);
        let over_the_cap = vec![""; ROW_CAP + 1];

        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&over_the_cap), false, cx);
            view.land_file(&path(1), added_rows(&["a"]), false, cx);
        });

        view.read_with(cx, |view, _| {
            assert!(matches!(view.files[0].content, Content::Rows(_)));
            assert!(matches!(view.files[1].content, Content::Notice(_)));
        });
    }

    #[gpui::test]
    fn a_tab_is_found_by_a_tab_and_not_by_the_spaces_it_is_drawn_as(cx: &mut gpui::TestAppContext) {
        let (view, cx) = finding_tab(&[&["\tlet\tx", "    let"]], cx);
        let found = |text: &str, cx: &mut gpui::VisualTestContext| {
            view.update_in(cx, |view, window, cx| view.show_find_text(text, window, cx));
            let drawn = view.read_with(cx, |view, _| view.drawn_matches(0));
            let (matches, _) = drawn.unwrap();
            let places = matches.iter().map(|it| (it.row, it.range.clone()));
            places.collect::<Vec<_>>()
        };

        assert_eq!(found("\tlet", cx), [(0, 0..7)]);
        assert_eq!(found("    let", cx), [(1, 0..7)]);
    }

    fn refusal_to_step(
        direction: CycleDirection,
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<BarRefusal> {
        view.read_with(cx, |view, _| view.refusal_to_step(direction))
    }

    #[gpui::test]
    fn a_step_is_refused_until_the_list_lands_and_where_the_arrow_greys_out(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![added_rows(&["a"]), added_rows(&["b"])], cx);
        assert_eq!(
            refusal_to_step(CycleDirection::Next, &view, cx),
            Some(BarRefusal::NotRead)
        );
        view.update(cx, |view, _| view.has_listed = true);

        assert_eq!(refusal_to_step(CycleDirection::Next, &view, cx), None);
        step_down(&view, cx);
        step_down(&view, cx);
        assert_eq!(
            refusal_to_step(CycleDirection::Next, &view, cx),
            Some(BarRefusal::NoChangeThatWay)
        );
        assert_eq!(refusal_to_step(CycleDirection::Previous, &view, cx), None);
    }

    #[gpui::test]
    fn a_step_asked_before_the_last_one_is_drawn_is_refused_until_it_is(
        cx: &mut gpui::TestAppContext,
    ) {
        let contents = (0..202).map(|_| added_rows(&["a"])).collect();
        let (view, cx) = tab_of(contents, cx);
        view.update(cx, |view, cx| {
            view.has_listed = true;
            view.collapsed = (1..201).map(path).collect();
            view.rebuild(cx);
        });
        step_down(&view, cx);

        let refused_before_drawing = view.update(cx, |view, cx| {
            view.step_change(CycleDirection::Next, cx);
            view.refusal_to_step(CycleDirection::Previous)
        });

        assert_eq!(refused_before_drawing, Some(BarRefusal::NotYetTaken));
        cx.run_until_parked();
        assert_eq!(refusal_to_step(CycleDirection::Previous, &view, cx), None);
    }

    fn unread_tab(
        count: usize,
        cx: &mut gpui::TestAppContext,
    ) -> (gpui::Entity<AllChangesTab>, &mut gpui::VisualTestContext) {
        cx.update(appearance);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::from("/repo"), cx));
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
        use super::super::text_selection::{SelectedColumn, TextPoint, TextSelection};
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

    fn fail_branch_read(
        base: &str,
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) {
        let order = listing_order(since_branch(base));
        view.update(cx, |view, cx| {
            view.note_list_failed(order, reading_order(), cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_failed_branch_read_after_a_modified_list_empties_the_tab_and_is_said_for_its_base(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = unread_tab(0, cx);
        land(&[path(0)], &view, cx);

        fail_branch_read("refs/heads/main", &view, cx);

        view.read_with(cx, |view, _| {
            assert!(view.files.is_empty());
            let main = listing_order(since_branch("refs/heads/main"));
            let other = listing_order(since_branch("refs/heads/dev"));
            assert!(view.has_failed_read(Some(&main)));
            assert!(!view.has_failed_read(Some(&other)));
        });
    }

    #[gpui::test]
    fn a_failed_branch_read_again_keeps_the_files_that_base_listed(cx: &mut gpui::TestAppContext) {
        let (view, cx) = unread_tab(0, cx);
        land_by(&[path(0)], since_branch("refs/heads/main"), &view, cx);

        fail_branch_read("refs/heads/main", &view, cx);

        assert_eq!(view.read_with(cx, |view, _| view.files.len()), 1);
    }

    #[gpui::test]
    fn a_list_that_lands_lets_the_failed_read_go(cx: &mut gpui::TestAppContext) {
        let (view, cx) = unread_tab(0, cx);
        fail_branch_read("refs/heads/main", &view, cx);

        land_by(&[path(0)], since_branch("refs/heads/main"), &view, cx);

        let main = listing_order(since_branch("refs/heads/main"));
        assert!(!view.read_with(cx, |view, _| view.has_failed_read(Some(&main))));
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
