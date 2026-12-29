use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::GitStatusIndicator;
use multishell_core::model::worktree::Worktree;
use multishell_daemon::ClientError;
use multishell_daemon::test_support::LinkedDaemon;
use multishell_git::test_repository::commit_file;
use multishell_git::{ChangeKind, FileMarks, FolderContents, WorktreeStatus};

use super::super::footer_text::FooterText;
use super::*;
use crate::files::{FilesChanged, ReadPace, file_changes, hear_files_changed};
use crate::git_state::{
    default_branch_for_test, hear_default_branch_for_test, hear_status_for_test,
};
use crate::hosts::Hosts;
use crate::test_support::scratch_project::{
    HOST, Scratch, connect_again, cut_link, git, scratch, scratch_on_a_host, stall_link,
};
use crate::workspace::always_read_as_in_front;

const PAST_A_LISTS_PAUSE: Duration = Duration::from_secs(5);

struct ListedProject {
    scratch: Scratch,
    window: gpui::WindowHandle<FilesPanel>,
}

impl ListedProject {
    /// The panel on `page` over a scratch repository `prepare` has written to.
    fn over(page: PanelPage, prepare: impl FnOnce(&Path)) -> ListedProject {
        ListedProject::of(scratch(), page, prepare)
    }

    fn of(mut scratch: Scratch, page: PanelPage, prepare: impl FnOnce(&Path)) -> ListedProject {
        prepare(&scratch.repository);
        let repository = WorktreeId::new(&scratch.repository);
        scratch.cx.update(|cx| {
            change(cx, |store| {
                store.select_worktree(Some(&repository));
                store.set_shows_files_panel(true);
                store.set_files_panel_mode(page.mode());
            });
            always_read_as_in_front(cx);
            git_state::start(cx);
        });
        let window = open_panel(&mut scratch.cx);
        ListedProject { scratch, window }
    }

    fn set_scope(&mut self, scope: ChangeScope) {
        self.scratch
            .cx
            .update(|cx| change(cx, |store| store.set_change_scope(scope)));
    }

    fn turn_to(&mut self, page: PanelPage) {
        self.scratch
            .cx
            .update(|cx| change(cx, |store| store.set_files_panel_mode(page.mode())));
    }

    fn open_folder(&mut self, folder: &str) {
        let is_listed = self.window.update(&mut self.scratch.cx, |panel, _, cx| {
            panel.set_folder_expanded(folder, true, cx)
        });
        assert!(is_listed.unwrap(), "{folder}");
    }

    fn shut_folder(&mut self, folder: &str) {
        let is_listed = self.window.update(&mut self.scratch.cx, |panel, _, cx| {
            panel.set_folder_expanded(folder, false, cx)
        });
        assert!(is_listed.unwrap(), "{folder}");
    }

    fn listed(&mut self, page: PanelPage) -> Vec<String> {
        listed_in(self.window, page, &mut self.scratch.cx)
    }

    fn footer(&mut self) -> String {
        self.whole_footer().changes
    }

    fn whole_footer(&mut self) -> FooterText {
        self.window
            .update(&mut self.scratch.cx, |panel, _, cx| {
                file_rows::panel_footer_text(panel, PanelPage::Changes, cx)
            })
            .unwrap()
    }

    fn cap_the_tracked_files(&mut self) {
        self.window
            .update(&mut self.scratch.cx, |panel, _, _| {
                let (_, state) = panel.shown_state_mut().unwrap();
                Arc::make_mut(&mut state.listing.as_mut().unwrap().files).is_tracked_capped = true;
            })
            .unwrap();
    }

    fn fail_a_read_of(&mut self, repository: &str) {
        let fail = |panel: &mut FilesPanel, _: &mut Window, cx: &mut Context<FilesPanel>| {
            let worktree = panel.worktree.clone().unwrap();
            let failed = Err(ClientError::Disconnected);
            panel.land_repository(&worktree, repository.to_owned(), Duration::ZERO, failed, cx);
        };
        self.window.update(&mut self.scratch.cx, fail).unwrap();
    }

    fn is_reading(&mut self) -> bool {
        self.is_reading_for(PanelPage::Changes)
    }

    fn is_reading_for(&mut self, page: PanelPage) -> bool {
        self.window
            .update(&mut self.scratch.cx, |panel, _, cx| {
                panel.is_reading(page, cx)
            })
            .unwrap()
    }

    fn until_listed(&mut self, page: PanelPage, paths: &[&str]) {
        let window = self.window;
        self.scratch.until(|cx| {
            cx.executor().advance_clock(PAST_A_LISTS_PAUSE);
            listed_in(window, page, cx) == paths
        });
    }

    /// Past the reads that follow git's first answers, so a later one is for
    /// what the test moved.
    fn until_settled(&mut self, page: PanelPage, paths: &[&str]) {
        let repository = self.scratch.repository.clone();
        self.scratch.until(|cx| {
            cx.update(|cx| {
                let search = default_branch_search(&ProjectId::new(&repository), cx);
                search != DefaultBranchSearch::Looking
                    && git_state::status_of(&WorktreeId::new(&repository), cx).is_some()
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
        self.scratch.until(|cx| {
            cx.executor().advance_clock(PAST_A_LISTS_PAUSE);
            window.update(cx, |panel, _, cx| holds(panel, cx)).unwrap()
        });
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

fn clone_holding(file: &str, folder: &Path) {
    std::fs::create_dir(folder).unwrap();
    git(folder, &["init", "-q"]);
    commit_file(folder, file, "a\n");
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
        commit_file(repository, "kept.txt", "a\n");
        commit_file(repository, "dropped.txt", "a\n");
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
            commit_file(repository, "a.txt", "one\n");
            git(repository, &["checkout", "-q", "-b", "feature"]);
            commit_file(repository, "a.txt", "two\n");
            std::fs::write(repository.join("a.txt"), "three\n").unwrap();
        });
        project.scratch.cx.update(|cx| {
            change(cx, |store| {
                store.set_git_status_indicator(indicator);
                store.set_change_scope(ChangeScope::Branch);
            });
        });
        let repository = WorktreeId::new(&project.scratch.repository);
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

    project.until_panel(|panel, _| panel.shown_state().unwrap().reading.is_none());
    project.cap_the_tracked_files();
    project.set_scope(ChangeScope::Branch);

    assert_eq!(project.listed(PanelPage::Changes), [""; 0]);
    let footer = project.whole_footer();
    assert_eq!(footer.changes, "No base branch to compare with");
    assert_eq!(
        footer.after_totals.as_deref(),
        Some("· Listing stops at 200000 tracked files.")
    );
    assert!(!project.is_reading());

    project.set_scope(ChangeScope::Modified);
    project.until_listed(PanelPage::Changes, &["notes.txt"]);
}

#[test]
fn branch_counts_from_the_base_though_a_tag_has_its_name() {
    let mut project = ListedProject::over(PanelPage::Changes, |repository| {
        git(repository, &["checkout", "-q", "-b", "feature"]);
        commit_file(repository, "own.txt", "one\n");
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
        commit_file(repository, "a.txt", "one\n");
        git(repository, &["checkout", "-q", "-b", "feature"]);
        commit_file(repository, "committed.txt", "one\n");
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
    let repository = ProjectId::new(&project.scratch.repository);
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
            hear_default_branch_for_test(ProjectId::new(&worktree), Some(base.clone()), cx);
            change(cx, |store| store.set_change_scope(scope));
            let mut key_under = |status: &WorktreeStatus| {
                hear_status_for_test(WorktreeId::new(&worktree), status.clone(), cx);
                listing_key(&WorktreeId::new(&worktree), PanelPage::Changes, cx).unwrap()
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

#[test]
fn a_change_during_a_read_lets_it_land_and_is_listed_after_it() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        std::fs::write(repository.join("notes.txt"), "a\n").unwrap();
    });
    project.until_settled(PanelPage::Files, &["notes.txt"]);
    let worktree = WorktreeId::new(&project.scratch.repository);
    project
        .window
        .update(&mut project.scratch.cx, |panel, _, _| {
            panel.shown_state_mut().unwrap().1.list_pace = ReadPace::default();
        })
        .unwrap();
    let hear_mark = |listing| {
        let marks = FileMarks {
            listing,
            contents: 1,
        };
        let status = WorktreeStatus {
            marks,
            ..WorktreeStatus::default()
        };
        project
            .scratch
            .cx
            .update(|cx| hear_status_for_test(worktree.clone(), status, cx));
        let read = |panel: &FilesPanel, _: &App| {
            let state = panel.shown_state().unwrap();
            let mark = state.listed_key.as_ref().and_then(|it| it.listing_mark);
            (state.reading.is_some(), mark)
        };
        project.window.read_with(&project.scratch.cx, read).unwrap()
    };

    assert_eq!(hear_mark(77), (true, Some(77)));
    assert_eq!(hear_mark(78), (true, Some(77)));

    project.until_settled(PanelPage::Files, &["notes.txt"]);
    project.until_panel(|panel, _| {
        let listed = panel.shown_state().unwrap().listed_key.as_ref();
        listed.is_some_and(|it| it.listing_mark == Some(78))
    });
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
        commit_file(repository, "a.txt", "start\n");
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
        commit_file(repository, "a.txt", "wanted\n");
    });
    project.begin_search("wanted");
    project.until_lines_found(&[1]);
    let worktree = WorktreeId::new(&project.scratch.repository);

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
            let marks = git_state::file_marks_of(&WorktreeId::new(&searched), cx);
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

#[test]
fn an_older_read_of_a_folder_never_lands_over_a_newer_one() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        std::fs::create_dir(repository.join("target")).unwrap();
        std::fs::write(repository.join("target/built.txt"), "a\n").unwrap();
    });
    project.until_settled(PanelPage::Files, &["target"]);
    let (answer_folder, folder_answered) = oneshot::channel::<()>();
    let (answer_repository, repository_answered) = oneshot::channel::<()>();

    project
        .window
        .update(&mut project.scratch.cx, |panel, _, cx| {
            let (worktree, state) = panel.shown_state_mut().unwrap();
            let left = worktree.clone();
            let older_folder = cx.spawn(async move |panel, cx| {
                let _sent = folder_answered.await;
                let _gone = panel.update(cx, |panel: &mut FilesPanel, cx| {
                    let none = Ok(FolderContents::default());
                    panel.land_folder(&left, "target".to_owned(), Duration::ZERO, none, cx);
                });
            });
            let older_repository = cx.spawn(async move |panel, cx| {
                let _sent = repository_answered.await;
                let _gone = panel.update(cx, |panel: &mut FilesPanel, cx| {
                    let older = FileListing {
                        tracked: vec!["older.txt".to_owned()],
                        ..FileListing::default()
                    };
                    let older = Ok(Some(older));
                    panel.land_repository(
                        &worktree,
                        "target".to_owned(),
                        Duration::ZERO,
                        older,
                        cx,
                    );
                });
            });
            let folder = || "target".to_owned();
            state
                .ignored_folders
                .reads
                .under_way
                .insert(folder(), older_folder);
            state
                .repositories
                .reads
                .under_way
                .insert(folder(), older_repository);
            begin_folder_reads("target", panel, cx);
        })
        .unwrap();
    project.until_panel(|panel, _| {
        let state = panel.shown_state().unwrap();
        state.ignored_folders.contents.contains_key("target")
            && state.repositories.contents.contains_key("target")
    });
    let _dropped = (answer_folder.send(()), answer_repository.send(()));
    project.scratch.cx.run_until_parked();

    project.until_panel(|panel, _| {
        let state = panel.shown_state().unwrap();
        assert_eq!(state.ignored_folders.contents["target"].entries.len(), 1);
        state.repositories.contents["target"].tracked.is_empty()
    });
}

fn begin_folder_reads(folder: &str, panel: &mut FilesPanel, cx: &mut Context<FilesPanel>) {
    let worktree = panel.worktree.clone().unwrap();
    panel.read_folder(worktree.clone(), folder.to_owned(), cx);
    panel.read_repository(worktree, folder.to_owned(), cx);
}

#[test]
fn a_nested_clone_git_can_no_longer_read_keeps_the_files_last_read() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        let clone = repository.join("clone");
        std::fs::create_dir(&clone).unwrap();
        git(&clone, &["init", "-q"]);
        commit_file(&clone, "kept.txt", "a\n");
    });
    project.until_settled(PanelPage::Files, &["clone"]);
    let read_the_clone = |project: &mut ListedProject| {
        let begin = |panel: &mut FilesPanel, _: &mut Window, cx: &mut Context<FilesPanel>| {
            let worktree = panel.worktree.clone().unwrap();
            panel.read_repository(worktree, "clone".to_owned(), cx);
        };
        project
            .window
            .update(&mut project.scratch.cx, begin)
            .unwrap();
        project.until_panel(|panel, _| {
            panel
                .shown_state()
                .unwrap()
                .repositories
                .reads
                .under_way
                .is_empty()
        });
    };
    read_the_clone(&mut project);

    let clone = project.scratch.repository.join("clone");
    std::fs::rename(
        clone.join(".git"),
        project.scratch.repository.join("moved.git"),
    )
    .unwrap();
    std::fs::write(clone.join(".git"), "gitdir: /nowhere/at/all\n").unwrap();
    read_the_clone(&mut project);

    project.until_panel(|panel, _| {
        let read = &panel.shown_state().unwrap().repositories.contents["clone"];
        assert_eq!(read.tracked, ["kept.txt"]);
        true
    });
}

#[test]
fn a_folder_read_that_ends_after_its_worktree_is_left_fills_nothing() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        std::fs::create_dir(repository.join("target")).unwrap();
        std::fs::write(repository.join("target/built.txt"), "a\n").unwrap();
    });
    project.until_settled(PanelPage::Files, &["target"]);
    let worktree = WorktreeId::new(&project.scratch.repository);

    project
        .window
        .update(&mut project.scratch.cx, |panel, _, cx| {
            begin_folder_reads("target", panel, cx);
            change(cx, |store| store.select_worktree(None));
        })
        .unwrap();
    for _ in 0..2 {
        let read_after = project.scratch.cx.update(|cx| {
            let client = Hosts::of_worktree(&worktree, cx).unwrap();
            let folder = worktree.join("target");
            cx.background_spawn(async move { client.folder_kind(folder).await.is_ok() })
        });
        assert!(project.scratch.finish(read_after));
    }

    project.until_panel(|panel, _| panel.worktree.is_none());
    project
        .window
        .update(&mut project.scratch.cx, |panel, _, _| {
            let state = &panel.worktrees[&worktree];
            assert!(state.ignored_folders.contents.is_empty());
            assert!(state.repositories.contents.is_empty());
        })
        .unwrap();
}

#[test]
fn a_nested_clone_deleted_while_open_takes_its_files_off_the_list() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        clone_holding("kept.txt", &repository.join("clone"));
    });
    project.until_settled(PanelPage::Files, &["clone"]);
    project.open_folder("clone");
    project.until_listed(PanelPage::Files, &["clone", "clone/kept.txt"]);

    std::fs::remove_dir_all(project.scratch.repository.join("clone")).unwrap();

    project.until_listed(PanelPage::Files, &[]);
}

#[test]
fn a_clone_deleted_inside_an_open_one_takes_its_files_off_the_list() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        let clone = repository.join("clone");
        clone_holding("kept.txt", &clone);
        clone_holding("deep.txt", &clone.join("inner"));
    });
    project.until_settled(PanelPage::Files, &["clone"]);
    project.open_folder("clone");
    project.until_listed(
        PanelPage::Files,
        &["clone", "clone/inner", "clone/kept.txt"],
    );
    project.open_folder("clone/inner");
    let opened = [
        "clone",
        "clone/inner",
        "clone/inner/deep.txt",
        "clone/kept.txt",
    ];
    project.until_listed(PanelPage::Files, &opened);

    let repository = project.scratch.repository.clone();
    std::fs::remove_dir_all(repository.join("clone/inner")).unwrap();
    std::fs::write(repository.join("new.txt"), "a\n").unwrap();

    project.until_listed(PanelPage::Files, &["clone", "clone/kept.txt", "new.txt"]);
}

/// `sub/` is a committed submodule holding `kept.txt`.
fn add_a_submodule(repository: &Path) {
    let upstream = repository.with_file_name("upstream");
    clone_holding("kept.txt", &upstream);
    let from = upstream.to_str().unwrap();
    let allowing_files = ["-c", "protocol.file.allow=always"];
    let add = ["submodule", "add", "-q", from, "sub"];
    git(repository, &[&allowing_files[..], &add].concat());
    git(repository, &["commit", "-q", "-m", "add the submodule"]);
}

fn change_of(path: &str, project: &mut ListedProject) -> Option<ChangeKind> {
    let rows = |panel: &mut FilesPanel, _: &mut Window, cx: &mut Context<FilesPanel>| {
        panel.rows(PanelPage::Files, cx)
    };
    let cx = &mut project.scratch.cx;
    let rows = project.window.update(cx, rows).unwrap();
    rows.iter().find(|row| row.path == path).unwrap().change
}

#[test]
fn an_open_submodule_follows_files_written_committed_and_deleted_after_its_first_edit() {
    let mut project = ListedProject::over(PanelPage::Files, add_a_submodule);
    project.until_settled(PanelPage::Files, &["sub", ".gitmodules"]);
    project.open_folder("sub");
    let kept = "sub/kept.txt";
    project.until_listed(PanelPage::Files, &["sub", kept, ".gitmodules"]);
    let submodule = project.scratch.repository.join("sub");
    std::fs::write(submodule.join("a.txt"), "a\n").unwrap();
    let edited = ["sub", "sub/a.txt", kept, ".gitmodules"];
    project.until_settled(PanelPage::Files, &edited);

    std::fs::write(submodule.join("b.txt"), "b\n").unwrap();
    let edited_again = ["sub", "sub/a.txt", "sub/b.txt", kept, ".gitmodules"];
    project.until_settled(PanelPage::Files, &edited_again);
    assert_eq!(
        change_of("sub/b.txt", &mut project),
        Some(ChangeKind::Added)
    );

    git(&submodule, &["add", "b.txt"]);
    git(&submodule, &["commit", "-q", "-m", "b"]);
    let window = project.window;
    project.scratch.until(|cx| {
        cx.executor().advance_clock(PAST_A_LISTS_PAUSE);
        let rows = window.update(cx, |panel, _, cx| panel.rows(PanelPage::Files, cx));
        let rows = rows.unwrap();
        let committed = rows.iter().find(|row| row.path == "sub/b.txt");
        committed.is_some_and(|row| row.change.is_none())
    });

    std::fs::remove_file(submodule.join("a.txt")).unwrap();
    project.until_listed(PanelPage::Files, &["sub", "sub/b.txt", kept, ".gitmodules"]);
}

#[test]
fn a_new_list_reads_an_open_clone_again_only_where_it_moved_or_its_last_read_failed() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        clone_holding("kept.txt", &repository.join("clone"));
    });
    project.until_settled(PanelPage::Files, &["clone"]);
    project.open_folder("clone");
    project.until_settled(PanelPage::Files, &["clone", "clone/kept.txt"]);
    let read_of_the_clone = |project: &mut ListedProject| {
        project.until_panel(|panel, _| {
            let reads = &panel.shown_state().unwrap().repositories.reads;
            reads.has_none_left()
        });
        let read = |panel: &FilesPanel, _: &App| {
            panel.shown_state().unwrap().repositories.contents["clone"].clone()
        };
        project.window.read_with(&project.scratch.cx, read).unwrap()
    };
    let repository = project.scratch.repository.clone();
    // macOS can tell of the clone's own creation as late as with the next change.
    std::fs::write(repository.join("first.txt"), "a\n").unwrap();
    let with_the_first_file = ["clone", "clone/kept.txt", "first.txt"];
    project.until_settled(PanelPage::Files, &with_the_first_file);
    let before = read_of_the_clone(&mut project);

    std::fs::write(repository.join("new.txt"), "a\n").unwrap();
    let with_the_new_file = ["clone", "clone/kept.txt", "first.txt", "new.txt"];
    project.until_settled(PanelPage::Files, &with_the_new_file);
    assert!(Arc::ptr_eq(&before, &read_of_the_clone(&mut project)));

    project.fail_a_read_of("clone");
    std::fs::write(repository.join("newer.txt"), "a\n").unwrap();
    let with_a_newer_file = [
        "clone",
        "clone/kept.txt",
        "first.txt",
        "new.txt",
        "newer.txt",
    ];
    project.until_settled(PanelPage::Files, &with_a_newer_file);
    assert!(!Arc::ptr_eq(&before, &read_of_the_clone(&mut project)));

    std::fs::write(repository.join("clone/more.txt"), "a\n").unwrap();
    let with_all = [
        "clone",
        "clone/kept.txt",
        "clone/more.txt",
        "first.txt",
        "new.txt",
        "newer.txt",
    ];
    project.until_listed(PanelPage::Files, &with_all);
}

#[test]
fn two_open_clones_git_cannot_list_are_not_read_again_and_again() {
    let clones = ["one", "two"];
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        for clone in clones {
            clone_holding("kept.txt", &repository.join(clone));
        }
    });
    project.until_settled(PanelPage::Files, &clones);
    for clone in clones {
        project.open_folder(clone);
    }
    let opened = ["one", "one/kept.txt", "two", "two/kept.txt"];
    project.until_settled(PanelPage::Files, &opened);
    let repository = project.scratch.repository.clone();
    for clone in clones {
        std::fs::write(repository.join(clone).join(".git/index"), "junk").unwrap();
    }
    project.until_panel(|panel, _| {
        let reads = &panel.shown_state().unwrap().repositories.reads;
        clones.iter().all(|it| reads.is_out_of_date(it)) && reads.under_way.is_empty()
    });

    for _ in 0..3 {
        project.ask_the_daemon_twice();
        let cx = &mut project.scratch.cx;
        cx.executor().advance_clock(PAST_A_LISTS_PAUSE);
        cx.run_until_parked();
    }
    let is_at_rest = |panel: &FilesPanel, _: &App| {
        let reads = &panel.shown_state().unwrap().repositories.reads;
        reads.under_way.is_empty() && reads.is_not_paused()
    };
    let is_at_rest = project.window.read_with(&project.scratch.cx, is_at_rest);
    assert!(is_at_rest.unwrap());
}

#[test]
fn a_write_in_an_open_nested_clone_under_a_shut_folder_is_read_as_that_one_opens() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        commit_file(repository, "libs/readme.txt", "a\n");
        clone_holding("kept.txt", &repository.join("libs/clone"));
    });
    project.until_settled(PanelPage::Files, &["libs"]);
    project.open_folder("libs");
    project.open_folder("libs/clone");
    let (clone, kept, readme) = ("libs/clone", "libs/clone/kept.txt", "libs/readme.txt");
    project.until_settled(PanelPage::Files, &["libs", clone, kept, readme]);
    project.until_panel(|panel, _| {
        let state = panel.shown_state().unwrap();
        state.repositories.reads.has_none_left()
    });

    project.shut_folder("libs");
    let new = project.scratch.repository.join("libs/clone/new.txt");
    std::fs::write(new, "a\n").unwrap();
    hear_a_write_in(clone, &mut project);
    for _ in 0..3 {
        let cx = &mut project.scratch.cx;
        cx.executor().advance_clock(PAST_A_LISTS_PAUSE);
        cx.run_until_parked();
        project.ask_the_daemon_twice();
    }
    let read = |panel: &FilesPanel, _: &App| {
        let read = &panel.shown_state().unwrap().repositories.contents[clone];
        read.untracked.len()
    };
    let untracked = project.window.read_with(&project.scratch.cx, read);
    assert_eq!(untracked.unwrap(), 0);

    project.open_folder("libs");

    let written = ["libs", clone, kept, "libs/clone/new.txt", readme];
    project.until_listed(PanelPage::Files, &written);
}

#[test]
fn an_open_clone_listed_as_a_project_inside_another_is_read_again_by_a_new_list() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        clone_holding("outer.txt", &repository.join("sub"));
        clone_holding("kept.txt", &repository.join("sub/inner"));
    });
    let (sub, inner) = ("sub", "sub/inner");
    project.until_settled(PanelPage::Files, &[sub]);
    project.open_folder(sub);
    project.until_listed(PanelPage::Files, &[sub, inner, "sub/outer.txt"]);
    project.open_folder(inner);
    let kept = "sub/inner/kept.txt";
    project.until_settled(PanelPage::Files, &[sub, inner, kept, "sub/outer.txt"]);
    let repository = project.scratch.repository.clone();
    let folder = repository.join(inner);
    let id = ProjectId::new(&folder);
    let mut main = Worktree::new(&folder, id.clone(), String::new());
    main.is_primary = true;
    project.scratch.cx.update(|cx| {
        change(cx, |store| {
            store.add_project(&folder, None);
            store.replace_worktrees(vec![main], &id, &Default::default());
        });
    });
    let nested = WorktreeId::new(&folder);
    project
        .scratch
        .until(|cx| cx.update(|cx| git_state::status_of(&nested, cx).is_some()));

    std::fs::write(folder.join("new.txt"), "a\n").unwrap();
    project.scratch.until(|cx| {
        let status = cx.update(|cx| git_state::status_of(&nested, cx).cloned());
        status.is_some_and(|it| it.untracked == 1)
    });
    std::fs::write(repository.join("newer.txt"), "a\n").unwrap();

    let new = "sub/inner/new.txt";
    let listed = [sub, inner, kept, new, "sub/outer.txt", "newer.txt"];
    project.until_listed(PanelPage::Files, &listed);
}

#[test]
fn a_new_list_reads_an_open_clone_inside_another_again_after_a_failed_read() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        clone_holding("outer.txt", &repository.join("sub"));
        clone_holding("kept.txt", &repository.join("sub/inner"));
    });
    let (sub, inner, outer) = ("sub", "sub/inner", "sub/outer.txt");
    project.until_settled(PanelPage::Files, &[sub]);
    project.open_folder(sub);
    project.until_listed(PanelPage::Files, &[sub, inner, outer]);
    project.open_folder(inner);
    let kept = "sub/inner/kept.txt";
    project.until_settled(PanelPage::Files, &[sub, inner, kept, outer]);
    let repository = project.scratch.repository.clone();

    for (was_ever_read, file) in [(true, "b.txt"), (false, "c.txt")] {
        project.until_panel(|panel, _| {
            let reads = &panel.shown_state().unwrap().repositories.reads;
            reads.has_none_left()
        });
        if !was_ever_read {
            let forget = |panel: &mut FilesPanel, _: &mut Window, _: &mut Context<FilesPanel>| {
                let (_, state) = panel.shown_state_mut().unwrap();
                state.repositories.contents.remove(inner);
            };
            let cx = &mut project.scratch.cx;
            project.window.update(cx, forget).unwrap();
        }
        project.fail_a_read_of(inner);
        std::fs::write(repository.join(file), "a\n").unwrap();
        project.until_panel(|panel, _| {
            let repositories = &panel.shown_state().unwrap().repositories;
            repositories.contents.contains_key(inner) && !repositories.reads.is_out_of_date(inner)
        });
    }
}

#[test]
fn a_folder_just_opened_counts_as_reading_until_its_files_are_in() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        clone_holding("kept.txt", &repository.join("clone"));
        std::fs::create_dir(repository.join("target")).unwrap();
        std::fs::write(repository.join("target/built.txt"), "a\n").unwrap();
        commit_file(repository, ".gitignore", "target/\n");
    });
    show_ignored_files(&mut project);
    let mut listed = vec!["clone", "target", ".gitignore"];
    project.until_settled(PanelPage::Files, &listed);
    assert!(!project.is_reading_for(PanelPage::Files));

    for (folder, file, place) in [
        ("clone", "clone/kept.txt", 1),
        ("target", "target/built.txt", 3),
    ] {
        project.open_folder(folder);
        assert!(project.is_reading_for(PanelPage::Files), "{folder}");
        listed.insert(place, file);
        project.until_settled(PanelPage::Files, &listed);
        project.until_panel(|panel, cx| !panel.is_reading(PanelPage::Files, cx));
    }
}

#[test]
fn a_linked_worktree_inside_the_worktree_lists_its_files_as_it_opens() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        commit_file(repository, "a.txt", "a\n");
        git(repository, &["worktree", "add", "-q", "linked"]);
    });
    project.until_settled(PanelPage::Files, &["linked", "a.txt"]);

    project.open_folder("linked");

    project.until_listed(PanelPage::Files, &["linked", "linked/a.txt", "a.txt"]);
}

fn search_again_after_a_cut(cut_and_search: impl FnOnce(&mut ListedProject, &LinkedDaemon)) {
    let (scratch, daemon) = scratch_on_a_host();
    let mut project = ListedProject::of(scratch, PanelPage::Search, |repository| {
        commit_file(repository, "a.txt", "wanted\n");
    });
    project
        .scratch
        .cx
        .update(|cx| git_state::host_connected(HOST, &daemon.client, cx));
    project.begin_search("want");
    project.until_panel(|panel, _| {
        let search = &panel.shown_state().unwrap().search;
        search.searched_marks.flatten().is_some() && !search.is_searching()
    });

    cut_and_search(&mut project, &daemon);
    project.until_panel(|panel, _| {
        let search = &panel.shown_state().unwrap().search;
        let lost = ClientError::Disconnected.to_string();
        search.failure().is_some_and(|it| it.text() == lost)
    });

    let _again = project.scratch.cx.update(|cx| {
        let again = connect_again(&daemon, cx);
        git_state::host_connected(HOST, &again.client, cx);
        again
    });
    project.until_lines_found(&[1]);
}

#[test]
fn a_search_begun_while_the_host_is_away_runs_once_it_is_back() {
    search_again_after_a_cut(|project, daemon| {
        project.scratch.cx.update(|cx| cut_link(daemon, cx));
        project.begin_search("wanted");
    });
}

#[test]
fn a_search_the_connection_cut_off_runs_again_once_the_host_is_back() {
    search_again_after_a_cut(|project, daemon| {
        project.scratch.cx.update(|cx| stall_link(daemon, cx));
        project.begin_search("wanted");
        project.scratch.cx.run_until_parked();
        project.scratch.cx.update(|cx| cut_link(daemon, cx));
    });
}

impl ListedProject {
    fn ask_the_daemon_twice(&mut self) {
        let worktree = WorktreeId::new(&self.scratch.repository);
        for _ in 0..2 {
            let asked = self.scratch.cx.update(|cx| {
                let client = Hosts::of_worktree(&worktree, cx).unwrap();
                let folder = worktree.clone();
                cx.background_spawn(async move {
                    client.folder_kind(folder.to_path_buf()).await.is_ok()
                })
            });
            assert!(self.scratch.finish(asked));
        }
    }
}

#[test]
fn a_list_that_failed_waits_out_its_pace_unless_the_scope_changes() {
    let mut project = ListedProject::over(PanelPage::Changes, |_| {});
    let repository = ProjectId::new(&project.scratch.repository);
    project.until_settled(PanelPage::Changes, &[]);
    project.set_scope(ChangeScope::Branch);
    let gone = default_branch_for_test("gone");
    project
        .scratch
        .cx
        .update(|cx| hear_default_branch_for_test(repository, Some(gone), cx));
    project.until_panel(|panel, _| {
        let state = panel.shown_state().unwrap();
        state.failed_since.is_some() && state.reading.is_none()
    });

    project
        .window
        .update(&mut project.scratch.cx, |panel, _, cx| {
            let (_, state) = panel.shown_state_mut().unwrap();
            state.list_pace.note_read(Duration::from_secs(3600));
            panel.read_if_stale(cx);
        })
        .unwrap();
    project.ask_the_daemon_twice();
    let is_waiting = |project: &mut ListedProject| {
        let read = |panel: &FilesPanel, _: &App| panel.shown_state().unwrap().reading.is_some();
        project.window.read_with(&project.scratch.cx, read).unwrap()
    };
    assert!(is_waiting(&mut project));

    project.set_scope(ChangeScope::Modified);
    let window = project.window;
    project.scratch.until(|cx| {
        let landed = |panel: &FilesPanel, _: &App| {
            let state = panel.shown_state().unwrap();
            state.failed_since.is_none() && state.reading.is_none()
        };
        window.read_with(cx, landed).unwrap()
    });
}

#[test]
fn a_list_the_connection_cut_off_sets_no_pace_for_the_next() {
    let mut project = ListedProject::over(PanelPage::Files, |_| {});
    project.until_settled(PanelPage::Files, &[]);

    let rest = project
        .window
        .update(&mut project.scratch.cx, |panel, _, cx| {
            let key = panel.shown_listing_key(cx).unwrap();
            let (worktree, state) = panel.shown_state_mut().unwrap();
            state.list_pace = ReadPace::default();
            let cost = Duration::from_secs(60);
            panel.land_listing(&worktree, key, cost, Err(ClientError::Disconnected), cx);
            panel.shown_state().unwrap().list_pace.rest()
        })
        .unwrap();

    assert_eq!(rest, Duration::ZERO);
}

#[test]
fn a_list_that_cannot_be_read_again_keeps_the_count_of_the_changes_still_shown() {
    let mut project = ListedProject::over(PanelPage::Changes, |repository| {
        std::fs::write(repository.join("notes.txt"), "a\n").unwrap();
    });
    project.until_settled(PanelPage::Changes, &["notes.txt"]);
    let before = project.footer();
    assert_ne!(before, "");

    project
        .window
        .update(&mut project.scratch.cx, |panel, _, cx| {
            let key = panel.shown_listing_key(cx).unwrap();
            let (worktree, _) = panel.shown_state_mut().unwrap();
            let failed = Err(ClientError::UnexpectedReply);
            panel.land_listing(&worktree, key, Duration::ZERO, failed, cx);
        })
        .unwrap();

    assert_eq!(project.footer(), before);
}

#[test]
fn the_list_is_let_go_of_while_no_page_shows_it_and_read_again_after() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        std::fs::write(repository.join("notes.txt"), "a\n").unwrap();
    });
    let worktree = WorktreeId::new(&project.scratch.repository);
    project.until_settled(PanelPage::Files, &["notes.txt"]);
    let holds_a_list = |project: &mut ListedProject| {
        let held = |panel: &FilesPanel, cx: &App| panel.last_listing(&worktree, cx).is_some();
        project.window.read_with(&project.scratch.cx, held).unwrap()
    };

    project.turn_to(PanelPage::Changes);
    assert!(holds_a_list(&mut project));
    for page in [PanelPage::Search, PanelPage::Review] {
        project.turn_to(page);
        assert!(!holds_a_list(&mut project), "{page:?}");
        project.turn_to(PanelPage::Files);
        project.until_listed(PanelPage::Files, &["notes.txt"]);
    }

    let set_shown = |project: &mut ListedProject, is_shown| {
        let cx = &mut project.scratch.cx;
        cx.update(|cx| change(cx, |store| store.set_shows_files_panel(is_shown)));
    };
    set_shown(&mut project, false);
    assert!(!holds_a_list(&mut project));
    set_shown(&mut project, true);
    project.until_listed(PanelPage::Files, &["notes.txt"]);
}

const BUILD: &str = "target";
const DEBUG: &str = "target/debug";

/// `target/` is ignored and holds `built.txt` and `debug/first.txt`.
fn write_an_ignored_build(repository: &Path) {
    commit_file(repository, ".gitignore", "target/\n");
    std::fs::create_dir_all(repository.join(DEBUG)).unwrap();
    std::fs::write(repository.join("target/built.txt"), "").unwrap();
    std::fs::write(repository.join("target/debug/first.txt"), "").unwrap();
}

fn show_ignored_files(project: &mut ListedProject) {
    let show = |cx: &mut App| change(cx, |store| store.set_shows_ignored_files(true));
    project.scratch.cx.update(show);
}

#[test]
fn what_an_open_ignored_folder_was_read_to_hold_is_listed_again_only_once_hidden_files_are() {
    let mut project = ListedProject::over(PanelPage::Files, write_an_ignored_build);
    show_ignored_files(&mut project);
    project.until_settled(PanelPage::Files, &[BUILD, ".gitignore"]);
    project.open_folder(BUILD);
    let opened = [BUILD, DEBUG, "target/built.txt", ".gitignore"];
    project.until_settled(PanelPage::Files, &opened);

    let hide = |cx: &mut App| change(cx, |store| store.set_shows_ignored_files(false));
    project.scratch.cx.update(hide);
    project.until_settled(PanelPage::Files, &[".gitignore"]);

    show_ignored_files(&mut project);
    project.until_settled(PanelPage::Files, &opened);
}

fn follow_the_open_build(project: &mut ListedProject) {
    let build = project.scratch.repository.join(BUILD);
    show_ignored_files(project);
    project.until_settled(PanelPage::Files, &[BUILD, ".gitignore"]);
    project.open_folder(BUILD);
    let opened = [BUILD, DEBUG, "target/built.txt", ".gitignore"];
    project.until_listed(PanelPage::Files, &opened);
    project.open_folder(DEBUG);
    let first = "target/debug/first.txt";
    let opened = [BUILD, DEBUG, first, "target/built.txt", ".gitignore"];
    project.until_settled(PanelPage::Files, &opened);

    std::fs::write(build.join("debug/second.txt"), "").unwrap();
    let second = "target/debug/second.txt";
    let written = [
        BUILD,
        DEBUG,
        first,
        second,
        "target/built.txt",
        ".gitignore",
    ];
    project.until_listed(PanelPage::Files, &written);

    std::fs::rename(
        build.join("debug/first.txt"),
        build.join("debug/zeroth.txt"),
    )
    .unwrap();
    let zeroth = "target/debug/zeroth.txt";
    let renamed = [
        BUILD,
        DEBUG,
        second,
        zeroth,
        "target/built.txt",
        ".gitignore",
    ];
    project.until_listed(PanelPage::Files, &renamed);

    std::fs::remove_dir_all(build.join("debug")).unwrap();
    project.until_listed(PanelPage::Files, &[BUILD, "target/built.txt", ".gitignore"]);
}

#[test]
fn the_open_ignored_folders_follow_files_written_renamed_and_removed_in_them() {
    let mut project = ListedProject::over(PanelPage::Files, write_an_ignored_build);
    follow_the_open_build(&mut project);
}

#[test]
fn a_hosts_open_ignored_folders_follow_their_files_too() {
    let (scratch, daemon) = scratch_on_a_host();
    let mut project = ListedProject::of(scratch, PanelPage::Files, write_an_ignored_build);
    let connect = |cx: &mut App| git_state::host_connected(HOST, &daemon.client, cx);
    project.scratch.cx.update(connect);
    follow_the_open_build(&mut project);
}

#[test]
fn an_open_ignored_folder_that_is_a_link_follows_the_files_where_it_leads() {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        std::fs::write(repository.join(".gitignore"), "node_modules/\n").unwrap();
        let package = repository.join("node_modules/.pnpm/pad");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("first.js"), "").unwrap();
        let link = repository.join("node_modules/pad");
        std::os::unix::fs::symlink(".pnpm/pad", link).unwrap();
    });
    let (modules, store, pad) = ("node_modules", "node_modules/.pnpm", "node_modules/pad");
    show_ignored_files(&mut project);
    project.until_settled(PanelPage::Files, &[modules, ".gitignore"]);
    project.open_folder(modules);
    project.until_listed(PanelPage::Files, &[modules, store, pad, ".gitignore"]);
    project.open_folder(pad);
    let first = "node_modules/pad/first.js";
    project.until_settled(
        PanelPage::Files,
        &[modules, store, pad, first, ".gitignore"],
    );

    let package = project.scratch.repository.join("node_modules/.pnpm/pad");
    std::fs::write(package.join("second.js"), "").unwrap();

    let second = "node_modules/pad/second.js";
    let shown = [modules, store, pad, first, second, ".gitignore"];
    project.until_listed(PanelPage::Files, &shown);

    std::fs::remove_dir_all(&package).unwrap();
    project.until_panel(|panel, _| {
        let read = &panel.shown_state().unwrap().ignored_folders.contents;
        read.get(pad).is_none_or(|it| it.entries.is_empty())
    });
    std::fs::create_dir(&package).unwrap();
    std::fs::write(package.join("third.js"), "").unwrap();

    let third = "node_modules/pad/third.js";
    project.until_listed(
        PanelPage::Files,
        &[modules, store, pad, third, ".gitignore"],
    );
}

/// The panel over the build with both its folders opened, its reads all landed.
fn over_an_open_build() -> ListedProject {
    let mut project = ListedProject::over(PanelPage::Files, write_an_ignored_build);
    show_ignored_files(&mut project);
    project.until_settled(PanelPage::Files, &[BUILD, ".gitignore"]);
    for folder in [BUILD, DEBUG] {
        project.open_folder(folder);
        project.until_panel(|panel, _| {
            let state = panel.shown_state().unwrap();
            state.ignored_folders.contents.contains_key(folder)
                && state.ignored_folders.reads.under_way.is_empty()
        });
    }
    project.until_panel(|panel, _| {
        panel
            .shown_state()
            .unwrap()
            .ignored_folders
            .reads
            .has_none_left()
    });
    project
}

fn hear_a_write_in(folder: &str, project: &mut ListedProject) {
    let change = FilesChanged {
        worktree: WorktreeId::new(&project.scratch.repository),
        paths: Some(vec![folder.to_owned()]),
    };
    let hear = |cx: &mut App| hear_files_changed(change, cx);
    project.scratch.cx.update(hear);
}

fn reads_and_owes_nothing(project: &mut ListedProject) -> bool {
    let holds = |panel: &mut FilesPanel, _: &mut Window, _: &mut Context<FilesPanel>| {
        let state = panel.shown_state().unwrap();
        state.ignored_folders.reads.has_none_left() && state.reading.is_none()
    };
    project
        .window
        .update(&mut project.scratch.cx, holds)
        .unwrap()
}

#[test]
fn a_write_under_a_shut_ignored_folder_reads_nothing_though_one_inside_it_was_left_open() {
    let mut project = over_an_open_build();
    hear_a_write_in(DEBUG, &mut project);
    assert!(!reads_and_owes_nothing(&mut project));
    project.until_panel(|panel, _| {
        panel
            .shown_state()
            .unwrap()
            .ignored_folders
            .reads
            .has_none_left()
    });

    project.shut_folder(BUILD);
    project.until_panel(|panel, _| {
        panel
            .shown_state()
            .unwrap()
            .ignored_folders
            .reads
            .under_way
            .is_empty()
    });

    for folder in [BUILD, DEBUG] {
        hear_a_write_in(folder, &mut project);
        assert!(reads_and_owes_nothing(&mut project), "{folder}");
    }
}

#[test]
fn a_write_in_a_shut_folder_of_an_open_ignored_one_reads_neither() {
    let mut project = over_an_open_build();
    project.shut_folder(DEBUG);

    hear_a_write_in(DEBUG, &mut project);

    assert!(reads_and_owes_nothing(&mut project));
}

#[test]
fn a_folder_left_open_in_a_shut_one_is_read_again_as_that_one_opens() {
    let mut project = over_an_open_build();
    project.shut_folder(BUILD);
    let is_rename_heard = Rc::new(Cell::new(false));
    let heard = is_rename_heard.clone();
    project.scratch.cx.update(|cx| {
        let changes = file_changes(cx);
        cx.subscribe(&changes, move |_, change: &FilesChanged, _| {
            let mut paths = change.paths.iter().flatten();
            heard.set(heard.get() || paths.any(|path| path == DEBUG));
        })
        .detach();
    });
    let debug = project.scratch.repository.join(DEBUG);
    std::fs::rename(debug.join("first.txt"), debug.join("second.txt")).unwrap();
    project.until_panel(|_, _| is_rename_heard.get());

    project.open_folder(BUILD);

    let second = "target/debug/second.txt";
    let opened = [BUILD, DEBUG, second, "target/built.txt", ".gitignore"];
    project.until_listed(PanelPage::Files, &opened);
}

#[test]
fn a_burst_in_an_open_ignored_folder_is_read_after_a_pause_and_not_while_off_screen() {
    let mut project = over_an_open_build();
    for _ in 0..20 {
        hear_a_write_in(DEBUG, &mut project);
        project.scratch.cx.run_until_parked();
    }
    let begun = |project: &mut ListedProject| {
        let count = |panel: &mut FilesPanel, _: &mut Window, _: &mut Context<FilesPanel>| {
            panel
                .shown_state()
                .unwrap()
                .ignored_folders
                .reads
                .under_way
                .len()
        };
        project
            .window
            .update(&mut project.scratch.cx, count)
            .unwrap()
    };
    assert_eq!(begun(&mut project), 0);

    project.turn_to(PanelPage::Changes);
    let cx = &mut project.scratch.cx;
    cx.executor().advance_clock(PAST_A_LISTS_PAUSE);
    cx.run_until_parked();
    assert_eq!(begun(&mut project), 0);
    assert!(!reads_and_owes_nothing(&mut project));

    project.turn_to(PanelPage::Files);
    project.until_panel(|panel, _| {
        panel
            .shown_state()
            .unwrap()
            .ignored_folders
            .reads
            .has_none_left()
    });
}

#[test]
fn a_change_in_another_worktree_looks_for_no_open_folder_of_the_one_shown() {
    let mut project = over_an_open_build();
    let searches = |project: &mut ListedProject| {
        let count = |panel: &FilesPanel, _: &App| {
            let state = panel.shown_state().unwrap();
            state.open_folder_searches.get()
        };
        let cx = &project.scratch.cx;
        project.window.read_with(cx, count).unwrap()
    };
    let before = searches(&mut project);

    let elsewhere = FilesChanged {
        worktree: WorktreeId::new(project.scratch.root.join("elsewhere")),
        paths: None,
    };
    let hear = |cx: &mut App| hear_files_changed(elsewhere, cx);
    project.scratch.cx.update(hear);
    assert_eq!(searches(&mut project), before);

    hear_a_write_in(DEBUG, &mut project);
    assert!(searches(&mut project) > before);
}

const WEB: &str = "web";
const WEB_BUILD: &str = "web/dist";

/// `web/` is tracked and open, as is `web/dist/`, which git ignores and holds `first.txt`.
fn over_an_open_build_in_a_plain_folder() -> ListedProject {
    let mut project = ListedProject::over(PanelPage::Files, |repository| {
        std::fs::create_dir_all(repository.join(WEB_BUILD)).unwrap();
        std::fs::write(repository.join("web/dist/first.txt"), "").unwrap();
        commit_file(repository, ".gitignore", "dist/\n");
        commit_file(repository, "web/index.js", "a\n");
    });
    show_ignored_files(&mut project);
    project.until_settled(PanelPage::Files, &[WEB, ".gitignore"]);
    project.open_folder(WEB);
    project.open_folder(WEB_BUILD);
    let first = "web/dist/first.txt";
    let opened = [WEB, WEB_BUILD, first, "web/index.js", ".gitignore"];
    project.until_settled(PanelPage::Files, &opened);
    project.until_panel(|panel, _| {
        panel
            .shown_state()
            .unwrap()
            .ignored_folders
            .reads
            .has_none_left()
    });
    project
}

impl ListedProject {
    fn write_second_file_in_the_build(&mut self) {
        let second = self.scratch.repository.join("web/dist/second.txt");
        std::fs::write(second, "").unwrap();
        hear_a_write_in(WEB_BUILD, self);
    }

    fn files_read_in_the_build_past_any_pause(&mut self) -> usize {
        for _ in 0..3 {
            let cx = &mut self.scratch.cx;
            cx.executor().advance_clock(PAST_A_LISTS_PAUSE);
            cx.run_until_parked();
            self.ask_the_daemon_twice();
        }
        let count = |panel: &FilesPanel, _: &App| {
            let state = panel.shown_state().unwrap();
            state.ignored_folders.contents[WEB_BUILD].entries.len()
        };
        self.window.read_with(&self.scratch.cx, count).unwrap()
    }
}

#[test]
fn a_write_in_an_open_ignored_folder_under_a_shut_plain_one_is_read_as_that_one_opens() {
    for is_shut_before_the_write in [true, false] {
        let mut project = over_an_open_build_in_a_plain_folder();
        if is_shut_before_the_write {
            project.shut_folder(WEB);
            project.write_second_file_in_the_build();
        } else {
            project.write_second_file_in_the_build();
            project.shut_folder(WEB);
        }
        assert_eq!(project.files_read_in_the_build_past_any_pause(), 1);

        project.open_folder(WEB);

        let written = [
            WEB,
            WEB_BUILD,
            "web/dist/first.txt",
            "web/dist/second.txt",
            "web/index.js",
            ".gitignore",
        ];
        project.until_listed(PanelPage::Files, &written);
    }
}

#[test]
fn a_filter_finds_a_file_written_in_an_open_ignored_folder_while_a_plain_one_hid_it() {
    let mut project = over_an_open_build_in_a_plain_folder();
    project.shut_folder(WEB);
    project.write_second_file_in_the_build();
    assert_eq!(project.files_read_in_the_build_past_any_pause(), 1);

    let filter = |panel: &mut FilesPanel, _: &mut Window, cx: &mut Context<FilesPanel>| {
        panel.set_filter("second", cx);
    };
    project
        .window
        .update(&mut project.scratch.cx, filter)
        .unwrap();

    project.until_listed(PanelPage::Files, &["web/dist/second.txt"]);
}
