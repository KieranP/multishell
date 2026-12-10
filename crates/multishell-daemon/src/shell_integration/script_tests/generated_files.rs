use std::fs;
use std::process::{Command, Stdio};

use multishell_test_support::scratch::scratch_dir;
use multishell_test_support::shells::{fish, is_installed};

use super::harness::{ZSH, scratch_environment};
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
