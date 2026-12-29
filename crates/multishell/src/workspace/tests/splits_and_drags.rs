use gpui::{Modifiers, MouseButton};

use super::keyed::Keyed;
use super::*;
use crate::terminal::daemon_session_for_test::DaemonSession;
use crate::test_support::drawn_elements::{bounds_of, click};
use crate::workspace::panel_widths::{saved_width, set_widths_file_for_test};

impl Keyed {
    pub(super) fn pane_bounds(&mut self) -> Vec<Bounds<Pixels>> {
        let panes = self.tab().root.session_ids();
        let drawn = self.window.read_with(&self.cx, |workspace, cx| {
            let drawn = panes.iter().map(|id| {
                let pane = workspace.panes().read(cx).pane(*id).unwrap();
                pane.read(cx).drawn_bounds().unwrap()
            });
            drawn.collect()
        });
        drawn.unwrap()
    }

    pub(super) fn move_holding(&mut self, to: gpui::Point<Pixels>) {
        self.cx
            .simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
    }

    pub(super) fn pick_up(&mut self, tab: &str) {
        let at = self.center(tab);
        self.cx
            .simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        self.move_holding(at + gpui::point(px(6.0), px(0.0)));
    }

    pub(super) fn release(&mut self, at: gpui::Point<Pixels>) {
        self.cx
            .simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn focused_pane_on_cat(&mut self) -> DaemonSession {
        self.cx.executor().allow_parking();
        let session = DaemonSession::open();
        let pane = self.tab().focused_session_id;
        update_pane(self.window, pane, &mut self.cx, |pane, _, cx| {
            session.show_in(pane, cx)
        });
        self.cx.run_until_parked();
        session
    }
}

#[test]
fn panes_left_after_others_close_still_fill_their_tab() {
    let mut keyed = Keyed::over_one_split(&[SplitAxis::Horizontal; 3]);
    let panes = keyed.tab().root.session_ids();
    let before = keyed.pane_bounds();
    let right_edge = before.last().unwrap().right();

    for closed in &panes[..2] {
        keyed
            .cx
            .update(|_, cx| change(cx, |store| store.close_session(*closed)));
        keyed.cx.run_until_parked();
    }

    let left = keyed.pane_bounds();
    assert_eq!(left.len(), 2);
    assert_eq!(left[0].left(), before[0].left());
    assert!((left[1].right() - right_edge).abs() < px(0.5), "{left:?}");
    assert!((left[0].size.width - left[1].size.width).abs() < px(1.0));
}

#[test]
fn escape_puts_a_dragged_tab_back_with_the_bands_gone_and_never_reaches_the_program() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two", "Three"]);
    let session = keyed.focused_pane_on_cat();
    let before = keyed.strip();
    let group = keyed.groups().remove(0);

    keyed.pick_up("tab One");
    let past_two = keyed.center("tab Three");
    keyed.move_holding(past_two);
    assert_ne!(keyed.strip(), before);
    let over_panes = keyed.center(&format!("group-body {group}"));
    keyed.move_holding(over_panes);
    assert!(keyed.cx.debug_bounds("band Before").is_some());

    keyed.cx.simulate_keystrokes("escape");
    keyed.cx.run_until_parked();

    assert_eq!(keyed.strip(), before);
    assert_eq!(keyed.cx.debug_bounds("band Before"), None);
    keyed.move_holding(past_two);
    keyed.release(past_two);
    assert_eq!(keyed.strip(), before);
    keyed.cx.simulate_input("typed");
    assert!(!session.echoed_through("typed").contains("^["));
}

#[test]
fn escape_with_no_tab_held_reaches_the_program() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
    let session = keyed.focused_pane_on_cat();

    keyed.pick_up("tab One");
    let home = keyed.center("tab One");
    keyed.release(home);
    keyed.click("tab Two");
    keyed.cx.simulate_keystrokes("escape");
    keyed.cx.simulate_input("typed");

    assert!(session.echoed_through("typed").contains("^[typed"));
}

#[test]
fn a_divider_held_by_its_edge_moves_by_what_the_pointer_does() {
    let grouped = Keyed::over_two_groups();
    grouped
        .cx
        .simulate_resize(gpui::size(px(1600.0), px(800.0)));
    let split = Keyed::over_one_split(&[SplitAxis::Horizontal]);
    for (mut keyed, divider) in [(grouped, "group-divider 1"), (split, "pane-divider 1")] {
        keyed.cx.run_until_parked();
        let before = keyed.bounds(divider);
        let held = gpui::point(before.left() + px(0.5), before.center().y);
        keyed
            .cx
            .simulate_mouse_down(held, MouseButton::Left, Modifiers::none());

        for moved in [px(30.0), px(40.0)] {
            keyed.move_holding(held + gpui::point(moved, px(0.0)));
        }

        let after = keyed.bounds(divider).left();
        assert!(
            (after - before.left() - px(40.0)).abs() < px(0.5),
            "{divider}"
        );
    }
}

impl Keyed {
    fn click_divider(&mut self, divider: &'static str, clicks: usize) {
        self.cx.run_until_parked();
        let position = self.center(divider);
        for click_count in 1..=clicks {
            self.cx.simulate_event(MouseDownEvent {
                button: MouseButton::Left,
                position,
                click_count,
                ..MouseDownEvent::default()
            });
            self.cx.simulate_event(gpui::MouseUpEvent {
                button: MouseButton::Left,
                position,
                click_count,
                ..gpui::MouseUpEvent::default()
            });
        }
        self.cx.run_until_parked();
    }

    fn group_weights(&mut self) -> Vec<f64> {
        self.saved(|workspace| {
            let worktree = WorktreeId::new(REPOSITORY);
            let groups = workspace.groups_in(&worktree);
            groups.map(|group| group.weight).collect()
        })
    }
}

#[test]
fn a_double_click_on_a_divider_gives_every_pane_or_group_of_its_split_an_equal_share() {
    let mut split = Keyed::over_one_split(&[SplitAxis::Horizontal; 2]);
    let tab = split.tab().id;
    split.cx.update(|_, cx| {
        change(cx, |store| {
            store.set_split_weights(&[3.0, 1.0, 2.0], &[], tab)
        });
    });
    let mut grouped = Keyed::over_two_groups();
    grouped.cx.update(|_, cx| {
        change(cx, |store| {
            store.set_group_weights(&[1.0, 3.0], &WorktreeId::new(REPOSITORY))
        });
    });

    split.click_divider("pane-divider 1", 1);
    assert_eq!(split.tab().root.weights_at(&[]).unwrap(), [3.0, 1.0, 2.0]);
    split.click_divider("pane-divider 1", 2);
    grouped.click_divider("group-divider 1", 2);

    assert_eq!(split.tab().root.weights_at(&[]).unwrap(), [1.0; 3]);
    assert_eq!(grouped.group_weights(), [1.0; 2]);
}

#[test]
fn weights_set_from_outside_show_under_a_held_divider_and_are_kept_unless_it_moves_again() {
    for moves_again in [false, true] {
        let mut keyed = Keyed::over_two_groups();
        keyed.cx.simulate_resize(gpui::size(px(1600.0), px(800.0)));
        keyed.cx.run_until_parked();
        let began = keyed.center("group-divider 1");
        keyed
            .cx
            .simulate_mouse_down(began, MouseButton::Left, Modifiers::none());
        let held = began + gpui::point(px(50.0), px(0.0));
        keyed.move_holding(began + gpui::point(px(6.0), px(0.0)));
        keyed.move_holding(held);
        assert!((keyed.center("group-divider 1").x - held.x).abs() < px(0.5));

        keyed.cx.update(|_, cx| {
            change(cx, |store| {
                store.set_group_weights(&[1.0, 3.0], &WorktreeId::new(REPOSITORY));
            });
        });
        keyed.cx.run_until_parked();
        assert!(keyed.center("group-divider 1").x < began.x - px(100.0));
        if moves_again {
            keyed.move_holding(held + gpui::point(px(10.0), px(0.0)));
            let moved = keyed.center("group-divider 1").x - began.x;
            assert!((moved - px(60.0)).abs() < px(0.5), "{moved:?}");
        }
        keyed.release(held);

        assert_eq!(
            keyed.group_weights() == [1.0, 3.0],
            !moves_again,
            "{moves_again}"
        );
    }
}

#[test]
fn a_panels_edge_let_go_outside_the_window_keeps_its_width_and_a_click_on_it_saves_none() {
    for edge in [PanelEdge::Sidebar, PanelEdge::FilesPanel] {
        let mut keyed = Keyed::over(|store| {
            store
                .open_tab(&WorktreeId::new(REPOSITORY), None, None)
                .unwrap();
            store.set_shows_files_panel(true);
        });
        keyed.cx.simulate_resize(gpui::size(px(1600.0), px(800.0)));
        keyed.cx.run_until_parked();
        let file = keyed.folder.path().join("panel-widths.json");
        keyed
            .cx
            .update(|_, cx| set_widths_file_for_test(file.clone(), cx));
        let is_sidebar = matches!(edge, PanelEdge::Sidebar);
        let width = |keyed: &Keyed| {
            let width = keyed.window.read_with(&keyed.cx, |workspace, _| {
                if is_sidebar {
                    workspace.sidebar_width
                } else {
                    workspace.files_panel_width
                }
            });
            width.unwrap()
        };
        let began = width(&keyed);
        let x = if is_sidebar { began } else { 1600.0 - began };
        let edge_at = gpui::point(px(x), px(400.0));
        keyed.cx.simulate_click(edge_at, Modifiers::none());
        keyed.let_motion_end();
        assert_eq!(saved_width(&file, edge), None);

        let outside = gpui::point(px(if is_sidebar { -40.0 } else { 1640.0 }), px(400.0));
        keyed
            .cx
            .simulate_mouse_down(edge_at, MouseButton::Left, Modifiers::none());
        keyed.move_holding(edge_at + gpui::point(px(6.0), px(0.0)));
        keyed.move_holding(outside);
        keyed.release(outside);
        keyed.let_motion_end();

        let left_at = width(&keyed);
        assert!(left_at < began);
        assert_eq!(saved_width(&file, edge), Some(left_at));
    }
}

#[test]
fn a_click_in_a_file_or_past_a_strips_last_tab_focuses_that_group() {
    let (_folder, mut store) = store_with_one_project();
    let repository = &WorktreeId::new(REPOSITORY);
    let pane_tab = store.open_tab(repository, None, None).unwrap();
    let panes = pane_tab.group_id;
    let file = store.open_file_tab("a.txt", repository).unwrap().id;
    let files = store
        .move_tab_to_new_group(file, TabPlacement::After, panes)
        .unwrap();
    store.open_all_changes_tab(repository).unwrap();
    store.select_worktree(Some(repository));
    let (mut visual, window) = active_window_over(store);
    let mut cx = visual.cx.clone();
    visual.simulate_resize(gpui::size(px(1400.0), px(800.0)));
    let focused = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            saved_workspace(cx)
                .unwrap()
                .focused_group(repository)
                .unwrap()
                .id
        })
    };

    for shown in ["a file", "all changes"] {
        if shown == "a file" {
            cx.update(|cx| change(cx, |store| store.activate_tab(file)));
        }
        for (target, expected) in [
            (format!("strip-end {panes}"), panes),
            (format!("group-body {files}"), files),
            (format!("strip-end {panes}"), panes),
            (format!("strip-end {files}"), files),
        ] {
            visual.run_until_parked();
            click(&target, &mut visual);
            assert_eq!(focused(&mut cx), expected, "{shown}, {target}");
        }
        cx.update(|cx| change(cx, |store| store.open_all_changes_tab(repository)));
    }
    let pane = pane_tab.focused_session_id;
    for (target, is_in_pane) in [
        (format!("strip-end {panes}"), true),
        (format!("group-body {files}"), false),
    ] {
        let bounds = bounds_of(&target, &mut visual).unwrap();
        visual.simulate_click(bounds.center(), Modifiers::none());
        visual.run_until_parked();
        let (pane_has_it, area_has_it) = window
            .update(&mut cx, |workspace, window, cx| {
                let pane = workspace.panes().read(cx).pane(pane).unwrap();
                let pane_has_it = pane.focus_handle(cx).is_focused(window);
                let area = workspace.tab_areas.get(repository).unwrap();
                let area_has_it = area.focus_handle(cx).contains_focused(window, cx);
                (pane_has_it, area_has_it)
            })
            .unwrap();
        assert_eq!(pane_has_it, is_in_pane, "{target}");
        assert!(area_has_it, "{target}");
    }
}
