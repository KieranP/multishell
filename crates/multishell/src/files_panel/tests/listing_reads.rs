use std::cell::Cell;
use std::rc::Rc;

use multishell_core::model::settings::GitStatusIndicator;
use multishell_daemon::{FileMarks, WorktreeStatus};

use super::*;
use crate::git_state::{
    default_branch_for_test, hear_default_branch_for_test, hear_status_for_test,
};
use crate::scratch_project::{Scratch, git, scratch};

struct ListedProject {
    scratch: Scratch,
    window: gpui::WindowHandle<FilesPanel>,
}

impl ListedProject {
    /// The panel on `page` over a scratch repository `prepare` has written to.
    fn over(page: PanelPage, prepare: impl FnOnce(&Path)) -> ListedProject {
        let mut scratch = scratch();
        prepare(&scratch.repository);
        let repository = scratch.repository.clone();
        scratch.cx.update(|cx| {
            change(cx, |store| {
                store.select_worktree(Some(&repository));
                store.set_shows_files_panel(true);
                store.set_files_panel_mode(page.mode());
            });
            git_state::start(true, cx);
        });
        let window = open_panel(&mut scratch.cx);
        ListedProject { scratch, window }
    }

    fn set_scope(&mut self, scope: ChangeScope) {
        self.scratch
            .cx
            .update(|cx| change(cx, |store| store.set_change_scope(scope)));
    }

    fn listed(&mut self, page: PanelPage) -> Vec<String> {
        listed_in(self.window, page, &mut self.scratch.cx)
    }

    fn footer(&mut self) -> String {
        let footer = self
            .window
            .update(&mut self.scratch.cx, |panel, _, cx| {
                file_rows::panel_footer_text(panel, PanelPage::Changes, cx)
            })
            .unwrap();
        footer.changes
    }

    fn is_reading(&mut self) -> bool {
        self.window
            .update(&mut self.scratch.cx, |panel, _, cx| {
                panel.is_reading(PanelPage::Changes, cx)
            })
            .unwrap()
    }

    fn until_listed(&mut self, page: PanelPage, paths: &[&str]) {
        let window = self.window;
        self.scratch
            .until(|cx| listed_in(window, page, cx) == paths);
    }

    /// Past the reads that follow git's first answers, so a later one is for
    /// what the test moved.
    fn until_settled(&mut self, page: PanelPage, paths: &[&str]) {
        let repository = self.scratch.repository.clone();
        self.scratch.until(|cx| {
            cx.update(|cx| {
                let search = git_state::default_branch_search(&repository, cx);
                search != git_state::DefaultBranchSearch::Looking
                    && git_state::status_of(&repository, cx).is_some()
            })
        });
        self.until_listed(page, paths);
        self.until_panel(|panel, cx| {
            let state = panel.shown_state().unwrap();
            let key = listing_key(panel.worktree.as_ref().unwrap(), page, cx);
            state.reading.is_none() && state.listed_key == key
        });
    }

    fn until_panel(&mut self, holds: impl Fn(&FilesPanel, &Context<FilesPanel>) -> bool) {
        let window = self.window;
        self.scratch
            .until(|cx| window.update(cx, |panel, _, cx| holds(panel, cx)).unwrap());
    }
}

fn listed_in(
    window: gpui::WindowHandle<FilesPanel>,
    page: PanelPage,
    cx: &mut TestAppContext,
) -> Vec<String> {
    let rows = window.update(cx, |panel, _, cx| panel.rows(page, cx));
    rows.unwrap().iter().map(|row| row.path.clone()).collect()
}

fn commit(repository: &Path, file: &str, text: &str) {
    std::fs::write(repository.join(file), text).unwrap();
    git(repository, &["add", file]);
    git(repository, &["commit", "-q", "-m", file]);
}

#[test]
fn a_new_file_renamed_is_listed_by_the_name_it_has_now() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        std::fs::write(repository.join("notes.txt"), "a\n").unwrap();
    });
    project.until_settled(PanelPage::Files, &["notes.txt"]);

    let repository = project.scratch.repository.clone();
    std::fs::rename(repository.join("notes.txt"), repository.join("ideas.txt")).unwrap();

    project.until_listed(PanelPage::Files, &["ideas.txt"]);
}

#[test]
fn a_commit_dropped_with_every_count_unmoved_takes_its_file_off_the_list() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        commit(repository, "kept.txt", "a\n");
        commit(repository, "dropped.txt", "a\n");
    });
    project.until_settled(PanelPage::Files, &["dropped.txt", "kept.txt"]);

    let repository = project.scratch.repository.clone();
    git(&repository, &["reset", "-q", "--hard", "HEAD~1"]);

    project.until_listed(PanelPage::Files, &["kept.txt"]);
}

#[test]
fn an_edit_back_to_the_bases_text_leaves_the_branch_list_under_either_indicator() {
    for (indicator, insertions) in [
        (GitStatusIndicator::StagedAndUnstaged, 1),
        (GitStatusIndicator::StagedOnly, 0),
    ] {
        let mut project = ListedProject::over(PanelPage::Changes, |repository| {
            commit(repository, "a.txt", "one\n");
            git(repository, &["checkout", "-q", "-b", "feature"]);
            commit(repository, "a.txt", "two\n");
            std::fs::write(repository.join("a.txt"), "three\n").unwrap();
        });
        project.scratch.cx.update(|cx| {
            change(cx, |store| {
                store.set_git_status_indicator(indicator);
                store.set_change_scope(ChangeScope::Branch);
            });
        });
        let repository = project.scratch.repository.clone();
        project.until_panel(|_, cx| {
            git_state::status_of(&repository, cx)
                .is_some_and(|it| (it.ahead, it.insertions) == (1, insertions))
        });
        project.until_settled(PanelPage::Changes, &["a.txt"]);

        std::fs::write(repository.join("a.txt"), "one\n").unwrap();

        project.until_listed(PanelPage::Changes, &[]);
        assert_eq!(project.footer(), "No changes since main");
    }
}

#[test]
fn under_branch_a_project_with_no_base_lists_nothing_and_says_so() {
    let mut project = ListedProject::over(PanelPage::Changes, |repository| {
        git(repository, &["branch", "-m", "trunk"]);
        std::fs::write(repository.join("notes.txt"), "a\n").unwrap();
    });
    project.until_settled(PanelPage::Changes, &["notes.txt"]);

    project.set_scope(ChangeScope::Branch);

    assert_eq!(project.listed(PanelPage::Changes), [""; 0]);
    assert_eq!(project.footer(), "No base branch to compare with");
    assert!(!project.is_reading());

    project.set_scope(ChangeScope::Modified);
    project.until_listed(PanelPage::Changes, &["notes.txt"]);
}

#[test]
fn branch_counts_from_the_base_though_a_tag_has_its_name() {
    let mut project = ListedProject::over(PanelPage::Changes, |repository| {
        git(repository, &["checkout", "-q", "-b", "feature"]);
        commit(repository, "own.txt", "one\n");
        git(repository, &["tag", "main"]);
    });
    project.until_settled(PanelPage::Changes, &[]);

    project.set_scope(ChangeScope::Branch);

    project.until_settled(PanelPage::Changes, &["own.txt"]);
}

#[test]
fn before_its_projects_first_scan_branch_lists_nothing_and_claims_no_missing_base() {
    let mut project = ListedProject::over(PanelPage::Changes, |repository| {
        std::fs::write(repository.join("notes.txt"), "a\n").unwrap();
    });
    project.until_settled(PanelPage::Changes, &["notes.txt"]);

    project.scratch.cx.update(|cx| {
        cx.set_global(GitState::default());
        change(cx, |store| store.set_change_scope(ChangeScope::Branch));
    });

    assert_eq!(project.listed(PanelPage::Changes), [""; 0]);
    assert_eq!(project.footer(), "");
    assert!(project.is_reading());
}

#[test]
fn a_new_scope_draws_none_of_the_last_ones_changes_until_its_own_land() {
    let mut project = ListedProject::over(PanelPage::Changes, |repository| {
        commit(repository, "a.txt", "one\n");
        git(repository, &["checkout", "-q", "-b", "feature"]);
        commit(repository, "committed.txt", "one\n");
        std::fs::write(repository.join("notes.txt"), "a\n").unwrap();
    });
    project.until_settled(PanelPage::Changes, &["notes.txt"]);

    for (scope, paths) in [
        (
            ChangeScope::Branch,
            &["committed.txt", "notes.txt"] as &[&str],
        ),
        (ChangeScope::Modified, &["notes.txt"]),
    ] {
        project.set_scope(scope);

        assert_eq!(project.listed(PanelPage::Changes), [""; 0], "{scope:?}");
        assert_eq!(project.footer(), "", "{scope:?}");
        assert!(project.is_reading(), "{scope:?}");
        project.until_listed(PanelPage::Changes, paths);
        assert_eq!(
            project.footer(),
            match paths.len() {
                1 => "1 changed file ·",
                _ => "2 changed files ·",
            }
        );
    }
}

#[test]
fn a_failure_against_the_last_base_is_not_said_of_the_new_one() {
    let mut project = ListedProject::over(PanelPage::Changes, |_| {});
    let repository = project.scratch.repository.clone();
    let hear_base = |project: &mut ListedProject, name: &str| {
        let base = default_branch_for_test(name);
        project.scratch.cx.update(|cx| {
            hear_default_branch_for_test(repository.clone(), Some(base), cx);
        });
    };
    project.until_settled(PanelPage::Changes, &[]);
    project.set_scope(ChangeScope::Branch);
    hear_base(&mut project, "gone");
    project.until_panel(|panel, cx| {
        let footer = file_rows::panel_footer_text(panel, PanelPage::Changes, cx);
        footer.changes == "Could not read the changes since gone"
    });

    hear_base(&mut project, "elsewhere");

    assert_eq!(project.footer(), "");
}

#[test]
fn a_list_is_read_again_for_what_it_draws_and_not_for_the_rest_of_a_status() {
    let panel = panel_window();
    let worktree = PathBuf::from(REPOSITORY);
    let base = default_branch_for_test("main");
    let marked = |listing, contents| WorktreeStatus {
        marks: FileMarks { listing, contents },
        ..WorktreeStatus::default()
    };
    let first = marked(1, 1);
    let reads_again_after = |scope: ChangeScope, next: &WorktreeStatus| {
        panel.cx.update(|cx| {
            hear_default_branch_for_test(worktree.clone(), Some(base.clone()), cx);
            change(cx, |store| store.set_change_scope(scope));
            let mut key_under = |status: &WorktreeStatus| {
                hear_status_for_test(worktree.clone(), status.clone(), cx);
                listing_key(&worktree, PanelPage::Changes, cx).unwrap()
            };
            key_under(&first) != key_under(next)
        })
    };
    let behind = WorktreeStatus {
        behind: 3,
        ..first.clone()
    };
    let (renamed, rewritten) = (marked(2, 1), marked(1, 2));

    for (scope, on_rewrite) in [(ChangeScope::Modified, false), (ChangeScope::Branch, true)] {
        assert!(!reads_again_after(scope, &first), "{scope:?}");
        assert!(!reads_again_after(scope, &behind), "{scope:?}");
        assert!(reads_again_after(scope, &renamed), "{scope:?}");
        assert_eq!(
            reads_again_after(scope, &rewritten),
            on_rewrite,
            "{scope:?}"
        );
    }
}

impl ListedProject {
    fn begin_search(&mut self, text: &str) {
        let query = TextSearchQuery {
            text: text.to_owned(),
            ..TextSearchQuery::default()
        };
        self.window
            .update(&mut self.scratch.cx, |panel, _, cx| {
                let worktree = panel.worktree.clone().unwrap();
                panel.set_query(worktree, query, Duration::ZERO, cx);
            })
            .unwrap();
    }

    fn until_lines_found(&mut self, lines: &[usize]) {
        self.until_panel(|panel, _| {
            let search = &panel.shown_state().unwrap().search;
            let found = search.results().map(|results| {
                let hits = results.files.iter().flat_map(|file| &file.hits);
                hits.map(|hit| hit.line).collect::<Vec<_>>()
            });
            !search.is_searching() && found.as_deref() == Some(lines)
        });
    }
}

#[test]
fn an_edit_that_leaves_every_count_alone_is_searched_again() {
    let mut project = ListedProject::over(PanelPage::Search, |repository| {
        commit(repository, "a.txt", "start\n");
        std::fs::write(repository.join("a.txt"), "wanted\nother\n").unwrap();
    });
    project.begin_search("wanted");
    project.until_lines_found(&[1]);

    let file = project.scratch.repository.join("a.txt");
    std::fs::write(file, "other\nwanted\n").unwrap();

    project.until_lines_found(&[2]);
}

#[test]
fn files_that_move_while_a_search_runs_are_searched_again_once_it_lands() {
    let mut project = ListedProject::over(PanelPage::Search, |repository| {
        commit(repository, "a.txt", "wanted\n");
    });
    project.begin_search("wanted");
    project.until_lines_found(&[1]);
    let worktree = project.scratch.repository.clone();

    project.begin_search("want");
    project.scratch.cx.update(|cx| {
        let marks = FileMarks {
            listing: 77,
            contents: 77,
        };
        let moved = WorktreeStatus {
            marks,
            ..WorktreeStatus::default()
        };
        hear_status_for_test(worktree.clone(), moved, cx);
    });

    let was_left_stale = Rc::new(Cell::new(false));
    let seen = Rc::clone(&was_left_stale);
    let searched = worktree.clone();
    project.scratch.cx.update(|cx| {
        let panel = project.window.entity(cx).unwrap();
        cx.observe(&panel, move |panel, cx| {
            let search = &panel.read(cx).shown_state().unwrap().search;
            let marks = git_state::file_marks_of(&searched, cx);
            let is_stale = !search.is_searching() && search.searched_marks != Some(marks);
            seen.set(seen.get() || is_stale);
        })
        .detach();
    });

    project.until_panel(|panel, cx| {
        let search = &panel.shown_state().unwrap().search;
        let marks = git_state::file_marks_of(&worktree, cx);
        !search.is_searching() && search.searched_marks == Some(marks)
    });

    assert!(!was_left_stale.get());
}
