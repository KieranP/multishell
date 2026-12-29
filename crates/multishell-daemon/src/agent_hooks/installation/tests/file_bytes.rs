use std::os::unix::fs::symlink;

use super::*;
use crate::agent_hooks::catalogue::GEMINI;

#[test]
fn installing_keeps_every_number_in_the_file_as_the_user_wrote_it() {
    let (_directory, file) = scratch_settings_file("settings.json");
    fs::write(
        &file,
        r#"{"a": 1.0, "c": 0.1, "big": 12345678901234567890123, "e": 1e-7, "s": "1.0", "hooks": {}}"#,
    )
    .unwrap();

    CLAUDE.install(&file, HELPER).unwrap();
    let installed = fs::read_to_string(&file).unwrap();
    for kept in [
        r#""a" : 1.0"#,
        r#""c" : 0.1"#,
        r#""big" : 12345678901234567890123"#,
        r#""e" : 1e-7"#,
        r#""s" : "1.0""#,
    ] {
        assert!(installed.contains(kept), "{kept} in {installed}");
    }
    assert!(!installed.contains("\\u0001"));
    assert!(
        installed.contains("\"timeout\" : 5,") || installed.contains("\"timeout\" : 5\n"),
        "{installed}"
    );

    CLAUDE.remove(&file).unwrap();
    let removed = fs::read_to_string(&file).unwrap();
    assert!(
        removed.contains(r#""c" : 0.1"#) && removed.contains(r#""a" : 1.0"#),
        "{removed}"
    );
}

#[test]
fn a_number_that_is_not_json_or_a_file_that_is_not_utf8_is_still_refused() {
    let (_directory, file) = scratch_settings_file("settings.json");
    for literal in ["01", "1-2", "-", "1e", "1.e5", "+1", ".5", "1."] {
        let theirs = format!(r#"{{"a": {literal}, "hooks": {{}}}}"#);
        fs::write(&file, &theirs).unwrap();
        let error = CLAUDE.install(&file, HELPER).unwrap_err();
        assert!(
            matches!(error, AgentHookRefusal::NotPlainJson { .. }),
            "{literal}: {error:?}"
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), theirs, "{literal}");
    }

    let mut latin1 = br#"{"a": ""#.to_vec();
    latin1.push(0xE9);
    latin1.extend_from_slice(br#"", "hooks": {}}"#);
    fs::write(&file, &latin1).unwrap();
    let error = CLAUDE.install(&file, HELPER).unwrap_err();
    assert!(
        matches!(error, AgentHookRefusal::NotPlainJson { .. }),
        "{error:?}"
    );
    assert_eq!(fs::read(&file).unwrap(), latin1);
}

#[test]
fn a_file_opening_with_a_byte_order_mark_is_installed_into_and_written_back_without_it() {
    let (_directory, file) = scratch_settings_file("settings.json");
    let theirs = "\u{feff}{\"model\": \"opus\"}";
    fs::write(&file, theirs).unwrap();

    CLAUDE.install(&file, HELPER).unwrap();

    assert!(has_our_hook_under_every_event_in(&CLAUDE, &file));
    assert_eq!(hook_file::read(&file).unwrap()["model"], "opus");
    assert!(fs::read_to_string(&file).unwrap().starts_with('{'));
    assert_eq!(fs::read_to_string(backup_of(&file)).unwrap(), theirs);
}

#[test]
fn hooks_in_a_commented_file_opening_with_a_byte_order_mark_are_found() {
    let (_directory, file) = scratch_settings_file("settings.json");
    CLAUDE.install(&file, HELPER).unwrap();
    let installed = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("\u{feff}// by hand\n{installed}")).unwrap();

    let state = CLAUDE.install_state(&file, HELPER);
    assert_eq!(state, InstallState::Current);
}

#[test]
fn a_file_holding_a_byte_order_mark_alone_is_refused() {
    let (_directory, file) = scratch_settings_file("settings.json");
    fs::write(&file, "\u{feff}\n").unwrap();

    let error = CLAUDE.install(&file, HELPER).unwrap_err();
    assert!(
        matches!(error, AgentHookRefusal::NotPlainJson { .. }),
        "{error:?}"
    );
}

#[test]
fn a_file_that_is_not_an_object_is_refused_not_rewritten() {
    let (_directory, file) = scratch_settings_file("settings.json");
    fs::write(&file, "[1, 2, 3]").unwrap();

    let error = GEMINI.install(&file, HELPER).unwrap_err();
    assert!(
        matches!(error, AgentHookRefusal::NotAnObject { .. }),
        "{error:?}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "[1, 2, 3]");
    assert!(!has_our_hook_under_every_event_in(&GEMINI, &file));
}

#[test]
fn a_file_naming_a_key_twice_is_refused_rather_than_rewritten_with_one_copy() {
    let theirs_list = [
        r#"{"permissions": {"allow": []}, "a": "x,\"y", "permissions": {"allow": ["Bash"]}}"#,
        r#"{"model": "opus", "model": "sonnet"}"#,
    ];
    for theirs in theirs_list {
        let (_directory, file) = scratch_settings_file("settings.json");
        fs::write(&file, theirs).unwrap();
        let error = CLAUDE.install(&file, HELPER).unwrap_err();
        assert!(
            matches!(error, AgentHookRefusal::NotPlainJson { .. }),
            "{theirs}: {error:?}"
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    }
}

#[test]
fn the_same_key_in_two_objects_is_no_repeat() {
    let (_directory, file) = scratch_settings_file("settings.json");
    fs::write(
        &file,
        r#"{"a": {"type": "x"}, "b": [{"type": "y"}, {"type": "z"}], "hooks": {}}"#,
    )
    .unwrap();

    CLAUDE.install(&file, HELPER).unwrap();

    assert!(has_our_hook_under_every_event_in(&CLAUDE, &file));
}

#[test]
fn a_file_with_comments_is_refused_rather_than_rewritten_without_them() {
    let (_directory, file) = scratch_settings_file("settings.json");
    let commented =
        "{\n  // the model I use everywhere\n  \"theme\": \"Default\",\n  \"hooks\": {}\n}";
    fs::write(&file, commented).unwrap();

    let error = GEMINI.install(&file, HELPER).unwrap_err();
    assert!(
        matches!(error, AgentHookRefusal::NotPlainJson { .. }),
        "{error:?}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), commented);
    assert!(!has_our_hook_under_every_event_in(&GEMINI, &file));
    assert!(!backup_of(&file).exists());
}

#[test]
fn a_link_into_a_directory_not_yet_made_is_written_through_rather_than_replaced() {
    let directory = scratch_dir("hooks");
    let home = directory.path().join("home/.claude");
    fs::create_dir_all(&home).unwrap();
    let tracked = directory.path().join("dotfiles/claude/settings.json");
    let link = home.join("settings.json");
    symlink("../../dotfiles/claude/settings.json", &link).unwrap();

    CLAUDE.install(&link, HELPER).unwrap();

    assert_eq!(
        fs::read_link(&link).unwrap(),
        Path::new("../../dotfiles/claude/settings.json")
    );
    assert!(has_our_hook_under_every_event_in(&CLAUDE, &tracked));
}

#[test]
fn a_symlinked_settings_file_is_written_through_rather_than_replaced() {
    let directory = scratch_dir("hooks");
    let dotfiles = directory.path().join("dotfiles");
    let home = directory.path().join("home/.claude");
    fs::create_dir_all(&dotfiles).unwrap();
    fs::create_dir_all(&home).unwrap();
    let tracked = dotfiles.join("settings.json");
    fs::write(&tracked, r#"{ "model": "opus" }"#).unwrap();
    let link = home.join("settings.json");
    symlink(&tracked, &link).unwrap();

    CLAUDE.install(&link, HELPER).unwrap();

    assert_eq!(fs::read_link(&link).unwrap(), tracked);
    assert!(has_our_hook_under_every_event_in(&CLAUDE, &tracked));
    assert_eq!(hook_file::read(&tracked).unwrap()["model"], "opus");
    assert!(
        fs::read_to_string(backup_of(&link))
            .unwrap()
            .contains("opus")
    );
    assert!(!backup_of(&tracked).exists());

    CLAUDE.remove(&link).unwrap();
    assert!(fs::read_link(&link).is_ok());
    assert!(!has_our_hook_under_every_event_in(&CLAUDE, &tracked));
}
