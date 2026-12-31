use super::*;
use crate::terminal::take_asked_links_for_test;
use multishell_daemon::LinkOpening;
use multishell_platform::default_application_opens_for_test;

struct PointedLink {
    _state_folder: TempDir,
    window: WindowHandle<Workspace>,
    visual: VisualTestContext,
    terminal: Entity<TerminalPane>,
    session: PaneId,
    position: gpui::Point<Pixels>,
}

impl PointedLink {
    fn under_the_pointer() -> PointedLink {
        let (folder, mut store, tab) = store_with_a_tab();
        let pane = tab.focused_session_id;
        store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
        let (mut cx, window) = window_over(store);
        cx.run_until_parked();
        let terminal = window
            .update(&mut cx, |workspace, window, cx| {
                window.activate_window();
                workspace.panes().read(cx).pane(pane).unwrap().clone()
            })
            .unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), &cx);
        let first_rows = "https://example.com\r\n".repeat(3);
        terminal.update(&mut visual, |pane, cx| pane.print_for_test(&first_rows, cx));
        visual.run_until_parked();
        let bounds = visual.debug_bounds(crate::terminal::PANE_SELECTOR).unwrap();
        let in_second_row = bounds.origin + gpui::point(px(40.0), px(24.0));
        visual.simulate_mouse_move(in_second_row, None, gpui::Modifiers::none());
        PointedLink {
            _state_folder: folder,
            window,
            visual,
            terminal,
            session: pane,
            position: in_second_row,
        }
    }

    fn hold_link_key(&mut self) {
        let link_key = self
            .visual
            .update(|_, cx| gpui::Modifiers::secondary_key(cx));
        self.visual.simulate_modifiers_change(link_key);
    }

    fn is_shown(&self) -> bool {
        self.terminal
            .read_with(&self.visual, |pane, _| pane.shows_link_for_test())
    }
}

#[test]
fn the_link_key_held_while_the_keyboard_is_elsewhere_shows_the_link_under_a_still_pointer() {
    let mut link = PointedLink::under_the_pointer();
    link.window
        .update(&mut link.visual.cx, |workspace, window, cx| {
            let sidebar = workspace.sidebar.clone();
            sidebar.update(cx, |sidebar, cx| sidebar.filter_projects(window, cx));
        })
        .unwrap();
    link.visual.simulate_input("a");

    link.hold_link_key();
    let while_held = link.is_shown();
    link.visual
        .simulate_modifiers_change(gpui::Modifiers::none());

    assert_eq!((while_held, link.is_shown()), (true, false));
}

#[test]
fn a_link_answered_after_its_pane_closed_opens_nothing() {
    let mut link = PointedLink::under_the_pointer();
    let folders = "/srv/docs\r\n".repeat(3);
    link.terminal.update(&mut link.visual, |pane, cx| {
        pane.print_for_test(&folders, cx);
    });
    link.hold_link_key();
    let link_key = link
        .visual
        .update(|_, cx| gpui::Modifiers::secondary_key(cx));
    link.visual.simulate_click(link.position, link_key);
    let PointedLink {
        _state_folder,
        mut visual,
        terminal,
        session,
        ..
    } = link;
    let asked = visual.update(|_, cx| take_asked_links_for_test(cx).remove(0));

    drop(terminal);
    visual.update(|_, cx| change(cx, |store| store.close_session(session)));
    visual.run_until_parked();
    let opening = LinkOpening::DefaultApplication {
        target: PathBuf::from("/srv/docs"),
    };
    asked.answer.send(opening).unwrap();
    visual.run_until_parked();

    assert!(visual.read(default_application_opens_for_test).is_empty());
}

#[test]
fn a_link_beneath_an_open_sheet_is_not_shown_though_the_last_input_was_typing() {
    let mut link = PointedLink::under_the_pointer();
    link.window
        .update(&mut link.visual.cx, |workspace, window, cx| {
            workspace.open_remote_project_sheet(window, cx);
        })
        .unwrap();
    link.visual.simulate_input("a");

    link.hold_link_key();

    assert!(!link.is_shown());
}
