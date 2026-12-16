use gpui::WindowVisibility;

use super::window_keybinds::Keyed;
use super::*;
use crate::hosts::Hosts;

impl Keyed {
    fn over_files_watched_by_git() -> Keyed {
        let mut keyed = Keyed::over(|store| store.set_shows_files_panel(true));
        keyed.cx.update(|window, cx| {
            Hosts::start_for_test(cx);
            git_state::start(false, cx);
            tell_looks(window, cx);
        });
        keyed
    }

    fn is_git_read_as_in_front(&mut self) -> bool {
        self.cx
            .update(|_, cx| git_state::order_for_test(cx).is_frontmost)
    }

    fn are_its_files_read_behind(&mut self) -> bool {
        self.cx.update(|_, cx| {
            let panel = git_state::order_for_test(cx).panel.as_ref();
            panel.unwrap().is_read_behind
        })
    }
}

#[test]
fn git_is_read_while_settings_has_the_keyboard_and_not_once_another_app_does() {
    let mut keyed = Keyed::over_files_watched_by_git();
    assert!(keyed.is_git_read_as_in_front());

    let mut in_settings = keyed.turn_to_settings();
    assert!(keyed.is_git_read_as_in_front());

    in_settings.deactivate_window();
    keyed.cx.run_until_parked();
    assert!(!keyed.is_git_read_as_in_front());

    in_settings.update(|window, _| window.activate_window());
    keyed.cx.run_until_parked();
    assert!(keyed.is_git_read_as_in_front());
}

#[test]
fn the_files_shown_are_read_behind_another_app_until_the_window_is_hidden() {
    let mut keyed = Keyed::over_files_watched_by_git();
    keyed.cx.deactivate_window();
    keyed.cx.run_until_parked();
    assert!(!keyed.is_git_read_as_in_front());

    for (visibility, is_read) in [
        (WindowVisibility::Visible, true),
        (WindowVisibility::Hidden, false),
        (WindowVisibility::Visible, true),
    ] {
        keyed.cx.simulate_visibility_change(visibility);
        keyed.cx.run_until_parked();
        assert_eq!(keyed.are_its_files_read_behind(), is_read, "{visibility:?}");
    }
}
