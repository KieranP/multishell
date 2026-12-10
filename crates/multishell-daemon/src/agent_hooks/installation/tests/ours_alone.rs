use std::collections::BTreeSet;

use super::*;
use crate::agent_hooks::catalogue::{COPILOT, OPENCODE};
use crate::agent_hooks::hook_line::is_our_hook;

const NOT_OURS: &str = r#"{"version":1,"hooks":{}}"#;

#[test]
fn copilot_gets_a_file_of_its_own_written_whole_and_deleted_to_remove_it() {
    let directory = scratch_dir("hooks");
    let file = directory.path().join("hooks/multishell.json");

    COPILOT.install(&file, HELPER).unwrap();
    let written: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(written["version"], 1);
    let hooks = written["hooks"].as_object().unwrap();
    assert_eq!(
        hooks.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        COPILOT
            .events
            .iter()
            .map(|it| it.name)
            .collect::<BTreeSet<_>>()
    );
    let stop = hooks["Stop"].as_array().unwrap();
    assert_eq!(stop.len(), 1);
    assert!(is_our_hook(stop[0]["command"].as_str().unwrap()));
    assert_eq!(stop[0]["timeoutSec"], 5);
    assert!(has_our_hook_under_every_event_in(&COPILOT, &file));

    COPILOT.remove(&file).unwrap();
    assert!(!file.exists());
    assert!(!has_our_hook_under_every_event_in(&COPILOT, &file));
}

#[test]
fn a_file_with_our_name_but_not_our_hooks_is_left_where_it_is() {
    let (_directory, file) = scratch_settings_file("multishell.json");
    fs::write(&file, NOT_OURS).unwrap();

    assert!(!has_our_hook_under_every_event_in(&COPILOT, &file));
    COPILOT.remove(&file).unwrap();
    assert!(file.exists());
}

#[test]
fn adding_over_a_file_with_our_name_but_not_ours_keeps_a_copy_of_it() {
    let (_directory, file) = scratch_settings_file("multishell.json");
    fs::write(&file, NOT_OURS).unwrap();

    COPILOT.install(&file, HELPER).unwrap();

    assert_eq!(fs::read_to_string(backup_of(&file)).unwrap(), NOT_OURS);
}

#[test]
fn updating_our_own_file_keeps_no_copy() {
    let (_directory, file) = scratch_settings_file("multishell.json");

    COPILOT.install(&file, HELPER).unwrap();
    COPILOT.install(&file, HELPER).unwrap();

    assert!(!backup_of(&file).exists());
}

#[test]
fn opencode_gets_a_plugin_that_calls_the_helper() {
    let directory = scratch_dir("hooks");
    let file = directory.path().join("plugin/multishell.js");

    OPENCODE.install(&file, HELPER).unwrap();
    let source = fs::read_to_string(&file).unwrap();
    assert!(
        source.contains("homedir() + \"/Library/Application Support/Multishell/bin/multishell\"")
    );
    assert!(source.contains("\"state\", state, \"--agent\", \"opencode\""));
    for state in ["running", "attention"] {
        assert!(
            source.contains(&format!("reportFor(id, \"{state}\"")),
            "{state}"
        );
    }
    for (end, state) in [
        ("succeeded", "done"),
        ("failed", "error"),
        ("stopped", "idle"),
    ] {
        assert!(source.contains(&format!("{end}: \"{state}\"")), "{end}");
        assert!(
            source.contains(&format!("runEnded(runEndStates.{end})")),
            "{end}"
        );
    }
    assert!(OPENCODE.our_file_contents(&file).is_some());
    assert!(OPENCODE.hooks_object(HELPER).is_empty());

    OPENCODE.remove(&file).unwrap();
    assert!(!file.exists());
}

#[test]
fn copilots_file_lists_its_notification_event_first_as_the_swift_build_wrote_it() {
    let snippet = COPILOT.snippet(HELPER);
    let notification = snippet.find("\"notification\" :").unwrap();
    let post_tool_use = snippet.find("\"PostToolUse\" :").unwrap();
    assert!(notification < post_tool_use, "{snippet}");
}
