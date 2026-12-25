//! The panel beside the tab area: the worktree in view's files, its changes,
//! and a search of its text. See docs/design/files/panel.md.

mod ci_failure_text;
mod ci_history_rows;
mod ci_page;
mod ci_workflow_rows;
mod file_rows;
mod file_tree;
mod fitted_width;
mod footer_text;
mod handoff_slot;
mod ignored_folders;
mod listing_order;
mod listing_reads;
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
mod search_reads;
mod search_rows;
mod service_page;
mod shown_page;
mod worktree_panel;

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, ListAlignment,
    ListState, Point, Role, ScrollHandle, Subscription, UniformListScrollHandle, Window, actions,
    div, prelude::*, px,
};
use multishell_core::model::review_comment::ReviewCommentId;
use multishell_core::model::worktree::WorktreeId;
use multishell_git::{ChangesSince, FileListing, TextSearchQuery};
use multishell_platform::beep;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::keyboard_control::KeyboardView;
use multishell_ui::components::text_field::{TextField, TextFieldColors, TextFieldEvent};
use multishell_ui::text_width::line_width_in;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};
use tokio::sync::oneshot;

use crate::detail_cover::ShownCover;
use crate::files::{LineMatch, file_changes};
use crate::git_state::{DefaultBranchSearch, FileMarksRead, GitState, default_branch_search};
use crate::handoff::handoff_state::HandoffState;
use crate::handoff::recipients::HandoffRecipient;
use crate::handoff::send_foot::{SendAsked, SendFoot};
use crate::review_comments::{ReviewComments, pending_count, pending_counts, review_offer};
use crate::services::{self, Services};
use crate::tabs::OpenPanes;
use crate::words::t;
use crate::workspace::worktree_in_view;
use crate::workspace_state::{WorkspaceState, saved_workspace};
use crate::worktrees::WorktreeStages;
use ci_page::CiPageState;
use file_rows::file_row_width;
pub(crate) use file_tree::FileTreeRow;
use file_tree::{FileTreeChanges, FilesPage, TreeInputs, file_tree_rows};
use fitted_width::fitted_list_width;
use footer_text::ListingRead;
use listing_order::counted_since;
pub(crate) use listing_order::{
    ListedChange, changes_in_list_order, changes_listing_order, listing_key,
};
use merge_form::MergeFields;
use merge_path_rows::CollapsedLists;
pub(crate) use pane_toggle::PanelPage;
#[cfg(test)]
pub(crate) use panel_header::PANEL_TOGGLE_SELECTOR;
pub(crate) use panel_header::files_panel_toggle;
pub(crate) use panel_width::{INITIAL_PANEL_WIDTH, MINIMUM_PANEL_WIDTH, panel_width_range};
use review_rows::ReviewRows;
use row_menu::RowMenu;
use shown_page::{offered_pages, set_page, toggle_panel};
pub(crate) use shown_page::{saved_page, show_modified_files, show_panel_page_of, toggle_pane};
pub(crate) use worktree_panel::SearchAnswer;
pub(crate) use worktree_panel::SearchFailure;
use worktree_panel::{BuiltRows, LandedListing, WorktreePanel};

actions!(files_panel, [SelectNextHit, SelectPreviousHit]);

/// Where Up and Down step the Search page's selection from its field.
pub(crate) const SEARCH_KEY_CONTEXT: &str = "FilesPanelSearch";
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
    panes: Entity<OpenPanes>,
    width: f32,
    _subscriptions: Vec<Subscription>,
}

/// What the panel last listed of a worktree.
pub(crate) struct LastListing<'a> {
    pub(crate) files: &'a FileListing,
    /// Not where its changes count from the base branch, as Changes under Branch lists them.
    pub(crate) counts_from_head: bool,
    /// Whether a read for the Files page would list the same now.
    pub(crate) is_current: bool,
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
        let file_changes = file_changes(cx);
        let subscriptions = vec![
            cx.subscribe(&file_changes, |panel, _, change, cx| {
                panel.follow_files_changed(change, cx);
            }),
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
            cx.observe_global::<Appearance>(FilesPanel::recolor_fields),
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
            panes,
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
        if !shown_page.is_some_and(PanelPage::lists_files)
            && let Some((_, state)) = self.shown_state_mut()
            && state.listed_key.is_some()
        {
            state.forget_listing();
        }
        self.read_what_moved(cx);
        self.read_owed_folders(cx);
        self.redraw_with_review_rows(cx);
    }

    fn recolor_fields(&mut self, cx: &mut Context<FilesPanel>) {
        let colors = field_colors(cx.global::<Appearance>().theme);
        for field in [&self.filter_field, &self.search_field, &self.paths_field] {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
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
                    ignored_roots: &landed.ignored_roots,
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
        self.read_owed_folders(cx);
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
                        self.read_folders_shown_by_opening(&worktree, path, cx);
                    }
                    self.read_owed_folders(cx);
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
        if !row.is_openable && page != PanelPage::Changes {
            beep(cx);
            return;
        }
        cx.emit(FilesPanelEvent::OpenFile(FileOpening {
            worktree,
            path: row.path.clone(),
            line: None,
            found: None,
            page,
        }));
    }

    pub(crate) fn last_listing(&self, worktree: &WorktreeId, cx: &App) -> Option<LastListing<'_>> {
        let state = self.worktrees.get(worktree)?;
        let landed = state.listing.as_ref()?;
        let files_key = listing_key(worktree, PanelPage::Files, cx);
        Some(LastListing {
            files: &landed.files,
            counts_from_head: landed.since == ChangesSince::Head,
            is_current: files_key.is_some_and(|key| state.answers(&key)),
        })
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
        match &state.listing {
            Some(landed) if landed.since == since => {
                ListingRead::Read(&landed.files, &landed.changes)
            }
            _ if state.failed_since.as_ref() == Some(&since) => ListingRead::Failed,
            _ => ListingRead::Unread,
        }
    }

    pub(crate) fn filter(&self) -> &str {
        self.shown_state().map_or("", |state| state.filter.as_str())
    }
}

#[cfg(test)]
impl FilesPanel {
    pub(crate) fn search_field_for_test(&self) -> &Entity<TextField> {
        &self.search_field
    }
}

/// Up and Down from the Search page's field step its selected line.
pub(crate) fn search_shortcuts() -> Vec<multishell_ui::key_binding::Shortcut> {
    vec![
        ("down", Box::new(SelectNextHit)),
        ("up", Box::new(SelectPreviousHit)),
    ]
}

/// Where a page's fields sit, under the header and over the rows.
fn field_area() -> gpui::Div {
    div()
        .flex_none()
        .px(px(LIST_SIDE_INSET))
        .pt(px(FIELD_TOP_INSET))
        .pb(px(FIELD_BOTTOM_INSET))
}

/// Whether git has looked for the project's base branch and found none.
fn has_no_base(worktree: &WorktreeId, cx: &App) -> bool {
    let worktree = saved_workspace(cx).and_then(|it| it.worktree(worktree));
    worktree.is_some_and(|it| {
        default_branch_search(&it.project_id, cx) == DefaultBranchSearch::NoneFound
    })
}

fn field_colors(theme: &Theme) -> TextFieldColors {
    TextFieldColors::of(theme, InterfaceSection::FilesPanel)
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
            .moves_tab_on()
            .takes_keyboard_as_controls_are_pressed(&self.focus_handle)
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
    mod search_reads;

    use multishell_core::model::project::ProjectId;
    use std::collections::{BTreeSet, HashSet};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use gpui::TestAppContext;
    use multishell_core::model::settings::ChangeScope;
    use multishell_core::model::worktree::Worktree;
    use multishell_core::store::{StateFile, WorkspaceStore};
    use multishell_git::{TextSearchFileHits, TextSearchHit, TextSearchResults};
    use multishell_platform::beeps_for_test;
    use multishell_ui::components::scroll_bar::{MeasuredList, Scrollable, drag_thumb_for_test};
    use multishell_ui::metrics::Metrics;
    use uuid::Uuid;

    use super::file_tree::IgnoredRoots;
    use super::search_rows::HitId;
    use super::*;
    use crate::git_state;
    use crate::themes::test_support::assert_focused_field_takes_a_chosen_theme;
    use crate::workspace_state::change;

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
            multishell_ui::appearance::set_default_appearance_for_test(cx);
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
                Worktree::new(
                    Path::new(folder),
                    ProjectId::new(repository),
                    head.to_owned(),
                )
            })
            .to_vec();
        store.replace_worktrees(worktrees, &ProjectId::new(repository), &BTreeSet::new());
        store.select_worktree(Some(&WorktreeId::new(repository)));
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
                let worktree = WorktreeId::new(REPOSITORY);
                let search = &mut panel.worktrees.get_mut(&worktree).unwrap().search;
                search.running = None;
                let (results, failure) = match answer {
                    Ok(results) => (results, None),
                    Err(failure) => (search.landed_results(&query), Some(failure)),
                };
                panel.land_search(&worktree, query, results, failure, cx);
            });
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
    fn a_click_on_a_file_left_off_disk_beeps_on_files_and_goes_to_it_on_changes() {
        let mut panel = panel_window();
        let listing = FileListing {
            tracked: vec!["far.txt".to_owned(), "near.txt".to_owned()],
            not_checked_out: vec!["far.txt".to_owned()],
            ..FileListing::default()
        };
        let mut beeps_clicking = |path: &str, page| {
            let changes = FileTreeChanges::default();
            let rows = file_tree_rows(&TreeInputs {
                listing: &listing,
                ignored_roots: &IgnoredRoots::of(&listing),
                changes: &changes,
                page: FilesPage::Files,
                expanded: &HashSet::new(),
                collapsed: &HashSet::new(),
                filter: "",
                read_folders: &HashMap::new(),
                read_repositories: &HashMap::new(),
            });
            let row = rows.iter().find(|it| it.path == path).unwrap();
            let before = panel.cx.read(beeps_for_test);
            panel.update(|panel, cx| panel.click_row(row, page, cx));
            (panel.cx.read(beeps_for_test) - before, panel.opened().len())
        };

        assert_eq!(beeps_clicking("far.txt", PanelPage::Files), (1, 0));
        assert_eq!(beeps_clicking("near.txt", PanelPage::Files), (0, 1));
        assert_eq!(beeps_clicking("far.txt", PanelPage::Changes), (0, 2));
    }

    #[test]
    fn a_new_querys_results_open_at_the_top_and_the_same_ones_again_stay_put() {
        let mut panel = panel_window();
        panel.cx.update(|cx| set_page(PanelPage::Search, cx));
        let paths: Vec<String> = (0..300).map(|index| format!("f{index}.rs")).collect();
        let hits: Vec<(&str, usize)> = paths.iter().map(|path| (path.as_str(), 1)).collect();
        panel.begin_search("foo");
        panel.land("foo", found(&hits));
        panel.cx.run_until_parked();
        let mut top_after_landing = |query: &str| {
            panel.update(|panel, _| {
                panel.search_list.scroll_to(gpui::ListOffset {
                    item_ix: 200,
                    offset_in_item: px(0.0),
                });
            });
            panel.cx.run_until_parked();
            panel.begin_search(query);
            panel.land(query, found(&hits));
            panel.cx.run_until_parked();
            panel.update(|panel, _| panel.search_list.logical_scroll_top().item_ix)
        };

        assert_eq!(top_after_landing("foo"), 200);
        assert_eq!(top_after_landing("bar"), 0);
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
        let metrics = Metrics::new(multishell_ui::metrics::DEFAULT_UI_FONT_SIZE);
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
            let shortcuts = multishell_ui::components::text_field::shortcuts();
            multishell_ui::key_binding::bind_keys_in(
                multishell_ui::components::text_field::KEY_CONTEXT,
                shortcuts,
                cx,
            );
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
            change(cx, |store| {
                store.select_worktree(Some(&WorktreeId::new(FEATURE)))
            });
        });
        visual.run_until_parked();

        visual.simulate_keystrokes("secondary-z");

        let filter = panel.update(|panel, cx| panel.filter_field.read(cx).text().to_owned());
        assert_eq!(filter, "");
    }

    type FieldOf = fn(&FilesPanel) -> &Entity<TextField>;

    const PANEL_FIELDS: [(PanelPage, FieldOf); 3] = [
        (PanelPage::Files, |panel| &panel.filter_field),
        (PanelPage::Search, |panel| &panel.search_field),
        (PanelPage::Search, |panel| &panel.paths_field),
    ];

    #[test]
    fn escape_empties_each_of_the_panels_fields_and_what_it_asks_for() {
        for (page, field) in PANEL_FIELDS {
            let mut panel = panel_window();
            panel.cx.update(|cx| {
                let shortcuts = multishell_ui::components::text_field::shortcuts();
                multishell_ui::key_binding::bind_keys_in(
                    multishell_ui::components::text_field::KEY_CONTEXT,
                    shortcuts,
                    cx,
                );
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
    fn each_of_the_panels_fields_takes_a_theme_edited_with_no_setting_changed() {
        for (page, field) in PANEL_FIELDS {
            let panel = panel_window();
            panel.cx.update(|cx| set_page(page, cx));
            let mut visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
            panel
                .window
                .update(&mut visual, |panel, window, cx| {
                    let field = field(panel).clone();
                    field.update(cx, |field, cx| {
                        field.set_text("absent", cx);
                        field.take_keyboard(window, cx);
                    });
                })
                .unwrap();

            assert_focused_field_takes_a_chosen_theme(InterfaceSection::FilesPanel, &mut visual);
        }
    }

    #[test]
    fn an_ignored_folder_opened_again_shows_what_was_written_in_it_since() {
        let mut scratch = crate::scratch_project::scratch();
        let repository = WorktreeId::new(&scratch.repository);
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
            let shortcuts = multishell_ui::components::text_field::shortcuts();
            multishell_ui::key_binding::bind_keys_in(
                multishell_ui::components::text_field::KEY_CONTEXT,
                shortcuts,
                cx,
            );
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
                    .debug_bounds(multishell_ui::components::tooltip::TOOLTIP_SELECTOR)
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
}
