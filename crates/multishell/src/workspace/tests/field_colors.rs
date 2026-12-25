use multishell_core::model::settings::ShortcutCommand;
use multishell_platform::are_native_controls_dark_for_test;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::sheet::sheet_theme;
use multishell_ui::theme::{InterfaceSection, builtin_theme};

use super::window_keybinds::Keyed;
use super::*;
use crate::themes::apply_theme;
use crate::themes::test_support::assert_focused_field_takes_a_chosen_theme;

#[test]
fn an_open_sidebar_filter_takes_a_chosen_theme() {
    let mut keyed = Keyed::over_tabs(0);
    keyed.run(ShortcutCommand::FilterProjects);
    keyed.cx.simulate_input("demo");
    keyed.cx.simulate_keystrokes("shift-left");

    assert_focused_field_takes_a_chosen_theme(InterfaceSection::ProjectsPanel, &mut keyed.cx);
}

#[test]
fn a_worktrees_open_name_field_takes_a_chosen_theme() {
    let feature = WorktreeId::new(FEATURE);
    let mut keyed = Keyed::over(|store| store.set_custom_name(&feature, Some("Scratch")));
    keyed
        .window
        .update(&mut keyed.cx, |workspace, window, cx| {
            workspace.sidebar.clone().update(cx, |sidebar, cx| {
                sidebar.rename_for_test(&feature, window, cx)
            });
        })
        .unwrap();

    assert_focused_field_takes_a_chosen_theme(InterfaceSection::ProjectsPanel, &mut keyed.cx);
}

#[test]
fn a_tabs_open_name_field_takes_a_chosen_theme() {
    let mut keyed = Keyed::over_named_tabs(&["One"]);
    keyed.begin_renaming("tab One");

    assert_focused_field_takes_a_chosen_theme(InterfaceSection::TerminalTab, &mut keyed.cx);
}

#[test]
fn the_windows_sheets_and_alerts_are_dark_as_the_theme_is_and_turn_with_it() {
    let mut keyed = Keyed::over_tabs(0);
    let is_dark = |keyed: &mut Keyed| {
        keyed.cx.run_until_parked();
        keyed.cx.update(|window, cx| {
            let handle = window.window_handle();
            (
                sheet_theme(window, cx).is_dark(),
                are_native_controls_dark_for_test(handle, cx),
            )
        })
    };
    let starts_dark = keyed
        .cx
        .read(|cx| cx.global::<Appearance>().theme.is_dark());
    assert_eq!(is_dark(&mut keyed), (starts_dark, Some(starts_dark)));

    for (theme, expected) in [("dracula", true), ("solarized-light", false)] {
        keyed
            .cx
            .update(|_, cx| cx.defer(|cx| apply_theme(builtin_theme(theme).unwrap(), cx)));
        assert_eq!(is_dark(&mut keyed), (expected, Some(expected)), "{theme}");
    }
}
