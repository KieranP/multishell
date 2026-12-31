use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;

use multishell_core::model::project::Project;
use multishell_core::model::worktree::Worktree;
use multishell_daemon::GitStateEvent;
use multishell_git::{MergeEvidence, MergeState};

use super::heard_events::take_event;
use super::test_support::worktree;
use super::watch_order::{ProjectOrders, mark_written, watch_order};
use super::*;
use crate::unlisted::forget_unlisted;
use crate::{projects, services, shared_settings};

#[test]
fn a_worktree_made_again_in_a_removed_ones_folder_has_no_status_until_read() {
    let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
    let project = &ProjectId::new("/code/widgets");
    let main = Worktree::new(project, project.clone(), "main".to_owned());
    let feature = Worktree::new(
        Path::new("/code/widgets-feat"),
        project.clone(),
        "feat".to_owned(),
    );
    store.add_project(project, None);
    let none = std::collections::BTreeSet::new();
    store.replace_worktrees(vec![main.clone(), feature.clone()], project, &none);
    let cx = gpui::TestAppContext::single();
    let status = WorktreeStatus {
        insertions: 3,
        ..Default::default()
    };
    cx.update(|cx| {
        crate::workspace_state::set_store_for_test(store, cx);
        hear_status_for_test(feature.id().clone(), status, cx);
    });

    cx.update(|cx| {
        crate::workspace_state::change(cx, |store| {
            store.replace_worktrees(vec![main.clone()], project, &none)
        });
        forget_unlisted(cx);
        crate::workspace_state::change(cx, |store| {
            store.replace_worktrees(vec![main.clone(), feature.clone()], project, &none)
        });
        forget_unlisted(cx);
    });

    let status = cx.update(|cx| status_of(feature.id(), cx).cloned());
    assert_eq!(status, None);
}

#[test]
fn a_merged_pull_request_is_proof_where_git_has_none_and_gits_own_proof_stands() {
    use multishell_services::{BranchServices, PullRequestState};

    let project = Project::new(Path::new("/code/widgets"));
    let feat = worktree("/code/feat", &project, false);
    let pull_request = services::samples::pull_request(1234, PullRequestState::Merged);
    let at_its_head = BranchServices {
        local_tip: Some(pull_request.head_commit.clone()),
        pull_request: Some(pull_request),
        ..BranchServices::default()
    };
    let moved_on = BranchServices {
        local_tip: Some("def5678".to_owned()),
        ..at_its_head.clone()
    };
    let trunk = default_branch_for_test("origin/main");
    let merged_by = |evidence| MergeState::Merged {
        evidence,
        into: "origin/main".to_owned(),
    };
    let by_pull_request = merged_by(MergeEvidence::PullRequest { number: 1234 });
    let squashed = merged_by(MergeEvidence::UpstreamGone);
    let rebased = merged_by(MergeEvidence::PatchEquivalent);
    let cx = gpui::TestAppContext::single();
    cx.update(|cx| {
        let stands = |cx: &App| merge_state_of(&feat, cx).map(Cow::into_owned);
        hear_default_branch_for_test(project.id().clone(), Some(trunk), cx);
        services::hear_branch_for_test(&feat, at_its_head, cx);
        assert_eq!(stands(cx), Some(by_pull_request.clone()));
        for unproven in [MergeState::Unmerged, squashed.clone()] {
            hear_merge_for_test(&feat, unproven, cx);
            assert_eq!(stands(cx), Some(by_pull_request.clone()));
        }
        hear_merge_for_test(&feat, rebased.clone(), cx);
        assert_eq!(stands(cx), Some(rebased));

        services::hear_branch_for_test(&feat, moved_on, cx);
        hear_merge_for_test(&feat, squashed.clone(), cx);
        assert_eq!(stands(cx), Some(squashed));
    });
}

#[test]
fn a_worktree_still_being_made_has_no_verdict_and_one_being_removed_keeps_its_own() {
    use crate::worktrees::{Stage, begin_stage_for_test, dismiss_stage_for_test};

    let project = Project::new(Path::new("/code/widgets"));
    let mut feat = worktree("/code/feat", &project, false);
    let merged = MergeState::Merged {
        evidence: MergeEvidence::Ancestor,
        into: "main".to_owned(),
    };
    let trunk = default_branch_for_test("main");
    let cx = gpui::TestAppContext::single();
    cx.update(|cx| {
        hear_default_branch_for_test(project.id().clone(), Some(trunk), cx);
        hear_merge_for_test(&feat, merged.clone(), cx);
        let state =
            |worktree: &Worktree, cx: &App| merge_state_of(worktree, cx).map(Cow::into_owned);
        assert_eq!(state(&feat, cx), Some(merged.clone()));

        feat.is_initializing = true;
        assert_eq!(state(&feat, cx), None);
        feat.is_initializing = false;

        for (stage, expected) in [
            (Stage::AddingWorktree, None),
            (Stage::PostCreateHook, None),
            (Stage::PreDeleteHook, Some(merged.clone())),
        ] {
            begin_stage_for_test(feat.id(), project.id(), stage, cx);
            assert_eq!(state(&feat, cx), expected, "{stage:?}");
            dismiss_stage_for_test(feat.id(), cx);
        }
    });
}

#[test]
fn merges_are_measured_against_the_branch_the_repositorys_file_names_once_it_is_read() {
    use multishell_daemon::SharedSettingsReading;

    let (folder, mut store) = crate::workspace_state::empty_store_for_test();
    let project = folder.path().join("widgets");
    store.add_project(&project, None);
    let cx = gpui::TestAppContext::single();
    let ordered = || {
        cx.update(|cx| {
            cx.global::<GitState>().sent[&None].projects[0]
                .default_branch_override
                .clone()
        })
    };
    cx.update(|cx| {
        crate::workspace_state::set_store_for_test(store, cx);
        Hosts::start_for_test(cx);
        start(cx);
    });
    assert_eq!(ordered(), None);

    cx.update(|cx| {
        let reading = SharedSettingsReading::File {
            text: r#"{ "defaultBranch": "develop" }"#.to_owned(),
            confined_paths: Default::default(),
        };
        shared_settings::hear_reading(ProjectId::new(&project), reading, cx);
    });

    assert_eq!(ordered().as_deref(), Some("develop"));
}

#[test]
fn a_host_that_is_back_has_every_file_open_from_it_read_again() {
    use std::cell::RefCell;
    use std::rc::Rc;

    let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
    for (project, host) in [("/code/here", None), ("/code/there", Some("box"))] {
        crate::workspace_state::add_project_for_test(&mut store, Path::new(project), host, &[]);
    }
    let changed = Rc::new(RefCell::new(Vec::new()));
    let heard = changed.clone();
    let cx = gpui::TestAppContext::single();
    cx.update(|cx| {
        crate::workspace_state::set_store_for_test(store, cx);
        Hosts::start_for_test(cx);
        start(cx);
        let hub = files::file_changes(cx);
        cx.subscribe(&hub, move |_, change: &files::FilesChanged, _| {
            heard
                .borrow_mut()
                .push((change.worktree.clone(), change.paths.clone()));
        })
        .detach();
    });

    cx.update(|cx| {
        let client = Hosts::client(None, cx).unwrap();
        host_connected("box", &client, cx);
    });

    assert_eq!(*changed.borrow(), [(WorktreeId::new("/code/there"), None)]);
}

#[test]
fn the_services_are_told_of_each_earlier_run_as_it_is_opened_and_closed() {
    let (folder, mut store) = crate::workspace_state::empty_store_for_test();
    let project = folder.path().join("widgets");
    crate::workspace_state::add_project_for_test(&mut store, &project, None, &[]);
    store.select_worktree(Some(&WorktreeId::new(&project)));
    let cx = gpui::TestAppContext::single();
    cx.update(|cx| {
        crate::workspace_state::set_store_for_test(store, cx);
        Hosts::start_for_test(cx);
        start(cx);
    });
    let told_after = |change: &dyn Fn(&mut App)| {
        cx.update(|cx| change(cx));
        cx.update(|cx| {
            let order = cx.global::<GitState>().sent_to_services.clone();
            order.unwrap().panel.unwrap().opened_runs
        })
    };
    let toggle = |run: &'static str| move |cx: &mut App| services::toggle_opened_ci_run(run, cx);

    assert_eq!(told_after(&|_| {}), Vec::<String>::new());
    assert_eq!(told_after(&toggle("r2")), ["r2"]);
    assert_eq!(told_after(&toggle("r1")), ["r1", "r2"]);
    assert_eq!(told_after(&toggle("r2")), ["r1"]);
    assert_eq!(told_after(&services::close_ci_runs), Vec::<String>::new());
}

#[test]
fn a_status_whose_counts_stand_redraws_nothing_but_tells_the_panel_its_files_moved() {
    let worktree = WorktreeId::new("/code/widgets");
    let marked = |listing| WorktreeStatus {
        untracked: 1,
        marks: FileMarks {
            listing,
            contents: 0,
        },
        ..WorktreeStatus::default()
    };
    let cx = gpui::TestAppContext::single();
    let told = std::rc::Rc::new(std::cell::Cell::new(0));
    cx.update(|cx| {
        hear_status_for_test(worktree.clone(), marked(1), cx);
        let told = told.clone();
        cx.observe_global::<GitState>(move |_| told.set(told.get() + 1))
            .detach();
    });

    cx.update(|cx| hear_status_for_test(worktree.clone(), marked(2), cx));

    let marks = cx.update(|cx| file_marks_of(&worktree, cx));
    assert_eq!(marks.map(|it| it.listing), Some(2));
    assert_eq!(told.get(), 0);
}

#[test]
fn a_row_takes_no_status_while_its_tree_is_written_and_is_asked_of_again_after() {
    use crate::worktrees::{Stage, StageFailure, begin_stage_for_test, fail_stage_for_test};
    let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
    let project = ProjectId::new("/code/widgets");
    let removed = WorktreeId::new("/code/widgets-old");
    let added = WorktreeId::new("/code/widgets-new");
    let mut adding = Worktree::new(&added, project.clone(), "new".to_owned());
    adding.is_initializing = true;
    let leaving = Worktree::new(&removed, project.clone(), "old".to_owned());
    store.add_project(&project, None);
    store.replace_worktrees(vec![adding, leaving], &project, &Default::default());
    let counting = |insertions| WorktreeStatus {
        insertions,
        ..Default::default()
    };
    let shown = |worktree: &WorktreeId, cx: &App| status_of(worktree, cx).map(|it| it.insertions);
    let written = |cx: &App| -> Vec<bool> {
        let workspace = saved_workspace(cx).unwrap();
        let listing = ListingState::default();
        let mut order = watch_order(workspace, None, true, &listing, &HashSet::new(), &|_| {
            ProjectOrders::default()
        });
        mark_written(&mut order, |it| is_being_written(&WorktreeId::new(it), cx));
        let rows = &order.projects[0].worktrees;
        [&added, &removed]
            .map(|it| {
                rows.iter()
                    .find(|row| row.folder == it.as_path())
                    .unwrap()
                    .is_being_written
            })
            .to_vec()
    };
    let cx = gpui::TestAppContext::single();

    cx.update(|cx| {
        crate::workspace_state::set_store_for_test(store, cx);
        hear_status_for_test(removed.clone(), counting(3), cx);
        begin_stage_for_test(&removed, &project, Stage::PreDeleteHook, cx);
        hear_status_for_test(removed.clone(), counting(900), cx);
        hear_status_for_test(added.clone(), counting(900), cx);
        assert_eq!((shown(&removed, cx), shown(&added, cx)), (Some(3), None));
        assert_eq!(written(cx), [true, true]);

        let refused = StageFailure::PreDeleteHook {
            has_timed_out: false,
            said: String::new(),
        };
        fail_stage_for_test(&removed, refused, cx);
        hear_status_for_test(removed.clone(), counting(4), cx);
        assert_eq!(shown(&removed, cx), Some(4));
        assert_eq!(written(cx), [true, false]);
    });
}

#[test]
fn git_follows_the_filters_text_once_typing_pauses_and_a_chevron_at_once() {
    let cx = gpui::TestAppContext::single();
    cx.update(|cx| {
        cx.default_global::<GitState>();
    });
    let show = |listing: &ListingState| cx.update(|cx| set_sidebar_listing(listing, cx));
    let followed = || cx.update(|cx| cx.global::<GitState>().sidebar_listing.clone());
    let pass = |time| {
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    };
    let moment = Duration::from_millis(10);
    let mut listing = ListingState::default();

    for text in ["f", "fe"] {
        listing.set_filter_text(text.to_owned());
        show(&listing);
        pass(FILTER_PAUSE - moment);
        assert_eq!(followed(), ListingState::default(), "{text}");
    }
    pass(moment);
    assert_eq!(followed(), listing);

    listing.toggle_while_filtering(&ProjectId::new("/repos/acme"));
    show(&listing);
    assert_eq!(followed(), listing);
}

#[test]
fn a_default_branch_is_looked_for_until_a_scan_answers_with_one_or_none() {
    let project = ProjectId::new("/repos/acme");
    let main = default_branch_for_test("origin/main");
    let cx = gpui::TestAppContext::single();
    cx.update(|cx| {
        assert_eq!(
            default_branch_search(&project, cx),
            DefaultBranchSearch::Looking
        );
        hear_default_branch_for_test(project.clone(), Some(main.clone()), cx);
        assert_eq!(
            default_branch_search(&project, cx),
            DefaultBranchSearch::Found(&main)
        );
        hear_default_branch_for_test(project.clone(), None, cx);
        assert_eq!(
            default_branch_search(&project, cx),
            DefaultBranchSearch::NoneFound
        );
        assert_eq!(default_branch_of(&project, cx), None);
    });
}

#[test]
fn detection_is_kept_beside_the_default_branch_in_force() {
    let project = ProjectId::new("/repos/acme");
    let cx = gpui::TestAppContext::single();
    cx.update(|cx| {
        cx.default_global::<GitState>();
        let event = GitStateEvent::Branches {
            project: project.to_path_buf(),
            default_branch: Some(default_branch_for_test("develop")),
            detected_default_branch: Some("main".to_owned()),
            last_commits: HashMap::new(),
            tips: HashMap::new(),
        };
        take_event(event, cx);

        assert_eq!(trunk_of(&project, cx), Some("develop"));
        assert_eq!(detected_default_branch_of(&project, cx), Some("main"));
    });
}

#[test]
fn a_missing_projects_default_branch_is_not_looked_for() {
    let project = ProjectId::new("/repos/gone");
    let cx = gpui::TestAppContext::single();
    cx.update(|cx| {
        projects::set_missing(&project, true, cx);
        assert_eq!(
            default_branch_search(&project, cx),
            DefaultBranchSearch::NoneFound
        );
    });
}

#[test]
fn a_project_gone_since_its_scan_has_no_default_branch_found_or_detected() {
    let project = ProjectId::new("/repos/gone");
    let main = default_branch_for_test("origin/main");
    let cx = gpui::TestAppContext::single();
    cx.update(|cx| {
        hear_default_branch_for_test(project.clone(), Some(main.clone()), cx);
        assert_eq!(detected_default_branch_of(&project, cx), Some("main"));

        projects::set_missing(&project, true, cx);

        assert_eq!(
            default_branch_search(&project, cx),
            DefaultBranchSearch::NoneFound
        );
        assert_eq!(detected_default_branch_of(&project, cx), None);
        assert_eq!(default_branch_of(&project, cx), Some(&main));
    });
}

#[test]
fn the_dashboard_has_git_read_for_a_worktree_only_while_one_of_its_panes_is_open() {
    use multishell_core::shared::id::PaneId;

    let (folder, mut store) = crate::workspace_state::empty_store_for_test();
    let project = folder.path().join("widgets");
    let side = folder.path().join("side");
    let others = [side.to_str().unwrap()];
    crate::workspace_state::add_project_for_test(&mut store, &project, None, &others);
    store.set_expanded(&ProjectId::new(&project), false);
    store.open_tab(&WorktreeId::new(&side), None, None).unwrap();
    let pane: PaneId = store.workspace().sessions[0].id;
    let cx = gpui::TestAppContext::single();
    cx.update(|cx| {
        crate::workspace_state::set_store_for_test(store, cx);
        Hosts::start_for_test(cx);
        start(cx);
        crate::agents::set_board_shown(true, cx);
    });
    let is_wanted = || {
        cx.run_until_parked();
        cx.update(|cx| {
            let order = &cx.global::<GitState>().sent[&None];
            order.projects[0].worktrees[1].is_wanted
        })
    };
    let note_open = |panes: &[PaneId]| {
        cx.update(|cx| crate::tabs::note_open_panes(panes.iter().copied().collect(), cx));
    };

    assert!(!is_wanted());
    note_open(&[pane]);
    assert!(is_wanted());
    note_open(&[]);
    assert!(!is_wanted());
}
