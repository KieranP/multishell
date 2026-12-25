//! Where the pages put things and how tall they draw them, and what a press on
//! Copy shows.

use std::time::Duration;

use gpui::{Bounds, Modifiers, Pixels, VisualTestContext, px};
use multishell_core::model::settings::ProjectAction;
use multishell_ui::components::tooltip::TOOLTIP_SELECTOR;

use super::location::SettingsSection;
use super::shared_settings_tests::{page, project, scratch};
use crate::workspace_state::change_project_settings;

fn bounds_of(selector: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(selector).expect(selector)
}

#[test]
fn copy_shows_its_tick_until_a_while_after_the_last_press_and_beside_no_other_name() {
    let mut scratch = scratch();
    let mut page = page(&mut scratch, SettingsSection::HooksEnvironment, "{}");
    let ticked = "copied-$MULTISHELL_BRANCH";
    let wait = |milliseconds, cx: &mut VisualTestContext| {
        cx.executor()
            .advance_clock(Duration::from_millis(milliseconds));
        cx.run_until_parked();
    };
    assert!(page.cx.debug_bounds(ticked).is_none());

    page.click("copy-$MULTISHELL_BRANCH");
    let copied = page.cx.read_from_clipboard().and_then(|it| it.text());
    assert_eq!(copied.as_deref(), Some("$MULTISHELL_BRANCH"));
    assert!(page.cx.debug_bounds(ticked).is_some());
    assert!(page.cx.debug_bounds("copied-$MULTISHELL_PORT").is_none());

    wait(800, page.cx);
    page.click(ticked);
    wait(800, page.cx);
    assert!(page.cx.debug_bounds(ticked).is_some());

    wait(500, page.cx);
    assert!(page.cx.debug_bounds(ticked).is_none());
}

#[test]
fn a_hook_box_keeps_one_height_however_long_its_text() {
    let height_with = |file: &str| {
        let mut scratch = scratch();
        let page = page(&mut scratch, SettingsSection::HooksCreate, file);
        bounds_of("hooks-post-create-box", page.cx).size.height
    };

    assert_eq!(height_with("{}"), px(64.0));
    assert_eq!(
        height_with(r#"{ "postCreateHook": "a\nb\nc\nd\ne\nf\ng\nh\ni" }"#),
        px(64.0)
    );
}

#[test]
fn a_page_with_no_actions_says_so_in_a_row_as_tall_as_an_actions() {
    let mut scratch = scratch();
    let mut page = page(&mut scratch, SettingsSection::Actions, "{}");
    let with_none = bounds_of("actions-add", page.cx);

    page.click("actions-add");

    assert!(page.cx.debug_bounds("action-row-0").is_some());
    assert_eq!(bounds_of("actions-add", page.cx), with_none);
}

#[test]
fn a_replaced_file_action_says_so_under_its_whole_row() {
    let file = r#"{ "actions": [{ "name": "Serve", "command": "bin/dev" }] }"#;
    let mut scratch = scratch();
    let page = page(&mut scratch, SettingsSection::Actions, file);
    let alone = bounds_of("file-action-command", page.cx);
    page.cx.update(|window, cx| {
        change_project_settings(
            &project(),
            |settings| {
                settings
                    .actions
                    .push(ProjectAction::new("Serve", "make serve"))
            },
            cx,
        );
        window.refresh();
    });
    page.cx.run_until_parked();

    let command = bounds_of("file-action-command", page.cx);
    let note = bounds_of("file-action-replaced", page.cx);

    assert_eq!(command.size, alone.size);
    assert!(note.top() >= command.bottom(), "{note:?} {command:?}");
    assert!(note.right() > command.left(), "{note:?} {command:?}");
}

#[test]
fn a_long_file_command_takes_two_lines_and_its_tooltip_holds_the_rest() {
    let height_of = |command: &str| {
        let file = format!(r#"{{ "actions": [{{ "name": "Serve", "command": "{command}" }}] }}"#);
        let mut scratch = scratch();
        let page = page(&mut scratch, SettingsSection::Actions, &file);
        let bounds = bounds_of("file-action-command", page.cx);
        page.cx
            .simulate_mouse_move(bounds.center(), None, Modifiers::none());
        page.cx.executor().advance_clock(Duration::from_secs(2));
        page.cx.run_until_parked();
        assert!(page.cx.debug_bounds(TOOLTIP_SELECTOR).is_some());
        bounds.size.height
    };

    let one_line = height_of("bin/dev");
    assert_eq!(
        height_of(&"bin/dev --port 3000 ".repeat(30)),
        one_line * 2.0
    );
}
