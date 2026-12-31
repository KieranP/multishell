//! Whether the tabs shown in a covered window read, over real git and this machine's daemon.

use multishell_core::model::worktree::WorktreeId;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{App, Entity, WindowHandle, WindowVisibility};
use multishell_core::model::settings::FileTabLayout;
use multishell_core::store::WorkspaceStore;
use multishell_daemon::test_support::LinkedDaemon;
use multishell_git::ChangeKind;
use multishell_highlight::Role;

use super::file_changes::{FilesChanged, hear_files_changed};
use super::file_tab::FileTab;
use super::review::HostsReviewCards;
use crate::git_state;
use crate::test_support::scratch_project::{
    Scratch, cut_link, git, scratch, scratch_on_a_host, stall_link,
};
use crate::workspace::Workspace;
use crate::workspace::tests::show_window_in;
use crate::workspace_state::{change, saved_workspace};

const PATH: &str = "a.rs";
pub(super) const PAST_ANY_PACE: Duration = Duration::from_secs(600);

/// A window on `a.rs` with its second line changed, in the tab `open` opens.
pub(super) struct EditedFileInAWindow {
    pub(super) scratch: Scratch,
    window: WindowHandle<Workspace>,
    file: PathBuf,
}

impl EditedFileInAWindow {
    pub(super) fn with(open: impl FnOnce(&mut WorkspaceStore, &Path)) -> EditedFileInAWindow {
        Self::over(scratch(), git_state::start, open)
    }

    /// Nothing but the window's own coming and going moves a view.
    pub(super) fn with_no_git_watch(
        open: impl FnOnce(&mut WorkspaceStore, &Path),
    ) -> EditedFileInAWindow {
        Self::over(scratch(), |_| {}, open)
    }

    /// Its project is on a host whose link stalls as `open`'s tab is about to read.
    pub(super) fn stalled_on_a_host(
        open: impl FnOnce(&mut WorkspaceStore, &Path),
    ) -> (EditedFileInAWindow, LinkedDaemon) {
        let (scratch, daemon) = scratch_on_a_host();
        let opened = Self::over(scratch, git_state::start, |_, _| {});
        let repository = opened.scratch.repository.clone();
        opened.scratch.cx.update(|cx| {
            stall_link(&daemon, cx);
            change(cx, |store| open(store, &repository));
        });
        opened.scratch.cx.run_until_parked();
        (opened, daemon)
    }

    fn over(
        mut scratch: Scratch,
        start_git_watch: impl FnOnce(&mut App),
        open: impl FnOnce(&mut WorkspaceStore, &Path),
    ) -> EditedFileInAWindow {
        let repository = WorktreeId::new(&scratch.repository);
        let file = repository.join(PATH);
        std::fs::write(&file, "one\ntwo\nthree\n").unwrap();
        git(&repository, &["add", PATH]);
        git(&repository, &["commit", "-q", "-m", "a"]);
        std::fs::write(&file, "one\nedited\nthree\n").unwrap();
        scratch.cx.update(|cx| {
            start_git_watch(cx);
            change(cx, |store| {
                open(store, &repository);
                store.select_worktree(Some(&repository));
            });
        });
        let window = show_window_in(&mut scratch.cx);
        scratch.cx.run_until_parked();
        EditedFileInAWindow {
            scratch,
            window,
            file,
        }
    }

    pub(super) fn set_visibility(&self, visibility: WindowVisibility) {
        let cx = &self.scratch.cx;
        cx.simulate_window_visibility_change(self.window.into(), visibility);
        cx.run_until_parked();
    }

    pub(super) fn save(&self, second_line: &str) {
        std::fs::write(&self.file, format!("one\n{second_line}\nthree\n")).unwrap();
        self.tell_of_a_change();
    }

    /// Its last line, inside a comment in the last commit, is code on disk.
    fn uncomment_last_line<V: HostsReviewCards>(&mut self, view: &Entity<V>) {
        let repository = &self.scratch.repository;
        std::fs::write(&self.file, "one\n/*\nthree\n*/\n").unwrap();
        git(repository, &["commit", "-qam", "comment"]);
        self.save("uncommented");
        self.wait_out_the_pace();
        self.until_shown(view, "uncommented");
    }

    fn choose_split(&self) {
        self.scratch
            .cx
            .update(|cx| change(cx, |store| store.set_file_tab_layout(FileTabLayout::Split)));
        self.scratch.cx.run_until_parked();
    }

    pub(super) fn delete(&self) {
        std::fs::remove_file(&self.file).unwrap();
        self.tell_of_a_change();
    }

    fn tell_of_a_change(&self) {
        let change = FilesChanged {
            worktree: WorktreeId::new(&self.scratch.repository),
            paths: Some(vec![PATH.to_owned()]),
        };
        self.scratch.cx.update(|cx| hear_files_changed(change, cx));
    }

    pub(super) fn wait_out_the_pace(&self) {
        let cx = &self.scratch.cx;
        cx.executor().advance_clock(PAST_ANY_PACE);
        cx.run_until_parked();
    }

    #[track_caller]
    pub(super) fn until_shown<V: HostsReviewCards>(&mut self, view: &Entity<V>, line: &str) {
        // A change the daemon heard for itself may have a read waiting on the clock.
        self.scratch.until(|cx| {
            cx.executor().advance_clock(PAST_ANY_PACE);
            cx.run_until_parked();
            cx.read(|cx| shows_line(view, line, cx))
        });
    }

    pub(super) fn window(&self) -> WindowHandle<Workspace> {
        self.window
    }

    fn file_tab(&mut self) -> Entity<FileTab> {
        let repository = WorktreeId::new(&self.scratch.repository);
        self.window
            .update(&mut self.scratch.cx, |workspace, _, cx| {
                let id = saved_workspace(cx).unwrap().file_tabs[0].id;
                let area = workspace.tab_area_of(&repository, cx).unwrap();
                area.read(cx).file_tab(id).unwrap().clone()
            })
            .unwrap()
    }
}

pub(super) fn shows_line<V: HostsReviewCards>(view: &Entity<V>, line: &str, cx: &App) -> bool {
    let rows = view.read(cx).rows_of(PATH);
    rows.is_some_and(|rows| rows.unified.iter().any(|row| row.text == line))
}

/// Whether Split's left and right columns draw the last line as a comment.
fn last_line_is_commented<V: HostsReviewCards>(view: &Entity<V>, cx: &App) -> Option<[bool; 2]> {
    let rows = view.read(cx).rows_of(PATH)?;
    let split = rows.split.as_ref()?;
    Some([&split.committed, &split.on_disk].map(|column| {
        let last = column.iter().find(|row| row.text == "three").unwrap();
        last.spans.iter().any(|(_, role)| *role == Role::Comment)
    }))
}

#[track_caller]
pub(super) fn choosing_split_colours_the_left_column<V: HostsReviewCards>(
    opened: &mut EditedFileInAWindow,
    view: &Entity<V>,
) {
    opened.uncomment_last_line(view);
    let commented = opened
        .scratch
        .cx
        .read(|cx| last_line_is_commented(view, cx));
    assert_eq!(commented, Some([false, false]));

    opened.choose_split();

    opened.scratch.until(|cx| {
        let commented = cx.read(|cx| last_line_is_commented(view, cx));
        commented == Some([true, false])
    });
}

#[track_caller]
pub(super) fn opened_in_a_file_tab() -> (EditedFileInAWindow, Entity<FileTab>) {
    let mut opened = EditedFileInAWindow::with(|store, repository| {
        store.open_file_tab(PATH, &WorktreeId::new(repository));
    });
    let view = opened.file_tab();
    opened.until_shown(&view, "edited");
    (opened, view)
}

#[test]
fn a_file_tab_in_a_covered_window_is_owed_its_read_until_the_window_shows() {
    let (mut opened, view) = opened_in_a_file_tab();

    opened.set_visibility(WindowVisibility::Hidden);
    opened.save("saved behind");
    opened.wait_out_the_pace();
    opened.scratch.cx.read(|cx| {
        assert!(view.read(cx).is_read_owed);
        assert!(shows_line(&view, "edited", cx));
    });

    opened.set_visibility(WindowVisibility::Visible);
    opened.until_shown(&view, "saved behind");
}

#[test]
fn a_window_shown_again_has_its_file_tab_read_though_nothing_else_changed() {
    let mut opened = EditedFileInAWindow::with_no_git_watch(|store, repository| {
        store.open_file_tab(PATH, &WorktreeId::new(repository));
    });
    let view = opened.file_tab();
    opened.until_shown(&view, "edited");

    opened.set_visibility(WindowVisibility::Hidden);
    opened.save("saved behind");
    opened.wait_out_the_pace();
    opened.set_visibility(WindowVisibility::Visible);

    opened.until_shown(&view, "saved behind");
}

#[test]
fn a_deletion_strikes_a_file_tab_in_a_covered_window_at_once_and_its_return_unstrikes_it() {
    let (mut opened, view) = opened_in_a_file_tab();

    opened.set_visibility(WindowVisibility::Hidden);
    opened.delete();
    opened
        .scratch
        .until(|cx| cx.read(|cx| view.read(cx).is_file_gone()));
    opened.scratch.cx.read(|cx| {
        assert_eq!(view.read(cx).change(), Some(ChangeKind::Deleted));
        assert!(view.read(cx).is_read_owed);
        assert!(shows_line(&view, "edited", cx));
    });

    opened.save("written again");
    opened
        .scratch
        .until(|cx| cx.read(|cx| !view.read(cx).is_file_gone()));
    assert!(opened.scratch.cx.read(|cx| view.read(cx).is_read_owed));

    opened.set_visibility(WindowVisibility::Visible);
    opened.until_shown(&view, "written again");
}

#[test]
fn a_deletion_heard_just_before_the_window_is_covered_strikes_the_file_tab_too() {
    let (mut opened, view) = opened_in_a_file_tab();

    opened.delete();
    opened.set_visibility(WindowVisibility::Hidden);
    opened.wait_out_the_pace();

    opened
        .scratch
        .until(|cx| cx.read(|cx| view.read(cx).is_file_gone()));
    assert!(opened.scratch.cx.read(|cx| view.read(cx).is_read_owed));
}

#[test]
fn a_read_the_connection_cut_off_sets_no_pace_for_the_next() {
    let (mut opened, daemon) = EditedFileInAWindow::stalled_on_a_host(|store, repository| {
        store.open_file_tab(PATH, &WorktreeId::new(repository));
    });
    let view = opened.file_tab();
    assert!(opened.scratch.cx.read(|cx| view.read(cx).is_read_awaited()));

    opened.scratch.cx.update(|cx| cut_link(&daemon, cx));
    opened
        .scratch
        .until(|cx| cx.read(|cx| !view.read(cx).is_read_awaited()));

    let cost = opened
        .scratch
        .cx
        .read(|cx| view.read(cx).read_pace.last_cost);
    assert_eq!(cost, Duration::ZERO);
}
