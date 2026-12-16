//! The Shortcuts page's recording and questions, driven as a user would.

use gpui::{Entity, Keystroke, Modifiers, TestAppContext, VisualTestContext, point, px};
use multishell_core::model::settings::{
    KeyCombination, ProjectAction, ProjectSettings, ShortcutCommand, ShortcutOverride,
    ShortcutOverrides,
};
use tempfile::TempDir;

use super::action_keys;
use super::location::{SettingsLocation, SettingsScope, SettingsSection};
use super::shared_settings_on_pages::{project, scratch};
use super::shortcuts::{self, RecordedKeys, keystroke_text};
use super::window::SettingsView;
use crate::menus::shortcuts_in_force;
use crate::workspace_state::{change, saved_workspace};

const ROW: ShortcutCommand = ShortcutCommand::SplitRight;
const HOLDER: ShortcutCommand = ShortcutCommand::NewTab;

fn terminal_page(
    scratch: &mut (TempDir, TestAppContext),
) -> (Entity<SettingsView>, &mut VisualTestContext) {
    let location = SettingsLocation {
        scope: SettingsScope::AllProjects,
        section: SettingsSection::ShortcutsTerminal,
    };
    let (view, cx) = scratch
        .1
        .add_window_view(|window, cx| SettingsView::new(location, window, cx));
    cx.run_until_parked();
    (view, cx)
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let target = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(target.center(), Modifiers::none());
    cx.run_until_parked();
}

fn click_the_header(cx: &mut VisualTestContext) {
    cx.simulate_click(point(px(400.0), px(20.0)), Modifiers::none());
    cx.run_until_parked();
}

fn keys_of(command: ShortcutCommand, cx: &mut VisualTestContext) -> Option<KeyCombination> {
    cx.update(|_, cx| shortcuts_in_force(cx).keys(command))
}

fn set_keys(change_keys: impl FnOnce(&mut ShortcutOverrides), cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let mut overrides = shortcuts_in_force(cx);
        change_keys(&mut overrides);
        change(cx, |store| store.set_shortcut_overrides(overrides));
        window.refresh();
    });
    cx.run_until_parked();
}

fn type_the_holders_keys(cx: &mut VisualTestContext) {
    let held = keys_of(HOLDER, cx).unwrap();
    cx.simulate_keystrokes(&keystroke_text(held));
    cx.run_until_parked();
}

fn edit(
    view: &Entity<SettingsView>,
    cx: &mut VisualTestContext,
) -> (Option<ShortcutCommand>, Option<RecordedKeys>, bool) {
    view.read_with(cx, |view, _| {
        (view.recording, view.recorded, view.is_asking_to_restore)
    })
}

fn is_asking_about_the_row(view: &Entity<SettingsView>, cx: &mut VisualTestContext) -> bool {
    matches!(
        edit(view, cx),
        (
            Some(ROW),
            Some(RecordedKeys::Taken { holder: HOLDER, .. }),
            false
        )
    )
}

#[test]
fn a_click_elsewhere_ends_a_recording_but_leaves_the_question_about_taken_keys() {
    let mut scratch = scratch();
    let (view, cx) = terminal_page(&mut scratch);
    click(ROW.word(), cx);
    click_the_header(cx);
    assert_eq!(edit(&view, cx), (None, None, false));

    click(ROW.word(), cx);
    type_the_holders_keys(cx);
    assert!(is_asking_about_the_row(&view, cx));
    click_the_header(cx);
    assert!(is_asking_about_the_row(&view, cx));

    let held = keys_of(HOLDER, cx);
    click("split-right-replace", cx);
    assert_eq!(keys_of(ROW, cx), held);
    assert_eq!(keys_of(HOLDER, cx), None);
    assert_eq!(edit(&view, cx), (None, None, false));
}

#[test]
fn a_change_of_keys_from_outside_ends_the_question_open_on_the_page() {
    let mut scratch = scratch();
    let (view, cx) = terminal_page(&mut scratch);
    click(ROW.word(), cx);
    type_the_holders_keys(cx);
    set_keys(|it| it.set(Some(ShortcutOverride::NoKeys), HOLDER), cx);
    assert_eq!(edit(&view, cx), (None, None, false));

    click("shortcuts-restore-defaults", cx);
    assert_eq!(edit(&view, cx), (None, None, true));
    set_keys(|it| it.set(None, HOLDER), cx);
    assert_eq!(edit(&view, cx), (None, None, false));
}

#[test]
fn the_page_asks_one_question_at_a_time() {
    let mut scratch = scratch();
    let (view, cx) = terminal_page(&mut scratch);
    let taken = keys_of(HOLDER, cx).unwrap();
    set_keys(
        |it| {
            it.set(Some(ShortcutOverride::NoKeys), ROW);
            let row_default = it.default_keys(ROW).unwrap();
            it.set(Some(ShortcutOverride::Keys(row_default)), HOLDER);
            it.set(
                Some(ShortcutOverride::Keys(taken)),
                ShortcutCommand::SplitDown,
            );
        },
        cx,
    );

    click("shortcuts-restore-defaults", cx);
    click("split-right-reset", cx);
    assert!(is_asking_about_the_row(&view, cx));

    click("shortcuts-restore-defaults", cx);
    assert_eq!(edit(&view, cx), (None, None, true));
}

#[test]
fn a_key_no_shortcut_can_be_goes_no_further_and_the_row_still_records() {
    let mut scratch = scratch();
    let (view, cx) = terminal_page(&mut scratch);
    click(ROW.word(), cx);
    let key = Keystroke::parse("f21").unwrap();

    let was_taken = view.update(cx, |view, cx| shortcuts::intercept(view, &key, cx));

    assert!(was_taken);
    assert_eq!(edit(&view, cx), (Some(ROW), None, false));
}

#[test]
fn an_action_recording_its_keys_lets_no_unusable_key_through_either() {
    let mut scratch = scratch();
    scratch.1.update(|cx| {
        change(cx, |store| {
            let mut settings = ProjectSettings::default();
            settings.actions = vec![ProjectAction::new("lint", "make lint")];
            store.set_project_settings(&project(), settings);
        });
    });
    let (view, cx) = terminal_page(&mut scratch);
    let row = cx.update(|_, cx| {
        let workspace = saved_workspace(cx).unwrap();
        workspace.project(&project()).unwrap().settings.actions[0].row
    });
    let key = Keystroke::parse("f21").unwrap();

    let was_taken = view.update(cx, |view, cx| {
        view.start_recording_action(project(), row, cx);
        action_keys::intercept(view, &key, cx)
    });

    assert!(was_taken);
    assert!(view.read_with(cx, |view, _| view.recording_action.is_some()));
}

#[test]
fn a_key_typed_in_another_window_ends_the_recording_and_sets_nothing() {
    let mut scratch = scratch();
    let (view, cx) = terminal_page(&mut scratch);
    click(ROW.word(), cx);
    let before = keys_of(ROW, cx);
    let other = cx.cx.add_empty_window();

    other.simulate_keystrokes("backspace");
    other.run_until_parked();

    assert_eq!(edit(&view, other), (None, None, false));
    assert_eq!(keys_of(ROW, other), before);
}
