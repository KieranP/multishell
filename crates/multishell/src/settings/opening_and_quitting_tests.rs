//! The Settings window asked for, hidden and left open at a quit.

use gpui::{TestAppContext, VisualTestContext};
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_platform::brings_forward_for_test;

use super::location::{SettingsLocation, SettingsSection};
use super::test_support::scratch;
use super::{close, is_open_for_test, open_window, show};
use crate::workspace_state::save_at_quit_for_test;

fn all_projects(section: SettingsSection) -> Option<SettingsLocation> {
    Some(SettingsLocation::all_projects(section))
}

fn shown_section(cx: &TestAppContext) -> SettingsSection {
    cx.update(|cx| {
        let window = open_window(cx).unwrap();
        window.read(cx).unwrap().location().section
    })
}

#[test]
fn settings_asked_for_twice_before_it_opens_is_one_window_at_the_page_asked_for_last() {
    let (_folder, cx) = scratch();

    cx.update(|cx| show(all_projects(SettingsSection::Appearance), cx));
    cx.update(|cx| {
        show(all_projects(SettingsSection::Terminal), cx);
        show(None, cx);
    });
    cx.run_until_parked();

    assert_eq!(cx.windows().len(), 1);
    assert_eq!(shown_section(&cx), SettingsSection::Terminal);
    cx.update(close);
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

#[test]
fn settings_asked_for_brings_the_app_forward_whether_it_opens_or_is_open() {
    let (_folder, cx) = scratch();

    cx.update(|cx| show(None, cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| brings_forward_for_test(cx)), 1);

    cx.update(|cx| show(None, cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| brings_forward_for_test(cx)), 2);
}

#[test]
fn settings_hidden_before_it_opens_never_shows_and_opens_when_asked_for_again() {
    let (_folder, cx) = scratch();

    cx.update(|cx| {
        show(None, cx);
        close(cx);
    });
    cx.run_until_parked();
    assert!(cx.windows().is_empty());

    cx.update(|cx| show(None, cx));
    cx.update(close);
    cx.run_until_parked();
    assert!(cx.windows().is_empty());

    cx.update(|cx| show(None, cx));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
}

#[test]
fn settings_closed_by_its_own_button_opens_again() {
    let (_folder, cx) = scratch();
    cx.update(|cx| show(None, cx));
    cx.run_until_parked();
    let window = cx.windows()[0];

    assert!(VisualTestContext::from_window(window, &cx).simulate_close());
    assert!(!cx.update(|cx| is_open_for_test(cx)));

    cx.update(|cx| show(None, cx));
    cx.run_until_parked();
    assert!(cx.update(|cx| is_open_for_test(cx)));
}

#[test]
fn a_number_still_being_typed_is_in_the_state_file_a_quit_leaves() {
    let (folder, cx) = scratch();
    cx.update(|cx| show(all_projects(SettingsSection::WorktreesNew), cx));
    cx.run_until_parked();
    cx.update(|cx| {
        let view = open_window(cx).unwrap().entity(cx).unwrap();
        let field = view.update(cx, |view, _| {
            let page_field = view.page_field("worktrees-hook-timeout").unwrap();
            page_field.field.clone()
        });
        field.update(cx, |field, cx| field.set_text("77", cx));
    });

    cx.update(save_at_quit_for_test);

    let file = StateFile::new(folder.path().join("state.json"));
    let (store, _) = WorkspaceStore::restored_from(file);
    assert_eq!(store.workspace().project_hook_timeout_seconds, 77);
}
