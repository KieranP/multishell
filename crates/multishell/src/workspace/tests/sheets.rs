use super::empty_worktrees::hear_agents;
use super::*;

const SMALLEST_WINDOW: gpui::Size<Pixels> = gpui::size(px(720.0), px(420.0));

fn assert_buttons_in_window(
    window_size: gpui::Size<Pixels>,
    buttons: [&'static str; 2],
    visual: &mut VisualTestContext,
) {
    for button in buttons {
        let bounds = visual.debug_bounds(button).unwrap();
        assert!(bounds.bottom() < window_size.height, "{button} {bounds:?}");
    }
}

fn new_worktree_sheet_shrunk_to_the_smallest_window(
    starts_agent: bool,
) -> (TempDir, VisualTestContext) {
    let (folder, mut store) = store_with_one_project();
    store.set_opens_terminal_on_select(false);
    store.set_preferred_agent(Some("codex"));
    store.set_auto_starts_agent_on_create(starts_agent);
    let (mut cx, window) = window_over(store);
    cx.update(|cx| hear_agents(&["claude", "codex"], cx));
    window
        .update(&mut cx, |workspace, window, cx| {
            workspace.open_new_worktree_sheet(Some(ProjectId::new(REPOSITORY)), window, cx);
        })
        .unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    visual.simulate_resize(gpui::size(SMALLEST_WINDOW.width, px(900.0)));
    visual.run_until_parked();
    assert_eq!(visual.debug_bounds("sheet-task").is_some(), starts_agent);
    visual.simulate_resize(SMALLEST_WINDOW);
    visual.run_until_parked();
    (folder, visual)
}

#[test]
fn a_sheet_stands_in_the_middle_of_its_window() {
    let (_folder, mut visual) = new_worktree_sheet_shrunk_to_the_smallest_window(false);
    let window = gpui::size(px(1000.0), px(900.0));
    visual.simulate_resize(window);
    visual.run_until_parked();

    let middle = visual.debug_bounds("sheet").unwrap().center();

    assert!(
        (middle.x - window.width / 2.0).abs() <= px(0.5),
        "{middle:?}"
    );
    assert!(
        (middle.y - window.height / 2.0).abs() <= px(0.5),
        "{middle:?}"
    );
}

#[test]
fn the_new_worktree_sheet_keeps_its_buttons_in_the_smallest_window() {
    for starts_agent in [false, true] {
        let (_folder, mut visual) = new_worktree_sheet_shrunk_to_the_smallest_window(starts_agent);

        assert_buttons_in_window(
            SMALLEST_WINDOW,
            ["sheet-cancel", "sheet-create"],
            &mut visual,
        );
    }
}

#[test]
fn the_new_worktree_sheets_last_row_scrolls_into_view_above_its_buttons() {
    let (_folder, mut visual) = new_worktree_sheet_shrunk_to_the_smallest_window(true);
    let buttons_top = visual.debug_bounds("sheet-create").unwrap().top();
    assert!(visual.debug_bounds("sheet-task").unwrap().bottom() > buttons_top);

    visual.simulate_event(gpui::ScrollEvent {
        position: gpui::point(px(360.0), buttons_top - px(40.0)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-1000.0))),
        ..Default::default()
    });
    visual.run_until_parked();

    let task = visual.debug_bounds("sheet-task").unwrap();
    assert!(task.bottom() <= buttons_top, "{task:?}");
    let create = visual.debug_bounds("sheet-create").unwrap();
    assert_eq!(create.top(), buttons_top);
}

#[test]
fn the_remote_project_sheet_keeps_its_buttons_in_a_window_shorter_than_it() {
    let (_folder, store) = store_with_one_project();
    let (mut cx, window) = window_over(store);
    window
        .update(&mut cx, |workspace, window, cx| {
            workspace.open_remote_project_sheet(window, cx);
        })
        .unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    for window_size in [SMALLEST_WINDOW, gpui::size(px(720.0), px(280.0))] {
        visual.simulate_resize(window_size);
        visual.run_until_parked();

        assert_buttons_in_window(window_size, ["sheet-cancel", "sheet-add"], &mut visual);
    }
}

#[test]
fn tab_into_a_sheets_field_below_the_rows_shown_scrolls_it_into_view() {
    use multishell_ui::components::text_field::{
        KEY_CONTEXT, MULTI_LINE_KEY_CONTEXT, multi_line_shortcuts, shortcuts,
    };
    let (_folder, mut visual) = new_worktree_sheet_shrunk_to_the_smallest_window(true);
    visual.update(|_, cx| {
        multishell_ui::key_binding::bind_keys_in(KEY_CONTEXT, shortcuts(), cx);
        multishell_ui::key_binding::bind_keys_in(
            MULTI_LINE_KEY_CONTEXT,
            multi_line_shortcuts(),
            cx,
        );
    });

    visual.simulate_keystrokes("tab");
    visual.run_until_parked();

    let buttons_top = visual.debug_bounds("sheet-create").unwrap().top();
    let task = visual.debug_bounds("sheet-task").unwrap();
    assert!(task.bottom() <= buttons_top, "{task:?}");

    visual.simulate_keystrokes(&["alt-enter"; 7].join(" "));
    visual.run_until_parked();
    let grown = visual.debug_bounds("sheet-task").unwrap();
    assert!(grown.size.height > task.size.height);
    assert!(grown.bottom() <= buttons_top, "{grown:?}");
}

#[test]
fn a_sheet_whose_rows_do_not_fit_has_a_scroll_bar_that_reaches_the_last() {
    use multishell_ui::components::scroll_bar::{drag_thumb_for_test, is_thumb_drawn_for_test};
    const BAR: &str = "sheet-rows-scroll-bar";
    let (_folder, mut visual) = new_worktree_sheet_shrunk_to_the_smallest_window(true);
    assert!(is_thumb_drawn_for_test(BAR, &mut visual));

    drag_thumb_for_test(BAR, 600.0, &mut visual);

    let buttons_top = visual.debug_bounds("sheet-create").unwrap().top();
    assert!(visual.debug_bounds("sheet-task").unwrap().bottom() <= buttons_top);
    visual.simulate_resize(gpui::size(SMALLEST_WINDOW.width, px(900.0)));
    visual.run_until_parked();
    assert!(!is_thumb_drawn_for_test(BAR, &mut visual));
}

#[test]
fn a_sheets_list_of_more_projects_than_its_window_holds_stays_in_it() {
    let (_folder, mut store) = store_with_one_project();
    for number in 0..60 {
        store.add_project(Path::new(&format!("/repos/demo-{number}")), None);
    }
    let (mut cx, window) = window_over(store);
    window
        .update(&mut cx, |workspace, window, cx| {
            workspace.open_new_worktree_sheet(Some(ProjectId::new(REPOSITORY)), window, cx);
        })
        .unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    visual.simulate_resize(SMALLEST_WINDOW);
    visual.run_until_parked();
    let project = visual.debug_bounds("sheet-pop-up Project").unwrap();

    visual.simulate_click(project.center(), gpui::Modifiers::none());
    visual.run_until_parked();

    let list = visual.debug_bounds("context-menu").unwrap();
    assert!(list.top() >= px(0.0) && list.bottom() <= SMALLEST_WINDOW.height);
}

#[test]
fn scrolling_a_sheets_rows_closes_its_open_pop_up_list() {
    let (_folder, mut visual) = new_worktree_sheet_shrunk_to_the_smallest_window(true);
    let project = visual
        .debug_bounds("sheet-pop-up Project")
        .unwrap()
        .center();
    visual.simulate_click(project, gpui::Modifiers::none());
    visual.run_until_parked();
    assert!(visual.debug_bounds("sheet-pop-up-list").is_some());

    let create = visual.debug_bounds("sheet-create").unwrap();
    visual.simulate_event(gpui::ScrollEvent {
        position: gpui::point(px(200.0), create.top() - px(30.0)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-60.0))),
        ..Default::default()
    });
    visual.run_until_parked();

    assert!(visual.debug_bounds("sheet-pop-up-list").is_none());
}
