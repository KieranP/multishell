use super::*;
use crate::agent_hooks::catalogue::ANTIGRAVITY;

const THEIRS: &str = r#"{"guard":{"enabled":true,"PreToolUse":[{"matcher":"run_command","hooks":[{"type":"command","command":"check"}]}]}}"#;

fn keys(settings: &Settings) -> Vec<&str> {
    settings.keys().map(String::as_str).collect()
}

#[test]
fn antigravity_gets_a_set_of_its_own_beside_the_users_and_remove_takes_only_that_set() {
    let (_directory, file) = scratch_settings_file("hooks.json");
    fs::write(&file, THEIRS).unwrap();

    ANTIGRAVITY.install(&file, HELPER).unwrap();
    let written = hook_file::read(&file).unwrap();
    assert_eq!(keys(&written), ["guard", "multishell"]);
    assert_eq!(written["multishell"]["enabled"], true);
    assert!(has_our_hook_under_every_event_in(&ANTIGRAVITY, &file));
    assert_eq!(
        ANTIGRAVITY.install_state(&file, HELPER),
        InstallState::Current
    );

    ANTIGRAVITY.remove(&file).unwrap();
    let left = hook_file::read(&file).unwrap();
    assert_eq!(keys(&left), ["guard"]);
    let original: Settings = serde_json::from_str(THEIRS).unwrap();
    assert_eq!(hook_file::render(&left), hook_file::render(&original));
}

#[test]
fn updating_antigravitys_set_keeps_it_switched_off_where_the_user_switched_it_off() {
    let (_directory, file) = scratch_settings_file("hooks.json");
    ANTIGRAVITY.install(&file, HELPER).unwrap();
    let mut written = hook_file::read(&file).unwrap();
    written["multishell"]["enabled"] = json!(false);
    hook_file::write(&written, &file).unwrap();

    ANTIGRAVITY.install(&file, HELPER).unwrap();
    assert_eq!(
        hook_file::read(&file).unwrap()["multishell"]["enabled"],
        false
    );
}

#[test]
fn a_refusal_names_the_set_it_could_not_read_not_hooks() {
    let (_directory, file) = scratch_settings_file("hooks.json");
    fs::write(&file, r#"{"multishell":{"Stop":"x"}}"#).unwrap();

    let error = ANTIGRAVITY.install(&file, HELPER).unwrap_err();
    assert!(
        matches!(
            &error,
            HookFileError::UnexpectedEntriesShape { section, event, .. }
                if section == "multishell" && event == "Stop"
        ),
        "{error:?}"
    );
}

#[test]
fn updating_a_set_whose_switch_is_null_switches_it_on() {
    let (_directory, file) = scratch_settings_file("hooks.json");
    fs::write(&file, r#"{"multishell":{"enabled":null}}"#).unwrap();

    ANTIGRAVITY.install(&file, HELPER).unwrap();
    assert_eq!(
        hook_file::read(&file).unwrap()["multishell"]["enabled"],
        true
    );
}
