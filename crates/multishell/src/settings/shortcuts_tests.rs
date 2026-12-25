//! The Shortcuts page's recording and questions, driven as a user would.

use gpui::{App, Entity, Keystroke, Modifiers, TestAppContext, VisualTestContext, point, px};
use multishell_core::model::settings::{
    KeyCombination, ProjectAction, ProjectSettings, ReservedShortcut, ShortcutCommand,
    ShortcutOverride, ShortcutOverrides, ShortcutPlatform, ShortcutRefusal,
};
#[cfg(target_os = "macos")]
use multishell_platform::hold_native_key_for_test;
use multishell_ui::keyboard_layout::us_layout_for_test;
use tempfile::TempDir;

use super::action_keys;
use super::location::{SettingsLocation, SettingsScope, SettingsSection};
use super::shared_settings_tests::{project, scratch};
use super::shortcuts::{RecordedKeys, keystroke_text};
use super::shortcuts_page;
use super::window::{KeysEdit, SettingsView};
use crate::clicks_for_test::click;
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
    view.read_with(cx, |view, _| match view.keys_edit {
        Some(KeysEdit::Recording { command, met }) => (Some(command), met, false),
        Some(KeysEdit::AskingToRestore) => (None, None, true),
        Some(KeysEdit::RecordingAction(_)) | None => (None, None, false),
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
fn the_arrow_that_puts_keys_back_is_only_as_wide_as_its_glyph() {
    let mut scratch = scratch();
    let (_, cx) = terminal_page(&mut scratch);
    set_keys(|it| it.set(Some(ShortcutOverride::NoKeys), ROW), cx);

    let arrow = cx.debug_bounds("split-right-reset").unwrap();
    assert_eq!(arrow.size.width, px(16.0));
}

fn type_with_shift_held(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_modifiers_change(Modifiers::command_shift());
    cx.simulate_keystrokes(keys);
    cx.simulate_modifiers_change(Modifiers::none());
    cx.run_until_parked();
}

#[test]
fn punctuation_typed_with_shift_is_recorded_as_the_key_with_shift() {
    let mut scratch = scratch();
    let (view, cx) = terminal_page(&mut scratch);
    cx.update(|_, cx| {
        cx.set_global(us_layout_for_test());
        change(cx, |store| {
            store.set_shortcut_overrides(ShortcutOverrides::on(ShortcutPlatform::Mac));
        });
    });
    cx.run_until_parked();

    click(ROW.word(), cx);
    type_with_shift_held("cmd-?", cx);
    assert_eq!(
        edit(&view, cx).1,
        Some(RecordedKeys::Refused(ShortcutRefusal::Reserved(
            ReservedShortcut::HelpSearch
        )))
    );

    type_with_shift_held("cmd-{", cx);
    assert_eq!(edit(&view, cx), (None, None, false));
    let saved = keys_of(ROW, cx).map(|it| it.glyphs());
    assert_eq!(saved.as_deref(), Some("⇧⌘["));
}

#[cfg(target_os = "macos")]
#[test]
fn keypad_enter_is_passed_over_and_the_row_still_records() {
    let mut scratch = scratch();
    let (view, cx) = terminal_page(&mut scratch);
    let before = keys_of(ROW, cx);
    click(ROW.word(), cx);

    let held = Modifiers {
        alt: true,
        ..Modifiers::command()
    };
    hold_native_key_for_test(Some((76, held)));
    cx.simulate_keystrokes("alt-cmd-enter");
    hold_native_key_for_test(None);

    assert_eq!(edit(&view, cx), (Some(ROW), None, false));
    assert_eq!(keys_of(ROW, cx), before);
}

#[test]
fn a_key_no_shortcut_can_be_goes_no_further_and_the_row_still_records() {
    let mut scratch = scratch();
    let (view, cx) = terminal_page(&mut scratch);
    click(ROW.word(), cx);
    let key = Keystroke::parse("f21").unwrap();

    let was_taken = view.update(cx, |view, cx| shortcuts_page::intercept(view, &key, cx));

    assert!(was_taken);
    assert_eq!(edit(&view, cx), (Some(ROW), None, false));
}

fn give_the_project_one_action(cx: &mut TestAppContext) {
    cx.update(|cx| {
        change(cx, |store| {
            let mut settings = ProjectSettings::default();
            settings.actions = vec![ProjectAction::new("lint", "make lint")];
            store.set_project_settings(&project(), settings);
        });
    });
}

#[test]
fn an_action_row_removed_or_left_with_no_name_as_it_records_keys_takes_none() {
    type Leave = fn(&mut ProjectSettings);
    let ways_out: [(&str, Leave); 2] = [
        ("removed", |settings| settings.actions.clear()),
        ("blanked", |settings| settings.actions[0].name.clear()),
    ];
    for (way_out, leave) in ways_out {
        let mut scratch = scratch();
        give_the_project_one_action(&mut scratch.1);
        let (view, cx) = terminal_page(&mut scratch);
        let settings_now = |cx: &App| {
            let workspace = saved_workspace(cx).unwrap();
            workspace.project(&project()).unwrap().settings.clone()
        };
        let row = cx.update(|_, cx| settings_now(cx).actions[0].row);
        view.update(cx, |view, cx| {
            view.start_recording_action(project(), row, cx)
        });
        cx.update(|_, cx| {
            let mut settings = settings_now(cx);
            leave(&mut settings);
            change(cx, |store| store.set_project_settings(&project(), settings));
        });
        let keys = Keystroke::parse("ctrl-alt-l").unwrap();

        let was_taken = view.update(cx, |view, cx| action_keys::intercept(view, &keys, cx));

        assert!(!was_taken, "{way_out}");
        let is_recording = view.read_with(cx, |view, _| view.recording_action().is_some());
        assert!(!is_recording, "{way_out}");
        cx.update(|_, cx| {
            let shortcuts = settings_now(cx).action_shortcuts;
            assert_eq!(shortcuts.keys("lint"), None, "{way_out}");
            assert_eq!(shortcuts.keys(""), None, "{way_out}");
        });
    }
}

#[test]
fn an_action_recording_its_keys_lets_no_unusable_key_through_either() {
    let mut scratch = scratch();
    give_the_project_one_action(&mut scratch.1);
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
    assert!(view.read_with(cx, |view, _| view.recording_action().is_some()));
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
