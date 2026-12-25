use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::Empty;
use multishell_daemon::test_support::LinkedDaemon;
use multishell_daemon::{SessionSummary, SessionUpdate};
use multishell_git::WorktreeStatus;
use multishell_git::test_repository::{commit_file, linked_worktree};
use multishell_platform::beeps_for_test;
use multishell_test_support::scratch::write_script;
use multishell_test_support::wait::poll_until;
use multishell_ui::components::drawn_alert;

use super::*;
use crate::alerts::alerts_before_window_for_test;
use crate::git_state;
use crate::questions::is_question_standing;
use crate::scratch_project::{
    DROPPED, HOST, Scratch, cut_link, cut_once_begun, git, host_not_connected, let_go, scratch,
    scratch_on_a_host, waiting_script,
};
use crate::workspace::tests::{store_with_one_project, window_over};
use crate::workspace_state::change;
use crate::worktrees::{
    RemovalFailure, RemovalOrder, can_remove, list_again_on_request, remove_worktree,
};

/// A `feature` worktree with work of its own, behind what its remote's main
/// holds and nobody has fetched.
pub(super) struct Behind {
    pub(super) scratch: Scratch,
    pub(super) feature: PathBuf,
    pub(super) window: AnyWindowHandle,
}

pub(super) fn behind(main_text: &str) -> Behind {
    behind_in(scratch(), main_text, |_| {})
}

pub(super) fn behind_on_a_host(main_text: &str) -> (Behind, LinkedDaemon) {
    let (scratch, daemon) = scratch_on_a_host();
    let client = daemon.client.clone();
    let behind = behind_in(scratch, main_text, |cx| {
        git_state::host_connected(HOST, &client, cx);
    });
    (behind, daemon)
}

fn behind_in(mut scratch: Scratch, main_text: &str, hear_git: impl FnOnce(&mut App)) -> Behind {
    let repository = ProjectId::new(&scratch.repository);
    let origin = scratch.root.join("origin.git");
    for (key, value) in [
        ("user.name", "t"),
        ("user.email", "t@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(&repository, &["config", key, value]);
    }
    let at = origin.to_str().unwrap();
    git(&repository, &["clone", "-q", "--bare", ".", at]);
    git(&repository, &["remote", "add", "origin", at]);
    git(&repository, &["fetch", "-q", "origin"]);
    let feature = linked_worktree(&repository, "feature");
    commit_file(&feature, "shared.txt", "from feature\n");
    commit_file(&repository, "landed.txt", "landed\n");
    commit_file(&repository, "shared.txt", main_text);
    git(&repository, &["push", "-q", "origin", "main"]);
    git(
        &repository,
        &["update-ref", "refs/remotes/origin/main", "main~2"],
    );
    let window = scratch.cx.add_window(|_, _| Empty).into();
    scratch.cx.update(|cx| {
        git_state::start(false, cx);
        hear_git(cx);
    });
    let listing = scratch
        .cx
        .update(|cx| list_again_on_request(repository.clone(), cx));
    scratch.finish(listing);
    scratch.until(|cx| cx.update(|cx| default_branch_of(&repository, cx).is_some()));
    Behind {
        scratch,
        feature,
        window,
    }
}

impl Behind {
    fn click(&mut self, method: UpdateMethod) {
        let (feature, window) = (self.feature.clone(), self.window);
        self.scratch
            .cx
            .update(|cx| ask_to_update(&WorktreeId::new(&feature), method, window, cx));
    }

    pub(super) fn update(&mut self, method: UpdateMethod) -> Result<BaseUpdateOutcome, NotUpdated> {
        self.run_to_its_end(method).map(|ended| ended.outcome)
    }

    pub(super) fn run_to_its_end(
        &mut self,
        method: UpdateMethod,
    ) -> Result<EndedUpdate, NotUpdated> {
        let (feature, window) = (self.feature.clone(), self.window);
        let updating = self.scratch.cx.update(|cx| {
            let asked = AskedUpdate::of(&WorktreeId::new(&feature), method, cx).unwrap();
            cx.spawn(async move |cx| asked.update_asking_first(window, cx).await)
        });
        self.scratch.finish(updating)
    }

    pub(super) fn until_asked(&mut self) -> String {
        self.scratch.until(|cx| cx.has_pending_prompt());
        self.scratch.cx.pending_prompt().unwrap().0
    }

    pub(super) fn has_taken_in_main(&self) -> bool {
        git(&self.feature, &["rev-list", "--count", "HEAD..main"]) == "0"
    }

    pub(super) fn is_idle(&mut self) -> bool {
        let feature = self.feature.clone();
        self.scratch
            .cx
            .update(|cx| base_update_step(&WorktreeId::new(&feature), cx).is_none())
    }
}

#[test]
fn a_merge_fetches_the_base_first_and_asks_nothing_of_a_branch_never_pushed() {
    let mut behind = behind("from feature\n");

    assert!(!behind.has_taken_in_main());

    let updated = behind.update(UpdateMethod::Merge);

    assert_eq!(updated.unwrap(), BaseUpdateOutcome::Updated);
    assert!(behind.has_taken_in_main());
    assert!(behind.is_idle());
}

#[test]
fn a_rebase_of_a_pushed_branch_runs_only_once_confirmed_and_a_second_question_beeps() {
    let mut behind = behind("from feature\n");
    git(&behind.feature, &["push", "-q", "origin", "feature"]);

    behind.click(UpdateMethod::Rebase);
    assert_eq!(behind.until_asked(), "Rebase feature onto origin/main?");
    behind.click(UpdateMethod::Rebase);
    behind
        .scratch
        .until(|cx| cx.update(|cx| beeps_for_test(cx) == 1));
    behind.scratch.cx.simulate_prompt_answer("Cancel");
    behind.scratch.cx.run_until_parked();
    assert!(behind.is_idle());
    assert!(!behind.has_taken_in_main());

    behind.click(UpdateMethod::Rebase);
    behind.until_asked();
    behind.scratch.cx.simulate_prompt_answer("Rebase");
    let deadline = Duration::from_secs(60);
    let is_done = poll_until(deadline, || {
        behind.scratch.cx.run_until_parked();
        behind.has_taken_in_main() && behind.is_idle()
    });

    assert!(is_done);
    assert!(!behind.scratch.cx.has_pending_prompt());
}

#[test]
fn a_conflict_stops_it_and_the_next_update_is_refused_over_that_stop() {
    let mut behind = behind("from main\n");

    let stopped = behind.update(UpdateMethod::Merge);
    let refused = behind.update(UpdateMethod::Rebase);

    let conflicted_paths = vec!["shared.txt".to_owned()];
    assert_eq!(
        stopped.unwrap(),
        BaseUpdateOutcome::Stopped { conflicted_paths }
    );
    assert!(
        matches!(
            refused,
            Err(NotUpdated::Refused(BaseUpdateRefusal::UnfinishedUpdate(
                UpdateMethod::Merge
            )))
        ),
        "{refused:?}"
    );
    assert!(behind.is_idle());
}

fn stop_hearing_the_watch(cx: &mut App) {
    cx.remove_global::<git_state::GitState>();
}

#[test]
fn a_branch_switched_since_the_menu_named_it_is_on_its_row_once_the_update_is_refused() {
    let mut behind = behind("from feature\n");
    let (feature, window) = (behind.feature.clone(), behind.window);
    let updating = behind.scratch.cx.update(|cx| {
        let asked = AskedUpdate::of(&WorktreeId::new(&feature), UpdateMethod::Merge, cx).unwrap();
        stop_hearing_the_watch(cx);
        git(&feature, &["checkout", "-q", "-b", "other"]);
        cx.spawn(async move |cx| asked.update_asking_first(window, cx).await)
    });

    let refused = behind.scratch.finish(updating);

    assert!(
        matches!(&refused, Err(NotUpdated::Refused(BaseUpdateRefusal::BranchMoved { to })) if to == "other"),
        "{refused:?}"
    );
    let listed = behind.scratch.cx.update(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        workspace
            .worktree(&WorktreeId::new(&feature))
            .unwrap()
            .branch
            .clone()
    });
    assert_eq!(listed.as_deref(), Some("other"));
}

#[test]
fn a_worktree_being_updated_cannot_be_removed_nor_updated_again() {
    let mut behind = behind("from feature\n");
    let feature = behind.feature.clone();
    let removing = behind.scratch.cx.update(|cx| {
        let listed = saved_workspace(cx)
            .unwrap()
            .worktree(&WorktreeId::new(&feature))
            .unwrap()
            .clone();
        assert!(can_remove(&listed, cx));
        begin_base_update_for_test(&WorktreeId::new(&feature), cx);
        assert!(!can_remove(&listed, cx));
        let order = RemovalOrder {
            worktree: WorktreeId::new(&feature),
            branch: listed.branch,
            deletes_branch: None,
            moves_to_trash: false,
        };
        remove_worktree(order, cx)
    });

    let removed = behind.scratch.finish(removing);
    let updated = behind.update(UpdateMethod::Merge);

    assert_eq!(removed, Err(RemovalFailure::UpdateUnderWay));
    assert!(matches!(updated, Err(NotUpdated::Busy)), "{updated:?}");
    assert!(behind.feature.exists());
}

#[test]
fn a_reason_found_after_the_fetch_asks_again_unless_it_was_agreed_to() {
    let pushed = Question {
        working_agent: None,
        rewrites_pushed_branch: true,
    };
    let working_too = Question {
        working_agent: Some("Codex".to_owned()),
        ..pushed.clone()
    };

    assert!(!Question::default().exceeds(Consent::default()));
    assert!(pushed.exceeds(Consent::default()));
    assert!(working_too.exceeds(pushed.consent()));
    assert!(!pushed.exceeds(working_too.consent()));
}

#[test]
fn a_bare_or_detached_worktree_and_one_on_the_base_have_no_base_to_update_from() {
    let project = ProjectId::new("/repos/widgets");
    let cx = gpui::TestAppContext::single();
    let mut worktree = Worktree::new(Path::new("/repos/feat"), project.clone(), "a1".to_owned());
    cx.update(|cx| {
        let base = git_state::default_branch_for_test("origin/main");
        git_state::hear_default_branch_for_test(project, Some(base.clone()), cx);

        assert_eq!(updatable_base(&worktree, cx), None);
        worktree.branch = Some("main".to_owned());
        assert_eq!(updatable_base(&worktree, cx), None);
        worktree.branch = Some("feat".to_owned());
        assert_eq!(updatable_base(&worktree, cx), Some(&base));
        worktree.is_bare = true;
        assert_eq!(updatable_base(&worktree, cx), None);
    });
}

#[test]
fn its_question_goes_with_the_worktree_and_nothing_is_rebased_or_said() {
    let mut behind = behind("from feature\n");
    let (feature, repository) = (behind.feature.clone(), behind.scratch.repository.clone());
    git(&feature, &["push", "-q", "origin", "feature"]);
    behind.scratch.cx.update(drawn_alert::init);
    behind.click(UpdateMethod::Rebase);
    behind.scratch.until(|cx| cx.read(is_question_standing));

    behind.scratch.cx.update(|cx| {
        change(cx, |store| {
            store.replace_worktrees(Vec::new(), &ProjectId::new(&repository), &BTreeSet::new());
        });
    });
    behind.scratch.cx.run_until_parked();

    assert!(!behind.scratch.cx.read(is_question_standing));
    let window = behind.window;
    let is_drawn = window.update(&mut behind.scratch.cx, |_, window, _| {
        window.has_active_prompt()
    });
    assert!(!is_drawn.unwrap());
    assert!(!behind.has_taken_in_main());
    assert!(behind.is_idle());
}

fn remove_project_at_step(place: usize, repository: PathBuf, feature: PathBuf, cx: &mut App) {
    let mut begun = Vec::new();
    cx.observe_global::<BaseUpdates>(move |cx| {
        let Some(step) = base_update_step(&WorktreeId::new(&feature), cx) else {
            return;
        };
        begun.push(step);
        if begun.len() == place + 1 {
            change(cx, |store| {
                store.remove_project(&ProjectId::new(&repository))
            });
        }
    })
    .detach();
}

#[test]
fn a_project_removed_at_any_step_before_git_writes_ends_the_update_with_nothing_merged() {
    let ended_at = [0, 1, 2].map(|place| {
        let mut behind = behind("from feature\n");
        let (repository, feature) = (behind.scratch.repository.clone(), behind.feature.clone());
        behind
            .scratch
            .cx
            .update(|cx| remove_project_at_step(place, repository, feature, cx));

        let updated = behind.update(UpdateMethod::Merge);

        assert!(behind.is_idle());
        let is_gone = matches!(updated, Err(NotUpdated::Gone));
        (is_gone, behind.has_taken_in_main())
    });

    assert_eq!(ended_at, [(true, false); 3]);
}

#[test]
fn a_step_goes_with_its_worktree_and_leaves_the_others() {
    let (_folder, store) = store_with_one_project();
    let kept = store.workspace().worktrees[0].id().clone();
    let gone = store.workspace().worktrees[1].id().clone();
    let left = vec![store.workspace().worktrees[0].clone()];
    let project = left[0].project_id.clone();
    let (cx, _window) = window_over(store);
    cx.update(|cx| {
        begin_base_update_for_test(&kept, cx);
        begin_base_update_for_test(&gone, cx);
        change(cx, |store| {
            store.replace_worktrees(left, &project, &BTreeSet::new());
        });
    });
    cx.run_until_parked();

    let step_of = |worktree: &WorktreeId| cx.read(|cx| base_update_step(worktree, cx));
    assert_eq!(step_of(&kept), Some(BaseUpdateStep::Fetching));
    assert_eq!(step_of(&gone), None);
}

#[test]
fn an_agent_at_work_in_the_worktree_is_named_and_an_idle_one_is_not() {
    let (_folder, mut store) = store_with_one_project();
    let worktree = &WorktreeId::new("/repos/demo");
    let pane = store
        .open_tab(worktree, None, None)
        .unwrap()
        .focused_session_id;
    store.select_worktree(Some(worktree));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let mut named_while = |is_agent_working| {
        let summary = SessionSummary {
            agent: Some("codex".to_owned()),
            is_agent_working,
            ..SessionSummary::default()
        };
        window
            .update(&mut cx, |workspace, _, cx| {
                let terminal = workspace.panes().read(cx).pane(pane).unwrap().clone();
                terminal.update(cx, |terminal, cx| {
                    terminal.apply_for_test(vec![SessionUpdate::Changed(summary)], cx);
                });
            })
            .unwrap();
        cx.update(|cx| working_agent_in(worktree, cx))
    };

    assert_eq!(named_while(true).as_deref(), Some("Codex"));
    assert_eq!(named_while(false), None);
}

#[test]
fn a_stop_is_the_rows_to_say_but_not_one_read_while_the_apps_own_update_runs() {
    let feature = WorktreeId::new("/repos/feat");
    let cx = gpui::TestAppContext::single();
    let read = WorktreeStatus {
        unfinished_update: Some(UpdateMethod::Rebase),
        conflicted: 2,
        ..WorktreeStatus::default()
    };
    cx.update(|cx| git_state::hear_status_for_test(feature.clone(), read, cx));
    let stop_during = |step| {
        cx.update(|cx| {
            set_base_update_step_for_test(&feature, step, cx);
            update_stop(&feature, cx)
        })
    };
    let stop = Some(UpdateStop {
        method: UpdateMethod::Rebase,
        conflicts: 2,
    });

    for method in [UpdateMethod::Merge, UpdateMethod::Rebase] {
        assert_eq!(stop_during(Some(BaseUpdateStep::Updating(method))), None);
        assert_eq!(stop_during(Some(BaseUpdateStep::Aborting(method))), stop);
    }
    assert_eq!(stop_during(Some(BaseUpdateStep::Checking)), stop);
    assert_eq!(stop_during(None), stop);
}

#[test]
fn a_conflict_stop_is_on_the_row_once_the_update_ends() {
    let mut behind = behind("from main\n");
    let feature = behind.feature.clone();

    behind.update(UpdateMethod::Merge).unwrap();

    let stop = behind
        .scratch
        .cx
        .update(|cx| update_stop(&WorktreeId::new(&feature), cx));
    assert_eq!(
        stop,
        Some(UpdateStop {
            method: UpdateMethod::Merge,
            conflicts: 1
        })
    );
}

pub(super) fn until_alerted(scratch: &mut Scratch) -> Vec<AlertWords> {
    scratch.until(|cx| cx.update(|cx| !alerts_before_window_for_test(cx).is_empty()));
    scratch.cx.update(|cx| alerts_before_window_for_test(cx))
}

#[test]
fn each_item_about_the_base_says_so_where_the_worktrees_host_is_away() {
    type Click = fn(&Path, AnyWindowHandle, &mut App);
    let clicks: [Click; 3] = [
        |feature, window, cx| {
            ask_to_update(&WorktreeId::new(feature), UpdateMethod::Merge, window, cx)
        },
        |feature, window, cx| {
            ask_to_abort(&WorktreeId::new(feature), UpdateMethod::Rebase, window, cx)
        },
        |feature, _, cx| send_conflicts_to_new_agent_tab(&WorktreeId::new(feature), cx),
    ];
    for click in clicks {
        let (mut behind, daemon) = behind_on_a_host("landed\n");
        let (feature, window) = (behind.feature.clone(), behind.window);

        behind.scratch.cx.update(|cx| {
            cut_link(&daemon, cx);
            click(&feature, window, cx);
        });

        let alerts = until_alerted(&mut behind.scratch);
        assert_eq!(alerts, [host_not_connected()]);
        assert!(behind.is_idle());
    }
}

#[test]
fn a_rebase_cut_off_says_the_host_may_finish_it() {
    let (mut behind, daemon) = behind_on_a_host("landed\n");
    let hook = behind.scratch.repository.join(".git/hooks/pre-rebase");
    write_script(&waiting_script(&behind.scratch), &hook).unwrap();

    behind.click(UpdateMethod::Rebase);
    cut_once_begun(&mut behind.scratch, &daemon);

    let alerts = until_alerted(&mut behind.scratch);
    let_go(&behind.scratch);
    let message = "The host may still finish the rebase. The worktree's row shows how it ended \
                   once the host is back.";
    let dropped = AlertWords::new(DROPPED.to_owned(), message.to_owned());
    assert_eq!(alerts, [dropped]);
    assert!(behind.is_idle());
}
