//! The panel beside the tab area: the worktree in view's files, its changes,
//! and a search of its text. See Docs/design/files/panel.md.

mod ci_failure_text;
mod ci_history_rows;
mod ci_page;
mod ci_workflow_rows;
mod file_rows;
mod file_tree;
mod fitted_width;
mod footer_text;
mod handoff_slot;
mod listings;
mod merge_form;
mod merge_path_rows;
mod pane_toggle;
mod panel_header;
mod panel_width;
mod pull_request_page;
mod review_page;
mod review_rows;
mod row_menu;
mod search_page;
mod search_rows;
mod service_page;
mod worktree_panel;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, ListAlignment,
    ListState, Point, Role, ScrollHandle, Subscription, UniformListScrollHandle, Window, actions,
    div, prelude::*, px,
};
use multishell_core::model::review_comment::ReviewCommentId;
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_daemon::{
    ChangeKind, ChangesSince, Client, ClientError, FileListing, FileListingOrder, FolderEntry,
    FolderKind, RequestFailure, SessionExit, StatusCounting, TextSearchFailure, TextSearchQuery,
    TextSearchResults,
};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::app::log_error;
use crate::appearance::Appearance;
use crate::components::text_field::{TextField, TextFieldColors, TextFieldEvent};
use crate::detail_cover::ShownCover;
use crate::files::LineMatch;
use crate::git_state::{self, DefaultBranchSearch, FileMarksRead, GitState, default_branch_search};
use crate::handoff::handoff_state::HandoffState;
use crate::handoff::recipients::HandoffRecipient;
use crate::handoff::send_foot::{SendAsked, SendFoot};
use crate::hosts::Hosts;
use crate::review_comments::{ReviewComments, pending_count, pending_counts, review_offer};
use crate::services::{self, Services};
use crate::tabs::OpenPanes;
use crate::text_width::line_width_in;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::window_requests::MainWindow;
use crate::words::t;
use crate::workspace::worktree_in_view;
use crate::workspace_state::{WorkspaceState, change, saved_workspace};
use crate::worktrees::WorktreeStages;
use ci_page::CiPageState;
use file_rows::file_row_width;
use file_tree::{FileTreeChanges, FileTreeRow, FilesPage, TreeInputs, file_tree_rows};
use fitted_width::fitted_list_width;
use footer_text::ListingRead;
pub(crate) use listings::{ListedPage, files_listing, search_listing};
use merge_form::MergeFields;
use merge_path_rows::CollapsedLists;
pub(crate) use pane_toggle::PanelPage;
use pane_toggle::{OfferedPages, pane_toggled};
#[cfg(test)]
pub(crate) use panel_header::PANEL_TOGGLE_SELECTOR;
pub(crate) use panel_header::files_panel_toggle;
pub(crate) use panel_width::{INITIAL_PANEL_WIDTH, MINIMUM_PANEL_WIDTH, panel_width_range};
use review_rows::ReviewRows;
use row_menu::RowMenu;
use search_rows::{HitId, changed_span, stepped_hit};
pub(crate) use worktree_panel::SearchAnswer;
pub(crate) use worktree_panel::SearchFailure;
use worktree_panel::{
    BuiltRows, LandedListing, ListingKey, WorktreePanel, is_own_repository, opened_ignored_folders,
    opened_repositories,
};

actions!(files_panel, [SelectNextHit, SelectPreviousHit]);

/// Where Up and Down step the Search page's selection from its field.
pub(crate) const SEARCH_KEY_CONTEXT: &str = "FilesPanelSearch";
/// How long typing pauses before git searches, as the Swift app waited.
const SEARCH_PAUSE: Duration = Duration::from_millis(150);
const LIST_SIDE_INSET: f32 = 6.0;
const LIST_BOTTOM_INSET: f32 = 8.0;
const FIELD_TOP_INSET: f32 = 8.0;
const FIELD_BOTTOM_INSET: f32 = 6.0;
/// How far past the Search page's edges its rows are laid out, so a step
/// from the field scrolls to a row whose height is known.
const SEARCH_LIST_OVERDRAW: f32 = 200.0;

/// What a click on a file asks of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileOpening {
    pub(crate) worktree: WorktreeId,
    pub(crate) path: String,
    pub(crate) line: Option<usize>,
    /// What the Search page found first on the line.
    pub(crate) found: Option<LineMatch>,
    /// The Changes page opens the file's diff.
    pub(crate) page: PanelPage,
}

pub(crate) enum FilesPanelEvent {
    OpenFile(FileOpening),
    /// A click on the Review page's row.
    ShowComment {
        worktree: WorktreeId,
        comment: ReviewCommentId,
    },
    /// The Review page's Send.
    SendReview(HandoffRecipient),
    /// The pull request page's.
    SendPullRequestFeedback(HandoffRecipient),
    /// The CI page's.
    SendCiFailures(HandoffRecipient),
}

pub(crate) struct FilesPanel {
    /// The worktree in view, whether the panel shows or not, as the helper's
    /// search reaches it shut.
    worktree: Option<WorktreeId>,
    worktrees: HashMap<WorktreeId, WorktreePanel>,
    filter_field: Entity<TextField>,
    search_field: Entity<TextField>,
    paths_field: Entity<TextField>,
    focus_handle: FocusHandle,
    list_scroll: UniformListScrollHandle,
    /// The Search page's rows differ in height, which a uniform list cannot draw.
    search_list: ListState,
    /// Whether each row the list was last told of is a line, not a file.
    search_row_kinds: Vec<bool>,
    pull_request_scroll: ScrollHandle,
    collapsed_lists: CollapsedLists,
    ci_page: CiPageState,
    ci_foot: Entity<SendFoot>,
    merge_fields: MergeFields,
    feedback_foot: Entity<SendFoot>,
    review_scroll: ScrollHandle,
    review_rows: Entity<ReviewRows>,
    review_foot: Entity<SendFoot>,
    /// The helper's searches, each answered when its query lands.
    search_waiters: Vec<SearchWaiter>,
    /// Each worktree's file whose tab is in front, its row lit.
    shown_files: HashMap<WorktreeId, String>,
    row_menu: Option<RowMenu>,
    width: f32,
    _subscriptions: Vec<Subscription>,
}

struct SearchWaiter {
    worktree: WorktreeId,
    query: TextSearchQuery,
    landed: oneshot::Sender<SearchAnswer>,
}

impl EventEmitter<FilesPanelEvent> for FilesPanel {}

impl Focusable for FilesPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl FilesPanel {
    pub(crate) fn new(
        panes: Entity<OpenPanes>,
        window: &mut Window,
        cx: &mut Context<FilesPanel>,
    ) -> FilesPanel {
        let colors = field_colors(cx.global::<Appearance>().theme);
        let mut field = |placeholder: String, cx: &mut Context<FilesPanel>| {
            cx.new(|cx| TextField::new(colors, window, cx).with_placeholder(placeholder.into()))
        };
        let filter_field = field(t!("files-panel-filter"), cx);
        let search_field = field(t!("search-page-field"), cx);
        let paths_field = field(t!("search-page-paths"), cx);
        let panel = cx.weak_entity();
        let review_rows = cx.new(|_| ReviewRows::new(panel));
        let mut foot = |page, offer_in| {
            let panes = panes.clone();
            cx.new(|cx| SendFoot::new(page, offer_in, panes, cx))
        };
        let review_foot = foot(PanelPage::Review, review_offer);
        let feedback_foot = foot(PanelPage::PullRequest, services::feedback_offer);
        let ci_foot = foot(PanelPage::CiRuns, services::ci_failures_offer);
        let subscriptions = vec![
            cx.subscribe(&review_foot, |_, _, SendAsked(recipient), cx| {
                cx.emit(FilesPanelEvent::SendReview(recipient.clone()));
            }),
            cx.subscribe(&feedback_foot, |_, _, SendAsked(recipient), cx| {
                cx.emit(FilesPanelEvent::SendPullRequestFeedback(recipient.clone()));
            }),
            cx.subscribe(&ci_foot, |_, _, SendAsked(recipient), cx| {
                cx.emit(FilesPanelEvent::SendCiFailures(recipient.clone()));
            }),
            cx.observe_global::<HandoffState>(|_, cx| cx.notify()),
            cx.subscribe(&filter_field, |panel, field, event, cx| match event {
                TextFieldEvent::Changed(_) => panel.follow_filter_field(cx),
                TextFieldEvent::Cancel => field.update(cx, TextField::clear),
                TextFieldEvent::Commit(_) => {}
            }),
            cx.subscribe(&search_field, |panel, field, event, cx| match event {
                TextFieldEvent::Changed(text) => {
                    let text = text.clone();
                    panel.edit_query(|query| query.text = text, cx);
                }
                TextFieldEvent::Commit(_) => panel.open_chosen_hit(cx),
                TextFieldEvent::Cancel => field.update(cx, TextField::clear),
            }),
            cx.subscribe(&paths_field, |panel, field, event, cx| match event {
                TextFieldEvent::Changed(text) => {
                    let text = text.clone();
                    panel.edit_query(|query| query.paths = text, cx);
                }
                TextFieldEvent::Cancel => field.update(cx, TextField::clear),
                TextFieldEvent::Commit(_) => {}
            }),
            cx.observe_global::<WorkspaceState>(FilesPanel::settle),
            cx.observe_global::<GitState>(FilesPanel::settle),
            cx.observe_global::<FileMarksRead>(FilesPanel::read_what_moved),
            cx.observe_global::<WorktreeStages>(FilesPanel::settle),
            cx.observe_global::<ShownCover>(FilesPanel::settle),
            cx.observe_global::<Services>(FilesPanel::settle),
            cx.observe_global::<ReviewComments>(FilesPanel::redraw_with_review_rows),
        ];
        cx.defer_in(window, |panel, _, cx| panel.settle(cx));
        FilesPanel {
            worktree: None,
            worktrees: HashMap::new(),
            filter_field,
            search_field,
            paths_field,
            focus_handle: cx.focus_handle(),
            list_scroll: UniformListScrollHandle::new(),
            search_list: ListState::new(0, ListAlignment::Top, px(SEARCH_LIST_OVERDRAW)),
            search_row_kinds: Vec::new(),
            pull_request_scroll: ScrollHandle::new(),
            collapsed_lists: CollapsedLists::default(),
            ci_page: CiPageState::default(),
            ci_foot,
            merge_fields: MergeFields::new(window, cx),
            feedback_foot,
            review_scroll: ScrollHandle::new(),
            review_rows,
            review_foot,
            search_waiters: Vec::new(),
            shown_files: HashMap::new(),
            row_menu: None,
            width: INITIAL_PANEL_WIDTH,
            _subscriptions: subscriptions,
        }
    }

    #[cfg(test)]
    pub(crate) fn review_foot_for_test(&self) -> Entity<SendFoot> {
        self.review_foot.clone()
    }

    #[cfg(test)]
    pub(crate) fn review_rows_drawn_for_test(&self, cx: &App) -> usize {
        self.review_rows.read(cx).draw_count
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    pub(crate) fn worktree(&self) -> Option<&WorktreeId> {
        self.worktree.as_ref()
    }

    /// The file whose tab is in front of the worktree's focused group, or at
    /// the top of its All changes tab in front; `None` for any other tab.
    pub(crate) fn set_shown_file(
        &mut self,
        worktree: WorktreeId,
        path: Option<String>,
        cx: &mut Context<FilesPanel>,
    ) {
        if self.shown_files.get(&worktree) == path.as_ref() {
            return;
        }
        match path {
            Some(path) => self.shown_files.insert(worktree, path),
            None => self.shown_files.remove(&worktree),
        };
        cx.notify();
    }

    /// What a double-click on the panel's edge sets its width to: the rows'
    /// fit on Files and Changes, and the first width on the pages whose text is cut.
    pub(crate) fn fitted_width(&mut self, window: &Window, cx: &App) -> f32 {
        let page = Self::shown_page(cx).unwrap_or(PanelPage::Files);
        if !page.lists_files() {
            return INITIAL_PANEL_WIDTH;
        }
        let rows = self.rows(page, cx);
        let appearance = cx.global::<Appearance>();
        let metrics = appearance.metrics;
        let width_of = line_width_in(window, appearance.ui_font_family.clone());
        let pending = self.worktree.as_ref().map(|it| pending_counts(it, cx));
        let pending = pending.unwrap_or_default();
        fitted_list_width(&rows, &pending, |row| {
            file_row_width(row, row.pending_comments(&pending), metrics, &width_of)
        })
    }

    pub(crate) fn shown_file(&self) -> Option<&str> {
        self.shown_files
            .get(self.worktree.as_ref()?)
            .map(String::as_str)
    }

    /// Follows the worktree in view and the settings, and reads what they
    /// left out of date.
    fn settle(&mut self, cx: &mut Context<FilesPanel>) {
        if let Some(workspace) = saved_workspace(cx) {
            self.worktrees
                .retain(|id, _| workspace.worktree(id).is_some());
            self.search_waiters
                .retain(|waiter| workspace.worktree(&waiter.worktree).is_some());
        }
        let in_view = worktree_in_view(cx).cloned();
        if in_view != self.worktree {
            if let Some(left) = self
                .worktree
                .as_ref()
                .and_then(|it| self.worktrees.get_mut(it))
            {
                left.forget_listing();
            }
            self.worktree = in_view;
            self.row_menu = None;
            self.search_list.reset(0);
            self.search_row_kinds.clear();
            self.pull_request_scroll.set_offset(Point::default());
            self.ci_page.begin_another_worktree(cx);
            self.review_scroll.set_offset(Point::default());
            self.fill_fields(cx);
        }
        let shown_page = FilesPanel::shown_page(cx);
        if shown_page != Some(PanelPage::PullRequest) {
            self.collapsed_lists = CollapsedLists::default();
        }
        self.ci_page
            .follow(shown_page == Some(PanelPage::CiRuns), cx);
        self.read_what_moved(cx);
        let colors = field_colors(cx.global::<Appearance>().theme);
        for field in [&self.filter_field, &self.search_field, &self.paths_field] {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        self.redraw_with_review_rows(cx);
    }

    fn read_what_moved(&mut self, cx: &mut Context<FilesPanel>) {
        self.read_if_stale(cx);
        self.search_again_if_stale(cx);
    }

    /// The Review page's rows are drawn again only when told to be.
    fn redraw_with_review_rows(&mut self, cx: &mut Context<FilesPanel>) {
        self.review_rows.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    /// The fields show the worktree in view's filter and query.
    fn fill_fields(&mut self, cx: &mut Context<FilesPanel>) {
        let (filter, query) = match self.shown_state() {
            Some(state) => (state.filter.clone(), state.search.query.clone()),
            None => (String::new(), TextSearchQuery::default()),
        };
        self.filter_field
            .update(cx, |field, cx| field.start_over_with(&filter, cx));
        self.search_field
            .update(cx, |field, cx| field.start_over_with(&query.text, cx));
        self.paths_field
            .update(cx, |field, cx| field.start_over_with(&query.paths, cx));
    }

    fn shown_state(&self) -> Option<&WorktreePanel> {
        self.worktrees.get(self.worktree.as_ref()?)
    }

    fn shown_state_mut(&mut self) -> Option<(WorktreeId, &mut WorktreePanel)> {
        let worktree = self.worktree.clone()?;
        let state = self.worktrees.entry(worktree.clone()).or_default();
        Some((worktree, state))
    }

    /// The page the panel shows, `None` while it is shut.
    fn shown_page(cx: &App) -> Option<PanelPage> {
        let workspace = saved_workspace(cx)?;
        workspace.shows_files_panel.then(|| saved_page(cx))
    }

    /// Reads the shown list where what it was read for has moved.
    fn read_if_stale(&mut self, cx: &mut Context<FilesPanel>) {
        let Some(page) = Self::shown_page(cx) else {
            return;
        };
        if !page.lists_files() {
            return;
        }
        let Some((worktree, _)) = self.shown_state_mut() else {
            return;
        };
        let Some(key) = listing_key(&worktree, page, cx) else {
            return;
        };
        let client = client_of(&worktree, cx);
        let Some((_, state)) = self.shown_state_mut() else {
            return;
        };
        if state.listed_key.as_ref() == Some(&key) {
            return;
        }
        let Some(client) = client else {
            return;
        };
        let reading = client.list_files(worktree.clone(), key.order.clone());
        let since = key.order.since.clone();
        state.listed_key = Some(key);
        state.reading = Some(cx.spawn(async move |panel, cx| {
            let read = reading.await;
            let _gone = panel.update(cx, |panel, cx| {
                panel.land_listing(&worktree, since, read, cx);
            });
        }));
        cx.notify();
    }

    fn land_listing(
        &mut self,
        worktree: &WorktreeId,
        since: ChangesSince,
        read: Result<FileListing, ClientError>,
        cx: &mut Context<FilesPanel>,
    ) {
        let Some(state) = self.worktrees.get_mut(worktree) else {
            return;
        };
        state.reading = None;
        state.built_rows = None;
        match read {
            Ok(listing) => {
                state.failed_since = None;
                let opened = opened_ignored_folders(&state.expanded, &listing.ignored);
                let repositories = opened_repositories(&state.expanded, &listing, None);
                state
                    .read_folders
                    .retain(|folder, _| opened.contains(folder));
                state.listing = Some(LandedListing::new(listing, since));
                for folder in opened {
                    self.read_folder(worktree.clone(), folder, cx);
                }
                for folder in repositories {
                    self.read_repository(worktree.clone(), folder, cx);
                }
            }
            Err(error) => {
                log_error("listing a worktree's files", &error);
                state.failed_since = Some(since);
                state.listed_key = None;
            }
        }
        cx.notify();
    }

    /// One level of an ignored folder, which git lists as a single entry.
    fn read_folder(&mut self, worktree: WorktreeId, folder: String, cx: &mut Context<FilesPanel>) {
        let Some(client) = client_of(&worktree, cx) else {
            return;
        };
        let reading = client.read_folder(worktree.clone(), folder.clone());
        cx.spawn(async move |panel, cx| {
            let read = reading.await;
            let _gone = panel.update(cx, |panel, cx| {
                panel.land_folder(&worktree, folder, read, cx);
            });
        })
        .detach();
    }

    fn land_folder(
        &mut self,
        worktree: &WorktreeId,
        folder: String,
        read: Result<Vec<FolderEntry>, ClientError>,
        cx: &mut Context<FilesPanel>,
    ) {
        let Some(state) = self.worktrees.get_mut(worktree) else {
            return;
        };
        match read {
            Ok(entries) => {
                state.read_folders.insert(folder, entries);
                state.built_rows = None;
                cx.notify();
            }
            Err(error) => log_error("reading an ignored folder", &error),
        }
    }

    /// A submodule or nested clone as it opens: its own files and changes, or
    /// none where nobody initialised it.
    fn read_repository(
        &mut self,
        worktree: WorktreeId,
        folder: String,
        cx: &mut Context<FilesPanel>,
    ) {
        let (Some(client), Some(key)) = (
            client_of(&worktree, cx),
            listing_key(&worktree, PanelPage::Files, cx),
        ) else {
            return;
        };
        let order = FileListingOrder {
            lists_ignored: false,
            ..key.order
        };
        let top = worktree.join(&folder);
        cx.spawn(async move |panel, cx| {
            let read = match client.folder_kind(top.clone()).await {
                Ok(FolderKind::Repository { main_worktree })
                    if is_own_repository(&main_worktree, &worktree, &folder) =>
                {
                    client.list_files(top, order).await
                }
                Ok(_) => Ok(FileListing::default()),
                Err(error) => Err(error),
            };
            let _gone = panel.update(cx, |panel, cx| {
                panel.land_repository(&worktree, folder, read, cx);
            });
        })
        .detach();
    }

    fn land_repository(
        &mut self,
        worktree: &WorktreeId,
        folder: String,
        read: Result<FileListing, ClientError>,
        cx: &mut Context<FilesPanel>,
    ) {
        let Some(state) = self.worktrees.get_mut(worktree) else {
            return;
        };
        match read {
            Ok(listing) => {
                let nested = opened_repositories(&state.expanded, &listing, Some(&folder));
                state.read_repositories.insert(folder, listing);
                state.built_rows = None;
                for folder in nested {
                    self.read_repository(worktree.clone(), folder, cx);
                }
                cx.notify();
            }
            Err(error) => log_error("listing a submodule's files", &error),
        }
    }

    /// The shown page's rows, built again only after what they come from moved.
    pub(crate) fn rows(&mut self, page: PanelPage, cx: &App) -> Rc<Vec<FileTreeRow>> {
        let Some(worktree) = self.worktree.clone() else {
            return Rc::default();
        };
        let lists_ignored = saved_workspace(cx).is_some_and(|it| it.shows_ignored_files);
        let since = counted_since(&worktree, page, cx);
        let state = self.worktrees.entry(worktree).or_default();
        if let Some(built) = &state.built_rows
            && (built.page, &built.since) == (page, &since)
        {
            return built.rows.clone();
        }
        let is_counted_so = |it: &LandedListing| Some(&it.since) == since.as_ref();
        let landed = state.listing.as_ref();
        let rows = Rc::new(match landed {
            Some(landed) if page != PanelPage::Changes || is_counted_so(landed) => {
                let (no_folders, no_changes) = (HashMap::new(), FileTreeChanges::default());
                file_tree_rows(&TreeInputs {
                    listing: &landed.files,
                    changes: match is_counted_so(landed) {
                        true => &landed.changes,
                        false => &no_changes,
                    },
                    page: match page {
                        PanelPage::Changes => FilesPage::Changes,
                        _ => FilesPage::Files,
                    },
                    expanded: &state.expanded,
                    collapsed: &state.collapsed,
                    filter: &state.filter,
                    read_folders: if lists_ignored {
                        &state.read_folders
                    } else {
                        &no_folders
                    },
                    read_repositories: &state.read_repositories,
                })
            }
            _ => Vec::new(),
        });
        state.built_rows = Some(BuiltRows {
            page,
            since,
            rows: rows.clone(),
        });
        rows
    }

    fn clear_filter_of(&mut self, worktree: &WorktreeId, cx: &mut Context<FilesPanel>) {
        if self.worktree.as_ref() == Some(worktree) {
            self.set_filter("", cx);
        } else if let Some(state) = self.worktrees.get_mut(worktree) {
            state.filter.clear();
            state.built_rows = None;
        }
    }

    /// Reads the field, not the change it reported: `set_filter` writes the field,
    /// so two queued changes each written back would undo each other for ever.
    fn follow_filter_field(&mut self, cx: &mut Context<FilesPanel>) {
        let text = self.filter_field.read(cx).text().to_owned();
        self.set_filter(&text, cx);
    }

    pub(crate) fn set_filter(&mut self, text: &str, cx: &mut Context<FilesPanel>) {
        let Some((_, state)) = self.shown_state_mut() else {
            return;
        };
        if state.filter == text {
            return;
        }
        state.filter = text.to_owned();
        state.built_rows = None;
        self.filter_field
            .update(cx, |field, cx| field.set_text(text, cx));
        cx.notify();
    }

    /// Opens or shuts a folder row as its chevron does; an ignored folder is
    /// read from disk each time it opens, its last rows shown meanwhile.
    fn toggle_folder(&mut self, row: &FileTreeRow, page: PanelPage, cx: &mut Context<FilesPanel>) {
        let Some((worktree, state)) = self.shown_state_mut() else {
            return;
        };
        let path = row.path.clone();
        state.built_rows = None;
        match page {
            PanelPage::Changes => {
                if !state.collapsed.remove(&path) {
                    state.collapsed.insert(path);
                }
            }
            _ => {
                if !state.expanded.remove(&path) {
                    state.expanded.insert(path.clone());
                    if row.is_repository {
                        self.read_repository(worktree.clone(), path.clone(), cx);
                    }
                    if row.is_ignored {
                        self.read_folder(worktree, path, cx);
                    }
                }
            }
        }
        cx.notify();
    }

    /// The helper's `files expand` and `collapse`; `false` where no folder row
    /// has the path.
    pub(crate) fn set_folder_expanded(
        &mut self,
        path: &str,
        expanded: bool,
        cx: &mut Context<FilesPanel>,
    ) -> bool {
        let Some(page) = Self::shown_page(cx) else {
            return false;
        };
        let rows = self.rows(page, cx);
        let Some(row) = rows.iter().find(|row| row.is_folder && row.path == path) else {
            return false;
        };
        if row.is_expanded != expanded {
            self.toggle_folder(row, page, cx);
        }
        true
    }

    fn click_row(&mut self, row: &FileTreeRow, page: PanelPage, cx: &mut Context<FilesPanel>) {
        if row.is_folder {
            self.toggle_folder(row, page, cx);
            return;
        }
        let Some(worktree) = self.worktree.clone() else {
            return;
        };
        if row.is_openable {
            cx.emit(FilesPanelEvent::OpenFile(FileOpening {
                worktree,
                path: row.path.clone(),
                line: None,
                found: None,
                page,
            }));
        }
    }

    pub(crate) fn is_reading(&self, page: PanelPage, cx: &App) -> bool {
        match self.listing_read(page, cx) {
            ListingRead::Unread => true,
            ListingRead::NoBase => false,
            ListingRead::Failed | ListingRead::Read(..) => self
                .shown_state()
                .is_some_and(|state| state.reading.is_some()),
        }
    }

    fn listing_read(&self, page: PanelPage, cx: &App) -> ListingRead<'_> {
        let (Some(worktree), Some(state)) = (&self.worktree, self.shown_state()) else {
            return ListingRead::Unread;
        };
        let Some(since) = counted_since(worktree, page, cx) else {
            return match has_no_base(worktree, cx) {
                true => ListingRead::NoBase,
                false => ListingRead::Unread,
            };
        };
        if state.failed_since.as_ref() == Some(&since) {
            return ListingRead::Failed;
        }
        match &state.listing {
            Some(landed) if landed.since == since => {
                ListingRead::Read(&landed.files, &landed.changes)
            }
            _ => ListingRead::Unread,
        }
    }

    pub(crate) fn filter(&self) -> &str {
        self.shown_state().map_or("", |state| state.filter.as_str())
    }

    fn edit_query(
        &mut self,
        edit: impl FnOnce(&mut TextSearchQuery),
        cx: &mut Context<FilesPanel>,
    ) {
        let Some((worktree, state)) = self.shown_state_mut() else {
            return;
        };
        let mut query = state.search.query.clone();
        edit(&mut query);
        if query == state.search.query {
            return;
        }
        self.set_query(worktree, query, SEARCH_PAUSE, cx);
    }

    fn set_query(
        &mut self,
        worktree: WorktreeId,
        query: TextSearchQuery,
        pause: Duration,
        cx: &mut Context<FilesPanel>,
    ) {
        self.search_waiters
            .retain(|waiter| waiter.worktree != worktree || waiter.query == query);
        self.worktrees
            .entry(worktree.clone())
            .or_default()
            .search
            .query = query;
        self.search(worktree, pause, cx);
    }

    /// The helper's `files search` on the worktree in view: the receiver gets
    /// git's answer, or is dropped where the search was.
    pub(crate) fn search_now(
        &mut self,
        query: TextSearchQuery,
        cx: &mut Context<FilesPanel>,
    ) -> Option<(WorktreeId, oneshot::Receiver<SearchAnswer>)> {
        let worktree = self.worktree.clone()?;
        self.search_field
            .update(cx, |field, cx| field.set_text(&query.text, cx));
        self.paths_field
            .update(cx, |field, cx| field.set_text(&query.paths, cx));
        let (landed, waiting) = oneshot::channel();
        self.search_waiters.push(SearchWaiter {
            worktree: worktree.clone(),
            query: query.clone(),
            landed,
        });
        self.set_query(worktree.clone(), query, Duration::ZERO, cx);
        Some((worktree, waiting))
    }

    /// Stops any search of the worktree under way and starts its query's,
    /// after `pause`; the rows shown stay until it lands.
    fn search(&mut self, worktree: WorktreeId, pause: Duration, cx: &mut Context<FilesPanel>) {
        let client = client_of(&worktree, cx);
        let marks = git_state::file_marks_of(&worktree, cx);
        let search = &mut self.worktrees.entry(worktree.clone()).or_default().search;
        search.pending = None;
        if let (Some(operation), Some(client)) = (search.running.take(), &client) {
            let stopping = client.stop_operation(operation);
            cx.background_spawn(async move {
                if let Err(error) = stopping.await {
                    log_error("stopping a text search", &error);
                }
            })
            .detach();
        }
        let query = search.query.clone();
        if query.is_empty() {
            search.answered = None;
            search.collapsed.clear();
            search.selected = None;
            search.opens_on_landing = false;
            self.search_waiters
                .retain(|waiter| waiter.worktree != worktree);
            cx.notify();
            return;
        }
        let Some(client) = client else {
            let failure = SearchFailure::Said(ClientError::Disconnected.to_string());
            self.land_search(&worktree, query, Err(failure), cx);
            return;
        };
        let operation = Uuid::new_v4();
        search.running = Some(operation);
        search.searched_marks = Some(marks);
        search.pending = Some(cx.spawn(async move |panel, cx| {
            if !pause.is_zero() {
                cx.background_executor().timer(pause).await;
            }
            let found = client
                .search_text(operation, worktree.clone(), query.clone())
                .await;
            let _gone = panel.update(cx, |panel, cx| {
                let Some(state) = panel.worktrees.get_mut(&worktree) else {
                    return;
                };
                if state.search.running != Some(operation) {
                    return;
                }
                state.search.running = None;
                match search_answer(found) {
                    Some(answer) => panel.land_search(&worktree, query, answer, cx),
                    None => state.search.opens_on_landing = false,
                }
                panel.search_again_if_stale(cx);
            });
        }));
        cx.notify();
    }

    fn land_search(
        &mut self,
        worktree: &WorktreeId,
        query: TextSearchQuery,
        answer: SearchAnswer,
        cx: &mut Context<FilesPanel>,
    ) {
        let search = &mut self.worktrees.entry(worktree.clone()).or_default().search;
        if search.answered_query() != Some(&query) {
            search.collapsed.clear();
            search.selected = None;
        }
        let (landed, waiting) = std::mem::take(&mut self.search_waiters)
            .into_iter()
            .partition(|waiter| waiter.worktree == *worktree && waiter.query == query);
        self.search_waiters = waiting;
        for waiter in landed {
            let _left = waiter.landed.send(answer.clone());
        }
        search.answered = Some((query, answer));
        if std::mem::take(&mut search.opens_on_landing)
            && let Some(hit) = search.chosen_hit()
        {
            self.open_hit(worktree.clone(), hit, cx);
        }
        cx.notify();
    }

    /// Searches the worktree in view again where its files moved since, once
    /// its page shows.
    fn search_again_if_stale(&mut self, cx: &mut Context<FilesPanel>) {
        if Self::shown_page(cx) != Some(PanelPage::Search) {
            return;
        }
        let Some(worktree) = self.worktree.clone() else {
            return;
        };
        let marks = git_state::file_marks_of(&worktree, cx);
        let Some(state) = self.worktrees.get(&worktree) else {
            return;
        };
        let search = &state.search;
        if search.query.is_empty() || search.is_searching() || search.searched_marks == Some(marks)
        {
            return;
        }
        self.search(worktree, Duration::ZERO, cx);
    }

    fn toggle_search_file(&mut self, path: &str, cx: &mut Context<FilesPanel>) {
        let Some((_, state)) = self.shown_state_mut() else {
            return;
        };
        let collapsed = &mut state.search.collapsed;
        if !collapsed.remove(path) {
            collapsed.insert(path.to_owned());
        }
        cx.notify();
    }

    fn step_hit(&mut self, is_down: bool, cx: &mut Context<FilesPanel>) {
        let Some((_, state)) = self.shown_state_mut() else {
            return;
        };
        let search = &mut state.search;
        let Some(results) = search.results() else {
            return;
        };
        let lines: Vec<(HitId, bool)> = results
            .files
            .iter()
            .flat_map(|file| {
                let is_shown = !search.collapsed.contains(&file.path);
                file.hits.iter().map(move |hit| {
                    let id = HitId {
                        path: file.path.clone(),
                        line: hit.line,
                    };
                    (id, is_shown)
                })
            })
            .collect();
        let Some(stepped) = stepped_hit(&lines, search.selected.as_ref(), is_down) else {
            return;
        };
        let rows = search_rows::search_rows(results, &search.collapsed, Some(&stepped));
        let index = rows.iter().position(|row| {
            matches!(
                row,
                search_rows::SearchRow::Hit {
                    is_selected: true,
                    ..
                }
            )
        });
        search.selected = Some(stepped);
        if let Some(index) = index {
            self.search_list.scroll_to_reveal_item(index);
        }
        cx.notify();
    }

    /// Tells the Search page's list where its rows moved, so the rows kept
    /// keep their heights and the scroll stays put.
    fn follow_search_rows(&mut self, kinds: Vec<bool>) {
        if let Some((replaced, count)) = changed_span(&self.search_row_kinds, &kinds) {
            self.search_list.splice(replaced, count);
            self.search_row_kinds = kinds;
        }
    }

    /// Return in the field, which waits where the rows shown answer the text before.
    fn open_chosen_hit(&mut self, cx: &mut Context<FilesPanel>) {
        let Some((worktree, state)) = self.shown_state_mut() else {
            return;
        };
        if state.search.is_searching_new_query() {
            state.search.opens_on_landing = true;
        } else if let Some(hit) = state.search.chosen_hit() {
            self.open_hit(worktree, hit, cx);
        }
    }

    fn open_hit(&mut self, worktree: WorktreeId, hit: HitId, cx: &mut Context<FilesPanel>) {
        let Some(state) = self.worktrees.get_mut(&worktree) else {
            return;
        };
        let found = state
            .search
            .results()
            .and_then(|results| search_rows::first_match(results, &hit));
        state.search.selected = Some(hit.clone());
        cx.emit(FilesPanelEvent::OpenFile(FileOpening {
            worktree,
            path: hit.path,
            line: Some(hit.line),
            found,
            page: PanelPage::Search,
        }));
        cx.notify();
    }
}

/// Up and Down from the Search page's field step its selected line.
pub(crate) fn search_shortcuts() -> Vec<crate::app::Shortcut> {
    vec![
        ("down", Box::new(SelectNextHit)),
        ("up", Box::new(SelectPreviousHit)),
    ]
}

/// The page kept for the panel, whether it shows or not.
pub(crate) fn saved_page(cx: &App) -> PanelPage {
    saved_workspace(cx).map_or(PanelPage::Files, |workspace| {
        PanelPage::of(workspace.files_panel_mode, offered_pages(cx))
    })
}

fn offered_pages(cx: &App) -> OfferedPages {
    let worktree = worktree_in_view(cx).and_then(|id| saved_workspace(cx)?.worktree(id));
    worktree.map_or_else(OfferedPages::default, |it| OfferedPages {
        pull_request: services::offers_pull_request_page(&it.project_id, cx),
        ci_runs: services::offers_ci_page(&it.project_id, cx),
    })
}

/// The View menu's pane items, as `pane_toggled` decides; Search's hands its
/// field the keyboard.
pub(crate) fn toggle_pane(asked: PanelPage, cx: &mut App) {
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    let (shows, page) = pane_toggled(
        workspace.shows_files_panel,
        saved_page(cx),
        asked,
        worktree_in_view(cx).is_some(),
    );
    change(cx, |store| {
        store.set_shows_files_panel(shows);
        if shows {
            store.set_files_panel_mode(page.mode());
        }
    });
    if !(shows && page == PanelPage::Search) {
        return;
    }
    let Some(handle) = cx.try_global::<MainWindow>().map(|main| main.0) else {
        return;
    };
    // A shortcut runs while its window is lent out to dispatch it.
    cx.defer(move |cx| {
        let _closed = handle.update(cx, |workspace, window, cx| {
            let field = workspace.files_panel().read(cx).search_field.clone();
            window.focus(&field.focus_handle(cx), cx);
        });
    });
}

/// A click on a worktree row's git badge, once the row has selected its
/// worktree: the panel open on what the badge counts, Changes under Modified.
pub(crate) fn show_modified_files(worktree: &WorktreeId, cx: &mut App) {
    change(cx, |store| {
        store.set_change_scope(ChangeScope::Modified);
        store.set_files_panel_mode(PanelPage::Changes.mode());
        store.set_shows_files_panel(true);
    });
    let Some(handle) = cx.try_global::<MainWindow>().map(|main| main.0) else {
        return;
    };
    let worktree = worktree.clone();
    // A click runs while its window is lent out to dispatch it.
    cx.defer(move |cx| {
        let _closed = handle.update(cx, |workspace, _, cx| {
            workspace.files_panel().update(cx, |panel, cx| {
                panel.clear_filter_of(&worktree, cx);
            });
        });
    });
}

pub(crate) fn show_panel_page(page: FilesPanelMode, cx: &mut App) {
    change(cx, |store| {
        store.set_files_panel_mode(page);
        store.set_shows_files_panel(true);
    });
}

/// A page's glyph in the panel's header.
fn set_page(page: PanelPage, cx: &mut App) {
    let saved = saved_workspace(cx).map(|it| it.files_panel_mode);
    if saved != Some(page.mode()) {
        change(cx, |store| store.set_files_panel_mode(page.mode()));
    }
}

/// Where a page's fields sit, under the header and over the rows.
fn field_area() -> gpui::Div {
    div()
        .flex_none()
        .px(px(LIST_SIDE_INSET))
        .pt(px(FIELD_TOP_INSET))
        .pb(px(FIELD_BOTTOM_INSET))
}

/// The header's toggle: shows or shuts the panel on the page it last showed.
pub(crate) fn toggle_panel(cx: &mut App) {
    let shows = saved_workspace(cx).is_some_and(|it| it.shows_files_panel);
    change(cx, |store| store.set_shows_files_panel(!shows));
}

/// A changed file as the Changes list shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ListedChange {
    pub(crate) path: String,
    pub(crate) kind: ChangeKind,
    pub(crate) lines: Option<(usize, usize)>,
}

/// The changed files in the Changes list's order with every folder open; a
/// submodule or nested repository listed as a change is left out, as the list leaves it.
pub(crate) fn changes_in_list_order(listing: &FileListing) -> Vec<ListedChange> {
    let changes = FileTreeChanges::new(&listing.changes);
    let none = HashSet::new();
    let rows = file_tree_rows(&TreeInputs {
        listing,
        changes: &changes,
        page: FilesPage::Changes,
        expanded: &none,
        collapsed: &none,
        filter: "",
        read_folders: &HashMap::new(),
        read_repositories: &HashMap::new(),
    });
    rows.into_iter()
        .filter(|row| !row.is_folder && !row.is_repository)
        .filter_map(|row| {
            Some(ListedChange {
                kind: row.change?,
                lines: row.lines,
                path: row.path,
            })
        })
        .collect()
}

/// What the All changes tab lists a worktree's files with: as the Changes page
/// does, but from `HEAD` under Branch with no base.
pub(crate) fn changes_listing_order(worktree: &WorktreeId, cx: &App) -> Option<FileListingOrder> {
    saved_workspace(cx)?.worktree(worktree)?;
    let since = counted_since(worktree, PanelPage::Changes, cx);
    listing_order(since.unwrap_or(ChangesSince::Head), cx)
}

/// `None` where `page` has nothing to list, under Branch with no base.
pub(crate) fn listing_key(worktree: &WorktreeId, page: PanelPage, cx: &App) -> Option<ListingKey> {
    let since = counted_since(worktree, page, cx)?;
    let marks = git_state::file_marks_of(worktree, cx);
    let is_from_base = since != ChangesSince::Head;
    Some(ListingKey {
        order: listing_order(since, cx)?,
        listing_mark: marks.map(|it| it.listing),
        contents_mark: marks.filter(|_| is_from_base).map(|it| it.contents),
    })
}

fn listing_order(since: ChangesSince, cx: &App) -> Option<FileListingOrder> {
    let workspace = saved_workspace(cx)?;
    Some(FileListingOrder {
        since,
        counting: StatusCounting {
            indicator: workspace.git_status_indicator,
            algorithm: workspace.diff_algorithm,
        },
        lists_ignored: workspace.shows_ignored_files,
    })
}

/// What `page` counts the worktree's changes from; `None` under Branch while
/// its project has no base, found or looked for.
fn counted_since(worktree: &WorktreeId, page: PanelPage, cx: &App) -> Option<ChangesSince> {
    let workspace = saved_workspace(cx)?;
    let project = &workspace.worktree(worktree)?.project_id;
    if page != PanelPage::Changes || workspace.change_scope == ChangeScope::Modified {
        return Some(ChangesSince::Head);
    }
    let base = git_state::default_branch_of(project, cx)?;
    Some(ChangesSince::BranchedFrom(base.full_name.clone()))
}

/// Whether git has looked for the project's base branch and found none.
fn has_no_base(worktree: &WorktreeId, cx: &App) -> bool {
    let worktree = saved_workspace(cx).and_then(|it| it.worktree(worktree));
    worktree.is_some_and(|it| {
        default_branch_search(&it.project_id, cx) == DefaultBranchSearch::NoneFound
    })
}

pub(crate) fn client_of(worktree: &WorktreeId, cx: &App) -> Option<Client> {
    let project = &saved_workspace(cx)?.worktree(worktree)?.project_id;
    Hosts::of_project(project, cx)
}

/// What the page lists for a search's reply; `None` for one stopped, which
/// a later search answers.
fn search_answer(
    found: Result<Result<TextSearchResults, TextSearchFailure>, ClientError>,
) -> Option<SearchAnswer> {
    Some(match found {
        Ok(Ok(results)) => Ok(results),
        Ok(Err(failure)) if failure.message.is_empty() => Err(SearchFailure::Said(t!(
            "search-page-git-failed-silently",
            status = exit_status(failure.exit)
        ))),
        Ok(Err(failure)) => Err(SearchFailure::Said(failure.message)),
        Err(ClientError::Refused(RequestFailure::Stopped)) => return None,
        Err(ClientError::Refused(RequestFailure::NoGit)) => Err(SearchFailure::NoGit),
        Err(error) => Err(SearchFailure::Said(error.to_string())),
    })
}

fn exit_status(exit: SessionExit) -> String {
    match exit {
        SessionExit::Code(code) => code.to_string(),
        SessionExit::Signal(signal) => format!("signal {signal}"),
    }
}

fn field_colors(theme: &Theme) -> TextFieldColors {
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    TextFieldColors {
        text: color(InterfaceColorKey::Text),
        placeholder: color(InterfaceColorKey::TextTertiary),
        selection: color(InterfaceColorKey::SelectionBackground),
    }
}

impl Render for FilesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let theme = appearance.theme;
        let metrics = appearance.metrics;
        let page = Self::shown_page(cx).unwrap_or(PanelPage::Files);
        self.follow_merge_form(page, window, cx);
        let body = match page {
            PanelPage::Search => search_page::search_page(self, theme, metrics, window, cx),
            PanelPage::Review => review_page::review_page(self, theme, metrics, window, cx),
            PanelPage::PullRequest => {
                pull_request_page::pull_request_page(self, theme, metrics, window, cx)
            }
            PanelPage::CiRuns => ci_page::ci_page(self, theme, metrics, window, cx),
            PanelPage::Files | PanelPage::Changes => {
                file_rows::file_list_page(self, page, theme, metrics, window, cx)
            }
        };
        let offered = offered_pages(cx);
        let has_pending = self
            .worktree
            .as_ref()
            .is_some_and(|it| pending_count(it, cx) > 0);
        div()
            .id("files-panel")
            .role(Role::Group)
            .aria_label(t!("files-panel-title"))
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .flex_none()
            .w(px(self.width))
            .h_full()
            .bg(theme.interface_color(InterfaceColorKey::Background, InterfaceSection::FilesPanel))
            .child(panel_header::panel_header(
                page,
                has_pending,
                offered,
                theme,
            ))
            .child(body)
            .children(self.row_menu_view(theme, metrics, cx))
    }
}

#[cfg(test)]
mod tests {
    mod layout;
    mod listing_reads;
    mod screen_reader;

    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use gpui::TestAppContext;
    use multishell_core::model::worktree::Worktree;
    use multishell_core::store::{StateFile, WorkspaceStore};
    use multishell_daemon::{TextSearchFileHits, TextSearchHit};

    use super::*;
    use crate::components::scroll_bar::{MeasuredList, Scrollable, drag_thumb_for_test};
    use crate::metrics::Metrics;

    #[test]
    fn the_git_badge_opens_the_panel_on_changes_under_modified() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let repository = Path::new("/repos/demo");
        store.add_project(repository, None);
        let worktree = Worktree::new(repository, repository.to_path_buf(), "main".to_owned());
        store.replace_worktrees(vec![worktree], repository, &BTreeSet::new());
        store.set_change_scope(ChangeScope::Branch);
        store.set_shows_files_panel(false);
        let cx = TestAppContext::single();

        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            show_modified_files(&repository.to_path_buf(), cx);
        });

        cx.update(|cx| {
            let workspace = saved_workspace(cx).unwrap();
            assert!(workspace.shows_files_panel);
            assert_eq!(workspace.files_panel_mode, FilesPanelMode::Changes);
            assert_eq!(workspace.change_scope, ChangeScope::Modified);
        });
    }

    pub(super) const REPOSITORY: &str = "/repos/demo";
    pub(super) const FEATURE: &str = "/repos/feature";

    pub(super) struct PanelWindow {
        pub(super) cx: TestAppContext,
        pub(super) window: gpui::WindowHandle<FilesPanel>,
        opened: Rc<std::cell::RefCell<Vec<FileOpening>>>,
        pub(super) comments_shown: Rc<std::cell::RefCell<Vec<ReviewCommentId>>>,
        pub(super) folder: tempfile::TempDir,
        _opening: Subscription,
    }

    fn open_panel(cx: &mut TestAppContext) -> gpui::WindowHandle<FilesPanel> {
        let panes = cx.update(|cx| {
            cx.set_global(Appearance {
                theme: crate::theme::default_theme(),
                metrics: Metrics::new(crate::metrics::DEFAULT_UI_FONT_SIZE),
                ui_font_family: crate::appearance::ui_font_family(cx),
            });
            cx.default_global::<ShownCover>();
            cx.default_global::<WorktreeStages>();
            cx.default_global::<GitState>();
            cx.new(|_| OpenPanes::default())
        });
        let window = cx.add_window(|window, cx| FilesPanel::new(panes, window, cx));
        cx.run_until_parked();
        window
    }

    pub(super) fn panel_window() -> PanelWindow {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let repository = Path::new(REPOSITORY);
        store.add_project(repository, None);
        let worktrees = [(REPOSITORY, "main"), (FEATURE, "feat")]
            .map(|(folder, head)| {
                Worktree::new(Path::new(folder), repository.to_path_buf(), head.to_owned())
            })
            .to_vec();
        store.replace_worktrees(worktrees, repository, &BTreeSet::new());
        store.select_worktree(Some(repository));
        store.set_shows_files_panel(true);
        let mut cx = TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
        });
        let window = open_panel(&mut cx);
        let opened = Rc::new(std::cell::RefCell::new(Vec::new()));
        let comments_shown = Rc::new(std::cell::RefCell::new(Vec::new()));
        let opening = {
            let (opened, panel) = (opened.clone(), window.root(&mut cx).unwrap());
            let comments_shown = comments_shown.clone();
            cx.update(|cx| {
                cx.subscribe(&panel, move |_, event, _| match event {
                    FilesPanelEvent::OpenFile(opening) => {
                        opened.borrow_mut().push(opening.clone());
                    }
                    FilesPanelEvent::ShowComment { comment, .. } => {
                        comments_shown.borrow_mut().push(*comment);
                    }
                    FilesPanelEvent::SendReview(_)
                    | FilesPanelEvent::SendPullRequestFeedback(_)
                    | FilesPanelEvent::SendCiFailures(_) => {}
                })
            })
        };
        PanelWindow {
            cx,
            window,
            opened,
            comments_shown,
            folder,
            _opening: opening,
        }
    }

    impl PanelWindow {
        fn update<R>(
            &mut self,
            act: impl FnOnce(&mut FilesPanel, &mut Context<FilesPanel>) -> R,
        ) -> R {
            let answer = self
                .window
                .update(&mut self.cx, |panel, _, cx| act(panel, cx))
                .unwrap();
            self.cx.run_until_parked();
            answer
        }

        fn begin_search(&mut self, text: &str) {
            let query = query(text);
            self.update(|panel, _| {
                let (_, state) = panel.shown_state_mut().unwrap();
                state.search.query = query;
                state.search.running = Some(Uuid::new_v4());
            });
        }

        fn land(&mut self, text: &str, answer: SearchAnswer) {
            let query = query(text);
            self.update(|panel, cx| {
                let worktree = PathBuf::from(REPOSITORY);
                panel.worktrees.get_mut(&worktree).unwrap().search.running = None;
                panel.land_search(&worktree, query, answer, cx);
            });
        }

        fn press_return(&mut self) {
            self.update(|panel, cx| panel.open_chosen_hit(cx));
        }

        pub(super) fn opened(&self) -> Vec<(String, Option<usize>)> {
            self.opened
                .borrow()
                .iter()
                .map(|it| (it.path.clone(), it.line))
                .collect()
        }
    }

    fn query(text: &str) -> TextSearchQuery {
        TextSearchQuery {
            text: text.to_owned(),
            ..TextSearchQuery::default()
        }
    }

    fn found(hits: &[(&str, usize)]) -> SearchAnswer {
        let files = hits
            .iter()
            .map(|(path, line)| TextSearchFileHits {
                path: (*path).to_owned(),
                hits: vec![TextSearchHit {
                    line: *line,
                    text: "foo".to_owned(),
                    text_offset: 0,
                    matches: std::iter::once(0..3).collect(),
                    match_count: 1,
                    is_cut_at_start: false,
                    is_cut_at_end: false,
                }],
            })
            .collect();
        Ok(TextSearchResults {
            files,
            ..TextSearchResults::default()
        })
    }

    #[test]
    fn return_before_a_new_querys_search_ends_opens_its_first_line_once_it_does() {
        let mut panel = panel_window();
        panel.begin_search("fo");
        panel.land("fo", found(&[("a.txt", 1)]));
        panel.begin_search("foo");

        panel.press_return();
        let while_searching = panel.opened();
        panel.land("foo", found(&[("b.txt", 3)]));

        assert_eq!(while_searching, []);
        assert_eq!(panel.opened(), [("b.txt".to_owned(), Some(3))]);
        panel.begin_search("foo");
        panel.land("foo", found(&[("c.txt", 1)]));
        assert_eq!(panel.opened().len(), 1);
    }

    #[test]
    fn a_return_waiting_while_the_text_is_typed_on_opens_the_last_texts_first_line() {
        let mut panel = panel_window();
        panel.begin_search("fo");
        panel.press_return();
        panel.begin_search("foo");
        panel.land("foo", found(&[("b.txt", 3)]));

        assert_eq!(panel.opened(), [("b.txt".to_owned(), Some(3))]);
    }

    #[test]
    fn a_return_waiting_as_another_worktree_is_shown_opens_in_its_own_with_its_own_text() {
        let mut panel = panel_window();
        let repository = PathBuf::from(REPOSITORY);
        panel.begin_search("foo");
        panel.press_return();
        panel.cx.update(|cx| {
            change(cx, |store| store.select_worktree(Some(Path::new(FEATURE))));
        });
        panel.cx.run_until_parked();
        panel.land("foo", found(&[("b.txt", 3)]));

        let opening = panel.opened.borrow()[0].clone();
        assert_eq!(opening.worktree, repository);
        assert_eq!(opening.found.unwrap().text, "foo");
    }

    #[test]
    fn return_during_a_rerun_of_the_rows_shown_opens_at_once() {
        let mut panel = panel_window();
        panel.begin_search("fo");
        panel.land("fo", found(&[("a.txt", 1)]));
        panel.begin_search("fo");

        panel.press_return();

        assert_eq!(panel.opened(), [("a.txt".to_owned(), Some(1))]);
    }

    #[test]
    fn a_return_waiting_on_a_search_that_fails_opens_nothing_later() {
        let mut panel = panel_window();
        panel.begin_search("fo(");
        panel.press_return();
        panel.land("fo(", Err(SearchFailure::NoGit));
        panel.begin_search("foo");
        panel.land("foo", found(&[("b.txt", 3)]));

        assert_eq!(panel.opened(), []);
    }

    #[test]
    fn return_opens_the_first_line_where_a_rerun_no_longer_lists_the_selected_one() {
        let mut panel = panel_window();
        panel.begin_search("fo");
        panel.land("fo", found(&[("a.txt", 1), ("b.txt", 2)]));
        panel.update(|panel, cx| panel.step_hit(false, cx));
        panel.land("fo", found(&[("a.txt", 1)]));

        panel.press_return();

        assert_eq!(panel.opened(), [("a.txt".to_owned(), Some(1))]);
    }

    #[test]
    fn a_search_asked_for_as_its_worktree_comes_into_view_outlasts_the_kept_one() {
        let mut panel = panel_window();
        let feature = PathBuf::from(FEATURE);
        panel.update(|panel, _| {
            let kept = panel.worktrees.entry(feature.clone()).or_default();
            kept.search.query = TextSearchQuery {
                paths: "src".to_owned(),
                ..query("widget")
            };
        });
        let window = panel.window;

        panel.cx.update(|cx| {
            change(cx, |store| store.select_worktree(Some(&feature)));
            cx.defer(move |cx| {
                let _waiting = window
                    .update(cx, |panel, _, cx| {
                        assert_eq!(panel.search_field.read(cx).text(), "widget");
                        panel.search_now(query("gadget"), cx)
                    })
                    .unwrap();
            });
        });
        panel.cx.run_until_parked();

        let (asked, text, paths) = panel.update(|panel, cx| {
            (
                panel.shown_state().unwrap().search.query.clone(),
                panel.search_field.read(cx).text().to_owned(),
                panel.paths_field.read(cx).text().to_owned(),
            )
        });
        assert_eq!(asked, query("gadget"));
        assert_eq!((text.as_str(), paths.as_str()), ("gadget", ""));
    }

    #[test]
    fn the_search_results_bar_counts_the_rows_not_drawn_yet_and_drags_to_the_last() {
        let mut panel = panel_window();
        panel.cx.update(|cx| set_page(PanelPage::Search, cx));
        panel.begin_search("foo");
        let paths: Vec<String> = (0..300).map(|index| format!("f{index}.rs")).collect();
        let hits: Vec<(&str, usize)> = paths.iter().map(|path| (path.as_str(), 1)).collect();
        panel.land("foo", found(&hits));
        let mut visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
        let rows = |panel: &mut PanelWindow| {
            panel.update(|panel, cx| {
                let list = panel.search_list.clone();
                let extent = MeasuredList {
                    list,
                    row_height: 0.0,
                }
                .extent(cx);
                let last = panel.search_list.bounds_for_item(599);
                (extent.furthest, last.map(|it| it.bottom()))
            })
        };
        let metrics = Metrics::new(crate::metrics::DEFAULT_UI_FONT_SIZE);
        let (furthest, last) = rows(&mut panel);
        assert!(furthest > 500.0 * (metrics.pane_row_height() - 2.0));
        assert_eq!(last, None);

        drag_thumb_for_test(search_page::SEARCH_SCROLL_BAR, 5000.0, &mut visual);

        assert!(rows(&mut panel).1.is_some());
    }

    #[test]
    fn undo_in_the_filter_never_brings_back_what_another_worktrees_held() {
        let mut panel = panel_window();
        panel.cx.update(|cx| {
            let shortcuts = crate::components::text_field::shortcuts();
            crate::app::bind_keys_in(crate::components::text_field::KEY_CONTEXT, shortcuts, cx);
            set_page(PanelPage::Files, cx);
        });
        let mut visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
        panel
            .window
            .update(&mut visual, |panel, window, cx| {
                window.focus(&panel.filter_field.focus_handle(cx), cx);
            })
            .unwrap();
        visual.run_until_parked();
        visual.simulate_input("main");
        visual.simulate_keystrokes("secondary-z secondary-shift-z secondary-a backspace");
        visual.update(|_, cx| {
            change(cx, |store| store.select_worktree(Some(Path::new(FEATURE))));
        });
        visual.run_until_parked();

        visual.simulate_keystrokes("secondary-z");

        let filter = panel.update(|panel, cx| panel.filter_field.read(cx).text().to_owned());
        assert_eq!(filter, "");
    }

    type FieldOf = fn(&FilesPanel) -> &Entity<TextField>;

    #[test]
    fn escape_empties_each_of_the_panels_fields_and_what_it_asks_for() {
        let fields: [(PanelPage, FieldOf); 3] = [
            (PanelPage::Files, |panel| &panel.filter_field),
            (PanelPage::Search, |panel| &panel.search_field),
            (PanelPage::Search, |panel| &panel.paths_field),
        ];
        for (page, field) in fields {
            let mut panel = panel_window();
            panel.cx.update(|cx| {
                let shortcuts = crate::components::text_field::shortcuts();
                crate::app::bind_keys_in(crate::components::text_field::KEY_CONTEXT, shortcuts, cx);
                set_page(page, cx);
            });
            let asked = |panel: &mut PanelWindow| {
                panel.update(|panel, cx| {
                    let state = panel.shown_state().unwrap();
                    let query = &state.search.query;
                    let asked = [&state.filter, &query.text, &query.paths].map(String::clone);
                    (field(panel).read(cx).text().to_owned(), asked.concat())
                })
            };
            let mut visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
            panel
                .window
                .update(&mut visual, |panel, window, cx| {
                    window.focus(&field(panel).focus_handle(cx), cx);
                })
                .unwrap();
            visual.run_until_parked();
            visual.simulate_input("main");
            assert_eq!(asked(&mut panel), ("main".to_owned(), "main".to_owned()));

            visual.simulate_keystrokes("escape");

            assert_eq!(asked(&mut panel), (String::new(), String::new()));
        }
    }

    #[test]
    fn an_ignored_folder_opened_again_shows_what_was_written_in_it_since() {
        let mut scratch = crate::scratch_project::scratch();
        let repository = scratch.repository.clone();
        let build = repository.join("build");
        std::fs::write(repository.join(".gitignore"), "build/\n").unwrap();
        std::fs::create_dir(&build).unwrap();
        std::fs::write(build.join("first.txt"), "").unwrap();
        scratch.cx.update(|cx| {
            change(cx, |store| {
                store.select_worktree(Some(&repository));
                store.set_shows_files_panel(true);
                store.set_files_panel_mode(PanelPage::Files.mode());
                store.set_shows_ignored_files(true);
            });
        });
        let window = open_panel(&mut scratch.cx);
        let is_listed = |path: &'static str| {
            move |cx: &mut TestAppContext| {
                let rows = window.update(cx, |panel, _, cx| panel.rows(PanelPage::Files, cx));
                rows.unwrap().iter().any(|row| row.path == path)
            }
        };
        let toggle = |scratch: &mut crate::scratch_project::Scratch, is_expanded| {
            let toggled = window.update(&mut scratch.cx, |panel, _, cx| {
                panel.set_folder_expanded("build", is_expanded, cx)
            });
            assert!(toggled.unwrap());
        };
        scratch.until(is_listed("build"));
        toggle(&mut scratch, true);
        scratch.until(is_listed("build/first.txt"));
        toggle(&mut scratch, false);
        std::fs::write(build.join("second.txt"), "").unwrap();

        toggle(&mut scratch, true);
        let shows_the_last_read = is_listed("build/first.txt")(&mut scratch.cx);

        assert!(shows_the_last_read);
        scratch.until(is_listed("build/second.txt"));
    }

    #[test]
    fn a_search_error_is_selected_and_copied_and_never_edited() {
        let said = "fatal: command line, 'fo(': Unmatched ( or \\(";
        let mut panel = panel_window();
        panel.cx.update(|cx| {
            let shortcuts = crate::components::text_field::shortcuts();
            crate::app::bind_keys_in(crate::components::text_field::KEY_CONTEXT, shortcuts, cx);
            set_page(PanelPage::Search, cx);
        });
        panel.begin_search("fo(");
        panel.land("fo(", Err(SearchFailure::Said(said.to_owned())));
        let mut visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
        let copied = |visual: &mut gpui::VisualTestContext| {
            visual.simulate_keystrokes("secondary-c");
            visual.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
        };
        visual.run_until_parked();
        let error = visual.debug_bounds(search_page::FAILURE_SELECTOR).unwrap();
        let (left, none) = (gpui::MouseButton::Left, gpui::Modifiers::none());
        let inset = gpui::point(px(1.0), px(1.0));
        let (from, to) = (error.origin + inset, error.bottom_right() - inset);

        visual.simulate_mouse_down(from, left, none);
        visual.simulate_mouse_move(to, left, none);
        visual.simulate_mouse_up(to, left, none);
        let dragged_over = copied(&mut visual);
        visual.simulate_keystrokes("secondary-x backspace secondary-v");
        visual.simulate_input("x");
        visual.simulate_keystrokes("secondary-a");

        assert_eq!(dragged_over.as_deref(), Some(said));
        assert_eq!(copied(&mut visual).as_deref(), Some(said));
    }

    #[test]
    fn resting_on_a_footer_that_says_something_shows_its_tooltip() {
        for page in [PanelPage::Changes, PanelPage::Search] {
            let mut panel = panel_window();
            panel.cx.update(|cx| set_page(page, cx));
            let shows_tooltip = |panel: &mut PanelWindow| {
                let mut visual =
                    gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
                visual.run_until_parked();
                let shown = visual.update(|_, cx| FilesPanel::shown_page(cx));
                assert_eq!(shown, Some(page));
                let footer = visual.debug_bounds(file_rows::FOOTER_SELECTOR).unwrap();
                let none = gpui::Modifiers::none();
                visual.simulate_mouse_move(gpui::Point::default(), None, none);
                visual.simulate_mouse_move(footer.center(), None, none);
                visual.executor().advance_clock(Duration::from_secs(2));
                visual.run_until_parked();
                visual
                    .debug_bounds(crate::components::tooltip::TOOLTIP_SELECTOR)
                    .is_some()
            };
            assert!(!shows_tooltip(&mut panel), "{page:?} says nothing yet");

            panel.update(|panel, _| {
                let (_, state) = panel.shown_state_mut().unwrap();
                let empty = LandedListing::new(FileListing::default(), ChangesSince::Head);
                state.listing = Some(empty);
            });
            panel.begin_search("fo");
            panel.land("fo", found(&[("a.txt", 1)]));

            assert!(shows_tooltip(&mut panel), "{page:?}");
        }
    }

    #[test]
    fn a_stopped_search_lands_nothing_and_a_silent_failure_names_its_status() {
        assert_eq!(
            search_answer(Err(ClientError::Refused(RequestFailure::Stopped))),
            None
        );
        let silent = TextSearchFailure {
            message: String::new(),
            exit: SessionExit::Code(2),
        };
        assert_eq!(
            search_answer(Ok(Err(silent))),
            Some(Err(SearchFailure::Said(
                "git grep ended with status 2 and said nothing.".to_owned()
            )))
        );
        assert_eq!(
            search_answer(Err(ClientError::Refused(RequestFailure::NoGit))),
            Some(Err(SearchFailure::NoGit))
        );
    }
}
