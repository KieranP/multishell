//! The panel beside the tab area: the worktree in view's files, its changes,
//! and a search of its text. See docs/design/files/panel.md.

mod ci_failure_excerpt;
mod ci_history_rows;
mod ci_page;
mod ci_workflow_rows;
mod file_rows;
mod file_tree;
mod fitted_width;
mod followed_folders;
mod footer_text;
mod handoff_slot;
mod ignored_folders;
mod kept_tree;
mod listing_order;
mod listing_reads;
mod merge_form;
mod merge_path_rows;
mod page_parts;
mod panel_header;
mod panel_page;
mod panel_width;
mod pull_request_page;
mod review_page;
mod review_rows;
mod row_clicks;
mod row_menu;
mod search_page;
mod search_reads;
mod search_rows;
mod search_state;
mod service_page;
mod shown_page;
mod worktree_panel;

use std::collections::HashMap;

use ci_page::CiPageState;
use file_rows::file_row_width;
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, ListAlignment,
    ListState, Point, Role, ScrollHandle, Subscription, UniformListScrollHandle, Window, div,
    prelude::*, px,
};
use multishell_core::model::review_comment::ReviewCommentId;
use multishell_core::model::worktree::WorktreeId;
use multishell_git::{ChangesSince, FileListing, TextSearchQuery};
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
use crate::workspace::{WindowLooks, worktree_in_view};
use crate::workspace_state::{WorkspaceState, listed_worktree, saved_workspace};
use crate::worktrees::WorktreeStages;
pub(crate) use file_tree::FileTreeRow;
use fitted_width::fitted_list_width;
use footer_text::ListingRead;
use listing_order::counted_since;
pub(crate) use listing_order::{
    ListedChange, changes_in_list_order, changes_listing_order, listing_key,
};
use merge_form::MergeFields;
use merge_path_rows::CollapsedLists;
use page_parts::PanelLook;
#[cfg(test)]
pub(crate) use panel_header::PANEL_TOGGLE_SELECTOR;
pub(crate) use panel_header::files_panel_toggle;
pub(crate) use panel_page::PanelPage;
pub(crate) use panel_width::{INITIAL_PANEL_WIDTH, MINIMUM_PANEL_WIDTH, panel_width_range};
use review_rows::ReviewRows;
use row_menu::RowMenu;
use search_page::SEARCH_LIST_OVERDRAW;
pub(crate) use search_page::{SEARCH_KEY_CONTEXT, search_shortcuts};
pub(crate) use search_state::{SearchAnswer, SearchFailure};
use shown_page::{offered_pages, set_page, toggle_panel};
pub(crate) use shown_page::{saved_page, show_modified_files, show_panel_page_of, toggle_pane};
use worktree_panel::WorktreePanel;

const LIST_SIDE_INSET: f32 = 6.0;
const LIST_BOTTOM_INSET: f32 = 8.0;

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
    /// The Changes page's button beside its filter.
    ShowAllChanges(WorktreeId),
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
            cx.observe_global::<WindowLooks>(FilesPanel::settle),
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
            ListingRead::Failed | ListingRead::Read(..) => {
                self.shown_state().is_some_and(|state| {
                    let is_reading_folders = page == PanelPage::Files && state.is_reading_folders();
                    state.reading.is_some() || is_reading_folders
                })
            }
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

/// Whether git has looked for the project's base branch and found none.
fn has_no_base(worktree: &WorktreeId, cx: &App) -> bool {
    let worktree = listed_worktree(worktree, cx);
    worktree.is_some_and(|it| {
        default_branch_search(&it.project_id, cx) == DefaultBranchSearch::NoneFound
    })
}

fn field_colors(theme: &Theme) -> TextFieldColors {
    TextFieldColors::of(theme, InterfaceSection::FilesPanel)
}

impl Render for FilesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = PanelLook::of(cx);
        let page = Self::shown_page(cx).unwrap_or(PanelPage::Files);
        self.follow_merge_form(page, window, cx);
        let body = match page {
            PanelPage::Search => search_page::search_page(self, look, window, cx),
            PanelPage::Review => review_page::review_page(self, look, window, cx),
            PanelPage::PullRequest => pull_request_page::pull_request_page(self, look, window, cx),
            PanelPage::CiRuns => ci_page::ci_page(self, look, window, cx),
            PanelPage::Files | PanelPage::Changes => {
                file_rows::file_list_page(self, page, look, window, cx)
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
            .bg(look.color(InterfaceColorKey::Background))
            .child(panel_header::panel_header(
                page,
                has_pending,
                offered,
                look.theme,
            ))
            .child(body)
            .children(self.row_menu_view(look.theme, look.metrics, cx))
    }
}

#[cfg(test)]
mod tests;
