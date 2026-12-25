//! One file tab: its file read through the host's daemon, re-read as the file and its git change,
//! and what it shows of the read. See docs/design/files/file-tabs.md.

mod find;
#[cfg(test)]
mod find_without_rows_tests;
mod hidden;
#[cfg(test)]
mod hidden_dot_tests;
#[cfg(test)]
mod kept_reading_tests;
#[cfg(test)]
mod layout_switch_tests;
#[cfg(test)]
mod order_change_tests;

use std::ops::Range;
#[cfg(target_os = "macos")]
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    App, AppContext, Context, FocusHandle, Focusable, Pixels, Subscription, Task,
    UniformListScrollHandle, Window,
};
use multishell_core::model::review_comment::ReviewCommentId;
use multishell_core::model::settings::{ChangeScope, DiffAlgorithm};
use multishell_core::model::tabs::{FileTabScroll, TabId};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::{ClientError, DiffLine, FileReadOrder};
use multishell_git::{ChangeKind, ChangesSince};
use tokio::sync::oneshot;

#[cfg(any(target_os = "linux", test))]
use super::browser_page::TabBrowserPage;
use super::diff::change_anchor::ChangeAnchor;
use super::diff::change_steps::{
    BarRefusal, CONTEXT_ROWS_ABOVE_A_CHANGE, StepOrigin, refusal_past_the_ends, step, step_origin,
};
use super::diff::diff_rows::{DiffRow, FileRows};
use super::diff::find_matches::{FindState, LineMatch};
use super::diff::scroll_place::rows_in_view;
use super::diff::text_selection::TextSelection;
use super::diff_view::row_height;
use super::drag_selecting::SelectionPointer;
use super::file_changes::{FilesChanged, file_changes};
use super::file_font;
use super::file_reads::{
    Built, built, coloured_rows, failed_for_want_of_git, is_split_chosen, read_order, shows_split,
};
use super::file_tab_cards::ShownCards;
use super::file_tab_menus::FileTabMenu;
#[cfg(target_os = "macos")]
use super::file_tab_page::PageMemory;
use super::file_tab_page::TabPage;
use super::file_tab_scroll::DrawnLayout;
use super::image_copies::ImageCopies;
use super::live_views::LiveViews;
use super::notice::Notice;
use super::read_pace::ReadPace;
use super::review::{
    GutterPointer, HostsReviewCards, ReviewComposer, follow_comments, scope_read_against,
};
use super::sideways_scroll::{MeasuredColumns, TextToShow};
use super::text_keys::Caret;
use super::text_menu::TextMenu;
use super::wheel_axis::WheelAxisLock;
use crate::app::log_error;
use crate::find::{HasFindBar, OpenFindField};
use crate::git_state::{self, GitState};
use crate::hosts::Hosts;
use crate::review_comments::ReviewComments;
use crate::workspace::worktree_in_view;
use crate::workspace_state::WorkspaceState;

/// What a read is asked for; a read under another key is thrown away.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ReadKey {
    since: ChangesSince,
    algorithm: DiffAlgorithm,
    is_for_split: bool,
}

/// What the tab draws under its bar.
#[derive(Clone)]
pub(crate) enum Shown {
    Nothing,
    Text(Arc<FileRows>),
    Image(ImageCopies),
    Notice(Notice),
}

impl Shown {
    fn content_memory(&self) -> u64 {
        match self {
            Shown::Nothing | Shown::Notice(_) => 0,
            Shown::Text(rows) => rows.text_memory(),
            Shown::Image(copies) => copies.memory(),
        }
    }

    /// The rows find searches, in the layout they show in.
    fn searched_rows(&self, cx: &App) -> &[DiffRow] {
        match self {
            Shown::Text(rows) => rows.searched(shows_split(rows, cx)),
            _ => &[],
        }
    }

    /// What the tab draws once `built` lands, `None` where the last read stays,
    /// as it does over one git or the disk could not answer.
    fn after(&self, built: Built, was_file_gone: bool, is_file_gone: bool) -> Option<Shown> {
        if is_file_gone && let Some(kept) = self.kept_once_gone() {
            return Some(kept);
        }
        let last_copies = match self {
            Shown::Image(copies) => Some(copies),
            _ => None,
        };
        let shown = match built {
            Built::Text(rows) => Some(Shown::Text(Arc::new(rows))),
            Built::Image(copies) => copies.after(last_copies).map(Shown::Image),
            Built::Notice(notice) => Some(Shown::Notice(notice)),
            Built::Unreadable => None,
        };
        let stays =
            matches!(self, Shown::Text(_) | Shown::Image(_)) && was_file_gone == is_file_gone;
        shown.or_else(|| (!stays).then(|| Shown::Notice(Notice::unreadable())))
    }

    /// The last text or copy read on disk, which a deleted file's tab keeps.
    fn kept_once_gone(&self) -> Option<Shown> {
        match self {
            Shown::Text(rows) => rows.kept_once_gone().map(Shown::Text),
            Shown::Image(copies) => copies.kept_once_gone().map(Shown::Image),
            Shown::Nothing | Shown::Notice(_) => None,
        }
    }
}

/// A line to bring into view once the rows come, and what the Search page
/// found on it.
#[derive(Clone, Debug)]
pub(crate) struct GoTo {
    pub(crate) line: usize,
    pub(crate) found: Option<LineMatch>,
}

pub(crate) struct FileTab {
    pub(super) id: TabId,
    pub(super) worktree: WorktreeId,
    pub(super) path: String,
    pub(super) shown: Shown,
    /// Drawn in place of the rows while the tab shows its Rendered side.
    pub(super) page: Option<TabPage>,
    pub(super) is_file_gone: bool,
    /// Kept while the tab is hidden, as its strike is, for the strip's dot.
    change: Option<ChangeKind>,
    /// What that dot counts from, `None` before the first read.
    change_since: Option<ChangesSince>,
    /// A hidden tab's dot counted again from another scope or base.
    recounting: Option<Task<()>>,
    is_in_front: bool,
    read_key: Option<ReadKey>,
    reading: Option<Task<()>>,
    /// The last read failed for want of git.
    is_git_missing: bool,
    pub(super) is_read_owed: bool,
    /// Whether a hidden tab's file is still there, for its strike and dot.
    looking: Option<Task<()>>,
    /// A read's cost takes in the page made from it.
    pub(super) read_pace: ReadPace,
    /// What the bar lays itself out in.
    pub(super) width: f32,
    pub(super) bar_menu: Option<FileTabMenu>,
    pub(super) find: FindState,
    /// The find's matches are places in the page's text, all in a row of its own.
    pub(super) finds_in_page: bool,
    /// The find's matches are rows of a split's right side.
    finds_in_split: bool,
    /// The find text is newer than any rows, so those that land show its first match.
    is_new_find_awaiting_rows: bool,
    #[cfg(target_os = "macos")]
    pub(super) page_memory: Rc<PageMemory>,
    find_field: Option<OpenFindField>,
    /// Cmd+F came while no bar was drawn, so its field takes the keyboard once one is.
    is_find_field_owed_keyboard: bool,
    pub(super) list: UniformListScrollHandle,
    /// How far a split's two columns are scrolled sideways, together.
    pub(super) offset_x: f32,
    pub(super) text_to_show: Option<TextToShow>,
    pub(super) wheel_axis: WheelAxisLock,
    pub(super) measured_columns: Option<MeasuredColumns>,
    /// Where the rows were left, saved or hidden, until they land again.
    pub(super) place: Option<FileTabScroll>,
    pub(super) drawn_layout: Option<DrawnLayout>,
    /// The change the arrows last stepped to, by its place among the file's
    /// changes, which Unified and Split count alike. The view boxes it.
    stepped: Option<usize>,
    /// That change while a hidden tab's rows are away.
    hidden_change: Option<ChangeAnchor>,
    pub(super) selection: Option<TextSelection>,
    pub(super) pointer: SelectionPointer,
    pub(super) gutter: GutterPointer,
    /// Where the rows were scrolled to as the pointer lit the gutter.
    pub(super) gutter_lit_at: Pixels,
    pub(super) cards: ShownCards,
    pub(super) composer: Option<ReviewComposer>,
    /// Where the last Shift and arrow left the selection's caret.
    pub(super) last_caret: Option<Caret>,
    pub(super) text_menu: Option<TextMenu>,
    /// The selection Cmd+F last put in the field.
    taken_find_text: Option<String>,
    pub(super) go_to: Option<GoTo>,
    #[cfg(any(target_os = "linux", test))]
    pub(super) browser_page: TabBrowserPage,
    pub(super) focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl FileTab {
    pub(crate) fn new(
        id: TabId,
        worktree: WorktreeId,
        path: String,
        saved_scroll: Option<FileTabScroll>,
        cx: &mut Context<FileTab>,
    ) -> FileTab {
        LiveViews::note(cx.weak_entity(), cx);
        let hub = file_changes(cx);
        let subscriptions = vec![
            cx.subscribe(&hub, |view, _, change: &FilesChanged, cx| {
                if change.touches(&view.worktree, &view.path) {
                    view.read_soon(cx);
                }
            }),
            cx.observe_global::<WorkspaceState>(|view, cx| {
                view.follow_key(cx);
                view.drop_selection_of_other_layout(cx);
                view.find_in_shown_layout(cx);
            }),
            cx.observe_global::<GitState>(|view, cx| {
                view.follow_key(cx);
                view.read_if_owed(cx);
            }),
            cx.observe_global::<ReviewComments>(|_, cx| cx.notify()),
        ];
        FileTab {
            id,
            worktree,
            path,
            shown: Shown::Nothing,
            page: None,
            is_file_gone: false,
            change: None,
            change_since: None,
            recounting: None,
            is_in_front: false,
            read_key: None,
            reading: None,
            is_git_missing: false,
            is_read_owed: true,
            looking: None,
            read_pace: ReadPace::default(),
            width: 0.0,
            bar_menu: None,
            find: FindState::default(),
            finds_in_page: false,
            finds_in_split: false,
            is_new_find_awaiting_rows: false,
            #[cfg(target_os = "macos")]
            page_memory: Rc::default(),
            find_field: None,
            is_find_field_owed_keyboard: false,
            list: UniformListScrollHandle::new(),
            offset_x: 0.0,
            text_to_show: None,
            wheel_axis: WheelAxisLock::default(),
            measured_columns: None,
            place: saved_scroll,
            drawn_layout: None,
            stepped: None,
            hidden_change: None,
            selection: None,
            pointer: SelectionPointer::default(),
            gutter: GutterPointer::default(),
            gutter_lit_at: Pixels::ZERO,
            cards: ShownCards::default(),
            composer: None,
            last_caret: None,
            text_menu: None,
            taken_find_text: None,
            go_to: None,
            #[cfg(any(target_os = "linux", test))]
            browser_page: TabBrowserPage::default(),
            focus_handle: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    pub(crate) fn content_memory(&self) -> u64 {
        self.shown.content_memory()
    }

    pub(crate) fn is_file_gone(&self) -> bool {
        self.is_file_gone
    }

    pub(crate) fn change(&self) -> Option<ChangeKind> {
        self.change
    }

    /// A tab out of front lets go of its rows and is owed its read, so text
    /// nobody sees holds no memory; back in front it reads at once.
    pub(crate) fn set_in_front(&mut self, is_in_front: bool, cx: &mut Context<FileTab>) {
        if self.is_in_front == is_in_front {
            return;
        }
        self.is_in_front = is_in_front;
        self.bar_menu = None;
        self.text_menu = None;
        if is_in_front {
            self.read_if_owed(cx);
            return;
        }
        // The read let go of below may have been about to find its file gone.
        if self.reading.is_some() {
            self.look_for_hidden_file(cx);
        }
        self.page = None;
        if !self.is_file_gone {
            self.keep_place();
            self.hidden_change = self.stepped_change().or_else(|| self.hidden_change.take());
            self.stepped = None;
            self.let_go_of_rows();
            self.reading = None;
            self.is_read_owed = true;
        }
    }

    fn let_go_of_rows(&mut self) {
        self.shown = Shown::Nothing;
        self.measured_columns = None;
        self.drop_selection();
    }

    /// In front of its group, in a window that is not covered or minimized.
    fn is_on_screen(&self, cx: &App) -> bool {
        self.is_in_front && git_state::reads_shown_tabs(cx)
    }

    /// On screen again after a change it only heard of.
    fn read_if_owed(&mut self, cx: &mut Context<FileTab>) {
        if !self.is_on_screen(cx) {
            return;
        }
        self.looking = None;
        self.recounting = None;
        if self.is_read_owed && self.reading.is_none() {
            self.read_now(cx);
        }
    }

    /// A Search page's hit: its line brought into view and its match selected.
    pub(crate) fn go_to(&mut self, go_to: GoTo, window: &mut Window, cx: &mut Context<FileTab>) {
        if self.shows_page_in_browser(cx) {
            return;
        }
        self.forget_place();
        if let Some(found) = &go_to.found {
            self.show_find_text(&found.text, window, cx);
            // The worktree may have left view while the host answered.
            if worktree_in_view(cx) == Some(&self.worktree) {
                let field = self.bring_up_find_field(window, cx);
                window.focus(&field.focus_handle(cx), cx);
                cx.notify();
            }
        }
        self.go_to = Some(go_to);
        self.apply_go_to(cx);
    }

    #[cfg(test)]
    pub(crate) fn line_to_show_for_test(&self) -> Option<usize> {
        self.go_to.as_ref().map(|it| it.line)
    }

    /// A Review row's comment, whose card is shown over the place kept for the tab.
    pub(crate) fn go_to_comment(&mut self, id: ReviewCommentId, cx: &mut Context<FileTab>) {
        self.go_to = None;
        self.reveal_comment(id, cx);
    }

    pub(super) fn is_read_awaited(&self) -> bool {
        self.is_read_owed || self.reading.is_some()
    }

    fn read_key(&self, cx: &App) -> Option<ReadKey> {
        let order = read_order(&self.worktree, cx)?;
        Some(ReadKey {
            since: order.since,
            algorithm: order.algorithm,
            is_for_split: is_split_chosen(cx),
        })
    }

    /// A read under way as the scope, algorithm, base or layout moves is thrown
    /// away and the next runs at once, not at its pace.
    fn follow_key(&mut self, cx: &mut Context<FileTab>) {
        let key = self.read_key(cx);
        if key.is_some() && key != self.read_key && self.read_key.is_some() {
            self.reading = None;
            self.read_now(cx);
        }
        self.recount_hidden_change(cx);
    }

    /// At the settle, or at the pace of ten times the last read's cost; a
    /// change heard during a read reads once after it. Off screen it is owed.
    fn read_soon(&mut self, cx: &mut Context<FileTab>) {
        self.is_read_owed = true;
        if !self.is_on_screen(cx) {
            return self.look_for_hidden_file(cx);
        }
        if self.reading.is_some() {
            return;
        }
        let wait = self.read_pace.wait();
        self.reading = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(wait).await;
            let _gone = view.update(cx, |view, cx| {
                view.reading = None;
                view.read_now(cx);
                // Covered since, it read nothing of a file that may have gone.
                view.look_for_hidden_file(cx);
            });
        }));
    }

    fn read_now(&mut self, cx: &mut Context<FileTab>) {
        self.read_telling(None, cx);
    }

    /// Reads the file as it now is, an edit nothing has heard of included. The
    /// answer comes once its rows land, and is an error where they never will.
    pub(crate) fn read_afresh(&mut self, cx: &mut Context<FileTab>) -> oneshot::Receiver<()> {
        let (landed, landing) = oneshot::channel();
        self.read_telling(Some(landed), cx);
        landing
    }

    fn read_telling(&mut self, landed: Option<oneshot::Sender<()>>, cx: &mut Context<FileTab>) {
        self.is_read_owed = true;
        if !self.is_on_screen(cx) {
            return;
        }
        let (Some(key), Some(client)) = (self.read_key(cx), Hosts::of_worktree(&self.worktree, cx))
        else {
            return;
        };
        self.is_read_owed = false;
        self.is_git_missing = false;
        self.read_key = Some(key.clone());
        let order = FileReadOrder {
            since: key.since.clone(),
            algorithm: key.algorithm,
        };
        let reading = client.read_file(self.worktree.to_path_buf(), self.path.clone(), order);
        let path = self.path.clone();
        let svg = cx.svg_renderer();
        let shows_text = self.shows_text();
        let is_for_split = key.is_for_split;
        let started = Instant::now();
        self.reading = Some(cx.spawn(async move |view, cx| {
            let read = reading.await;
            let built = match read {
                Ok(read) => {
                    let (is_file_gone, change) = (read.is_file_gone, read.change);
                    let built = cx
                        .background_spawn(async move {
                            built(read, &path, &svg, shows_text, is_for_split)
                        })
                        .await;
                    Ok((built, is_file_gone, change))
                }
                Err(error) => Err(error),
            };
            let _gone = view.update(cx, |view, cx| {
                view.reading = None;
                view.read_pace.note_read(started.elapsed());
                match built {
                    Ok(((built, lines_to_colour), is_file_gone, change))
                        if view.read_key.as_ref() == Some(&key) =>
                    {
                        view.note_change(change, &built, is_file_gone);
                        view.change_since = Some(key.since.clone());
                        view.land(built, is_file_gone, cx);
                        if let Some(lines) = lines_to_colour {
                            view.colour_rows(lines, is_for_split, cx);
                        }
                        if let Some(landed) = landed {
                            let _given_up = landed.send(());
                        }
                    }
                    Ok(_) => {}
                    Err(error) => view.note_read_failed(&error, cx),
                }
                if view.is_read_owed {
                    view.read_soon(cx);
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn note_read_failed(&mut self, error: &ClientError, cx: &mut Context<FileTab>) {
        log_error("reading a file tab's file", error);
        self.is_git_missing = failed_for_want_of_git(error);
        self.apply_go_to(cx);
    }

    /// The dot stays over a read git could not answer, its silence being no
    /// word that nothing changed.
    fn note_change(&mut self, change: Option<ChangeKind>, built: &Built, is_file_gone: bool) {
        if is_file_gone {
            self.change = Some(ChangeKind::Deleted);
        } else if change.is_some() || self.is_file_gone || !built.lacks_gits_answer() {
            self.change = change;
        }
    }

    fn land(&mut self, built: Built, is_file_gone: bool, cx: &mut Context<FileTab>) {
        let was_file_gone = std::mem::replace(&mut self.is_file_gone, is_file_gone);
        let Some(shown) = self.shown.after(built, was_file_gone, is_file_gone) else {
            return self.apply_go_to(cx);
        };
        let stepped = self.stepped_change().or_else(|| self.hidden_change.take());
        let previous = match &self.shown {
            Shown::Text(rows) => Some(rows.clone()),
            _ => None,
        };
        self.measured_columns = None;
        self.shown = shown;
        self.hidden_change = None;
        self.stepped = match &self.shown {
            Shown::Text(rows) => stepped.and_then(|change| change.place_in(&rows.unified)),
            _ => None,
        };
        self.carry_selection(previous.as_deref());
        self.drop_selection_of_other_layout(cx);
        self.follow_changed_rows(previous.as_deref(), cx);
        self.restore_place(cx);
        let is_new_find = self.is_new_find_awaiting_rows && self.shows_text();
        self.search_again(is_new_find, cx);
        self.apply_go_to(cx);
    }

    /// The rows shown, coloured once `lines` are parsed, unless others have
    /// landed by then.
    fn colour_rows(&self, lines: Vec<DiffLine>, is_for_split: bool, cx: &Context<FileTab>) {
        let Shown::Text(rows) = &self.shown else {
            return;
        };
        let (rows, path) = (rows.clone(), self.path.clone());
        let to_colour = rows.as_ref().clone();
        let colouring = cx.background_spawn(async move {
            let started = Instant::now();
            let coloured = coloured_rows(to_colour, &lines, &path, is_for_split);
            (coloured, started.elapsed())
        });
        cx.spawn(async move |view, cx| {
            let (coloured, cost) = colouring.await;
            let _gone = view.update(cx, |view, cx| {
                view.read_pace.last_cost += cost;
                view.land_colours(&rows, coloured, cx);
            });
        })
        .detach();
    }

    fn land_colours(
        &mut self,
        uncoloured: &Arc<FileRows>,
        coloured: FileRows,
        cx: &mut Context<FileTab>,
    ) {
        if !matches!(&self.shown, Shown::Text(shown) if Arc::ptr_eq(shown, uncoloured)) {
            return;
        }
        let coloured = Arc::new(coloured);
        if let Some(measured) = &mut self.measured_columns {
            measured.take_colours(uncoloured, &coloured);
        }
        self.shown = Shown::Text(coloured);
        cx.notify();
    }

    /// Comments and the composer stay on the lines they quote, a gone file's on
    /// those they were written on. A drag down the gutter ends.
    fn follow_changed_rows(&mut self, previous: Option<&FileRows>, cx: &mut Context<FileTab>) {
        let Shown::Text(rows) = &self.shown else {
            return;
        };
        if previous == Some(rows) {
            return;
        }
        // Both name rows of the text before this one.
        self.gutter = GutterPointer::default();
        if self.is_file_gone {
            return;
        }
        let scope = self.scope_of_read(cx);
        follow_comments(&self.worktree, &self.path, &rows.unified, scope, cx);
        if let Some(composer) = &mut self.composer {
            composer.follow_lines(&self.path, &rows.unified, scope);
        }
    }

    /// What the rows were read against.
    pub(super) fn scope_of_read(&self, cx: &App) -> ChangeScope {
        let key = self.read_key.clone().or_else(|| self.read_key(cx));
        key.map_or(ChangeScope::Modified, |key| scope_read_against(&key.since))
    }

    /// Waits for a read on its way, the rows shown being older than the search.
    fn apply_go_to(&mut self, cx: &mut Context<FileTab>) {
        if self.reading.is_some() {
            return;
        }
        // A page's lines are not the file's, so its find selects its first match.
        if self.shows_page(cx) {
            self.go_to = None;
            return;
        }
        let Shown::Text(rows) = &self.shown else {
            return;
        };
        let Some(go_to) = self.go_to.take() else {
            return;
        };
        let line = u32::try_from(go_to.line).unwrap_or(u32::MAX);
        let rows = rows.clone();
        let Some((row, drawn)) = rows
            .searched(shows_split(&rows, cx))
            .iter()
            .enumerate()
            .find(|(_, row)| row.new_number == Some(line))
        else {
            return;
        };
        let is_match_there = go_to
            .found
            .as_ref()
            .is_some_and(|found| self.find.select_at(row, drawn.drawn_offset(found.column)));
        if is_match_there {
            self.show_found_match(cx);
        } else {
            self.reveal_row(row);
        }
        cx.notify();
    }

    /// At the next draw, scrolled only as far as shows it, and not at all where
    /// it shows already.
    pub(super) fn show_text(&mut self, text: TextToShow) {
        self.list.scroll_to_item(
            self.cards.gaps.slot_of(text.row),
            gpui::ScrollStrategy::Nearest,
        );
        self.text_to_show = Some(text);
    }

    fn reveal_row(&self, row: usize) {
        self.list.scroll_to_item_strict_with_offset(
            self.cards.gaps.slot_of(row),
            gpui::ScrollStrategy::Top,
            CONTEXT_ROWS_ABOVE_A_CHANGE,
        );
    }

    pub(crate) fn step_change(&mut self, direction: CycleDirection, cx: &mut Context<FileTab>) {
        let found = self.shown_changes(cx);
        let Some(start) = step(found, self.step_origin(found, cx), direction) else {
            return;
        };
        self.stepped = found.iter().position(|change| change.start == start);
        self.reveal_row(start);
        cx.notify();
    }

    pub(super) fn step_ends(&self, cx: &App) -> (bool, bool) {
        if self.shows_page(cx) {
            return (false, false);
        }
        let found = self.shown_changes(cx);
        let origin = self.step_origin(found, cx);
        (
            step(found, origin, CycleDirection::Previous).is_some(),
            step(found, origin, CycleDirection::Next).is_some(),
        )
    }

    fn shown_changes(&self, cx: &App) -> &[Range<usize>] {
        match &self.shown {
            Shown::Text(rows) => rows.changes(shows_split(rows, cx)),
            _ => &[],
        }
    }

    fn step_origin(&self, found: &[Range<usize>], cx: &App) -> StepOrigin {
        let stepped = self
            .stepped
            .and_then(|place| found.get(place))
            .map(|change| change.start);
        // The list has yet to scroll to the last step.
        if let Some(stepped) = stepped
            && self.list.0.borrow().deferred_scroll_to_item.is_some()
        {
            return StepOrigin::At(stepped);
        }
        let selected = self
            .shown_selection(cx)
            .and_then(TextSelection::row_to_step_from);
        step_origin(stepped, selected, &self.rows_in_view(cx))
    }

    pub(super) fn rows_in_view(&self, cx: &App) -> Range<usize> {
        let handle = &self.list.0.borrow().base_handle;
        let slots = rows_in_view(
            f32::from(handle.offset().y),
            f32::from(handle.bounds().size.height),
            row_height(file_font(cx).1),
        );
        let gaps = &self.cards.gaps;
        gaps.rows_before(slots.start)..gaps.rows_before(slots.end)
    }

    /// The rows of the change last stepped to, which the view boxes.
    pub(super) fn stepped_rows(&self, cx: &App) -> Option<Range<usize>> {
        self.shown_changes(cx).get(self.stepped?).cloned()
    }

    fn stepped_change(&self) -> Option<ChangeAnchor> {
        let Shown::Text(rows) = &self.shown else {
            return None;
        };
        ChangeAnchor::of(&rows.unified, self.stepped?)
    }

    /// The user's, or find's: one off the stepped change lets go of its box,
    /// as the next step counts from here.
    pub(super) fn select(&mut self, selection: TextSelection, cx: &App) {
        let row = selection.range.start.row;
        self.selection = Some(selection);
        if self
            .stepped_rows(cx)
            .is_some_and(|boxed| !boxed.contains(&row))
        {
            self.stepped = None;
        }
    }

    /// The bar draws arrows only over rows with line changes.
    pub(crate) fn refusal_to_step(
        &self,
        direction: CycleDirection,
        cx: &App,
    ) -> Option<BarRefusal> {
        let on_a_page = || self.shows_page(cx).then_some(BarRefusal::ShowsRenderedPage);
        if let Some(refusal) = self.refusal_to_act_on_rows().or_else(on_a_page) {
            return Some(refusal);
        }
        if let Shown::Text(rows) = &self.shown
            && rows.counts.is_empty()
        {
            return Some(BarRefusal::NoChangeThatWay);
        }
        refusal_past_the_ends(self.step_ends(cx), direction)
    }

    /// An image or a notice being read again may yet turn to rows.
    pub(crate) fn refusal_to_act_on_rows(&self) -> Option<BarRefusal> {
        match &self.shown {
            Shown::Nothing if self.is_git_missing => Some(BarRefusal::GitNotFound),
            Shown::Nothing => Some(BarRefusal::NotRead),
            Shown::Image(_) | Shown::Notice(_) if self.reading.is_some() => {
                Some(BarRefusal::NotRead)
            }
            Shown::Image(_) => Some(BarRefusal::ShowsImage),
            Shown::Notice(_) => Some(BarRefusal::ShowsNotice),
            Shown::Text(_) => None,
        }
    }

    fn shows_text(&self) -> bool {
        matches!(self.shown, Shown::Text(_))
    }
}

impl Focusable for FileTab {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use gpui::Entity;
    use multishell_ui::appearance::set_default_appearance_for_test;
    use multishell_ui::components::scroll_bar::{Scrollable, drag_thumb_for_test};

    use super::super::diff::diff_rows::tests::patched_rows;
    use super::super::diff_view::SCROLL_BAR;
    use super::super::drag_selecting::DragSelecting;
    use multishell_core::model::settings::{FileTabLayout, ShortcutOverrides, ShortcutPlatform};

    use super::*;

    pub(super) fn three_rows() -> FileRows {
        let lines: Vec<multishell_daemon::DiffLine> = ["points = 1", "other", "points += 2"]
            .into_iter()
            .enumerate()
            .map(|(index, text)| {
                let number = Some(u32::try_from(index + 1).unwrap());
                multishell_daemon::DiffLine::new(
                    multishell_daemon::LineKind::Context,
                    number,
                    number,
                    text,
                )
            })
            .collect();
        FileRows::build(&lines, false, false)
    }

    fn line_three_with_points() -> GoTo {
        GoTo {
            line: 3,
            found: Some(LineMatch {
                text: "points".to_owned(),
                column: 0,
            }),
        }
    }

    fn one_added_line() -> FileRows {
        FileRows::build(
            &[multishell_daemon::DiffLine::new(
                multishell_daemon::LineKind::Added,
                None,
                Some(1),
                "new",
            )],
            false,
            false,
        )
    }

    #[gpui::test]
    fn a_step_is_refused_until_rows_with_a_change_that_way_are_shown(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(set_default_appearance_for_test);
        let (view, cx) = cx.add_window_view(|_, cx| {
            FileTab::new(
                TabId::new(),
                WorktreeId::new("/repo"),
                "a.rs".to_owned(),
                None,
                cx,
            )
        });
        let refusal = |direction, cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |view, cx| view.refusal_to_step(direction, cx))
        };

        assert_eq!(refusal(CycleDirection::Next, cx), Some(BarRefusal::NotRead));
        view.update(cx, |view, _| view.shown = Shown::Notice(Notice::binary(3)));
        assert_eq!(
            refusal(CycleDirection::Next, cx),
            Some(BarRefusal::ShowsNotice)
        );
        view.update(cx, |view, _| {
            view.shown = Shown::Image(ImageCopies::default())
        });
        assert_eq!(
            refusal(CycleDirection::Next, cx),
            Some(BarRefusal::ShowsImage)
        );
        view.update(cx, |view, _| {
            view.shown = Shown::Text(Arc::new(three_rows()));
        });
        assert_eq!(
            refusal(CycleDirection::Next, cx),
            Some(BarRefusal::NoChangeThatWay)
        );
        view.update(cx, |view, _| {
            view.shown = Shown::Text(Arc::new(one_added_line()));
        });
        assert_eq!(refusal(CycleDirection::Next, cx), None);
        assert_eq!(
            refusal(CycleDirection::Previous, cx),
            Some(BarRefusal::NoChangeThatWay)
        );
    }

    #[gpui::test]
    fn the_search_pages_line_keeps_find_on_its_match_once_the_field_settles(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(set_default_appearance_for_test);
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut view = FileTab::new(
                TabId::new(),
                WorktreeId::new("/repo"),
                "a.rs".to_owned(),
                None,
                cx,
            );
            view.shown = Shown::Text(Arc::new(three_rows()));
            view
        });

        view.update_in(cx, |view, window, cx| {
            view.go_to(line_three_with_points(), window, cx);
        });
        cx.run_until_parked();

        let selected = view.read_with(cx, |view, _| {
            view.find.selected_match().map(|found| found.at)
        });
        assert_eq!(selected, Some(2));
    }

    #[gpui::test]
    fn the_search_pages_line_holds_when_the_file_is_read_after_it_opens(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(set_default_appearance_for_test);
        let (view, cx) = cx.add_window_view(|_, cx| {
            FileTab::new(
                TabId::new(),
                WorktreeId::new("/repo"),
                "a.rs".to_owned(),
                None,
                cx,
            )
        });

        view.update_in(cx, |view, window, cx| {
            view.go_to(line_three_with_points(), window, cx);
        });
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            view.land(Built::Text(three_rows()), false, cx)
        });
        cx.run_until_parked();

        let selected = view.read_with(cx, |view, _| {
            view.find.selected_match().map(|found| found.at)
        });
        assert_eq!(selected, Some(2));
    }

    pub(in crate::files) fn shown_tab(
        cx: &mut gpui::TestAppContext,
    ) -> (Entity<FileTab>, &mut gpui::VisualTestContext) {
        cx.update(set_default_appearance_for_test);
        cx.update(|cx| {
            multishell_ui::key_binding::bind_keys_in(
                super::super::KEY_CONTEXT,
                super::super::shortcuts(&ShortcutOverrides::on(ShortcutPlatform::Mac)),
                cx,
            );
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut view = FileTab::new(
                TabId::new(),
                WorktreeId::new("/repo"),
                "a.rs".to_owned(),
                None,
                cx,
            );
            view.shown = Shown::Text(Arc::new(three_rows()));
            view
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.focus(&view.read(cx).focus_handle.clone(), cx));
        (view, cx)
    }

    pub(in crate::files) fn is_tab_focused(
        view: &Entity<FileTab>,
        cx: &mut gpui::VisualTestContext,
    ) -> bool {
        cx.update(|window, cx| view.read(cx).focus_handle.is_focused(window))
    }

    /// Over `row`'s line number, in the window.
    pub(in crate::files) fn in_gutter(
        view: &Entity<FileTab>,
        row: usize,
        cx: &mut gpui::VisualTestContext,
    ) -> Point {
        let bounds = view.read_with(cx, |view, _| view.list.0.borrow().base_handle.bounds());
        let height = super::super::diff_view::row_height(12.0);
        let top = super::super::diff_view::VERTICAL_INSET + height * row as f32 + height / 2.0;
        gpui::point(
            bounds.origin.x + gpui::px(height + 2.0),
            bounds.origin.y + gpui::px(top),
        )
    }

    pub(in crate::files) type Point = gpui::Point<gpui::Pixels>;

    pub(in crate::files) fn clipboard_text(cx: &mut gpui::VisualTestContext) -> Option<String> {
        cx.read_from_clipboard().and_then(|item| item.text())
    }

    pub(super) fn selected_text(
        view: &Entity<FileTab>,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<String> {
        view.read_with(cx, |view, cx| view.selected_text(cx))
    }

    #[gpui::test]
    fn a_drag_down_the_rows_then_copy_takes_the_lines_it_crossed(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        let (from, to) = (in_gutter(&view, 0, cx), in_gutter(&view, 2, cx));

        cx.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(to, gpui::MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(to, gpui::MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_keystrokes("cmd-c");

        assert_eq!(clipboard_text(cx).as_deref(), Some("points = 1\nother\n"));
    }

    #[gpui::test]
    fn shift_and_the_arrows_grow_the_selection_from_a_click(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        let on_first = in_gutter(&view, 0, cx);
        cx.simulate_click(on_first, gpui::Modifiers::none());

        cx.simulate_keystrokes("shift-down shift-right shift-right cmd-c");
        assert_eq!(clipboard_text(cx).as_deref(), Some("points = 1\not"));
        cx.simulate_keystrokes("shift-end cmd-c");
        assert_eq!(
            clipboard_text(cx).as_deref(),
            Some("points = 1\nother\npoints += 2")
        );
    }

    #[test]
    fn shift_grows_the_selection_by_a_word_to_a_lines_ends_and_by_a_paragraph() {
        for (keys, copied) in [
            ("alt-shift-right", "points"),
            (
                "alt-shift-right alt-shift-right alt-shift-right",
                "points = 1\nother",
            ),
            ("cmd-shift-right", "points = 1"),
            ("alt-shift-down alt-shift-down", "points = 1\nother"),
        ] {
            let mut cx = gpui::TestAppContext::single();
            let (view, cx) = shown_tab(&mut cx);
            let on_first = in_gutter(&view, 0, cx);
            cx.simulate_click(on_first, gpui::Modifiers::none());

            cx.simulate_keystrokes(keys);
            cx.simulate_keystrokes("cmd-c");

            assert_eq!(clipboard_text(cx).as_deref(), Some(copied), "{keys}");
        }
    }

    #[gpui::test]
    fn the_keys_scroll_a_row_a_page_and_to_either_end_and_select_nothing(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        let lines: Vec<_> = (1..=200)
            .map(|line| {
                let kind = multishell_daemon::LineKind::Context;
                multishell_daemon::DiffLine::new(kind, Some(line), Some(line), "text")
            })
            .collect();
        let rows = FileRows::build(&lines, false, false);
        view.update(cx, |view, cx| {
            view.shown = Shown::Text(Arc::new(rows));
            cx.notify();
        });
        cx.run_until_parked();
        let mut scrolled = |keys: &str| {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            view.read_with(cx, |view, _| {
                let handle = view.list.0.borrow().base_handle.clone();
                (
                    -f32::from(handle.offset().y),
                    f32::from(handle.max_offset().y),
                    f32::from(handle.bounds().size.height),
                )
            })
        };
        let row = super::super::diff_view::row_height(12.0);

        assert_eq!(scrolled("down").0, row);
        let (paged, furthest, height) = scrolled("pagedown");
        assert!(paged > height - 2.0 * row && paged <= height + row);
        assert_eq!(scrolled("end").0, furthest);
        assert!(scrolled("pageup").0 < furthest);
        assert_eq!(scrolled("cmd-up").0, 0.0);
        assert!(view.read_with(cx, |view, _| view.selection.is_none()));
    }

    #[gpui::test]
    fn a_right_click_opens_a_menu_whose_copy_takes_the_word_it_fell_on(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        let on_other = in_gutter(&view, 1, cx);
        let right = gpui::MouseButton::Right;

        cx.simulate_mouse_down(on_other, right, gpui::Modifiers::none());
        cx.simulate_mouse_up(on_other, right, gpui::Modifiers::none());
        assert_eq!(view.read_with(cx, |view, _| view.text_menu), Some(on_other));
        let copy = cx.debug_bounds("context-menu-item 2").unwrap().center();
        cx.simulate_click(copy, gpui::Modifiers::none());

        assert_eq!(clipboard_text(cx).as_deref(), Some("other"));
        assert_eq!(view.read_with(cx, |view, _| view.text_menu), None);
    }

    /// Two hundred lines, those at `added` each a change of its own.
    pub(in crate::files) fn long_tab<'a>(
        added: &[usize],
        cx: &'a mut gpui::TestAppContext,
    ) -> (Entity<FileTab>, &'a mut gpui::VisualTestContext) {
        let (view, cx) = shown_tab(cx);
        let lines: Vec<&str> = (0..200)
            .map(|row| {
                if added.contains(&row) {
                    "+new"
                } else {
                    " kept"
                }
            })
            .collect();
        show_rows(&view, &lines, cx);
        (view, cx)
    }

    pub(in crate::files) fn show_rows(
        view: &Entity<FileTab>,
        lines: &[&str],
        cx: &mut gpui::VisualTestContext,
    ) {
        view.update(cx, |view, cx| {
            view.land(Built::Text(patched_rows(lines)), false, cx);
            cx.notify();
        });
        cx.run_until_parked();
    }

    pub(super) fn step(
        view: &Entity<FileTab>,
        direction: CycleDirection,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<usize> {
        view.update(cx, |view, cx| view.step_change(direction, cx));
        cx.run_until_parked();
        boxed_row(view, cx)
    }

    #[gpui::test]
    fn the_stepped_changes_box_stands_in_the_text_clear_of_the_gutter(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = long_tab(&[1, 2], cx);
        step(&view, CycleDirection::Next, cx);

        let edge = cx.debug_bounds("stepped-box 1").unwrap();
        let column = cx.debug_bounds("diff-column 0").unwrap();
        let gutter = view.read_with(cx, |view, _| {
            view.measured_columns.as_ref().unwrap().columns[0].gutter_width
        });

        assert!(edge.left() > column.left() + gpui::px(gutter));
        assert!(edge.right() < column.right());
        assert!(cx.debug_bounds("stepped-box 2").is_some());
        assert!(cx.debug_bounds("stepped-box 3").is_none());
    }

    pub(super) fn boxed_row(
        view: &Entity<FileTab>,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<usize> {
        view.read_with(cx, |view, cx| view.stepped_rows(cx).map(|rows| rows.start))
    }

    #[gpui::test]
    fn a_step_after_a_scroll_by_hand_goes_on_from_what_is_in_view(cx: &mut gpui::TestAppContext) {
        let (view, cx) = long_tab(&[2, 100, 198], cx);
        let row = row_height(12.0);
        assert_eq!(step(&view, CycleDirection::Next, cx), Some(2));

        scroll_list(&view, -100.0 * row, cx);

        assert_eq!(step(&view, CycleDirection::Next, cx), Some(100));
        assert_eq!(step(&view, CycleDirection::Next, cx), Some(198));
        scroll_list(&view, -90.0 * row, cx);
        assert_eq!(step(&view, CycleDirection::Previous, cx), Some(2));
    }

    #[gpui::test]
    fn two_steps_before_a_draw_go_two_changes_on(cx: &mut gpui::TestAppContext) {
        let (view, cx) = long_tab(&[2, 100, 198], cx);

        view.update(cx, |view, cx| {
            view.step_change(CycleDirection::Next, cx);
            view.step_change(CycleDirection::Next, cx);
        });

        assert_eq!(boxed_row(&view, cx), Some(100));
    }

    #[gpui::test]
    fn shift_and_down_with_nothing_selected_starts_at_the_first_row_in_view(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = long_tab(&[], cx);
        scroll_list(&view, -50.0 * row_height(12.0), cx);

        cx.simulate_keystrokes("shift-down");

        let rows = view.read_with(cx, |view, _| {
            let range = view.selection.as_ref().unwrap().range.clone();
            (range.start.row, range.end.row)
        });
        assert_eq!(rows, (50, 51));
    }

    #[gpui::test]
    fn the_box_stays_on_its_change_over_a_re_read_and_a_hide(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        show_rows(&view, &[" a", "-b", "+B", " c", "+d"], cx);
        step(&view, CycleDirection::Next, cx);
        assert_eq!(step(&view, CycleDirection::Next, cx), Some(4));

        show_rows(&view, &["+new", " a", "-b", "+B", " c", "+d", "+e"], cx);
        assert_eq!(boxed_row(&view, cx), Some(5));

        view.update(cx, |view, cx| view.set_in_front(false, cx));
        assert_eq!(boxed_row(&view, cx), None);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        show_rows(&view, &[" a", "-b", "+B", " c", "+d"], cx);
        assert_eq!(boxed_row(&view, cx), Some(4));

        show_rows(&view, &[" a", "-b", "+B", " c"], cx);
        assert_eq!(boxed_row(&view, cx), None);
    }

    #[gpui::test]
    fn the_box_survives_a_second_hide_before_the_rows_are_back(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        show_rows(&view, &[" a", "+b"], cx);
        step(&view, CycleDirection::Next, cx);

        view.update(cx, |view, cx| {
            view.set_in_front(false, cx);
            view.set_in_front(true, cx);
            view.set_in_front(false, cx);
            view.set_in_front(true, cx);
        });
        show_rows(&view, &[" a", "+b"], cx);

        assert_eq!(boxed_row(&view, cx), Some(1));
    }

    #[gpui::test]
    fn a_click_off_the_box_lets_it_go_and_the_next_step_counts_from_the_click(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        show_rows(&view, &["+a", " b", "+c", " d", " e", "+f"], cx);
        assert_eq!(step(&view, CycleDirection::Next, cx), Some(0));
        let (inside, outside) = (in_gutter(&view, 0, cx), in_gutter(&view, 4, cx));

        cx.simulate_click(inside, gpui::Modifiers::none());
        assert_eq!(boxed_row(&view, cx), Some(0));
        cx.simulate_click(outside, gpui::Modifiers::none());
        assert_eq!(boxed_row(&view, cx), None);

        assert_eq!(step(&view, CycleDirection::Next, cx), Some(5));
    }

    fn match_at(line: usize, text: &str, column: usize) -> GoTo {
        let found = Some(LineMatch {
            text: text.to_owned(),
            column,
        });
        GoTo { line, found }
    }

    fn chosen(view: &Entity<FileTab>, cx: &mut gpui::VisualTestContext) -> Option<(usize, usize)> {
        view.read_with(cx, |view, _| {
            let found = view.find.selected_match()?;
            Some((found.at, found.range.start))
        })
    }

    #[gpui::test]
    fn a_search_line_selects_the_match_at_its_column_past_the_lines_tabs(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        show_rows(&view, &[" total", " \ttotals + total\tx", " end"], cx);

        view.update_in(cx, |view, window, cx| {
            view.go_to(match_at(2, "total", 10), window, cx);
        });
        assert_eq!(chosen(&view, cx), Some((1, 13)));
        view.update_in(cx, |view, window, cx| {
            view.go_to(match_at(2, "total\tx", 10), window, cx);
        });
        assert_eq!(chosen(&view, cx), Some((1, 13)));
    }

    #[gpui::test]
    fn a_search_line_waits_for_the_read_on_its_way_unless_a_step_moves_on(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        show_rows(&view, &[" total", " b"], cx);
        let newer = [" b", " b", " total", " total"];
        for (steps, expected) in [(0, (3, 0)), (1, (2, 0))] {
            view.update_in(cx, |view, window, cx| {
                view.reading = Some(Task::ready(()));
                view.go_to(match_at(4, "total", 0), window, cx);
                for _ in 0..steps {
                    view.step_find(CycleDirection::Next, cx);
                }
                view.reading = None;
            });
            show_rows(&view, &newer, cx);
            assert_eq!(chosen(&view, cx), Some(expected), "{steps}");
            show_rows(&view, &[" total", " b"], cx);
        }
    }

    /// A read that finds the file gone, `lines` being its committed text.
    pub(in crate::files) fn show_deleted(
        view: &Entity<FileTab>,
        lines: &[&str],
        cx: &mut gpui::VisualTestContext,
    ) {
        view.update(cx, |view, cx| {
            view.land(Built::Text(patched_rows(lines)), true, cx);
            cx.notify();
        });
        cx.run_until_parked();
    }

    /// As a read against the base branch leaves the tab.
    pub(in crate::files) fn read_under_branch(
        view: &Entity<FileTab>,
        cx: &mut gpui::VisualTestContext,
    ) {
        view.update(cx, |view, cx| {
            view.read_key = Some(ReadKey {
                since: ChangesSince::BranchedFrom("main".to_owned()),
                algorithm: DiffAlgorithm::default(),
                is_for_split: false,
            });
            cx.notify();
        });
        cx.run_until_parked();
    }

    pub(super) fn bind_the_find_field(cx: &mut gpui::VisualTestContext) {
        cx.update(|_, cx| {
            use multishell_ui::components::text_field;
            let bind = multishell_ui::key_binding::bind_keys_in;
            bind(text_field::KEY_CONTEXT, text_field::shortcuts(), cx);
            bind(
                super::super::FIND_FIELD_KEY_CONTEXT,
                crate::find::field_shortcuts(),
                cx,
            );
        });
    }

    #[gpui::test]
    fn a_triple_click_then_copy_takes_the_line_and_its_break(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        let on_other = in_gutter(&view, 1, cx);

        cx.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: on_other,
            modifiers: gpui::Modifiers::none(),
            click_count: 3,
            first_mouse: false,
        });
        cx.simulate_mouse_up(on_other, gpui::MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_keystrokes("cmd-c");

        assert_eq!(clipboard_text(cx).as_deref(), Some("other\n"));
    }

    #[gpui::test]
    fn select_all_then_copy_takes_every_row(cx: &mut gpui::TestAppContext) {
        let (_view, cx) = shown_tab(cx);

        cx.simulate_keystrokes("cmd-a cmd-c");

        assert_eq!(
            clipboard_text(cx).as_deref(),
            Some("points = 1\nother\npoints += 2")
        );
    }

    #[gpui::test]
    fn copy_with_nothing_selected_leaves_the_clipboard_alone(cx: &mut gpui::TestAppContext) {
        let (_view, cx) = shown_tab(cx);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("kept".to_owned()));

        cx.simulate_keystrokes("cmd-c");

        assert_eq!(clipboard_text(cx).as_deref(), Some("kept"));
    }

    #[gpui::test]
    fn the_match_find_lands_on_is_what_copy_takes(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);

        view.update_in(cx, |view, window, cx| {
            view.go_to(line_three_with_points(), window, cx);
        });
        cx.run_until_parked();
        view.update(cx, |view, cx| view.copy_selection(cx));

        assert_eq!(clipboard_text(cx).as_deref(), Some("points"));
    }

    #[gpui::test]
    fn a_hidden_tab_lets_its_selection_go_with_its_rows(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        cx.simulate_keystrokes("cmd-a");

        view.update(cx, |view, cx| view.set_in_front(false, cx));

        assert!(view.read_with(cx, |view, _| view.selection.is_none()));
    }

    pub(in crate::files) fn list_top(
        view: &Entity<FileTab>,
        cx: &mut gpui::VisualTestContext,
    ) -> f32 {
        view.read_with(cx, |view, _| {
            f32::from(view.list.0.borrow().base_handle.offset().y)
        })
    }

    pub(in crate::files) fn scroll_list(
        view: &Entity<FileTab>,
        y: f32,
        cx: &mut gpui::VisualTestContext,
    ) {
        view.read_with(cx, |view, _| {
            let handle = view.list.0.borrow().base_handle.clone();
            handle.set_offset(gpui::point(gpui::px(0.0), gpui::px(y)));
        });
    }

    #[gpui::test]
    fn dragging_the_scroll_bar_to_the_bottom_ends_at_the_last_row_and_selects_nothing(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = long_tab(&[2], cx);

        drag_thumb_for_test(SCROLL_BAR, 5000.0, cx);

        let furthest = view.read_with(cx, |view, cx| view.list.extent(cx).furthest);
        assert!(furthest > 100.0);
        assert_eq!(list_top(&view, cx), -furthest);
        assert!(view.read_with(cx, |view, _| view.selection.is_none()));
    }

    #[gpui::test]
    fn a_tab_hidden_and_shown_again_lands_on_the_line_it_was_left_at(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        let row = super::super::diff_view::row_height(12.0);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        scroll_list(&view, -row, cx);

        view.update(cx, |view, cx| view.set_in_front(false, cx));
        scroll_list(&view, 0.0, cx);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        view.update(cx, |view, cx| {
            view.land(Built::Text(three_rows()), false, cx)
        });

        assert_eq!(list_top(&view, cx), -row);
    }

    #[gpui::test]
    fn a_saved_scroll_lands_when_the_rows_first_come(cx: &mut gpui::TestAppContext) {
        cx.update(set_default_appearance_for_test);
        let saved = FileTabScroll {
            line: 3,
            is_committed_line: false,
            rows_from_line: 0.0,
            x: 20.0,
        };
        let (view, cx) = cx.add_window_view(|_, cx| {
            FileTab::new(
                TabId::new(),
                WorktreeId::new("/repo"),
                "a.rs".to_owned(),
                Some(saved),
                cx,
            )
        });

        view.update(cx, |view, cx| {
            view.land(Built::Text(three_rows()), false, cx)
        });

        let row = super::super::diff_view::row_height(12.0);
        assert_eq!(list_top(&view, cx), -2.0 * row);
        assert_eq!(view.read_with(cx, |view, _| view.offset_x), 20.0);
    }

    #[gpui::test]
    fn the_quit_reads_each_open_tabs_scroll_by_its_line(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        let row = super::super::diff_view::row_height(12.0);
        scroll_list(&view, -row, cx);

        let scrolls = cx.update(|_, cx| super::super::file_tab_scrolls(cx));

        let id = view.read_with(cx, |view, _| view.id);
        assert_eq!(scrolls.get(&id).map(|scroll| scroll.line), Some(2));
    }

    /// A hundred lines, one replaced, then a hundred more: line n sits on
    /// Unified's row n and on Split's row n - 1 past the change.
    pub(super) fn edited_rows() -> FileRows {
        use multishell_daemon::{DiffLine, LineKind};
        let context =
            |number: u32| DiffLine::new(LineKind::Context, Some(number), Some(number), "same");
        let mut lines: Vec<DiffLine> = (1..=100).map(context).collect();
        lines.push(DiffLine::new(LineKind::Removed, Some(101), None, "old"));
        lines.push(DiffLine::new(LineKind::Added, None, Some(101), "new"));
        lines.extend((102..=200).map(context));
        FileRows::build(&lines, false, false)
    }

    #[gpui::test]
    fn a_switch_to_split_keeps_the_line_at_the_top(cx: &mut gpui::TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let (store, _) = multishell_core::store::WorkspaceStore::restored_from(
            multishell_core::store::StateFile::new(folder.path().join("state.json")),
        );
        cx.update(|cx| crate::workspace_state::set_store_for_test(store, cx));
        cx.update(set_default_appearance_for_test);
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut view = FileTab::new(
                TabId::new(),
                WorktreeId::new("/repo"),
                "a.rs".to_owned(),
                None,
                cx,
            );
            view.shown = Shown::Text(Arc::new(edited_rows()));
            view
        });
        cx.run_until_parked();
        let row = super::super::diff_view::row_height(12.0);
        scroll_list(&view, -120.0 * row, cx);

        cx.update(|_, cx| {
            crate::workspace_state::change(cx, |store| {
                store.set_file_tab_layout(FileTabLayout::Split);
            });
        });
        cx.run_until_parked();

        assert_eq!(list_top(&view, cx), -119.0 * row);
    }

    pub(super) fn choose_layout(layout: FileTabLayout, cx: &mut gpui::VisualTestContext) {
        cx.update(|_, cx| {
            crate::workspace_state::change(cx, |store| store.set_file_tab_layout(layout));
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_sideways_scroll_past_the_widest_line_is_drawn_back_within_the_text(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);

        view.update(cx, |view, cx| {
            view.set_width(1_000.0);
            view.offset_x = 5_000.0;
            cx.notify();
        });
        cx.run_until_parked();

        assert_eq!(view.read_with(cx, |view, _| view.offset_x), 0.0);
    }
}
