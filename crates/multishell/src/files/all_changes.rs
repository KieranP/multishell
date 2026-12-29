//! The All changes tab: every changed file of a worktree in the Changes list's
//! order, each read as a file tab reads it. See docs/design/files/all-changes-tab.md.

mod bar;
mod bar_menu;
pub(super) mod cards;
mod changed_file;
#[cfg(test)]
mod covered_window_tests;
mod empty_reason;
mod file_box;
mod file_header;
#[cfg(test)]
mod file_header_tests;
mod find;
mod folds;
mod gutter;
mod held_places;
mod item_geometry;
mod item_view;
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
mod view;

use std::collections::{HashMap, HashSet};
use std::ops::{Range, RangeInclusive};
use std::sync::Arc;

use bar_menu::OpenBarMenu;
use cards::holds_open;
pub(super) use changed_file::{ChangedFile, Content};
use find::{FileMatches, UnreadMatch};
use folds::stretches;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, ListAlignment, ListState, Subscription,
    Task, px,
};
use gutter::FileGutter;
use held_places::HeldPlaces;
pub(super) use items::Item;
use items::{Body, FileLayout, ItemIndex, items};
use multishell_core::model::tabs::AllChangesScroll;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{FileReadOrder, opens_as_image};
use multishell_git::FileListingOrder;

use super::bar_refusal::BarRefusal;
use super::diff::caret_movement::Caret;
use super::diff::change_anchor::ChangeAnchor;
use super::diff::find_matches::FindState;
use super::drag_selecting::SelectionPointer;
use super::file_changes::{FilesChanged, file_changes};
use super::file_reads::{is_split_chosen, read_order};
use super::live_views::LiveViews;
use super::read_pace::ReadPace;
use super::review::{PlacedCard, ReviewComposer};
use super::sideways_scroll::{MeasuredColumns, TextToShow};
use super::text_menu::TextMenu;
use super::wheel_axis::WheelAxisLock;
use crate::files_panel::changes_listing_order;
use crate::find::OpenFindField;
use crate::git_state::GitState;
use crate::git_state::line_counts::LineCounts;
use crate::review_comments::ReviewComments;
use crate::workspace::{WindowLooks, open_file_in_tab, reads_shown_tabs};
use crate::workspace_state::WorkspaceState;
pub(crate) use kept_place::all_changes_scrolls;
use listing::Listing;
use placement::AwaitedPlace;
use read_queue::ReadQueue;
use selection::FileSelection;
use top_file::StickyHeader;
#[cfg(test)]
pub(super) use view::SHOW_BRANCH_SELECTOR;

/// The pixels the list draws past the clip, so a scroll finds rows laid out.
const OVERDRAW: f32 = 400.0;

/// The file the Changes panel lights moved, or went.
pub(crate) struct LitFileMoved;

pub(crate) struct AllChangesTab {
    worktree: WorktreeId,
    is_in_front: bool,
    /// What the files shown were listed with, `None` while the tab is hidden.
    listed_with: Option<FileListingOrder>,
    read_with: Option<FileReadOrder>,
    listing: Option<Listing>,
    pub(super) has_listed: bool,
    /// The last listing failed for want of git.
    is_git_missing: bool,
    /// The Changes list shows changes, each a nested repository the tab leaves out.
    lists_only_nested_repositories: bool,
    /// The Branch listing that failed, said while it is still the one asked for.
    failed_branch_read: Option<FileListingOrder>,
    bar_menu: Option<OpenBarMenu>,
    is_list_owed: bool,
    list_pace: ReadPace,
    files: Vec<ChangedFile>,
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
    is_split_chosen: bool,
    /// As its group gave it at its last draw.
    width: f32,
    pub(super) items: Arc<Vec<Item>>,
    stops: Vec<Range<usize>>,
    pub(super) list: ListState,
    /// The stop the arrows last stepped to, by item.
    stepped: Option<usize>,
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
    column_cache: HashMap<String, MeasuredColumns>,
    find: FindState<ItemIndex>,
    find_field: Option<OpenFindField>,
    file_matches: HashMap<String, FileMatches>,
    /// The chosen match while its file's rows are away.
    unread_match: Option<UnreadMatch>,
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
    focus_handle: FocusHandle,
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
            cx.observe_global::<WindowLooks>(AllChangesTab::read_if_owed),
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
            is_split_chosen: false,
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
            unread_match: None,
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
        self.keep_found_match();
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
        self.is_in_front && reads_shown_tabs(cx)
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

    /// The tab at `path`'s header, expanded, once the list has it. A file changed no longer, though
    /// its row was still drawn, opens in its own tab.
    pub(crate) fn reveal(&mut self, path: &str, cx: &mut Context<AllChangesTab>) {
        let is_list_current = self.has_listed && self.listing.is_none() && !self.is_list_owed;
        if is_list_current && self.file_of(path).is_none() {
            return open_file_in_tab(&self.worktree, path, cx);
        }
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
        let is_split_chosen = is_split_chosen(cx);
        if is_split_chosen != self.is_split_chosen {
            self.switch_layout(is_split_chosen, cx);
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
            .filter_map(|file| file.content.rows())
            .map(|rows| rows.text_memory())
            .sum()
    }

    /// The files the list laid out in its last frame, bar collapsed ones: the
    /// only files read, as `near`.
    fn note_laid_out(&mut self, files: &[usize], cx: &mut Context<AllChangesTab>) {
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
    fn rebuild(&mut self, cx: &mut Context<AllChangesTab>) {
        let held = self.held_places();
        self.lay_out(held, cx);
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
                let is_held = |row| {
                    cards.iter().any(|card| holds_open(card, row)) || self.is_row_opened(file, row)
                };
                let (changes, body): (&[Range<usize>], Body) = match &file.content {
                    Content::Rows(rows) => {
                        let is_split = self.draws_split(rows);
                        let changes = rows.changes(is_split);
                        let count = rows.searched(is_split).len();
                        (changes, Body::Stretches(stretches(changes, count, is_held)))
                    }
                    Content::Unread | Content::Notice(_) | Content::PastRowCap => {
                        (&[], Body::Notice)
                    }
                };
                FileLayout {
                    is_collapsed: self.collapsed.contains(&file.change.path),
                    body,
                    changes,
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
        self.put_places_back(held, cx);
        self.note_lit_file(cx);
        cx.notify();
    }

    /// A scroll the user made: a Changes click's file is lit no longer, nor is
    /// the list still on its way anywhere.
    fn note_scrolled(&mut self) {
        self.lit_by_click = None;
        self.awaited_place = None;
        self.kept_place = None;
    }

    fn header_of(&self, path: &str) -> Option<usize> {
        let file = self.file_of(path)?;
        self.items
            .iter()
            .position(|item| *item == Item::Header { file })
    }

    fn is_collapsed(&self, path: &str) -> bool {
        self.collapsed.contains(path)
    }

    fn toggle_collapsed(&mut self, file: usize, cx: &mut Context<AllChangesTab>) {
        let Some(path) = self.path_of(file).map(str::to_owned) else {
            return;
        };
        if !self.collapsed.remove(&path) {
            self.kept_place.take_if(|kept| kept.path == path);
            self.collapsed.insert(path);
        }
        self.rebuild(cx);
    }

    fn refusal_to_act_on_rows(&self) -> Option<BarRefusal> {
        match (self.has_listed, self.is_git_missing) {
            (true, _) => None,
            (false, true) => Some(BarRefusal::GitNotFound),
            (false, false) => Some(BarRefusal::NotRead),
        }
    }

    /// What a file's header counts: its rows', or the Changes list's where it
    /// has none or a change since has outdated them.
    fn line_counts(&self, file: &ChangedFile) -> Option<LineCounts> {
        let path = &file.change.path;
        let is_outdated = self.read_queue.holds(path) || self.reads.contains_key(path);
        match &file.content {
            Content::Rows(rows) if !is_outdated => Some(rows.counts),
            _ => file.change.lines,
        }
    }

    fn counts(&self) -> LineCounts {
        self.files
            .iter()
            .filter_map(|file| self.line_counts(file))
            .sum()
    }
}

impl EventEmitter<LitFileMoved> for AllChangesTab {}

impl Focusable for AllChangesTab {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[cfg(test)]
pub(super) mod tests;
