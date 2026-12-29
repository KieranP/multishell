use gpui::{Entity, Pixels, Point};

use super::*;
use crate::workspace::PanePlace;

struct ShownPane {
    _folder: TempDir,
    visual: VisualTestContext,
    terminal: Entity<TerminalPane>,
    center: Point<Pixels>,
}

impl ShownPane {
    fn in_an_active_window() -> ShownPane {
        let (_folder, mut store, tab) = store_with_a_tab();
        let pane = tab.focused_session_id;
        store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
        let (mut visual, window) = active_window_over(store);
        let terminal = window
            .update(&mut visual, |workspace, _, cx| {
                workspace.panes().read(cx).pane(pane).unwrap().clone()
            })
            .unwrap();
        let bounds = visual.debug_bounds(crate::terminal::PANE_SELECTOR).unwrap();
        ShownPane {
            _folder,
            visual,
            terminal,
            center: bounds.center(),
        }
    }
}

#[test]
fn the_mouses_back_and_forward_buttons_reach_a_pane() {
    let ShownPane {
        _folder,
        mut visual,
        terminal,
        center,
    } = ShownPane::in_an_active_window();

    for direction in [
        gpui::NavigationDirection::Back,
        gpui::NavigationDirection::Forward,
    ] {
        let button = MouseButton::Navigate(direction);
        visual.simulate_mouse_down(center, button, gpui::Modifiers::none());
        let is_held = terminal.read_with(&visual, |pane, _| pane.holds_a_button_for_test());
        visual.simulate_mouse_up(center, button, gpui::Modifiers::none());
        assert!(is_held, "{direction:?}");
    }
}

#[test]
fn a_pane_of_a_worktree_no_longer_in_view_has_nothing_to_capture() {
    let (_folder, mut store, tab) = store_with_a_tab();
    let pane = tab.focused_session_id;
    store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let place = |cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, _, cx| workspace.place_of_pane(pane, cx))
            .unwrap()
    };
    assert!(matches!(place(&mut cx), PanePlace::Shown(Some(_))));

    cx.update(|cx| {
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(FEATURE)))
        })
    });
    cx.run_until_parked();

    assert!(matches!(place(&mut cx), PanePlace::OffScreen));
}

#[test]
fn a_pane_hidden_mid_drag_takes_the_release_when_the_pointer_comes_back() {
    let ShownPane {
        _folder,
        mut visual,
        terminal,
        center,
    } = ShownPane::in_an_active_window();
    let left = MouseButton::Left;

    visual.simulate_mouse_down(center, left, gpui::Modifiers::none());
    visual.update(|_, cx| {
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(FEATURE)))
        })
    });
    visual.run_until_parked();
    visual.simulate_mouse_up(center, left, gpui::Modifiers::none());
    visual.update(|_, cx| {
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(REPOSITORY)))
        })
    });
    visual.run_until_parked();
    visual.simulate_mouse_move(center, None, gpui::Modifiers::none());

    let is_held = terminal.read_with(&visual, |pane, _| pane.holds_a_button_for_test());
    assert!(!is_held);
}

#[test]
fn a_panes_mouse_reporting_toggle_outlasts_a_settings_reread() {
    let (_folder, mut store, tab) = store_with_a_tab();
    let pane = tab.focused_session_id;
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let terminal = window
        .update(&mut cx, |workspace, _, cx| {
            workspace.panes().read(cx).pane(pane).unwrap().clone()
        })
        .unwrap();

    terminal.update(&mut cx, |pane, cx| pane.toggle_mouse_reporting_for_test(cx));
    cx.update(|cx| {
        crate::terminal::change_settings_for_test(
            |settings| settings.cursor_blinks = Some(false),
            cx,
        );
    });
    cx.run_until_parked();

    let reports = terminal.read_with(&cx, |pane, _| pane.reports_mouse_for_test());
    assert!(!reports);
}
