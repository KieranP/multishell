//! `multishell config project`: a project's own settings read and written.

use gpui::App;
use multishell_core::integrations::agents::is_agent_choice;
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ProjectSettings;
use multishell_daemon::control::{ControlRefusal, ControlReply, ProjectControlId};
use serde_json::Value;

use super::json_reply;
use super::lookups::{invalid_value, named_project, no_setting};
use crate::settings::is_shell_choice;
use crate::workspace_state::change;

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
    Ok(())
}

fn named_settings(
    id: &ProjectControlId,
    key: Option<&str>,
    cx: &App,
) -> Result<Value, ControlRefusal> {
    let mut named = named_project(id, cx)?.settings.named_settings();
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
    let project = named_project(id, cx)?;
    if !ProjectSettings::is_settable_key(key) {
        return Err(no_setting(key));
    }
    project
        .settings
        .with_named_setting(key, value)
        .filter(|settings| is_picker_choice(key, settings, project.host.is_some()))
        .map(|settings| (project.id().clone(), settings))
        .ok_or_else(|| invalid_value(key, value))
}

/// The settings keep any agent or shell text; the pickers offer fewer. A
/// shell on another host cannot be looked at from here.
fn is_picker_choice(key: &str, settings: &ProjectSettings, is_remote: bool) -> bool {
    match key {
        "preferredAgentID" => settings
            .preferred_agent_id
            .as_deref()
            .is_none_or(is_agent_choice),
        "defaultShell" => settings
            .preferred_shell_id
            .as_deref()
            .is_none_or(|id| is_shell_choice(id, is_remote)),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::{Context, IntoElement, Render, TestAppContext, Window, div};
    use multishell_daemon::control::control_id;

    use super::*;
    use crate::workspace_state::{empty_store_for_test, set_store_for_test};

    const REPOSITORY: &str = "/repos/acme";

    fn scratch() -> (tempfile::TempDir, TestAppContext) {
        let (folder, mut store) = empty_store_for_test();
        store.add_project(Path::new(REPOSITORY), None);
        let cx = TestAppContext::single();
        cx.update(|cx| set_store_for_test(store, cx));
        (folder, cx)
    }

    struct DrawCounter(usize);

    impl Render for DrawCounter {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0 += 1;
            div()
        }
    }

    #[test]
    fn a_setting_written_redraws_a_window_once_and_a_refused_one_not_at_all() {
        let (_folder, mut cx) = scratch();
        let id = control_id::project(REPOSITORY);
        let window = cx.add_window(|_, _| DrawCounter(0));
        cx.run_until_parked();
        let draws_over = |value: &str| {
            let draws = || window.read_with(&cx, |counter, _| counter.0).unwrap();
            let before = draws();
            let written = cx.update(|cx| write(&id, "iconTint", value, cx));
            cx.run_until_parked();
            (written.is_ok(), draws() - before)
        };

        assert_eq!(draws_over("3"), (true, 1));
        assert_eq!(draws_over("no tint"), (false, 0));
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
