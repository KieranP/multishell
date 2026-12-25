use gpui::WindowVisibility;

use super::window_keybinds::Keyed;
use super::*;
use crate::detail_cover::{DetailCover, cover_detail};
use crate::worktrees::{
    Stage, StageFailure, begin_stage_for_test, dismiss_stage_for_test, fail_stage_for_test,
};

impl Keyed {
    fn fail_to_remove(&mut self, worktree: &str) {
        let worktree = &WorktreeId::new(worktree);
        self.cx.update(|_, cx| {
            let project = ProjectId::new(REPOSITORY);
            begin_stage_for_test(worktree, &project, "main", Stage::PreDeleteHook, cx);
            let failure = StageFailure::PreDeleteHook {
                did_finish: true,
                said: "exit 1".to_owned(),
            };
            fail_stage_for_test(worktree, failure, cx);
        });
        self.cx.run_until_parked();
    }

    fn dismiss(&mut self, worktree: &str) {
        self.cx
            .update(|_, cx| dismiss_stage_for_test(&WorktreeId::new(worktree), cx));
        self.cx.run_until_parked();
    }

    fn seen(&mut self) -> (bool, bool) {
        let pane = self.tab().focused_session_id;
        let seen = self.window.read_with(&self.cx, |workspace, cx| {
            let pane = workspace.panes().read(cx).pane(pane).unwrap();
            let worktree = workspace.seen_worktree.is_some();
            (pane.read(cx).is_seen_for_test(), worktree)
        });
        seen.unwrap()
    }
}

#[test]
fn a_pane_and_its_worktree_are_not_seen_behind_a_stage_and_are_once_it_is_dismissed() {
    let mut keyed = Keyed::over_tabs(1);
    assert_eq!(keyed.seen(), (true, true));

    keyed.fail_to_remove(REPOSITORY);
    assert_eq!(keyed.seen(), (false, false));

    keyed.dismiss(REPOSITORY);
    assert_eq!(keyed.seen(), (true, true));
    assert!(keyed.has_keyboard_in_focused_pane());
}

#[test]
fn a_worktree_turned_to_while_it_has_a_stage_is_not_seen_until_the_stage_goes() {
    let mut keyed = Keyed::over(|store| {
        for worktree in [REPOSITORY, FEATURE] {
            store
                .open_tab(&WorktreeId::new(worktree), None, None)
                .unwrap();
        }
    });
    keyed.fail_to_remove(FEATURE);
    assert_eq!(keyed.seen(), (true, true));

    for (turned_to, seen) in [(FEATURE, (false, false)), (REPOSITORY, (true, true))] {
        keyed.cx.update(|_, cx| {
            change(cx, |store| {
                store.select_worktree(Some(&WorktreeId::new(turned_to)))
            });
        });
        keyed.cx.run_until_parked();
        assert_eq!(keyed.seen(), seen, "{turned_to}");
    }
}

#[test]
fn a_pane_and_its_worktree_are_seen_only_in_a_window_in_front_with_no_cover_over_them() {
    let mut keyed = Keyed::over_tabs(1);

    for cover in [DetailCover::AgentsDashboard, DetailCover::DebugInfo] {
        keyed.cx.update(|_, cx| cover_detail(cover, cx));
        keyed.cx.run_until_parked();
        assert_eq!(keyed.seen(), (false, false), "{cover:?}");
        assert!(!keyed.has_keyboard_in_focused_pane(), "{cover:?}");
        keyed.cx.update(|_, cx| uncover_detail(cx));
        keyed.cx.run_until_parked();
        assert_eq!(keyed.seen(), (true, true), "{cover:?}");
        assert!(keyed.has_keyboard_in_focused_pane(), "{cover:?}");
    }

    keyed.cx.deactivate_window();
    keyed.cx.run_until_parked();
    assert_eq!(keyed.seen(), (false, false));
}

#[test]
fn a_pane_stays_seen_while_settings_or_a_field_has_the_keyboard_and_not_in_a_hidden_window() {
    let mut keyed = Keyed::over_tabs(1);
    keyed.type_in_the_filter();
    assert_eq!(keyed.seen(), (true, true));

    keyed.turn_to_settings();
    assert_eq!(keyed.seen(), (true, true));

    for (visibility, seen) in [
        (WindowVisibility::Hidden, (false, false)),
        (WindowVisibility::Visible, (true, true)),
    ] {
        keyed.cx.simulate_visibility_change(visibility);
        keyed.cx.run_until_parked();
        assert_eq!(keyed.seen(), seen, "{visibility:?}");
    }
}

#[test]
fn leaving_the_app_from_its_settings_window_leaves_the_pane_unseen() {
    let mut keyed = Keyed::over_tabs(1);
    let mut in_settings = keyed.turn_to_settings();
    assert_eq!(keyed.seen(), (true, true));

    in_settings.deactivate_window();
    in_settings.run_until_parked();

    assert_eq!(keyed.seen(), (false, false));
}

#[test]
fn only_the_focused_pane_of_a_split_is_seen() {
    let mut keyed = Keyed::over_one_split(&[SplitAxis::Horizontal]);
    let tab = keyed.tab();
    let seen = |keyed: &mut Keyed, pane: PaneId| {
        let seen = keyed.window.read_with(&keyed.cx, |workspace, cx| {
            let pane = workspace.panes().read(cx).pane(pane).unwrap();
            pane.read(cx).is_seen_for_test()
        });
        seen.unwrap()
    };
    let panes = tab.root.session_ids();
    let other = *panes
        .iter()
        .find(|id| **id != tab.focused_session_id)
        .unwrap();
    assert!(seen(&mut keyed, tab.focused_session_id));
    assert!(!seen(&mut keyed, other));

    keyed.cx.update(|_, cx| {
        change(cx, |store| store.focus_session(other));
    });
    keyed.cx.run_until_parked();

    assert!(seen(&mut keyed, other));
    assert!(!seen(&mut keyed, tab.focused_session_id));
}

#[test]
fn a_stage_ending_gives_the_pane_the_keyboard_unless_a_field_took_it_meanwhile() {
    let mut shown_over_a_board = Keyed::over_tabs(1);
    shown_over_a_board.fail_to_remove(REPOSITORY);
    for is_shown in [true, false] {
        shown_over_a_board
            .cx
            .update(|_, cx| agents::set_board_shown(is_shown, cx));
        shown_over_a_board.cx.run_until_parked();
    }
    shown_over_a_board.dismiss(REPOSITORY);
    assert!(shown_over_a_board.has_keyboard_in_focused_pane());

    let mut typing = Keyed::over_tabs(1);
    typing.fail_to_remove(REPOSITORY);
    typing.type_in_the_filter();
    typing.dismiss(REPOSITORY);
    typing.cx.simulate_input("demo");
    assert_eq!(typing.filter_text(), "demo");
}

/// Whether each pane's program is told it is on screen, tab by tab.
fn told_visible(keyed: &mut Keyed) -> Vec<bool> {
    let panes: Vec<PaneId> = keyed.saved(|workspace| {
        let worktree = WorktreeId::new(REPOSITORY);
        let tabs = workspace.tabs_in(&worktree);
        tabs.flat_map(|tab| tab.session_ids()).collect()
    });
    let told = keyed.window.read_with(&keyed.cx, |workspace, cx| {
        let open = workspace.panes().read(cx);
        let told = panes.iter().map(|id| {
            let pane = open.pane(*id).unwrap();
            pane.read(cx).is_visible_for_test()
        });
        told.collect()
    });
    told.unwrap()
}

#[test]
fn every_pane_of_the_tab_shown_is_told_it_is_on_screen_and_a_tab_behind_it_is_not() {
    let mut split = Keyed::over_one_split(&[SplitAxis::Horizontal]);
    assert_eq!(told_visible(&mut split), [true, true]);

    let mut tabs = Keyed::over_tabs(2);
    let mut told = told_visible(&mut tabs);
    told.sort_unstable();
    assert_eq!(told, [false, true]);
}

#[test]
fn a_pane_is_told_it_is_on_screen_behind_another_app_but_not_under_a_cover_or_in_a_hidden_window() {
    let mut keyed = Keyed::over_tabs(1);
    keyed.cx.deactivate_window();
    keyed.cx.run_until_parked();
    assert_eq!(told_visible(&mut keyed), [true]);

    keyed
        .cx
        .update(|_, cx| cover_detail(DetailCover::AgentsDashboard, cx));
    keyed.cx.run_until_parked();
    assert_eq!(told_visible(&mut keyed), [false]);
    keyed.cx.update(|_, cx| uncover_detail(cx));
    keyed.cx.run_until_parked();
    assert_eq!(told_visible(&mut keyed), [true]);

    for (visibility, told) in [
        (WindowVisibility::Hidden, false),
        (WindowVisibility::Visible, true),
    ] {
        keyed.cx.simulate_visibility_change(visibility);
        keyed.cx.run_until_parked();
        assert_eq!(told_visible(&mut keyed), [told], "{visibility:?}");
    }
}
