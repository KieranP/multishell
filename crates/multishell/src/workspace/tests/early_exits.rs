use std::time::Duration;

use gpui::VisualTestContext;
use multishell_test_support::scratch::write_script;

use super::*;
use crate::test_support::scratch_project::{Scratch, scratch};

struct Ending {
    scratch: Scratch,
    window: WindowHandle<Workspace>,
    pane: PaneId,
}

impl Ending {
    fn of_shell(script: &str, settings: &str) -> Ending {
        let mut scratch = scratch();
        let shell = write_script(script, &scratch.root.join("shell")).unwrap();
        let repository = WorktreeId::new(&scratch.repository);
        let pane = scratch.cx.update(|cx| {
            change(cx, |store| {
                store.set_preferred_shell(Some("custom"));
                store.set_custom_shell_path(shell.to_str().unwrap());
                let tab = store.open_tab(&repository, None, None).unwrap();
                store.select_worktree(Some(&repository));
                tab.focused_session_id
            })
        });
        let config_folder = scratch.root.join(".config/ghostty");
        std::fs::create_dir_all(&config_folder).unwrap();
        std::fs::write(config_folder.join("config"), settings).unwrap();
        let window = show_window_with_home(&scratch.root, &mut scratch.cx);
        window
            .update(&mut scratch.cx, |_, window, _| window.activate_window())
            .unwrap();
        scratch.cx.run_until_parked();
        Ending {
            scratch,
            window,
            pane: pane.unwrap(),
        }
    }

    fn tabs(cx: &TestAppContext) -> usize {
        cx.read(|cx| saved_workspace(cx).unwrap().tabs.len())
    }

    fn until_shown(&mut self, wanted: &str) -> String {
        let (window, pane) = (self.window, self.pane);
        let mut shown = String::new();
        self.scratch.until(|cx| {
            shown = window
                .read_with(cx, |workspace, cx| {
                    let pane = workspace.panes().read(cx).pane(pane);
                    pane.and_then(|it| it.read(cx).text(true))
                })
                .unwrap()
                .unwrap_or_default();
            shown.contains(wanted) || Ending::tabs(cx) == 0
        });
        shown
    }

    fn has_shell(&self) -> bool {
        self.window
            .read_with(&self.scratch.cx, |workspace, cx| {
                workspace.panes().read(cx).has_shell(self.pane)
            })
            .unwrap()
    }

    fn until_closed(&mut self) {
        self.scratch.until(|cx| Ending::tabs(cx) == 0);
    }

    fn visual(&self) -> VisualTestContext {
        VisualTestContext::from_window(self.window.into(), &self.scratch.cx)
    }

    fn end_after(&mut self, runtime: Duration) {
        self.until_shown("waiting");
        self.scratch.cx.executor().advance_clock(runtime);
        self.visual().simulate_keystrokes("enter");
    }
}

const WAITS_THEN_FAILS: &str = "echo waiting; read line; exit 3";

#[test]
fn a_shell_that_fails_as_it_starts_keeps_its_pane_saying_why_until_a_key_is_pressed() {
    let mut ending = Ending::of_shell("echo no such theme; exit 3", "");

    let shown = ending.until_shown("Press any key");

    assert!(shown.contains("no such theme"), "{shown}");
    assert!(
        shown.contains("This terminal's program failed as soon as it started."),
        "{shown}"
    );
    assert!(shown.contains("Exit status: 3"), "{shown}");
    assert!(shown.contains("Runtime: 0 ms"), "{shown}");
    let mut visual = ending.visual();
    visual.simulate_modifiers_change(gpui::Modifiers::shift());
    visual.simulate_modifiers_change(gpui::Modifiers::none());
    visual.run_until_parked();
    assert_eq!(Ending::tabs(&ending.scratch.cx), 1);
    visual.simulate_input("a");
    ending.until_closed();
}

#[test]
fn a_pane_kept_for_why_its_shell_failed_no_longer_counts_as_having_one() {
    let mut ending = Ending::of_shell(WAITS_THEN_FAILS, "");
    ending.until_shown("waiting");
    let while_it_ran = ending.has_shell();

    ending.end_after(Duration::from_millis(100));
    ending.until_shown("Press any key");

    assert!(while_it_ran);
    assert!(!ending.has_shell());
}

#[test]
fn a_shell_killed_as_it_starts_names_the_signal() {
    let mut ending = Ending::of_shell("kill -9 $$", "");

    let shown = ending.until_shown("Press any key");

    assert!(shown.contains("Ended by signal: 9"), "{shown}");
}

#[test]
fn a_shell_that_ends_at_once_with_status_0_closes_its_tab() {
    Ending::of_shell("exit 0", "").until_closed();
}

#[test]
fn a_shell_that_fails_once_it_has_run_for_longer_closes_its_tab() {
    let mut ending = Ending::of_shell(WAITS_THEN_FAILS, "");
    ending.end_after(Duration::from_millis(251));
    ending.until_closed();
}

#[test]
fn ghosttys_setting_says_how_soon_a_failure_is_kept_on_screen() {
    let setting = "abnormal-command-exit-runtime = 1000";
    let mut ending = Ending::of_shell(WAITS_THEN_FAILS, setting);
    ending.end_after(Duration::from_millis(900));
    let shown = ending.until_shown("Press any key");
    assert!(shown.contains("Runtime: 900 ms"), "{shown}");
}
