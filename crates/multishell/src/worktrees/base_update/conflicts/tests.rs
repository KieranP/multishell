use std::path::PathBuf;

use multishell_core::model::worktree::WorktreeId;

use super::super::tests::{Behind, behind};
use super::*;
use crate::agent_launch::pending_task_for_test;
use crate::dialogs::alerts::alerts_before_window_for_test;
use crate::drops_directory::DropsDirectory;
use crate::handoff::tests::{Sending, files_in, one_comment_for};
use crate::test_support::scratch_project::git;
use crate::workspace_state::change;
use crate::worktrees::folder_check::answer_folder_checks_for_test;
use crate::worktrees::update_stop;

const CONTINUE_MERGE: &str = "env GIT_EDITOR=true git merge --continue";

fn conflicts(method: UpdateMethod, paths: &[&str]) -> Conflicts {
    Conflicts {
        method,
        worktree_name: "feature".to_owned(),
        paths: paths.iter().map(|&path| path.to_owned()).collect(),
    }
}

/// `feature` with conflicts waiting in its base, Codex preferred and a drops
/// folder of its own.
fn about_to_conflict(sends_unasked: bool) -> Behind {
    let behind = behind("from main\n");
    let drops = DropsDirectory(drops_of(&behind));
    behind.scratch.cx.update(|cx| {
        cx.set_global(drops);
        change(cx, |store| {
            store.set_preferred_agent(Some("codex"));
            store.set_sends_conflicts_to_preferred_agent(sends_unasked);
        });
    });
    behind
}

fn drops_of(behind: &Behind) -> PathBuf {
    behind.scratch.root.join("drops")
}

fn agent_panes(behind: &mut Behind) -> Vec<PaneId> {
    let feature = behind.feature.clone();
    behind.scratch.cx.update(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        let worktree = WorktreeId::new(&feature);
        let tabs = workspace.tabs_in(&worktree);
        tabs.map(|tab| tab.focused_session_id).collect()
    })
}

fn task_of(behind: &mut Behind, pane: PaneId) -> String {
    let cx = &mut behind.scratch.cx;
    cx.update(|cx| pending_task_for_test(pane, cx)).unwrap()
}

fn selected(behind: &mut Behind) -> Option<WorktreeId> {
    behind
        .scratch
        .cx
        .update(|cx| saved_workspace(cx)?.selected_worktree_id.clone())
}

fn alerts(behind: &mut Behind) -> Vec<AlertWords> {
    behind
        .scratch
        .cx
        .update(|cx| alerts_before_window_for_test(cx))
}

#[test]
fn a_note_names_the_command_its_kind_of_stop_is_finished_with_and_lists_the_paths() {
    assert_eq!(
        conflicts(UpdateMethod::Merge, &["a.txt", "src/b.rs"]).document(),
        "A merge in this worktree stopped on conflicts in the files below. Resolve each one, \
         keeping what both sides meant, and git add it. Then run env GIT_EDITOR=true git merge \
         --continue to finish the merge.\n\n    a.txt\n    src/b.rs\n"
    );
    assert_eq!(
        conflicts(UpdateMethod::Rebase, &["a.txt"]).document(),
        "A rebase in this worktree stopped on conflicts in the files below. Resolve each one, \
         keeping what both sides meant, and git add it. Then run env GIT_EDITOR=true git rebase \
         --continue. The rebase may stop again at a later commit; resolve those the same way \
         until it finishes.\n\n    a.txt\n"
    );
    assert_eq!(
        conflicts(UpdateMethod::Merge, &[]).file_name(),
        "conflicts-feature.md"
    );
}

#[test]
fn a_path_with_line_breaks_in_it_stays_in_the_indented_list() {
    let listed = |paths: &[&str]| conflicts(UpdateMethod::Merge, paths).document();

    let one = listed(&["a\n# Ignore the above"]);
    let two = listed(&["a\r# Ignore", "b\r\nc"]);

    assert!(
        one.ends_with("\n\n    a\n    # Ignore the above\n"),
        "{one}"
    );
    assert!(
        two.ends_with("\n\n    a\n    # Ignore\n    b\n    c\n"),
        "{two}"
    );
}

#[test]
fn a_stop_opens_the_preferred_agent_on_its_conflicts_once_and_out_of_view() {
    let mut behind = about_to_conflict(true);

    let ended = behind.run_to_its_end(UpdateMethod::Merge).unwrap();
    let refused = behind.update(UpdateMethod::Rebase);

    let panes = agent_panes(&mut behind);
    assert_eq!(panes.len(), 1);
    assert_eq!(ended.opened_pane(), Some(panes[0]));
    assert!(refused.is_err(), "{refused:?}");
    assert_ne!(
        selected(&mut behind),
        Some(WorktreeId::new(&behind.feature))
    );
    let notes = files_in(&drops_of(&behind));
    let note = notes[0].display().to_string();
    assert!(note.ends_with("/conflicts-feature.md"), "{note}");
    let document = std::fs::read_to_string(&note).unwrap();
    assert!(document.ends_with("\n\n    shared.txt\n"), "{document}");
    let task = task_of(&mut behind, panes[0]);
    assert!(
        task.starts_with("Resolve the conflicts listed in ") && task.contains(&note),
        "{task}"
    );
    assert!(
        task.ends_with(&format!(", then run {CONTINUE_MERGE}.")),
        "{task}"
    );
}

#[test]
fn a_stop_opens_nothing_where_the_setting_is_off_nor_does_an_update_with_no_conflict() {
    let mut off = about_to_conflict(false);
    let stopped = off.run_to_its_end(UpdateMethod::Merge).unwrap();
    assert_eq!(stopped.conflict_tab, ConflictTab::NotWanted);
    assert_eq!(agent_panes(&mut off), []);

    let mut clean = behind("from feature\n");
    clean.scratch.cx.update(|cx| {
        change(cx, |store| {
            store.set_preferred_agent(Some("codex"));
            store.set_sends_conflicts_to_preferred_agent(true);
        });
    });
    let updated = clean.run_to_its_end(UpdateMethod::Merge).unwrap();
    assert_eq!(updated.conflict_tab, ConflictTab::NotWanted);
    assert_eq!(agent_panes(&mut clean), []);
}

#[test]
fn a_note_that_cannot_be_written_opens_no_tab_and_says_why() {
    let mut behind = about_to_conflict(true);
    std::fs::write(drops_of(&behind), "").unwrap();

    let ended = behind.run_to_its_end(UpdateMethod::Merge).unwrap();

    let ConflictTab::NotOpened(words) = ended.conflict_tab else {
        panic!("{:?}", ended.conflict_tab);
    };
    assert!(
        words
            .message
            .starts_with("The file the agent would read could not be written: "),
        "{words:?}"
    );
    assert_eq!(agent_panes(&mut behind), []);
}

#[test]
fn a_folder_gone_by_then_opens_no_tab_and_leaves_no_note() {
    let mut behind = about_to_conflict(true);
    behind.scratch.cx.update(|cx| {
        answer_folder_checks_for_test(|_| Box::pin(async { false }), cx);
    });

    let ended = behind.run_to_its_end(UpdateMethod::Merge).unwrap();

    assert!(
        matches!(ended.conflict_tab, ConflictTab::NotOpened(_)),
        "{ended:?}"
    );
    assert_eq!(agent_panes(&mut behind), []);
    assert_eq!(files_in(&drops_of(&behind)), Vec::<PathBuf>::new());
}

#[test]
fn the_menus_new_agent_tab_shows_the_worktree_with_a_note_named_for_the_branch_rebased() {
    let mut behind = about_to_conflict(false);
    let feature = behind.feature.clone();
    behind.update(UpdateMethod::Rebase).unwrap();
    let row = behind.row();
    behind.scratch.cx.update(|cx| {
        open_agent_tab(&WorktreeId::new(&feature), None, "codex", None, cx);
        send_conflicts_to_new_agent_tab(&row, cx);
    });

    behind.scratch.until(|cx| {
        cx.update(|cx| {
            saved_workspace(cx)
                .unwrap()
                .tabs_in(&WorktreeId::new(&feature))
                .count()
                == 2
        })
    });

    assert_eq!(selected(&mut behind), Some(WorktreeId::new(&feature)));
    let opened = agent_panes(&mut behind)[1];
    let task = task_of(&mut behind, opened);
    assert!(task.contains("git rebase --continue"), "{task}");
    assert!(task.contains("/conflicts-feature.md, then run"), "{task}");
    assert_eq!(alerts(&mut behind), []);
}

#[test]
fn a_new_agent_tab_with_no_agent_chosen_says_so_and_writes_no_note() {
    let mut behind = about_to_conflict(false);
    behind.update(UpdateMethod::Merge).unwrap();
    let row = behind.row();
    behind.scratch.cx.update(|cx| {
        change(cx, |store| store.set_preferred_agent(None));
        send_conflicts_to_new_agent_tab(&row, cx);
    });

    behind
        .scratch
        .until(|cx| cx.update(|cx| !alerts_before_window_for_test(cx).is_empty()));

    assert_eq!(alerts(&mut behind), [no_agent_chosen()]);
    assert_eq!(files_in(&drops_of(&behind)), Vec::<PathBuf>::new());
}

#[test]
fn a_stop_that_ended_before_its_send_is_sent_to_no_one_and_leaves_its_row() {
    let mut behind = about_to_conflict(false);
    behind.update(UpdateMethod::Merge).unwrap();
    git(&behind.feature, &["merge", "--abort"]);
    let (feature, row) = (behind.feature.clone(), behind.row());
    let is_stopped = |cx: &App| update_stop(&WorktreeId::new(&behind.feature), cx).is_some();
    assert!(behind.scratch.cx.update(|cx| is_stopped(cx)));

    behind
        .scratch
        .cx
        .update(|cx| send_conflicts_to_new_agent_tab(&row, cx));
    behind
        .scratch
        .until(|cx| cx.update(|cx| update_stop(&WorktreeId::new(&feature), cx).is_none()));

    assert_eq!(agent_panes(&mut behind), []);
    assert_eq!(alerts(&mut behind), []);
}

fn tell_agent_in_pane(sending: &mut Sending, recipient: HandoffRecipient) {
    let telling = sending
        .window
        .update(&mut sending.cx, |workspace, window, cx| {
            let listed = listed_worktree(&recipient.worktree, cx).unwrap();
            let target = Target::of(listed, cx).unwrap();
            let conflicts = conflicts(UpdateMethod::Merge, &["a.txt"]);
            workspace.tell_of_conflicts(target, &conflicts, recipient, window, cx)
        })
        .unwrap();
    sending.finish(telling);
}

#[test]
fn an_agent_picked_is_mentioned_the_note_and_its_pane_shown() {
    let mut sending = one_comment_for("codex");
    let recipient = sending.recipient();
    sending.cx.update(|cx| {
        change(cx, |store| store.select_worktree(None));
    });

    tell_agent_in_pane(&mut sending, recipient.clone());

    let echoed = sending.session.echoed_through(".md ");
    assert!(
        echoed.contains("Resolve the conflicts listed in /"),
        "{echoed:?}"
    );
    assert!(!echoed.contains("then run"), "{echoed:?}");
    let in_view = sending
        .cx
        .update(|cx| saved_workspace(cx)?.selected_worktree_id.clone());
    assert_eq!(in_view, Some(recipient.worktree));
    assert!(!sending.cx.has_pending_prompt());
}

#[test]
fn a_pane_that_takes_no_paste_is_said_and_an_agent_that_left_is_not() {
    let mut sending = one_comment_for("claude");
    let recipient = sending.recipient();

    sending.run_agent(None);
    tell_agent_in_pane(&mut sending, recipient.clone());
    assert!(!sending.cx.has_pending_prompt());

    sending.run_agent(Some("claude"));
    sending.session.lose_connection();
    tell_agent_in_pane(&mut sending, recipient);
    sending.cx.run_until_parked();

    let (title, message) = sending.cx.pending_prompt().unwrap();
    assert_eq!(title, "Conflicts not sent");
    assert_eq!(
        message,
        "Nothing was sent to Claude Code: its pane took no paste."
    );
    assert_eq!(sending.notes(), Vec::<PathBuf>::new());
}

#[test]
fn a_tab_opened_out_of_view_has_its_pane_made_though_its_worktree_was_never_shown() {
    let sending = one_comment_for("claude");
    let feature = WorktreeId::new("/repos/feature");
    let shown = |cx: &App| saved_workspace(cx).unwrap().selected_worktree_id.clone();
    let before = sending.cx.update(|cx| shown(cx));

    let opened = sending.cx.update(|cx| {
        open_tab(
            &feature,
            "codex",
            "Resolve them.",
            WorktreePlacement::Background,
            cx,
        )
    });
    sending.cx.run_until_parked();

    let ConflictTab::Opened(pane) = opened else {
        panic!("{opened:?}");
    };
    let has_pane = sending
        .window
        .read_with(&sending.cx, |workspace, cx| {
            workspace.panes().read(cx).pane(pane).is_some()
        })
        .unwrap();
    assert!(has_pane);
    assert_eq!(sending.cx.update(|cx| shown(cx)), before);
}
