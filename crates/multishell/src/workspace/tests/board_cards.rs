use gpui::{Bounds, Modifiers, Pixels, Point, ScrollDelta, ScrollEvent, VisualTestContext, point};
use multishell_ui::components::scroll_bar::{drag_thumb_for_test, is_thumb_drawn_for_test};

use super::*;
use crate::git_state::{hear_status_for_test, status_summary};
use crate::test_support::drawn_elements::bounds_of;
use crate::workspace_state::add_project_with_worktree_for_test;

const CARD_SIDE_PADDING: f32 = 9.0;
const WIDEST_CHARACTER: f32 = 10.0;
const SCROLL_BAR: &str = "agents-dashboard-scroll-bar";

struct DrawnCard {
    _folder: TempDir,
    cx: VisualTestContext,
}

impl DrawnCard {
    fn bounds(&mut self, selector: &'static str) -> Bounds<Pixels> {
        self.cx.debug_bounds(selector).unwrap()
    }

    fn inner_right(&mut self) -> Pixels {
        self.bounds("board-card").right() - px(CARD_SIDE_PADDING)
    }

    fn resize(&mut self, width: f32, height: f32) {
        self.cx.simulate_resize(gpui::size(px(width), px(height)));
        self.cx.run_until_parked();
    }

    fn scroll(&mut self, position: Point<Pixels>, x: f32, y: f32) {
        self.cx.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(x), px(y))),
            ..Default::default()
        });
        self.cx.run_until_parked();
    }
}

/// The only card of a board whose columns are at their narrowest.
fn narrow_card(repository: &'static str, branch: &str, status: WorktreeStatus) -> DrawnCard {
    let (folder, mut store) = crate::workspace_state::empty_store_for_test();
    let repository = PathBuf::from(repository);
    let mut worktree = Worktree::new(
        &repository,
        ProjectId::new(&repository),
        "abc1234".to_owned(),
    );
    worktree.branch = Some(branch.to_owned());
    add_project_with_worktree_for_test(&mut store, worktree);
    store
        .open_tab(&WorktreeId::new(&repository), None, None)
        .unwrap();
    store.select_worktree(Some(&WorktreeId::new(&repository)));
    store.set_shows_all_terminals(true);
    let (cx, window) = window_over(store);
    let mut cx = VisualTestContext::from_window(window.into(), &cx);
    cx.simulate_resize(gpui::size(px(1160.0), px(600.0)));
    cx.update(|_, cx| {
        agents::set_board_shown(true, cx);
        hear_status_for_test(WorktreeId::new(&repository), status, cx);
    });
    cx.run_until_parked();
    DrawnCard {
        _folder: folder,
        cx,
    }
}

#[test]
fn a_card_short_of_room_drops_git_counts_its_tooltip_still_tells() {
    let status = WorktreeStatus {
        changed_files: 5,
        insertions: 12_345,
        deletions: 16_789,
        unscored_files: 12,
        unstaged: 5,
        ahead: 13,
        behind: 12,
        ..WorktreeStatus::default()
    };
    let mut card = narrow_card(REPOSITORY, "feature/login-screen", status.clone());

    let badge = card.bounds("card-git-badge");
    assert_eq!(badge.right(), card.inner_right());
    assert!(badge.left() > card.bounds("card-branch").right());

    card.cx
        .simulate_mouse_move(badge.center(), None, Modifiers::none());
    card.cx.executor().advance_clock(Duration::from_secs(2));
    card.cx.run_until_parked();
    let told = format!("tooltip {}", status_summary(&status));
    assert!(bounds_of(&told, &mut card.cx).is_some());
    assert_eq!(card.bounds("card-git-badge"), badge);
}

#[test]
fn a_long_project_name_on_a_card_leaves_half_the_line_to_its_branch() {
    let mut card = narrow_card(
        "/repos/a-project-whose-name-is-far-too-long-for-a-card",
        "a-branch-whose-name-is-far-too-long-for-one-as-well",
        WorktreeStatus::default(),
    );

    let branch = card.bounds("card-branch");
    let project = card.bounds("card-project");

    let difference = f32::from(branch.size.width - project.size.width).abs();
    assert!(
        difference < WIDEST_CHARACTER,
        "{branch:?} beside {project:?}"
    );
    assert!(branch.right() <= card.inner_right());
}

#[test]
fn a_pane_of_a_worktree_two_projects_list_has_one_card_named_for_the_first() {
    let (_folder, mut store) = store_with_one_project();
    let copy = &ProjectId::new("/repos/copy");
    store.add_project(copy, None);
    let listed = [copy, Path::new(FEATURE)]
        .map(|folder| Worktree::new(folder, copy.clone(), "abc1234".to_owned()));
    store.replace_worktrees(listed.to_vec(), copy, &BTreeSet::new());
    let tab = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap();
    store.select_worktree(Some(&WorktreeId::new(FEATURE)));
    let (cx, window) = window_over(store);
    cx.run_until_parked();

    let cards = window
        .read_with(&cx, |workspace, cx| {
            let feature = Path::new(FEATURE);
            let rows = &saved_workspace(cx).unwrap().worktrees;
            assert_eq!(rows.iter().filter(|it| it.folder() == feature).count(), 2);
            board_cards(workspace.panes.read(cx), cx)
        })
        .unwrap();

    let carded: Vec<_> = cards.iter().map(|it| it.pane).collect();
    assert_eq!(carded, [tab.focused_session_id]);
    assert_eq!(cards[0].project_name, "demo");
}

fn plain_card() -> DrawnCard {
    narrow_card(REPOSITORY, "main", WorktreeStatus::default())
}

#[test]
fn a_board_too_wide_for_the_window_has_a_scroll_bar_that_moves_it_and_a_fitting_one_none() {
    let mut card = plain_card();
    card.resize(1900.0, 600.0);
    assert!(!is_thumb_drawn_for_test(SCROLL_BAR, &mut card.cx));

    card.resize(800.0, 600.0);
    assert!(is_thumb_drawn_for_test(SCROLL_BAR, &mut card.cx));

    let before = card.bounds("board-card").left();
    drag_thumb_for_test(SCROLL_BAR, 1000.0, &mut card.cx);
    assert!(card.bounds("board-card").left() < before);
}

#[test]
fn a_board_scrolls_only_the_way_the_wheel_turns() {
    let mut card = plain_card();
    card.resize(800.0, 150.0);
    card.scroll(point(px(600.0), px(100.0)), -1000.0, 0.0);
    let at_the_end = card.bounds("board-card");
    let over_the_card = point(at_the_end.center().x, at_the_end.top() + px(10.0));

    card.scroll(over_the_card, 0.0, -5.0);
    let moved_up = card.bounds("board-card");
    assert_eq!(moved_up.left(), at_the_end.left());
    assert_eq!(moved_up.top(), at_the_end.top() - px(5.0));

    card.scroll(over_the_card, 10.0, 0.0);
    let moved_sideways = card.bounds("board-card");
    assert_eq!(moved_sideways.left(), moved_up.left() + px(10.0));
    assert_eq!(moved_sideways.top(), moved_up.top());
}

#[test]
fn the_pointer_stays_an_arrow_over_a_card_and_a_switch() {
    let mut card = plain_card();
    for control in ["board-card", "show-all-terminals"] {
        let place = card.bounds(control).center();
        card.cx.simulate_mouse_move(place, None, Modifiers::none());
        card.cx.run_until_parked();
        let state = card.cx.read(|cx| cx.debug_state());
        let windows = state["windows"].as_array().unwrap();
        let has_hand = windows
            .iter()
            .any(|it| it["cursor_style"] == "PointingHand");
        assert!(!has_hand, "{control}");
    }
}

#[test]
fn a_cards_git_counts_follow_a_status_that_arrives_after_the_board_was_built() {
    let (_folder, mut store, _tab) = store_with_a_tab();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    store.set_shows_all_terminals(true);
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    window
        .update(&mut cx, |workspace, _, cx| workspace.update_board(cx))
        .unwrap();
    let status = WorktreeStatus {
        insertions: 12,
        ..Default::default()
    };

    cx.update(|cx| {
        hear_status_for_test(WorktreeId::new(REPOSITORY), status.clone(), cx);
    });
    cx.run_until_parked();

    let shown = window
        .update(&mut cx, |workspace, _, cx| {
            let board = workspace.board.read(cx).board_for_test();
            board
                .columns
                .iter()
                .flat_map(|column| column.cards.clone())
                .next()
                .unwrap()
                .status
        })
        .unwrap();
    assert_eq!(shown, Some(status));
}

#[test]
fn a_hidden_board_is_not_redrawn_by_its_clock_and_a_shown_one_is() {
    let (_folder, store) = store_with_one_project();
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let board = window
        .update(&mut cx, |workspace, _, _| workspace.board.clone())
        .unwrap();
    let redraws = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = redraws.clone();
    let _observing = cx.update(|cx| cx.observe(&board, move |_, _| counted.set(counted.get() + 1)));
    let tick = agents::ELAPSED_TICK + Duration::from_secs(1);

    cx.executor().advance_clock(tick);
    cx.run_until_parked();
    let while_hidden = redraws.get();
    cx.update(|cx| agents::set_board_shown(true, cx));
    cx.run_until_parked();
    let on_showing = redraws.get();
    cx.executor().advance_clock(tick);
    cx.run_until_parked();

    assert_eq!(while_hidden, 0);
    assert!(redraws.get() > on_showing);
}
