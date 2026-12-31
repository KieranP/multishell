//! The Settings window over a scratch store, for its tests.

use std::path::Path;

use gpui::{Entity, TestAppContext, VisualTestContext};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::{ProjectAction, ProjectSettings};
use multishell_core::store::WorkspaceStore;
use multishell_daemon::SharedSettingsReading;
use multishell_ui::appearance::set_default_appearance_for_test;
use multishell_ui::nodes_for_test::{SpokenNode, SpokenNodes};
use tempfile::TempDir;

use super::location::{SettingsLocation, SettingsScope, SettingsSection};
use super::window::SettingsView;
use crate::shared_settings::hear_reading;
use crate::test_support::drawn_elements::click;
use crate::workspace_state::{change_project_settings, empty_store_for_test, set_store_for_test};

const REPOSITORY: &str = "/repos/acme";

pub(super) fn set_up(store: WorkspaceStore, cx: &mut TestAppContext) {
    cx.update(|cx| {
        set_store_for_test(store, cx);
        cx.set_global(crate::app::control_words());
        set_default_appearance_for_test(cx);
    });
}

pub(super) struct Page<'a> {
    _folder: &'a TempDir,
    pub(super) cx: &'a mut VisualTestContext,
}

pub(super) fn project() -> ProjectId {
    ProjectId::new(REPOSITORY)
}

pub(super) fn scratch() -> (TempDir, TestAppContext) {
    let (folder, mut store) = empty_store_for_test();
    store.add_project(Path::new(REPOSITORY), None);
    let mut cx = TestAppContext::single();
    set_up(store, &mut cx);
    (folder, cx)
}

pub(super) fn page<'a>(
    (folder, cx): &'a mut (TempDir, TestAppContext),
    section: SettingsSection,
    file: &str,
) -> Page<'a> {
    let location = SettingsLocation {
        scope: SettingsScope::Project(project()),
        section,
    };
    cx.update(|cx| hear_reading(project(), reading(file), cx));
    let (_, cx) = open(cx, location);
    Page {
        _folder: folder,
        cx,
    }
}

pub(super) fn open(
    cx: &mut TestAppContext,
    location: SettingsLocation,
) -> (Entity<SettingsView>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
    cx.run_until_parked();
    (view, cx)
}

pub(super) fn set_own(
    scratch: &mut (TempDir, TestAppContext),
    change: impl FnOnce(&mut ProjectSettings),
) {
    scratch
        .1
        .update(|cx| change_project_settings(&project(), change, cx));
}

pub(super) fn node(nodes: &SpokenNodes, role: &str, label: &str) -> SpokenNode {
    let mut found = nodes.labelled(label);
    found.retain(|it| it.role == role);
    assert_eq!(found.len(), 1, "{role} {label}");
    found[0].clone()
}

pub(super) fn reading(text: &str) -> SharedSettingsReading {
    SharedSettingsReading::File {
        text: text.to_owned(),
        confined_paths: Default::default(),
    }
}

impl Page<'_> {
    pub(super) fn click(&mut self, selector: &str) {
        click(selector, self.cx);
    }
}

pub(super) fn project_page(
    section: SettingsSection,
    change: impl FnOnce(&mut WorkspaceStore, &ProjectId),
) -> (TempDir, TestAppContext, SettingsLocation) {
    let (folder, mut store) = empty_store_for_test();
    store.add_project(Path::new(REPOSITORY), None);
    change(&mut store, &project());
    let mut cx = TestAppContext::single();
    set_up(store, &mut cx);
    let scope = SettingsScope::Project(project());
    (folder, cx, SettingsLocation { scope, section })
}

pub(super) fn actions_page_over(names: &[&str]) -> (TempDir, TestAppContext, SettingsLocation) {
    project_page(SettingsSection::Actions, |store, project| {
        let mut settings = store.workspace().projects[0].settings.clone();
        settings.actions = names
            .iter()
            .map(|name| ProjectAction::new(*name, "true"))
            .collect();
        store.set_project_settings(project, settings);
    })
}
