use std::fs;
use std::process::{Command, Stdio};

use multishell_test_support::scratch::{scratch_dir, write_script};
use multishell_test_support::shells::{fish, is_installed};

use super::harness::{
    Integration, Terminal, ZSH, bashes, in_pane, in_session, scratch_environment,
};
use crate::shell_integration::IntegrationFiles;
use crate::shell_integration::scripts::{bash_init, fish_init, zsh_files};

const HELPER: &str = "/x/multishell";

#[test]
fn every_generated_file_parses_in_its_shell() {
    let directory = scratch_dir("syntax");
    let mut files: Vec<(&str, String)> = zsh_files(HELPER)
        .into_iter()
        .map(|(_, text)| (ZSH, text))
        .collect();
    files.push(("/bin/bash", bash_init(HELPER)));
    files.extend(fish().map(|fish| (fish, fish_init(HELPER))));
    for (index, (shell, text)) in files.into_iter().enumerate() {
        if !is_installed(shell) {
            continue;
        }
        let file = directory.path().join(format!("file{index}"));
        fs::write(&file, &text).unwrap();
        let output = Command::new(shell)
            .arg("-n")
            .arg(&file)
            .env_clear()
            .envs(scratch_environment(directory.path()))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{shell} -n: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn a_helper_path_holding_shell_characters_is_the_one_each_shell_keeps() {
    let scratch = scratch_dir("helper-path");
    let folder = scratch.path().join("a$b `c` \"d\" \\e 'f' g!");
    fs::create_dir_all(&folder).unwrap();
    let helper = write_script("exit 0", &folder.join("multishell")).unwrap();
    let helper_text = helper.display().to_string();
    let integration = Integration::with_helper(&helper_text);
    let input = "printf '<%s>\\n' \"$_multishell_bin\"\nexit\n";
    let shells = std::iter::once(ZSH)
        .chain(bashes())
        .chain(fish())
        .filter(|shell| is_installed(shell));
    for shell in shells {
        let environment = in_session(
            in_pane(integration.environment(Terminal::NotGhostty), "helper-path"),
            &integration.home().join("no-socket"),
        );
        let output = integration.interactive_output(shell, environment, input);
        assert!(
            output.contains(&format!("<{helper_text}>")),
            "{shell}: {output:?}"
        );
    }
}

#[test]
fn the_files_written_are_the_scripts_generated_for_the_helper_given() {
    let files = IntegrationFiles::write(HELPER, None).unwrap();
    let mut written: Vec<String> = fs::read_dir(files.zsh_directory())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    written.sort();
    assert_eq!(written, [".zprofile", ".zshenv", ".zshrc"]);
    for (name, text) in zsh_files(HELPER) {
        let on_disk = fs::read_to_string(files.zsh_directory().join(name)).unwrap();
        assert_eq!(on_disk, text, "{name}");
    }
    assert_eq!(
        fs::read_to_string(files.bash_init()).unwrap(),
        bash_init(HELPER)
    );
    assert_eq!(
        fs::read_to_string(files.fish_init()).unwrap(),
        fish_init(HELPER)
    );
}
