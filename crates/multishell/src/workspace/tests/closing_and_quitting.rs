use gpui::VisualTestContext;
use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
use multishell_platform::{beeps_for_test, is_close_button_enabled_for_test, quits_for_test};

use super::*;
use crate::menus::{MenuCommand, RunMenuCommand};

pub(super) struct Open {
    _folder: TempDir,
    pub(super) cx: VisualTestContext,
    window: WindowHandle<Workspace>,
    tab: TabId,
    pub(super) pane: PaneId,
}

/// One terminal, its shell running, on this machine or on `host`.
pub(super) fn one_shell_open(host: Option<&str>) -> Open {
    let (folder, mut store) = store_with_a_project_on(host);
    let tab = store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    store.set_shortcut_overrides(ShortcutOverrides::on(ShortcutPlatform::Mac));
    let (cx, window) = window_over(store);
    cx.update(crate::menus::init);
    let mut open = Open {
        _folder: folder,
        cx: VisualTestContext::from_window(window.into(), &cx),
        window,
        tab: tab.id,
        pane: tab.focused_session_id,
    };
    window
        .update(&mut open.cx, |workspace, window, cx| {
            window.activate_window();
            if let Some(pane) = workspace.panes().read(cx).pane(tab.focused_session_id) {
                pane.clone()
                    .update(cx, |pane, cx| pane.hold_shell_for_test(cx));
            }
        })
        .unwrap();
    open.cx.run_until_parked();
    open
}

impl Open {
    pub(super) fn set_agent_working(&mut self, is_agent_working: bool) {
        let summary = SessionSummary {
            is_agent_working,
            ..SessionSummary::default()
        };
        let pane = self.pane;
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                let pane = workspace.panes().read(cx).pane(pane).unwrap().clone();
                pane.update(cx, |pane, cx| {
                    pane.apply_for_test(vec![SessionUpdate::Changed(summary)], cx);
                });
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    pub(super) fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    fn ask_to_quit(&mut self) {
        self.cx.dispatch_action(RunMenuCommand {
            command: MenuCommand::Quit,
        });
        self.cx.run_until_parked();
    }

    pub(super) fn answer(&mut self, button: &str) {
        self.cx.simulate_prompt_answer(button);
        self.cx.run_until_parked();
    }

    pub(super) fn question(&self) -> Option<(String, String)> {
        self.cx.pending_prompt()
    }

    fn beeps(&mut self) -> usize {
        self.cx.update(|_, cx| beeps_for_test(cx))
    }

    pub(super) fn quits(&mut self) -> usize {
        self.cx.update(|_, cx| quits_for_test(cx))
    }

    pub(super) fn is_tab_open(&mut self) -> bool {
        let tab = self.tab;
        self.cx
            .update(|_, cx| saved_workspace(cx).unwrap().tab(tab).is_some())
    }
}

#[test]
fn quitting_with_a_shell_open_asks_once_and_quits_only_on_quit() {
    let mut open = one_shell_open(None);

    open.ask_to_quit();
    open.ask_to_quit();
    assert_eq!(
        open.question().unwrap(),
        (
            "Quit Multishell?".to_owned(),
            "One terminal is still open and will be closed.".to_owned()
        )
    );
    open.answer("Cancel");
    assert_eq!((open.question(), open.quits()), (None, 0));

    open.set_agent_working(true);
    open.ask_to_quit();
    let (_, message) = open.question().unwrap();
    assert!(message.ends_with("One of them has an agent that is still working."));
    open.answer("Quit");
    assert_eq!(open.quits(), 1);
}

#[test]
fn a_quit_or_close_asked_for_while_another_question_stands_beeps_and_asks_nothing() {
    let mut open = one_shell_open(None);
    open.set_agent_working(true);

    open.press("cmd-w");
    open.ask_to_quit();
    open.press("cmd-shift-w");
    assert_eq!(open.beeps(), 2);
    assert_eq!(open.question().unwrap().0, "Close this pane?");

    open.answer("Cancel");
    assert_eq!((open.question(), open.quits()), (None, 0));
    open.ask_to_quit();
    assert_eq!(open.question().unwrap().0, "Quit Multishell?");
}

#[test]
fn a_shell_on_a_host_outlives_the_app_so_quitting_asks_nothing() {
    let mut open = one_shell_open(Some("build-box"));
    let has_shell = open
        .window
        .update(&mut open.cx, |workspace, _, cx| {
            workspace.panes().read(cx).has_shell(open.pane)
        })
        .unwrap();
    assert!(has_shell);

    open.ask_to_quit();

    assert_eq!((open.question(), open.quits()), (None, 1));
}

#[test]
fn closing_the_window_quits_and_a_cancel_keeps_the_window() {
    let mut open = one_shell_open(None);

    assert!(!open.cx.simulate_close());
    open.cx.run_until_parked();
    assert!(open.question().is_some());
    open.answer("Cancel");
    assert_eq!(open.quits(), 0);

    assert!(!open.cx.simulate_close());
    open.cx.run_until_parked();
    open.answer("Quit");
    assert_eq!(open.quits(), 1);
}

#[test]
fn a_window_is_not_closed_from_under_its_sheet() {
    let mut open = one_shell_open(None);
    let window = gpui::AnyWindowHandle::from(open.window);
    let is_closable = |open: &mut Open| {
        open.cx
            .update(|_, cx| is_close_button_enabled_for_test(window, cx))
    };
    assert!(is_closable(&mut open));

    open.window
        .update(&mut open.cx, |workspace, window, cx| {
            workspace.open_new_worktree_sheet(None, window, cx);
        })
        .unwrap();
    assert!(!open.cx.simulate_close());
    open.cx.run_until_parked();
    assert_eq!((open.question(), open.quits()), (None, 0));
    assert!(!is_closable(&mut open));

    open.window
        .update(&mut open.cx, |workspace, window, cx| {
            workspace.close_sheet(window, cx);
        })
        .unwrap();
    assert!(is_closable(&mut open));
}

#[test]
fn closing_a_pane_or_tab_whose_agent_works_asks_and_an_idle_ones_closes_at_once() {
    for (keys, title, action) in [
        ("cmd-w", "Close this pane?", "Close Pane"),
        ("cmd-shift-w", "Close this tab?", "Close Tab"),
    ] {
        let mut open = one_shell_open(None);
        open.set_agent_working(true);

        open.press(keys);
        let (asked, message) = open.question().unwrap();
        assert_eq!(asked, title);
        assert_eq!(
            message,
            "An agent here reported that it is still working. Closing ends it."
        );
        assert!(open.is_tab_open());
        open.answer("Cancel");
        assert!(open.is_tab_open(), "{keys}");

        open.press(keys);
        open.answer(action);
        assert!(!open.is_tab_open(), "{keys}");

        let mut idle = one_shell_open(None);
        idle.press(keys);
        assert_eq!(idle.question(), None);
        assert!(!idle.is_tab_open(), "{keys}");
    }
}
