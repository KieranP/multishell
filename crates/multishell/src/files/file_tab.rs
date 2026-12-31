//! One file tab: its file read through the host's daemon, re-read as the file and its git change,
//! and what it shows of the read. See docs/design/files/file-tabs.md.

mod bar;
#[cfg(any(target_os = "linux", test))]
mod browser_page;
mod cards;
mod find;
#[cfg(test)]
mod find_without_rows_tests;
mod go_to;
mod gutter;
mod hidden;
#[cfg(test)]
mod hidden_dot_tests;
#[cfg(test)]
mod kept_reading_tests;
#[cfg(test)]
mod layout_switch_tests;
mod menus;
#[cfg(test)]
mod order_change_tests;
mod page;
mod page_images;
mod page_source;
mod reads;
mod rows_view;
mod scroll;
mod selection;
mod stepping;
mod text_keys;
mod view;

#[cfg(target_os = "macos")]
use std::rc::Rc;
use std::sync::Arc;

#[cfg(any(target_os = "linux", test))]
use browser_page::TabBrowserPage;
use gpui::{
    App, Context, FocusHandle, Focusable, Pixels, Subscription, Task, UniformListScrollHandle,
};
use multishell_core::model::tabs::{FileTabScroll, TabId};
use multishell_core::model::worktree::WorktreeId;
use multishell_git::{ChangeKind, ChangesSince};

use super::bar_refusal::BarRefusal;
use super::diff::caret_movement::Caret;
use super::diff::change_anchor::ChangeAnchor;
use super::diff::diff_rows::{DiffRow, FileRows};
use super::diff::find_matches::FindState;
use super::diff::text_selection::TextSelection;
use super::drag_selecting::SelectionPointer;
use super::file_changes::{FilesChanged, file_changes};
use super::file_reads::{Built, shows_split};
use super::image_copies::ImageCopies;
use super::live_views::LiveViews;
use super::notice::Notice;
use super::read_pace::ReadPace;
use super::review::{GutterPointer, ReviewComposer};
use super::sideways_scroll::{MeasuredColumns, TextToShow};
use super::text_menu::TextMenu;
use super::wheel_axis::WheelAxisLock;
use crate::find::OpenFindField;
use crate::git_state::GitState;
use crate::review_comments::ReviewComments;
use crate::workspace::{WindowLooks, reads_shown_tabs};
use crate::workspace_state::WorkspaceState;
#[cfg(target_os = "linux")]
pub(crate) use browser_page::keep_browser_pages;
use cards::ShownCards;
#[cfg(test)]
pub(crate) use cards::tests::open_composer_for_test;
pub(crate) use go_to::GoTo;
use menus::FileTabMenu;
#[cfg(target_os = "macos")]
use page::PageMemory;
use page::TabPage;
use reads::ReadKey;
use scroll::DrawnLayout;
pub(crate) use scroll::file_tab_scrolls;

/// What the tab draws under its bar.
#[derive(Clone)]
pub(super) enum Shown {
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

    fn image_copies(&self) -> Option<&ImageCopies> {
        match self {
            Shown::Image(copies) => Some(copies),
            _ => None,
        }
    }

    fn committed_object(&self) -> Option<String> {
        self.image_copies()?.committed_object().map(str::to_owned)
    }

    /// What the tab draws once `built` lands, `None` where the last read stays,
    /// as it does over one git or the disk could not answer.
    fn after(&self, built: Built, was_file_gone: bool, is_file_gone: bool) -> Option<Shown> {
        if is_file_gone && let Some(kept) = self.kept_once_gone() {
            return Some(kept);
        }
        let shown = match built {
            Built::Text(rows) => Some(Shown::Text(Arc::new(rows))),
            Built::Image(copies) => copies.after(self.image_copies()).map(Shown::Image),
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

pub(crate) struct FileTab {
    id: TabId,
    worktree: WorktreeId,
    path: String,
    pub(super) shown: Shown,
    /// Drawn in place of the rows while the tab shows its Rendered side.
    page: Option<TabPage>,
    is_file_gone: bool,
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
    width: f32,
    bar_menu: Option<FileTabMenu>,
    find: FindState,
    /// The find's matches are places in the page's text, all in a row of its own.
    finds_in_page: bool,
    /// The find's matches are rows of a split's right side.
    finds_in_split: bool,
    /// The find text is newer than any rows, so those that land show its first match.
    is_new_find_awaiting_rows: bool,
    #[cfg(target_os = "macos")]
    page_memory: Rc<PageMemory>,
    find_field: Option<OpenFindField>,
    /// Cmd+F came while no bar was drawn, so its field takes the keyboard once one is.
    is_find_field_owed_keyboard: bool,
    list: UniformListScrollHandle,
    /// How far a split's two columns are scrolled sideways, together.
    pub(super) offset_x: f32,
    text_to_show: Option<TextToShow>,
    wheel_axis: WheelAxisLock,
    pub(super) measured_columns: Option<MeasuredColumns>,
    /// Where the rows were left, saved or hidden, until they land again.
    kept_place: Option<FileTabScroll>,
    drawn_layout: Option<DrawnLayout>,
    /// The change the arrows last stepped to, by its place among the file's
    /// changes, which Unified and Split count alike. The view boxes it.
    stepped: Option<usize>,
    /// That change while the rows are away.
    unread_change: Option<ChangeAnchor>,
    selection: Option<TextSelection>,
    pointer: SelectionPointer,
    gutter: GutterPointer,
    /// Where the rows were scrolled to as the pointer lit the gutter.
    gutter_lit_at: Pixels,
    cards: ShownCards,
    composer: Option<ReviewComposer>,
    /// Where the last Shift and arrow left the selection's caret.
    last_caret: Option<Caret>,
    text_menu: Option<TextMenu>,
    /// The selection Cmd+F last put in the field.
    taken_find_text: Option<String>,
    go_to: Option<GoTo>,
    #[cfg(any(target_os = "linux", test))]
    browser_page: TabBrowserPage,
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl FileTab {
    pub(super) fn rows(&self) -> Option<&Arc<FileRows>> {
        match &self.shown {
            Shown::Text(rows) => Some(rows),
            _ => None,
        }
    }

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
            cx.observe_global::<GitState>(FileTab::read_what_moved),
            cx.observe_global::<WindowLooks>(FileTab::read_what_moved),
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
            kept_place: saved_scroll,
            drawn_layout: None,
            stepped: None,
            unread_change: None,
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
            self.unread_change = self.stepped_change().or_else(|| self.unread_change.take());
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
        self.is_in_front && reads_shown_tabs(cx)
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

    /// As `refusal_to_act_on_rows`, and refused too over a rendered page, which draws none.
    pub(super) fn refusal_to_act_on_drawn_rows(&self, cx: &App) -> Option<BarRefusal> {
        let on_a_page = || self.shows_page(cx).then_some(BarRefusal::ShowsRenderedPage);
        self.refusal_to_act_on_rows().or_else(on_a_page)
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
pub(super) mod tests;
