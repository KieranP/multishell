//! Settings from the keyboard alone, with the Mac's keyboard navigation on and off.

use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use multishell_platform::turn_keyboard_navigation_on_for_test;
use multishell_ui::components::keyboard_control::keys_for_test::{
    is_in_a_text_field, is_ringed, press, press_and_let_go, tab_to,
};
use multishell_ui::components::text_field;
use multishell_ui::nodes_for_test::focused_label;
use tempfile::TempDir;

use super::location::{SettingsLocation, SettingsScope, SettingsSection};
use super::shared_settings_tests::{open, project, scratch};
use super::window::SettingsView;
use crate::words::t;
use crate::workspace_state::saved_workspace;

const MORE_TABS_THAN_STOPS: usize = 40;

fn page(
    scratch: &mut (TempDir, TestAppContext),
    section: SettingsSection,
) -> (Entity<SettingsView>, &mut VisualTestContext) {
    let cx = &mut scratch.1;
    cx.update(|cx| {
        multishell_ui::key_binding::bind_keys_in(
            text_field::KEY_CONTEXT,
            text_field::shortcuts(),
            cx,
        );
        crate::settings::bind_keys(cx);
    });
    let scope = match section {
        SettingsSection::Worktrees => SettingsScope::Project(project()),
        _ => SettingsScope::AllProjects,
    };
    open(cx, SettingsLocation { scope, section })
}

fn shows_ignored_files(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| saved_workspace(cx).unwrap().shows_ignored_files)
}

#[test]
fn tab_stops_at_text_fields_alone_with_keyboard_navigation_off() {
    let mut scratch = scratch();
    let (_, cx) = page(&mut scratch, SettingsSection::WorktreesNew);
    let mut reached = Vec::new();
    for _ in 0..MORE_TABS_THAN_STOPS {
        press("tab", cx);
        assert!(is_in_a_text_field(cx), "{:?}", focused_label(cx));
        assert!(!is_ringed(cx));
        reached.push(focused_label(cx));
    }
    reached.sort();
    reached.dedup();
    assert!(reached.len() > 1, "{reached:?}");
}

#[test]
fn tab_reaches_a_switch_and_space_or_return_flips_it() {
    turn_keyboard_navigation_on_for_test();
    let mut scratch = scratch();
    let (_, cx) = page(&mut scratch, SettingsSection::General);
    let was_on = shows_ignored_files(cx);

    tab_to(&t!("general-show-hidden-files"), cx);
    assert!(is_ringed(cx));
    press_and_let_go("space", cx);
    assert_eq!(shows_ignored_files(cx), !was_on);
    press_and_let_go("enter", cx);
    assert_eq!(shows_ignored_files(cx), was_on);
    assert_eq!(
        focused_label(cx),
        Some(t!("general-show-hidden-files").to_owned())
    );
}

#[test]
fn return_opens_a_pop_up_whose_list_the_arrows_then_walk_and_escape_closes() {
    turn_keyboard_navigation_on_for_test();
    let mut scratch = scratch();
    let (view, cx) = page(&mut scratch, SettingsSection::General);
    let is_open =
        |cx: &mut VisualTestContext| view.read_with(cx, |it, _| it.is_menu_open("general-editor"));

    tab_to(&t!("general-editor"), cx);
    for key in ["enter", "space"] {
        press_and_let_go(key, cx);
        assert!(is_open(cx), "{key}");
        press_and_let_go("escape", cx);
        assert!(!is_open(cx), "{key}");
    }
    assert_eq!(focused_label(cx), Some(t!("general-editor").to_owned()));
}

#[test]
fn space_opens_the_help_beside_a_label_and_closes_it_again() {
    turn_keyboard_navigation_on_for_test();
    let mut scratch = scratch();
    let (_, cx) = page(&mut scratch, SettingsSection::General);

    tab_to(&t!("action-more-info"), cx);
    press_and_let_go("space", cx);
    assert!(cx.debug_bounds("popover-bubble").is_some());
    press_and_let_go("space", cx);
    assert!(cx.debug_bounds("popover-bubble").is_none());
}

#[test]
fn the_arrows_step_a_slider_that_has_the_keyboard() {
    turn_keyboard_navigation_on_for_test();
    let mut scratch = scratch();
    let (_, cx) = page(&mut scratch, SettingsSection::Appearance);
    let size_now = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| saved_workspace(cx).unwrap().appearance.terminal_font_size)
    };
    let before = size_now(cx);

    tab_to(&t!("appearance-terminal-size"), cx);
    press("right", cx);
    press("up", cx);
    assert_eq!(size_now(cx), before + 2.0);
    press("left", cx);
    assert_eq!(size_now(cx), before + 1.0);
}

#[test]
fn the_page_scrolls_to_a_control_the_keyboard_comes_to() {
    turn_keyboard_navigation_on_for_test();
    let mut scratch = scratch();
    let (_, cx) = page(&mut scratch, SettingsSection::WorktreesExisting);
    let height = px(240.0);
    cx.simulate_resize(size(px(760.0), height));
    cx.run_until_parked();
    let switch = "worktrees-trash-removed";
    assert!(cx.debug_bounds(switch).unwrap().bottom() > height);

    tab_to(&t!("worktrees-trash-removed"), cx);

    assert!(cx.debug_bounds(switch).unwrap().bottom() < height);
}

#[test]
fn tab_passes_a_disabled_switch_by() {
    turn_keyboard_navigation_on_for_test();
    let mut scratch = scratch();
    let (_, cx) = page(&mut scratch, SettingsSection::WorktreesExisting);
    let is_reached = |label: String, cx: &mut VisualTestContext| {
        (0..MORE_TABS_THAN_STOPS).any(|_| {
            press("tab", cx);
            focused_label(cx) == Some(label.clone())
        })
    };

    assert!(is_reached(t!("worktrees-trash-removed"), cx));
    assert!(!is_reached(t!("worktrees-send-conflicts"), cx));
}

#[test]
fn the_arrows_step_through_the_pages_once_tab_is_on_them() {
    turn_keyboard_navigation_on_for_test();
    let mut scratch = scratch();
    let (view, cx) = page(&mut scratch, SettingsSection::General);
    let section = |cx: &mut VisualTestContext| view.read_with(cx, |it, _| it.location().section);

    tab_to(&t!("settings-pages"), cx);
    press("down", cx);

    assert_ne!(section(cx), SettingsSection::General);
}

#[test]
fn tab_goes_on_after_a_button_that_its_own_press_takes_away() {
    turn_keyboard_navigation_on_for_test();
    let mut scratch = scratch();
    let (_, cx) = page(&mut scratch, SettingsSection::Worktrees);
    let override_help = t!(
        "project-override-help",
        setting = t!("project-branch-prefix")
    );

    tab_to(&override_help, cx);
    press_and_let_go("space", cx);
    let prefix = cx.update(|_, cx| {
        let project = saved_workspace(cx).unwrap().project(&project()).unwrap();
        project.settings.branch_prefix.clone()
    });
    assert!(prefix.is_some());
    press("tab", cx);

    assert_eq!(focused_label(cx), Some(t!("project-branch-prefix")));
}
