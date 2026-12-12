use super::*;
use crate::agent_hooks::catalogue::{CODEX, COPILOT, GEMINI, integrations};
use crate::agent_hooks::fixtures::{groups, retired_claude_hook_line};

/// What a build before the exit events' three-second timeout wrote.
fn stale_codex_settings() -> Settings {
    let mut settings = CODEX.adding(&Settings::new(), HELPER);
    settings["hooks"]["Interrupt"][0]["hooks"][0]["timeout"] = json!(5);
    settings
}

fn write_json(settings: &Settings, file: &Path) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, serde_json::to_vec(settings).unwrap()).unwrap();
}

#[test]
fn an_installation_reads_absent_then_current_then_stale() {
    let directory = scratch_dir("hooks");
    let ours = directory.path().join("hooks/multishell.json");
    let shared = directory.path().join(".codex/hooks.json");

    assert_eq!(COPILOT.install_state(&ours, HELPER), InstallState::Absent);
    COPILOT.install(&ours, HELPER).unwrap();
    assert_eq!(COPILOT.install_state(&ours, HELPER), InstallState::Current);
    fs::write(
        &ours,
        r#"{"version":1,"hooks":{"SubagentStart":[{"command":"multishell agent-hook"}]}}"#,
    )
    .unwrap();
    assert_eq!(COPILOT.install_state(&ours, HELPER), InstallState::Stale);

    assert_eq!(CODEX.install_state(&shared, HELPER), InstallState::Absent);
    write_json(&stale_codex_settings(), &shared);
    assert_eq!(CODEX.install_state(&shared, HELPER), InstallState::Stale);
    CODEX.install(&shared, HELPER).unwrap();
    assert_eq!(CODEX.install_state(&shared, HELPER), InstallState::Current);
}

#[test]
fn a_file_of_ours_an_older_build_wrote_or_the_user_edited_is_stale_until_update() {
    let directory = scratch_dir("hooks");
    let file = directory.path().join("hooks/multishell.json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(
        &file,
        r#"{"version":1,"hooks":{"Stop":[{"command":"multishell agent-hook","timeoutSec":9}]}}"#,
    )
    .unwrap();

    assert_eq!(COPILOT.install_state(&file, HELPER), InstallState::Stale);
    COPILOT.install(&file, HELPER).unwrap();
    assert_eq!(COPILOT.install_state(&file, HELPER), InstallState::Current);
}

#[test]
fn a_shared_file_missing_an_event_this_build_added_is_stale_not_absent() {
    let directory = scratch_dir("hooks");
    let file = directory.path().join(".claude/settings.json");
    let mut written = CLAUDE.adding(&Settings::new(), HELPER);
    written["hooks"]
        .as_object_mut()
        .unwrap()
        .remove("Notification");
    write_json(&written, &file);

    assert_eq!(CLAUDE.install_state(&file, HELPER), InstallState::Stale);
}

#[test]
fn a_shared_file_is_current_only_while_our_hooks_are_what_this_build_writes() {
    let current = CODEX.adding(&Settings::new(), HELPER);
    assert!(CODEX.is_current(&current, HELPER));
    assert!(!CODEX.is_current(&stale_codex_settings(), HELPER));

    let mut extra = current.clone();
    let stop = extra["hooks"]["Stop"].clone();
    extra["hooks"]
        .as_object_mut()
        .unwrap()
        .insert("Obsolete".to_owned(), stop);
    assert!(!CODEX.is_current(&extra, HELPER));
}

#[test]
fn installing_over_a_stale_install_replaces_ours_and_keeps_theirs() {
    let directory = scratch_dir("hooks");
    let file = directory.path().join(".codex/hooks.json");
    let mut stale = stale_codex_settings();
    stale["hooks"]["Stop"].as_array_mut().unwrap().insert(
        0,
        json!({"hooks": [{"type": "command", "command": "~/bin/theirs.sh"}]}),
    );
    write_json(&stale, &file);

    CODEX.install(&file, HELPER).unwrap();

    let written = hook_file::read(&file).unwrap();
    assert!(CODEX.is_current(&written, HELPER));
    let stop = written["hooks"]["Stop"].as_array().unwrap();
    assert_eq!(stop.len(), 2);
    assert_eq!(stop[0]["hooks"][0]["command"], "~/bin/theirs.sh");
}

#[test]
fn a_null_hooks_key_reads_absent_installs_current_and_removes_back_to_absent() {
    for agent in integrations().filter(|it| !it.is_ours_alone()) {
        let (_directory, file) = scratch_settings_file("settings.json");
        let original = r#"{"hooks":null,"model":"opus"}"#;
        fs::write(&file, original).unwrap();

        assert_eq!(
            agent.install_state(&file, HELPER),
            InstallState::Absent,
            "{}",
            agent.id
        );
        agent.remove(&file).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), original, "{}", agent.id);

        agent.install(&file, HELPER).unwrap();
        assert_eq!(
            agent.install_state(&file, HELPER),
            InstallState::Current,
            "{}",
            agent.id
        );

        agent.remove(&file).unwrap();
        assert_eq!(
            agent.install_state(&file, HELPER),
            InstallState::Absent,
            "{}",
            agent.id
        );
        assert_eq!(hook_file::read(&file).unwrap()["model"], "opus");
        agent.install(&file, HELPER).unwrap();
        assert_eq!(
            agent.install_state(&file, HELPER),
            InstallState::Current,
            "{}",
            agent.id
        );
    }
}

#[test]
fn a_settings_file_holding_only_the_retired_line_asks_for_update_which_replaces_it() {
    let (_directory, file) = scratch_settings_file("settings.json");
    let names: Vec<&str> = CLAUDE.events.iter().map(|it| it.name).collect();
    let mut written = Settings::new();
    written.insert(
        "hooks".to_owned(),
        groups(&names, &retired_claude_hook_line()),
    );
    write_json(&written, &file);

    assert_eq!(CLAUDE.install_state(&file, HELPER), InstallState::Stale);
    CLAUDE.install(&file, HELPER).unwrap();

    assert_eq!(CLAUDE.install_state(&file, HELPER), InstallState::Current);
    assert!(!fs::read_to_string(&file).unwrap().contains("claude-hook"));
}

#[test]
fn hooks_the_user_added_by_hand_to_a_settings_file_with_comments_read_as_installed() {
    let directory = scratch_dir("hooks");
    let file = directory.path().join(".gemini/settings.json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let rendered = hook_file::render(&GEMINI.adding(&Settings::new(), HELPER));
    fs::write(
        &file,
        format!("// mine, with a \"quote\" and /* a block */\n{rendered}"),
    )
    .unwrap();

    assert_eq!(GEMINI.install_state(&file, HELPER), InstallState::Current);
}
