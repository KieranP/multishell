mod file_bytes;
mod install_state;
mod named_set;
mod ours_alone;

use std::path::PathBuf;

use multishell_test_support::scratch::scratch_dir;
use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::agent_hooks::catalogue::CLAUDE;
use crate::agent_hooks::event::AgentHookEvent;
use crate::agent_hooks::fixtures::{HELPER, has_our_hook_under_every_event_in, settings};
use crate::agent_hooks::integration::Format;

/// Where a settings file would go, alone in a scratch directory.
fn scratch_settings_file(name: &str) -> (TempDir, PathBuf) {
    let directory = scratch_dir("hooks");
    let file = directory.path().join(name);
    (directory, file)
}

fn backup_of(file: &Path) -> PathBuf {
    let mut backup = file.as_os_str().to_owned();
    backup.push(".before-multishell");
    PathBuf::from(backup)
}

#[test]
fn removing_nothing_leaves_the_file_and_makes_no_backup() {
    let (directory, file) = scratch_settings_file("settings.json");
    let theirs =
        r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo bye"}]}]},"z":1}"#;
    fs::write(&file, theirs).unwrap();

    CLAUDE.remove(&file).unwrap();

    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    let beside: Vec<_> = fs::read_dir(directory.path())
        .unwrap()
        .map(|it| it.unwrap().file_name())
        .collect();
    assert_eq!(beside, ["settings.json"]);
}

#[test]
fn remove_takes_back_a_half_written_install() {
    let (_directory, file) = scratch_settings_file("settings.json");
    let half = CLAUDE.adding(&Settings::new(), HELPER);
    let stop = half["hooks"]["Stop"].clone();
    hook_file::write(&settings(json!({"hooks": {"Stop": stop}})), &file).unwrap();
    assert!(!has_our_hook_under_every_event_in(&CLAUDE, &file));

    CLAUDE.remove(&file).unwrap();
    assert!(!hook_file::read(&file).unwrap().contains_key("hooks"));
}

#[test]
fn installing_refuses_a_file_whose_entries_it_cannot_read() {
    let (_directory, file) = scratch_settings_file("settings.json");
    let original = r#"{"hooks":{"Stop":"echo done"}}"#;
    fs::write(&file, original).unwrap();

    let error = CLAUDE.install(&file, HELPER).unwrap_err();
    assert!(
        matches!(&error, HookFileError::UnexpectedEntriesShape { event, .. } if event == "Stop"),
        "{error:?}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
    assert!(!has_our_hook_under_every_event_in(&CLAUDE, &file));
    assert_eq!(
        CLAUDE.events_of_unexpected_shape(&hook_file::read(&file).unwrap()),
        ["Stop"]
    );
}

#[test]
fn adding_over_an_older_install_fills_only_what_is_missing() {
    let (_directory, file) = scratch_settings_file("settings.json");
    let events: Vec<AgentHookEvent> = CLAUDE
        .events
        .iter()
        .filter(|it| it.subagent_phase.is_none())
        .copied()
        .collect();
    let before_counting_events = AgentHookIntegration::new(
        "claude",
        ".claude/settings.json",
        Box::leak(events.into_boxed_slice()),
        Format::UserSettingsFile {
            timeout_is_in_milliseconds: false,
        },
    );
    before_counting_events.install(&file, HELPER).unwrap();
    assert!(has_our_hook_under_every_event_in(
        &before_counting_events,
        &file
    ));
    assert!(!has_our_hook_under_every_event_in(&CLAUDE, &file));

    CLAUDE.install(&file, HELPER).unwrap();

    assert!(has_our_hook_under_every_event_in(&CLAUDE, &file));
    let written = hook_file::read(&file).unwrap();
    for event in CLAUDE.events {
        assert_eq!(
            written["hooks"][event.name].as_array().unwrap().len(),
            1,
            "{}",
            event.name
        );
    }
}

#[test]
fn installing_refuses_a_file_whose_hooks_are_not_an_object() {
    let (_directory, file) = scratch_settings_file("settings.json");
    let original = r#"{"hooks":["Stop"]}"#;
    fs::write(&file, original).unwrap();

    let error = CLAUDE.install(&file, HELPER).unwrap_err();
    assert!(
        matches!(error, HookFileError::UnexpectedSectionShape { .. }),
        "{error:?}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
    assert!(!has_our_hook_under_every_event_in(&CLAUDE, &file));
}

#[test]
fn installing_into_a_file_creates_it_keeps_a_backup_and_is_idempotent() {
    let directory = scratch_dir("hooks");
    let file = directory.path().join(".claude/settings.json");
    let backup = backup_of(&file);

    assert!(!has_our_hook_under_every_event_in(&CLAUDE, &file));
    CLAUDE.install(&file, HELPER).unwrap();
    assert!(has_our_hook_under_every_event_in(&CLAUDE, &file));
    assert!(!backup.exists());

    fs::write(&file, r#"{ "model": "opus", "hooks": {} }"#).unwrap();
    CLAUDE.install(&file, HELPER).unwrap();
    assert!(
        fs::read_to_string(&backup)
            .unwrap()
            .contains("\"model\": \"opus\"")
    );
    let written = hook_file::read(&file).unwrap();
    assert_eq!(written["model"], "opus");
    assert!(has_our_hook_under_every_event_in(&CLAUDE, &file));

    CLAUDE.install(&file, HELPER).unwrap();
    assert!(
        fs::read_to_string(&backup)
            .unwrap()
            .contains("\"hooks\": {}")
    );

    CLAUDE.remove(&file).unwrap();
    assert!(!has_our_hook_under_every_event_in(&CLAUDE, &file));
    assert_eq!(hook_file::read(&file).unwrap()["model"], "opus");
}
