//! `multishell config project`: a project's own settings read and written.

use gpui::App;
use multishell_core::integrations::agents::{NONE_ID, startable_ids};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::ProjectSettings;
use multishell_daemon::control::{ControlRefusal, ControlReply, ProjectControlId};
use serde_json::Value;

use super::json_reply;
use super::project_requests::project_with_control_id;
use crate::settings::is_shell_choice;
use crate::workspace_state::{change, saved_workspace};

pub(super) fn read(
    id: &ProjectControlId,
    key: Option<&str>,
    cx: &App,
) -> Result<ControlReply, ControlRefusal> {
    named_settings(id, key, cx).map(|value| json_reply(&value))
}

pub(super) fn write(
    id: &ProjectControlId,
    key: &str,
    value: &str,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let (project, settings) = settings_with(id, key, value, cx)?;
    change(cx, |store| store.set_project_settings(&project, settings));
    cx.refresh_windows();
    Ok(())
}

fn named_settings(
    id: &ProjectControlId,
    key: Option<&str>,
    cx: &App,
) -> Result<Value, ControlRefusal> {
    let mut named = project(id, cx)?.settings.named_settings();
    match key {
        None => Ok(Value::Object(named)),
        Some(key) => named.remove(key).ok_or_else(|| no_setting(key)),
    }
}

fn settings_with(
    id: &ProjectControlId,
    key: &str,
    value: &str,
    cx: &App,
) -> Result<(ProjectId, ProjectSettings), ControlRefusal> {
    let project = project(id, cx)?;
    if !ProjectSettings::is_settable_key(key) {
        return Err(no_setting(key));
    }
    project
        .settings
        .with_named_setting(key, value)
        .filter(|settings| is_picker_choice(key, settings, project.host.is_some()))
        .map(|settings| (project.id().clone(), settings))
        .ok_or_else(|| ControlRefusal::InvalidValue {
            key: key.to_owned(),
            value: value.to_owned(),
        })
}

/// The settings keep any agent or shell text; the pickers offer fewer. A
/// shell on another host cannot be looked at from here.
fn is_picker_choice(key: &str, settings: &ProjectSettings, is_remote: bool) -> bool {
    match key {
        "preferredAgentID" => settings
            .preferred_agent_id
            .as_deref()
            .is_none_or(|id| id == NONE_ID || startable_ids().any(|it| it == id)),
        "defaultShell" => settings
            .preferred_shell_id
            .as_deref()
            .is_none_or(|id| is_shell_choice(id, is_remote)),
        _ => true,
    }
}

fn project<'a>(id: &ProjectControlId, cx: &'a App) -> Result<&'a Project, ControlRefusal> {
    saved_workspace(cx)
        .and_then(|workspace| workspace.project(project_with_control_id(workspace, id)?))
        .ok_or_else(|| ControlRefusal::NoProject { id: id.to_owned() })
}

fn no_setting(key: &str) -> ControlRefusal {
    ControlRefusal::NoSetting {
        key: key.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::TestAppContext;
    use multishell_core::store::{StateFile, WorkspaceStore};
    use multishell_daemon::control::control_id;

    use super::*;
    use crate::workspace_state::set_store_for_test;

    const REPOSITORY: &str = "/repos/acme";

    fn scratch() -> (tempfile::TempDir, TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        store.add_project(Path::new(REPOSITORY), None);
        let cx = TestAppContext::single();
        cx.update(|cx| set_store_for_test(store, cx));
        (folder, cx)
    }

    #[test]
    fn a_setting_written_is_read_back_and_a_bad_agent_shell_key_or_project_is_refused() {
        let (_folder, cx) = scratch();
        let id = control_id::project(REPOSITORY);
        cx.update(|cx| {
            assert_eq!(write(&id, "iconTint", "3", cx), Ok(()));
            assert_eq!(write(&id, "defaultShell", "/bin/sh", cx), Ok(()));
            assert_eq!(
                read(&id, Some("iconTint"), cx),
                Ok(ControlReply::output("3".to_owned()))
            );
            for (key, value) in [
                ("preferredAgentID", "bogus"),
                ("defaultShell", "/no/such/shell"),
                ("autoStartAgent", "maybe"),
            ] {
                let refusal = write(&id, key, value, cx).err();
                let invalid = ControlRefusal::InvalidValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                };
                assert_eq!(refusal, Some(invalid));
            }
            assert_eq!(
                write(&id, "sharedHooks", "[]", cx).err(),
                Some(no_setting("sharedHooks"))
            );
            assert_eq!(
                read(&"p-00000000".into(), None, cx).err(),
                Some(ControlRefusal::NoProject {
                    id: "p-00000000".into()
                })
            );
        });
    }
}
