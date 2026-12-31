//! Whether Gemini starts a turn of its own when a background shell ends, which
//! only two settings together make it do; see docs/design/agents/background-work.md.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use multishell_core::shared::text::without_byte_order_mark;
use serde_json::{Map, Value};

use super::gemini_trusted_folders::GeminiTrustedFolders;
use crate::agent_hooks::integration::{home_directory, non_empty_variable};
use crate::agent_hooks::json::comments::without_comments;
use crate::agent_hooks::json::object_of;

/// The completion behaviours Gemini reads as a turn a shell's end starts.
const WAKING_COMPLETION_BEHAVIORS: [&str; 2] = ["inject", "notify"];

type Settings = Map<String, Value>;

pub(crate) fn wakes_for_background_shells(
    environment: &HashMap<String, String>,
    directory: Option<&str>,
) -> bool {
    let mut steering = false;
    let mut completion = "silent".to_owned();
    // Gemini's merge order, the last word winning.
    for settings in layers_in_merge_order(environment, directory) {
        let object = |value: Option<&Value>, key: &str| value?.as_object()?.get(key).cloned();
        if let Some(Value::Bool(value)) = object(settings.get("experimental"), "modelSteering") {
            steering = value;
        }
        let shell = object(settings.get("tools"), "shell");
        if let Some(Value::String(value)) = object(shell.as_ref(), "backgroundCompletionBehavior") {
            completion = value;
        }
    }
    steering && WAKING_COMPLETION_BEHAVIORS.contains(&completion.as_str())
}

/// As Gemini's docs/reference/configuration.md names them.
fn default_system_settings(system: &str) -> &'static str {
    match system {
        "macos" => "/Library/Application Support/GeminiCli/settings.json",
        _ => "/etc/gemini-cli/settings.json",
    }
}

/// System defaults, user, project, system; the project's only where Gemini
/// trusts it.
fn layers_in_merge_order(
    environment: &HashMap<String, String>,
    directory: Option<&str>,
) -> Vec<Settings> {
    // Gemini tests each path variable for truth, so an empty one is unset.
    let system_file = PathBuf::from(
        non_empty_variable(environment, "GEMINI_CLI_SYSTEM_SETTINGS_PATH")
            .unwrap_or(default_system_settings(std::env::consts::OS)),
    );
    let defaults_file = non_empty_variable(environment, "GEMINI_CLI_SYSTEM_DEFAULTS_PATH")
        .map_or_else(
            || system_file.with_file_name("system-defaults.json"),
            PathBuf::from,
        );
    let defaults = read(&defaults_file);
    let user = read(&gemini_directory(environment).join("settings.json"));
    let system = read(&system_file);
    let outside: Vec<&Settings> = [&defaults, &user, &system].into_iter().flatten().collect();
    let project = directory
        .filter(|directory| is_trusted(directory, environment, &outside))
        .and_then(|directory| read(&Path::new(directory).join(".gemini/settings.json")));
    [defaults, user, project, system]
        .into_iter()
        .flatten()
        .collect()
}

/// An empty `HOME` is Gemini's cue for the temporary directory, unlike the
/// hooks' own fallback to the account's home.
fn gemini_directory(environment: &HashMap<String, String>) -> PathBuf {
    let base = match non_empty_variable(environment, "GEMINI_CLI_HOME") {
        Some(home) => PathBuf::from(home),
        None => match environment.get("HOME") {
            Some(home) if home.is_empty() => PathBuf::from(node_temporary_directory(environment)),
            _ => home_directory(environment),
        },
    };
    base.join(".gemini")
}

/// Node's `os.tmpdir()`: the first set of three variables, its trailing slash
/// dropped, else `/tmp`.
fn node_temporary_directory(environment: &HashMap<String, String>) -> String {
    let Some(directory) = ["TMPDIR", "TMP", "TEMP"]
        .into_iter()
        .find_map(|name| non_empty_variable(environment, name))
    else {
        return "/tmp".to_owned();
    };
    match directory.strip_suffix('/') {
        Some(trimmed) if !trimmed.is_empty() => trimmed.to_owned(),
        _ => directory.to_owned(),
    }
}

/// Gemini's own rule: a refusal in the environment, then the folder rules.
fn is_trusted(
    directory: &str,
    environment: &HashMap<String, String>,
    settings: &[&Settings],
) -> bool {
    let named = |name: &str| environment.get(name).map(String::as_str);
    // Checked first, as Gemini 0.66's checkPathTrust does: a refusal outranks every rule.
    if named("GEMINI_RESTRICTED_MODE") == Some("true")
        || named("GEMINI_CLI_TRUST_WORKSPACE") == Some("false")
    {
        return false;
    }
    if named("GEMINI_CLI_TRUST_WORKSPACE") == Some("true") {
        return true;
    }
    let is_enabled = settings.iter().fold(true, |enabled, file| {
        file.get("security")
            .and_then(|security| security.get("folderTrust"))
            .and_then(|trust| trust.get("enabled"))
            .and_then(Value::as_bool)
            .unwrap_or(enabled)
    });
    if !is_enabled {
        return true;
    }
    let rules_file = non_empty_variable(environment, "GEMINI_CLI_TRUSTED_FOLDERS_PATH")
        .map_or_else(
            || gemini_directory(environment).join("trustedFolders.json"),
            PathBuf::from,
        );
    std::fs::read_to_string(rules_file)
        .ok()
        .and_then(|text| GeminiTrustedFolders::parse(without_byte_order_mark(&text)))
        .is_some_and(|rules| rules.trusts(directory))
}

/// Gemini reads its settings with comments allowed, a key named twice taking
/// its last value, as `serde_json` keeps it.
fn read(file: &Path) -> Option<Settings> {
    let text = std::fs::read_to_string(file).ok()?;
    object_of(serde_json::from_str(&without_comments(without_byte_order_mark(&text))).ok()?)
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;
    use tempfile::TempDir;

    use super::*;

    const STEERING: &str = r#"{"experimental":{"modelSteering":true}}"#;
    const INJECTING: &str = r#"{"tools":{"shell":{"backgroundCompletionBehavior":"inject"}}}"#;

    struct Files {
        root: TempDir,
    }

    impl Files {
        fn new() -> Files {
            Files {
                root: scratch_dir("gemini-settings"),
            }
        }

        fn home(&self) -> PathBuf {
            self.root.path().join("home")
        }

        fn workspace(&self) -> PathBuf {
            self.root.path().join("repo")
        }

        fn system(&self) -> PathBuf {
            self.root.path().join("system/settings.json")
        }

        fn defaults(&self) -> PathBuf {
            self.root.path().join("system/system-defaults.json")
        }

        fn environment(&self) -> HashMap<String, String> {
            HashMap::from([
                ("GEMINI_CLI_HOME".to_owned(), text(&self.home())),
                (
                    "GEMINI_CLI_SYSTEM_SETTINGS_PATH".to_owned(),
                    text(&self.system()),
                ),
            ])
        }

        fn wakes_in(&self, environment: &HashMap<String, String>) -> bool {
            wakes_for_background_shells(environment, Some(&text(&self.workspace())))
        }

        fn wakes(&self) -> bool {
            self.wakes_in(&self.environment())
        }

        fn write(&self, text: &str, file: &Path) {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }

        fn user(&self, text: &str) {
            self.write(text, &self.home().join(".gemini/settings.json"));
        }

        fn project(&self, text: &str) {
            self.write(text, &self.workspace().join(".gemini/settings.json"));
        }

        fn trust(&self, rules: &[(&Path, &str)]) {
            let rules: Map<String, Value> = rules
                .iter()
                .map(|(path, level)| (text(path), Value::String((*level).to_owned())))
                .collect();
            self.write(&Value::Object(rules).to_string(), &self.rules_file());
        }

        fn rules_file(&self) -> PathBuf {
            self.home().join(".gemini/trustedFolders.json")
        }
    }

    fn text(path: &Path) -> String {
        path.display().to_string()
    }

    fn steering_and(behavior: &str) -> String {
        format!(
            r#"{{"experimental":{{"modelSteering":true}},"tools":{{"shell":{{"backgroundCompletionBehavior":"{behavior}"}}}}}}"#
        )
    }

    #[test]
    fn an_empty_home_reads_the_user_settings_under_the_temporary_directory() {
        for variable in ["TMPDIR", "TMP", "TEMP"] {
            let files = Files::new();
            let temporary = files.root.path().join("temporary");
            files.write(
                &steering_and("inject"),
                &temporary.join(".gemini/settings.json"),
            );
            let environment = HashMap::from([
                ("HOME".to_owned(), String::new()),
                (variable.to_owned(), format!("{}/", text(&temporary))),
                (
                    "GEMINI_CLI_SYSTEM_SETTINGS_PATH".to_owned(),
                    text(&files.system()),
                ),
            ]);
            assert!(files.wakes_in(&environment), "{variable}");
        }
    }

    #[test]
    fn a_key_repeated_in_the_settings_is_read_as_gemini_reads_it_the_last_winning() {
        let files = Files::new();
        files.user(
            r#"{"experimental":{"modelSteering":false},"experimental":{"modelSteering":true},"tools":{"shell":{"backgroundCompletionBehavior":"inject"}}}"#,
        );
        assert!(files.wakes());
        files.user(
            r#"{"experimental":{"modelSteering":true},"experimental":{"modelSteering":false},"tools":{"shell":{"backgroundCompletionBehavior":"inject"}}}"#,
        );
        assert!(!files.wakes());
    }

    #[test]
    fn settings_and_trust_rules_opening_with_a_byte_order_mark_are_read() {
        let files = Files::new();
        files.user(&format!("\u{feff}{STEERING}"));
        files.project(&format!("\u{feff}{INJECTING}"));
        assert!(!files.wakes());
        let rules = format!(
            "\u{feff}{{\"{}\": \"TRUST_FOLDER\"}}",
            text(&files.workspace())
        );
        files.write(&rules, &files.rules_file());
        assert!(files.wakes());
    }

    #[test]
    fn the_system_settings_are_where_gemini_documents_them_on_each_system() {
        assert_eq!(
            default_system_settings("macos"),
            "/Library/Application Support/GeminiCli/settings.json"
        );
        assert_eq!(
            default_system_settings("linux"),
            "/etc/gemini-cli/settings.json"
        );
    }

    #[test]
    fn with_no_settings_a_shells_end_wakes_nothing() {
        assert!(!Files::new().wakes());
    }

    #[test]
    fn steering_and_an_injecting_or_notifying_shell_both_are_needed() {
        let files = Files::new();
        files.user(STEERING);
        assert!(!files.wakes());
        for behavior in ["notify", "inject"] {
            files.user(&steering_and(behavior));
            assert!(files.wakes(), "{behavior}");
            files.user(&format!(
                r#"{{"tools":{{"shell":{{"backgroundCompletionBehavior":"{behavior}"}}}}}}"#
            ));
            assert!(!files.wakes(), "{behavior} without steering");
        }
    }

    #[test]
    fn the_project_fills_what_the_user_left_and_the_system_file_has_the_last_word() {
        let files = Files::new();
        files.user(STEERING);
        files.project(INJECTING);
        files.trust(&[(&files.workspace(), "TRUST_FOLDER")]);
        assert!(files.wakes());
        files.write(
            r#"{"experimental":{"modelSteering":false}}"#,
            &files.system(),
        );
        assert!(!files.wakes());
    }

    #[test]
    fn a_folder_named_twice_in_the_trust_rules_takes_its_last_level() {
        let files = Files::new();
        files.user(STEERING);
        files.project(INJECTING);
        let folder = text(&files.workspace());
        files.write(
            &format!(r#"{{"{folder}":"DO_NOT_TRUST","{folder}":"TRUST_FOLDER"}}"#),
            &files.rules_file(),
        );
        assert!(files.wakes());
        files.write(
            &format!(r#"{{"{folder}":"TRUST_FOLDER","{folder}":"DO_NOT_TRUST"}}"#),
            &files.rules_file(),
        );
        assert!(!files.wakes());
    }

    #[test]
    fn an_untrusted_projects_settings_are_not_read_as_gemini_does_not() {
        let files = Files::new();
        files.user(STEERING);
        files.project(INJECTING);
        assert!(!files.wakes());
        files.trust(&[(files.root.path(), "DO_NOT_TRUST")]);
        assert!(!files.wakes());
    }

    #[test]
    fn the_longest_rule_decides_and_trust_parent_covers_the_rules_parent() {
        let files = Files::new();
        files.user(STEERING);
        files.project(INJECTING);
        let sibling = files.root.path().join("o");
        files.trust(&[(&sibling, "TRUST_PARENT")]);
        assert!(files.wakes());
        files.trust(&[
            (&sibling, "TRUST_PARENT"),
            (&files.workspace(), "DO_NOT_TRUST"),
        ]);
        assert!(!files.wakes());
    }

    #[test]
    fn a_rule_whose_name_starts_the_folders_name_does_not_cover_it() {
        let files = Files::new();
        files.user(STEERING);
        files.project(INJECTING);
        let workspace = text(&files.workspace());
        let start = PathBuf::from(&workspace[..workspace.len() - 1]);
        files.trust(&[(&start, "TRUST_FOLDER")]);
        assert!(!files.wakes());
    }

    #[test]
    fn with_folder_trust_off_every_project_is_trusted() {
        let files = Files::new();
        files.user(
            r#"{"experimental":{"modelSteering":true},"security":{"folderTrust":{"enabled":false}}}"#,
        );
        files.project(INJECTING);
        assert!(files.wakes());
    }

    #[test]
    fn an_environment_refusing_trust_outranks_every_rule() {
        let refusals: [&[(&str, &str)]; 3] = [
            &[("GEMINI_RESTRICTED_MODE", "true")],
            &[("GEMINI_CLI_TRUST_WORKSPACE", "false")],
            &[
                ("GEMINI_RESTRICTED_MODE", "true"),
                ("GEMINI_CLI_TRUST_WORKSPACE", "true"),
            ],
        ];
        for refusal in refusals {
            let files = Files::new();
            files.user(STEERING);
            files.project(INJECTING);
            files.trust(&[(&files.workspace(), "TRUST_FOLDER")]);
            let mut environment = files.environment();
            for (key, value) in refusal {
                environment.insert((*key).to_owned(), (*value).to_owned());
            }
            assert!(!files.wakes_in(&environment), "{refusal:?}");
        }
    }

    #[test]
    fn the_longest_rule_is_counted_in_utf16_units_as_gemini_counts_it() {
        let files = Files::new();
        files.user(STEERING);
        files.project(INJECTING);
        for (sibling, is_the_longer) in [("😀😀😀😀", true), ("€€€", false)] {
            files.trust(&[
                (&files.workspace(), "DO_NOT_TRUST"),
                (&files.root.path().join(sibling), "TRUST_PARENT"),
            ]);
            assert_eq!(files.wakes(), is_the_longer, "{sibling}");
        }
    }

    #[test]
    fn of_two_rules_the_same_length_the_first_in_the_file_decides() {
        let files = Files::new();
        files.user(STEERING);
        files.project(INJECTING);
        let sibling = text(&files.root.path().join("abcd"));
        let workspace = text(&files.workspace());
        files.write(
            &format!(r#"{{"{sibling}": "TRUST_PARENT", "{workspace}": "DO_NOT_TRUST"}}"#),
            &files.rules_file(),
        );
        assert!(files.wakes());
    }

    #[test]
    fn two_spellings_of_one_folder_are_one_rule_the_later_value_winning() {
        let files = Files::new();
        files.user(STEERING);
        files.project(INJECTING);
        let folder = text(&files.workspace());
        files.write(
            &format!(r#"{{"{folder}/": "DO_NOT_TRUST", "{folder}": "TRUST_FOLDER"}}"#),
            &files.rules_file(),
        );
        assert!(files.wakes());
    }

    #[test]
    fn an_empty_trusted_folders_path_falls_back_to_the_default_as_gemini_does() {
        let files = Files::new();
        files.user(STEERING);
        files.project(INJECTING);
        files.trust(&[(&files.workspace(), "TRUST_FOLDER")]);
        let mut environment = files.environment();
        environment.insert("GEMINI_CLI_TRUSTED_FOLDERS_PATH".to_owned(), String::new());
        assert!(files.wakes_in(&environment));
    }

    #[test]
    fn an_empty_system_defaults_path_falls_back_to_the_default_as_gemini_does() {
        let files = Files::new();
        files.write(STEERING, &files.defaults());
        files.user(INJECTING);
        let mut environment = files.environment();
        environment.insert("GEMINI_CLI_SYSTEM_DEFAULTS_PATH".to_owned(), String::new());
        assert!(files.wakes_in(&environment));
    }

    #[test]
    fn the_system_defaults_beside_the_system_file_are_the_first_layer() {
        let files = Files::new();
        files.write(STEERING, &files.defaults());
        files.user(INJECTING);
        assert!(files.wakes());
        files.user(
            r#"{"experimental":{"modelSteering":false},"tools":{"shell":{"backgroundCompletionBehavior":"inject"}}}"#,
        );
        assert!(!files.wakes());
    }

    #[test]
    fn comments_are_read_past_and_a_slash_inside_a_string_is_kept() {
        let files = Files::new();
        files.user(
            "{\n  // Steering lets a finished shell start a turn.\n  \
             \"experimental\": { \"modelSteering\": true }, /* and this */\n  \
             \"context\": { \"fileName\": \"http://example.com//x\" },\n  \
             \"tools\": { \"shell\": { \"backgroundCompletionBehavior\": \"inject\" } }\n}\n",
        );
        assert!(files.wakes());
    }
}
