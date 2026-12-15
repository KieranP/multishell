//! `multishell config project`: a project's own settings read and written.

use std::path::Path;

use gpui::App;
use multishell_core::integrations::shells::{CUSTOM_SHELL_ID, LOGIN_SHELL_ID};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::ProjectSettings;
use multishell_core::shared::agent_ids::NONE_ID;
use multishell_core::shared::agents::startable_ids;
use multishell_daemon::control::{ControlRefusal, ControlReply};
use serde_json::Value;

use super::{json_reply, project_with_control_id};
use crate::settings::is_executable;
use crate::workspace_state::{change, saved_workspace};

pub(super) fn read(id: &str, key: Option<&str>, cx: &App) -> ControlReply {
    answered(named_settings(id, key, cx).map(|value| json_reply(&value)))
}

pub(super) fn write(id: &str, key: &str, value: &str, cx: &mut App) -> ControlReply {
    let written = settings_with(id, key, value, cx).map(|(project, settings)| {
        change(cx, |store| store.set_project_settings(&project, settings));
        cx.refresh_windows();
        ControlReply::done()
    });
    answered(written)
}

fn answered(reply: Result<ControlReply, ControlRefusal>) -> ControlReply {
    reply.unwrap_or_else(ControlReply::refused)
}

fn named_settings(id: &str, key: Option<&str>, cx: &App) -> Result<Value, ControlRefusal> {
    let mut named = project(id, cx)?.settings.named_settings();
    match key {
        None => Ok(Value::Object(named)),
        Some(key) => named.remove(key).ok_or_else(|| no_setting(key)),
    }
}

fn settings_with(
    id: &str,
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
        "defaultShell" => settings.preferred_shell_id.as_deref().is_none_or(|id| {
            [LOGIN_SHELL_ID, CUSTOM_SHELL_ID].contains(&id)
                || (id.starts_with('/') && (is_remote || is_executable(Path::new(id))))
        }),
        _ => true,
    }
}

fn project<'a>(id: &str, cx: &'a App) -> Result<&'a Project, ControlRefusal> {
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
            assert_eq!(write(&id, "iconTint", "3", cx), ControlReply::done());
            assert_eq!(
                write(&id, "defaultShell", "/bin/sh", cx),
                ControlReply::done()
            );
            assert_eq!(
                read(&id, Some("iconTint"), cx),
                ControlReply::output("3".to_owned())
            );
            for (key, value) in [
                ("preferredAgentID", "bogus"),
                ("defaultShell", "/no/such/shell"),
                ("autoStartAgent", "maybe"),
            ] {
                let refusal = write(&id, key, value, cx).refusal;
                let invalid = ControlRefusal::InvalidValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                };
                assert_eq!(refusal, Some(invalid));
            }
            assert_eq!(
                write(&id, "sharedHooks", "[]", cx).refusal,
                Some(no_setting("sharedHooks"))
            );
            assert_eq!(
                read("p-00000000", None, cx).refusal,
                Some(ControlRefusal::NoProject {
                    id: "p-00000000".to_owned()
                })
            );
        });
    }
}
