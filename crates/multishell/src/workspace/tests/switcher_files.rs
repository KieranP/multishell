use std::time::Duration;

use multishell_git::FileMarks;

use super::*;
use crate::quick_switcher::SwitcherScope;
use crate::scratch_project::{Scratch, scratch};

struct Choosing {
    scratch: Scratch,
    window: WindowHandle<Workspace>,
}

impl Choosing {
    fn over_the_board() -> Choosing {
        let mut scratch = scratch();
        std::fs::write(scratch.repository.join("a.txt"), "one\n").unwrap();
        std::fs::write(scratch.repository.join("a.bin"), [0, 159, 146, 150]).unwrap();
        std::os::unix::fs::symlink("a.txt", scratch.repository.join("link.txt")).unwrap();
        let repository = scratch.repository.clone();
        let window = show_window_in(&mut scratch.cx);
        scratch.cx.update(|cx| {
            change(cx, |store| {
                store.select_worktree(Some(&WorktreeId::new(&repository)));
                store.set_expanded(&ProjectId::new(&repository), false);
            });
            agents::set_board_shown(true, cx);
        });
        scratch.cx.run_until_parked();
        Choosing { scratch, window }
    }

    fn choose(&mut self, path: &str) {
        let target = SwitcherTarget::File {
            path: path.to_owned(),
            worktree: WorktreeId::new(&self.scratch.repository),
        };
        self.window
            .update(&mut self.scratch.cx, |workspace, window, cx| {
                workspace.act_on_switcher_choice(target, window, cx);
            })
            .unwrap();
    }

    fn open_tabs(cx: &TestAppContext) -> Vec<String> {
        cx.read(|cx| {
            let workspace = saved_workspace(cx).unwrap();
            workspace
                .file_tabs
                .iter()
                .map(|it| it.path.clone())
                .collect()
        })
    }

    fn is_board_shown(&self) -> bool {
        self.scratch.cx.read(agents::is_board_shown)
    }

    fn is_project_expanded(&self) -> bool {
        let saved = |cx: &App| saved_workspace(cx).unwrap().projects[0].is_expanded;
        self.scratch.cx.read(saved)
    }
}

#[test]
fn a_file_chosen_over_the_board_takes_it_down_and_expands_its_project_once_it_opens() {
    for path in ["a.txt", "link.txt"] {
        let mut choosing = Choosing::over_the_board();

        choosing.choose(path);
        assert!(choosing.is_board_shown(), "{path}");
        choosing
            .scratch
            .until(|cx| !Choosing::open_tabs(cx).is_empty());
        choosing.scratch.cx.run_until_parked();

        assert_eq!(Choosing::open_tabs(&choosing.scratch.cx), ["a.txt"]);
        assert!(!choosing.is_board_shown(), "{path}");
        assert!(choosing.is_project_expanded(), "{path}");
    }
}

#[test]
fn a_file_no_tab_opens_leaves_the_board_up_and_its_project_collapsed() {
    let mut choosing = Choosing::over_the_board();

    choosing.choose("a.bin");
    choosing.scratch.until(|cx| cx.read(beeps_for_test) == 1);

    assert!(choosing.is_board_shown());
    assert!(!choosing.is_project_expanded());
}

#[test]
fn a_board_raised_after_a_file_is_chosen_stays_up_as_the_file_opens() {
    let mut choosing = Choosing::over_the_board();
    choosing
        .scratch
        .cx
        .update(|cx| agents::set_board_shown(false, cx));

    choosing.choose("a.txt");
    choosing
        .scratch
        .cx
        .update(|cx| agents::set_board_shown(true, cx));
    choosing
        .scratch
        .until(|cx| !Choosing::open_tabs(cx).is_empty());
    choosing.scratch.cx.run_until_parked();

    assert!(choosing.is_board_shown());
    assert!(choosing.is_project_expanded());
}

#[test]
fn hidden_files_shown_or_hidden_while_the_switcher_is_up_join_and_leave_its_list() {
    let mut scratch = scratch();
    let repository = WorktreeId::new(&scratch.repository);
    std::fs::write(repository.join(".gitignore"), "*.log\n").unwrap();
    std::fs::write(repository.join("run.log"), "").unwrap();
    std::fs::write(repository.join("run.txt"), "").unwrap();
    let show_hidden = |scratch: &mut Scratch, is_shown| {
        scratch.cx.update(|cx| {
            change(cx, |store| store.set_shows_ignored_files(is_shown));
        });
    };
    show_hidden(&mut scratch, false);
    let window = show_window_in(&mut scratch.cx);
    scratch.cx.update(|cx| {
        change(cx, |store| store.select_worktree(Some(&repository)));
    });
    window
        .update(&mut scratch.cx, |workspace, window, cx| {
            workspace.show_quick_switcher(Some(SwitcherScope::Files), window, cx);
            let switcher = workspace.quick_switcher().unwrap().clone();
            switcher.update(cx, |switcher, cx| switcher.type_text("run", cx));
        })
        .unwrap();
    let lists = |cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, _, cx| {
                let switcher = workspace.quick_switcher().unwrap().clone();
                let results = switcher.update(cx, |switcher, cx| switcher.results(cx));
                let rows = results.sections.into_iter().flat_map(|it| it.rows);
                rows.map(|row| row.title).collect::<Vec<_>>()
            })
            .unwrap()
    };
    scratch.until(|cx| lists(cx) == ["run.txt"]);

    show_hidden(&mut scratch, true);
    assert_eq!(lists(&mut scratch.cx), ["run.txt"]);
    scratch.until(|cx| lists(cx) == ["run.txt", "run.log"]);

    show_hidden(&mut scratch, false);
    scratch.until(|cx| lists(cx) == ["run.txt"]);
}

/// The Files page over a repository holding `run.txt`, its list read.
struct ListedFilesPage {
    scratch: Scratch,
    window: WindowHandle<Workspace>,
}

impl ListedFilesPage {
    fn new() -> ListedFilesPage {
        let mut scratch = scratch();
        let repository = WorktreeId::new(&scratch.repository);
        std::fs::write(repository.join("run.txt"), "").unwrap();
        let window = show_window_in(&mut scratch.cx);
        scratch.cx.update(|cx| {
            change(cx, |store| {
                store.select_worktree(Some(&repository));
                store.set_shows_files_panel(true);
                store.set_files_panel_mode(PanelPage::Files.mode());
            });
            git_state::start(true, cx);
        });
        let mut page = ListedFilesPage { scratch, window };
        page.until_the_panels_list_is_current();
        page
    }

    fn until_the_panels_list_is_current(&mut self) {
        let window = self.window;
        let repository = WorktreeId::new(&self.scratch.repository);
        self.scratch.until(|cx| {
            cx.executor().advance_clock(Duration::from_secs(5));
            window
                .update(cx, |workspace, _, cx| {
                    let panel = workspace.files_panel.read(cx);
                    panel
                        .last_listing(&repository, cx)
                        .is_some_and(|last| last.is_current)
                })
                .unwrap()
        });
    }

    /// The files the switcher lists for `run` as it opens, and whether it asked
    /// git for them.
    fn open_switcher(&mut self) -> (Vec<String>, bool) {
        self.window
            .update(&mut self.scratch.cx, |workspace, window, cx| {
                workspace.show_quick_switcher(Some(SwitcherScope::Files), window, cx);
                let switcher = workspace.quick_switcher().unwrap().clone();
                switcher.update(cx, |switcher, cx| {
                    switcher.type_text("run", cx);
                    let results = switcher.results(cx);
                    let rows = results.sections.into_iter().flat_map(|it| it.rows);
                    let listed = rows.map(|row| row.title).collect();
                    (listed, switcher.files_landed(cx).is_some())
                })
            })
            .unwrap()
    }
}

#[test]
fn the_switcher_lists_the_files_the_panel_holds_and_asks_git_for_none() {
    let mut page = ListedFilesPage::new();

    assert_eq!(page.open_switcher(), (vec!["run.txt".to_owned()], false));
}

#[test]
fn files_that_moved_since_the_panel_listed_them_are_listed_as_held_and_asked_for_again() {
    let mut page = ListedFilesPage::new();
    let moved = WorktreeStatus {
        marks: FileMarks {
            listing: 77,
            contents: 1,
        },
        ..WorktreeStatus::default()
    };
    let repository = WorktreeId::new(&page.scratch.repository);
    page.scratch
        .cx
        .update(|cx| git_state::hear_status_for_test(repository, moved, cx));

    assert_eq!(page.open_switcher(), (vec!["run.txt".to_owned()], true));
}
