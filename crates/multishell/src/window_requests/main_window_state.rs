//! Whether the main window is open and on a screen, as a request that sizes it
//! or reads what it shows needs. See Docs/design/agents/command-line.md.

use gpui::{App, Window};
use multishell_daemon::control::ControlRefusal;

use super::main_window;
use super::main_window_requests::is_window_kept_hidden;
use crate::platform::is_minimized;

#[derive(Clone, Copy)]
pub(super) struct MainWindowState {
    is_minimized: bool,
    is_on_a_screen: bool,
}

impl MainWindowState {
    pub(super) fn of(window: &Window, cx: &App) -> MainWindowState {
        MainWindowState {
            is_minimized: is_minimized(window, cx),
            // A script drives an unattended window as if it were on a screen.
            is_on_a_screen: window.is_visible() || is_window_kept_hidden(),
        }
    }

    pub(super) fn refusal_to_size(self) -> Option<ControlRefusal> {
        self.is_minimized
            .then_some(ControlRefusal::WindowMinimized {})
    }
}

/// Off screen, nothing reads a file or All changes tab, nor the Files panel.
pub(super) fn refusal_to_read_in_main_window(cx: &mut App) -> Option<ControlRefusal> {
    let state = main_window(cx).and_then(|handle| {
        handle
            .update(cx, |_, window, cx| MainWindowState::of(window, cx))
            .ok()
    });
    refusal_to_read(state)
}

/// `None` is a closed window.
fn refusal_to_read(state: Option<MainWindowState>) -> Option<ControlRefusal> {
    let Some(state) = state else {
        return Some(ControlRefusal::NoWindow {});
    };
    state
        .refusal_to_size()
        .or_else(|| (!state.is_on_a_screen).then_some(ControlRefusal::WindowCovered {}))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::{TestAppContext, WindowHandle, WindowVisibility};
    use multishell_core::shared::cycle_direction::CycleDirection;
    use multishell_daemon::control::{ControlReply, FindBarAction};
    use uuid::Uuid;

    use super::*;
    use crate::platform::minimize_for_test;
    use crate::window_requests::file_tab_find_requests::find_in_file_tab;
    use crate::window_requests::file_tab_requests::step_to_change;
    use crate::window_requests::files_requests::{filter_files, list_files, set_folder_expanded};
    use crate::window_requests::main_window_requests::{resize_window, set_full_screen};
    use crate::window_requests::{MainWindow, no_window};
    use crate::workspace::Workspace;
    use crate::workspace::tests::{store_with_one_project, window_over};
    use crate::workspace_state::change;

    const REPOSITORY: &str = "/repos/demo";

    fn state(is_minimized: bool, is_on_a_screen: bool) -> MainWindowState {
        MainWindowState {
            is_minimized,
            is_on_a_screen,
        }
    }

    #[test]
    fn a_window_takes_a_size_unless_it_is_minimized() {
        assert_eq!(state(false, true).refusal_to_size(), None);
        assert_eq!(state(false, false).refusal_to_size(), None);
        assert_eq!(
            state(true, false).refusal_to_size(),
            Some(ControlRefusal::WindowMinimized {})
        );
    }

    #[test]
    fn a_window_is_read_in_only_on_a_screen_and_a_minimized_one_is_not_called_covered() {
        assert_eq!(refusal_to_read(Some(state(false, true))), None);
        assert_eq!(
            refusal_to_read(Some(state(false, false))),
            Some(ControlRefusal::WindowCovered {})
        );
        assert_eq!(
            refusal_to_read(Some(state(true, false))),
            Some(ControlRefusal::WindowMinimized {})
        );
        assert_eq!(refusal_to_read(None), Some(ControlRefusal::NoWindow {}));
    }

    struct FileTabInFront {
        cx: TestAppContext,
        window: WindowHandle<Workspace>,
        tab: Uuid,
    }

    fn file_tab_beside_the_files_panel() -> FileTabInFront {
        let repository = Path::new(REPOSITORY);
        let (_folder, mut store) = store_with_one_project();
        store.select_worktree(Some(repository));
        store.set_shows_files_panel(true);
        let tab = store.open_file_tab("a.rs", repository).unwrap().id.uuid();
        let (cx, window) = window_over(store);
        cx.update(|cx| cx.set_global(MainWindow(window)));
        cx.run_until_parked();
        FileTabInFront { cx, window, tab }
    }

    impl FileTabInFront {
        fn replies_that_read_in_the_window(&self) -> Vec<(&'static str, ControlReply)> {
            let find = FindBarAction::Open {
                text: "one".to_owned(),
            };
            self.cx.update(|cx| {
                vec![
                    (
                        "tabs step",
                        step_to_change(self.tab, CycleDirection::Next, cx),
                    ),
                    ("tabs find", find_in_file_tab(self.tab, &find, cx)),
                    ("files list", list_files(cx)),
                    ("files filter", filter_files("a", cx)),
                    ("files expand", set_folder_expanded("src", true, cx)),
                ]
            })
        }

        fn cover(&self) {
            self.cx
                .simulate_window_visibility_change(self.window.into(), WindowVisibility::Hidden);
            self.cx.run_until_parked();
        }
    }

    #[test]
    fn file_tabs_and_the_files_panel_are_refused_in_a_covered_window_and_taken_in_one_on_screen() {
        let opened = file_tab_beside_the_files_panel();
        let covered = Some(ControlRefusal::WindowCovered {});
        for (request, reply) in opened.replies_that_read_in_the_window() {
            assert_ne!(reply.refusal, covered, "{request}");
        }

        opened.cover();

        for (request, reply) in opened.replies_that_read_in_the_window() {
            assert_eq!(reply.refusal, covered, "{request}");
        }
    }

    #[test]
    fn every_request_that_needs_the_window_out_of_the_dock_says_it_is_minimized() {
        let opened = file_tab_beside_the_files_panel();
        opened.cover();
        opened
            .cx
            .update(|cx| minimize_for_test(opened.window.into(), cx));

        let mut replies = opened.replies_that_read_in_the_window();
        replies.extend(opened.cx.update(|cx| {
            [
                ("window size", resize_window(900.0, 600.0, cx)),
                ("window full-screen", set_full_screen(true, cx)),
            ]
        }));

        for (request, reply) in replies {
            let minimized = Some(ControlRefusal::WindowMinimized {});
            assert_eq!(reply.refusal, minimized, "{request}");
        }
        let is_full_screen = opened.cx.update(|cx| {
            let window = opened.window;
            window
                .update(cx, |_, window, _| window.is_fullscreen())
                .unwrap()
        });
        assert!(!is_full_screen);
    }

    #[test]
    fn the_window_is_refused_before_the_worktree_the_files_panel_would_list() {
        let opened = file_tab_beside_the_files_panel();
        opened
            .cx
            .update(|cx| change(cx, |store| store.select_worktree(None)));
        let nothing_in_view = opened.cx.update(list_files);
        opened.cover();
        let covered = opened.cx.update(list_files);
        let closed = TestAppContext::single().update(list_files);

        assert_eq!(
            nothing_in_view.refusal,
            Some(ControlRefusal::NothingInView {})
        );
        assert_eq!(covered.refusal, Some(ControlRefusal::WindowCovered {}));
        assert_eq!(closed, no_window());
    }
}
