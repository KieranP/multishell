//! How a session's shell is started so its integration reaches that session
//! only: zsh rides `ZDOTDIR`, bash `--init-file`, fish `-C`.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use multishell_core::integrations::shells::{any_shell_quoted, any_shell_quoted_line};
use multishell_subprocess::login_shell::{LOGIN_FLAG, command_line_invocation, program_name};

use super::IntegrationFiles;
use super::scripts::{USER_ZDOTDIR_VARIABLE, leading_path_statement};

const SCRIPT_START: &[u8; 2] = b"#!";

/// A shell's program, its name, arguments and the variables it adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ShellStart {
    pub(crate) program: PathBuf,
    pub(crate) argument_zero: OsString,
    pub(crate) arguments: Vec<String>,
    pub(crate) environment: Vec<(String, OsString)>,
}

/// Every shell starts as a login shell, as a terminal's does. bash reads no
/// `--init-file` as one, so it runs plain and the file reads the login chain.
pub(crate) fn shell_start(
    shell: &Path,
    files: Option<&IntegrationFiles>,
    inherited_zdotdir: Option<&OsStr>,
) -> ShellStart {
    let mut start = ShellStart {
        program: shell.to_owned(),
        argument_zero: login_argument_zero(shell),
        arguments: Vec::new(),
        environment: Vec::new(),
    };
    if is_script(shell) {
        shell.as_os_str().clone_into(&mut start.argument_zero);
        start.arguments.push(LOGIN_FLAG.to_owned());
    }
    let Some(files) = files else {
        return start;
    };
    match program_name(shell) {
        "zsh" => {
            start
                .environment
                .push(("ZDOTDIR".to_owned(), files.zsh_directory().into()));
            if let Some(user) = inherited_zdotdir.filter(|it| !it.is_empty()) {
                start
                    .environment
                    .push((USER_ZDOTDIR_VARIABLE.to_owned(), user.to_owned()));
            }
        }
        "bash" => {
            start.argument_zero = shell.as_os_str().to_owned();
            start.arguments = vec![
                "--init-file".to_owned(),
                files.bash_init().display().to_string(),
                "-i".to_owned(),
            ];
        }
        "fish" => {
            let path = files.fish_init().display().to_string();
            start.arguments.extend([
                "-C".to_owned(),
                format!("source {}", any_shell_quoted(&path)),
            ]);
        }
        _ => {}
    }
    start
}

/// `words` run through `shell` for its PATH, then `exec` hands the session to
/// `start`, so a tab's command leaves a shell with its integration behind it.
pub(crate) fn command_then_shell(words: &[String], shell: &Path, start: &ShellStart) -> ShellStart {
    if let Some(saved) = saved_with_hand_over(words) {
        return saved.handing_over_to(start);
    }
    let command_line = any_shell_quoted_line(words);
    // A newline, not `; `: a line ending in `&` or a comment would swallow the hand-over.
    through_login_shell(&format!("{command_line}\n{}", hand_over(start)), shell)
}

/// A tab's command as older state files hold it: whole, down to the shell it hands over to.
/// One saved now is its words alone.
struct SavedWithHandOver<'a> {
    program: &'a str,
    flags: &'a [String],
    command_line: &'a str,
}

fn saved_with_hand_over(words: &[String]) -> Option<SavedWithHandOver<'_>> {
    let (line, invocation) = words.split_last()?;
    let (program, flags) = invocation.split_first()?;
    let (command_line, shell) = line.rsplit_once("\nexec ")?;
    let starts_a_login_shell =
        shell.ends_with(" -l") || shell.contains(" -l -C ") || shell.contains(" --init-file ");
    (flags.last()? == "-c" && starts_a_login_shell).then_some(SavedWithHandOver {
        program,
        flags,
        command_line,
    })
}

impl SavedWithHandOver<'_> {
    fn handing_over_to(&self, start: &ShellStart) -> ShellStart {
        let mut arguments = self.flags.to_vec();
        arguments.push(format!("{}\n{}", self.command_line, hand_over(start)));
        ShellStart {
            program: self.program.into(),
            argument_zero: self.program.into(),
            arguments,
            environment: Vec::new(),
        }
    }
}

/// `line` read by `shell`, for the PATH the user's own startup files give it.
pub(super) fn through_login_shell(line: &str, shell: &Path) -> ShellStart {
    let (program, flags) = command_line_invocation(shell);
    let mut arguments: Vec<String> = flags.iter().map(|flag| (*flag).to_owned()).collect();
    arguments.push(format!("{}{line}", leading_path_line(&program, flags)));
    ShellStart {
        argument_zero: program.clone().into_os_string(),
        program,
        arguments,
        environment: Vec::new(),
    }
}

/// Empty where no login profile runs to move the helper's folder back.
fn leading_path_line(shell: &Path, flags: &[&str]) -> String {
    if flags.contains(&LOGIN_FLAG) {
        format!("{}\n", leading_path_statement(program_name(shell)))
    } else {
        String::new()
    }
}

/// Through `env`, since csh and tcsh take no `VAR=value` before a command.
pub(super) fn hand_over(start: &ShellStart) -> String {
    let mut words = vec!["exec".to_owned()];
    if !start.environment.is_empty() {
        words.push("env".to_owned());
        words.extend(
            start
                .environment
                .iter()
                .map(|(key, value)| format!("{key}={}", value.to_string_lossy())),
        );
    }
    words.push(start.program.display().to_string());
    if start.argument_zero.to_string_lossy().starts_with('-') {
        words.push(LOGIN_FLAG.to_owned());
    }
    words.extend(start.arguments.iter().cloned());
    any_shell_quoted_line(words)
}

/// A leading dash on the program's name is how every Unix shell is told it is
/// a login shell, as `login` and `exec -l` start one.
fn login_argument_zero(shell: &Path) -> OsString {
    let mut argument = OsString::from("-");
    argument.push(shell.file_name().unwrap_or(shell.as_os_str()));
    argument
}

/// The kernel hands a `#!` script's interpreter the script's path for its name, so a
/// leading dash is lost and only a flag the script passes on can say it is a login one.
fn is_script(shell: &Path) -> bool {
    let mut start = [0; SCRIPT_START.len()];
    let read = File::open(shell).and_then(|mut file| file.read_exact(&mut start));
    read.is_ok() && start == *SCRIPT_START
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::CommandExt as _;

    use multishell_core::integrations::editors::custom_editor_command_line;
    use multishell_test_support::scratch::{scratch_dir, write_script};
    use multishell_test_support::shells::{ScratchShell, bare_shell_environment, every_installed};

    use super::*;

    fn files() -> IntegrationFiles {
        IntegrationFiles::write("/x/multishell", None).unwrap()
    }

    #[test]
    fn a_login_shell_is_named_with_a_leading_dash() {
        assert_eq!(login_argument_zero(Path::new("/bin/zsh")), "-zsh");
        assert_eq!(
            login_argument_zero(Path::new("/opt/homebrew/bin/fish")),
            "-fish"
        );
    }

    #[test]
    fn zsh_is_pointed_at_our_startup_files_and_told_where_the_users_were() {
        let files = files();
        let start = shell_start(
            Path::new("/bin/zsh"),
            Some(&files),
            Some(OsStr::new("/u/z")),
        );
        assert_eq!(start.argument_zero, "-zsh");
        assert!(start.arguments.is_empty());
        assert_eq!(
            start.environment,
            [
                ("ZDOTDIR".to_owned(), files.zsh_directory().into()),
                ("MULTISHELL_USER_ZDOTDIR".to_owned(), "/u/z".into()),
            ]
        );
        let unset = shell_start(Path::new("/bin/zsh"), Some(&files), Some(OsStr::new("")));
        assert_eq!(unset.environment.len(), 1, "an empty ZDOTDIR is no user's");
    }

    #[test]
    fn bash_reads_our_init_file_as_an_interactive_shell_that_is_not_a_login_one() {
        let files = files();
        let start = shell_start(Path::new("/bin/bash"), Some(&files), None);
        assert_eq!(start.argument_zero, "/bin/bash");
        assert_eq!(
            start.arguments,
            [
                "--init-file".to_owned(),
                files.bash_init().display().to_string(),
                "-i".to_owned()
            ]
        );
        assert!(start.environment.is_empty());
    }

    #[test]
    fn a_login_fish_sources_our_file_once_its_own_config_has() {
        let files = files();
        let start = shell_start(Path::new("/usr/bin/fish"), Some(&files), None);
        assert_eq!(start.argument_zero, "-fish");
        assert_eq!(start.arguments[0], "-C");
        assert_eq!(
            start.arguments[1],
            format!(
                "source {}",
                any_shell_quoted(&files.fish_init().display().to_string())
            )
        );
    }

    #[test]
    fn a_shell_that_is_a_script_is_told_by_a_flag_that_it_is_a_login_one() {
        let files = files();
        let shells = scratch_dir("script-shells");
        let started = |name: &str, files: Option<&IntegrationFiles>| {
            let script = "printf '%s|' \"$@\"";
            let shell = write_script(script, &shells.path().join(name)).unwrap();
            let start = shell_start(&shell, files, None);
            let output = std::process::Command::new(&start.program)
                .arg0(&start.argument_zero)
                .args(&start.arguments)
                .output()
                .unwrap();
            String::from_utf8(output.stdout).unwrap()
        };

        assert_eq!(started("zsh", Some(&files)), "-l|");
        assert_eq!(started("zsh", None), "-l|");
        assert_eq!(started("nu", Some(&files)), "-l|");
        assert_eq!(started("bash", None), "-l|");
        assert!(started("fish", Some(&files)).starts_with("-l|-C|source "));
        assert!(started("bash", Some(&files)).starts_with("--init-file|"));
    }

    #[test]
    fn a_tab_command_runs_through_the_shell_then_hands_over_to_it_with_its_integration() {
        let files = files();
        let shells = scratch_dir("tab-shells");
        let zsh = write_script("exit 0", &shells.path().join("zsh")).unwrap();
        let words = ["npm".to_owned(), "run dev".to_owned()];

        let start = command_then_shell(&words, &zsh, &shell_start(&zsh, Some(&files), None));

        assert_eq!(start.program, zsh);
        assert_eq!(start.arguments[..3], ["-l", "-i", "-c"]);
        let zdotdir = any_shell_quoted(&format!("ZDOTDIR={}", files.zsh_directory().display()));
        assert_eq!(
            start.arguments[3],
            format!(
                "{}\nnpm 'run dev'\nexec env {zdotdir} {} -l",
                leading_path_statement("zsh"),
                any_shell_quoted(&zsh.display().to_string())
            )
        );
        assert!(start.environment.is_empty());
    }

    #[test]
    fn a_shell_that_refuses_the_login_flag_or_is_unknown_runs_the_command_as_it_can() {
        let words = ["true".to_owned()];
        let shells = scratch_dir("tab-shells");
        let [tcsh, nu] =
            ["tcsh", "nu"].map(|name| write_script("exit 0", &shells.path().join(name)).unwrap());

        let through_tcsh = command_then_shell(&words, &tcsh, &shell_start(&tcsh, None, None));
        let through_nu = command_then_shell(&words, &nu, &shell_start(&nu, None, None));

        assert_eq!(through_tcsh.program, tcsh);
        assert_eq!(through_tcsh.arguments[..2], ["-i", "-c"]);
        let tcsh = any_shell_quoted(&tcsh.display().to_string());
        assert_eq!(through_tcsh.arguments[2], format!("true\nexec {tcsh} -l"));
        assert_eq!(through_nu.program, Path::new("/bin/sh"));
        assert_eq!(through_nu.arguments[..1], ["-c"]);
    }

    fn output_of(start: &ShellStart, shell: &ScratchShell) -> std::process::Output {
        std::process::Command::new(&start.program)
            .args(&start.arguments)
            .env_clear()
            .envs(bare_shell_environment(shell.home()))
            .envs(shell.environment())
            .current_dir(shell.home())
            .output()
            .unwrap()
    }

    #[test]
    fn a_saved_editor_line_reads_its_files_path_as_written_under_every_shell() {
        let scratch = scratch_dir("editor line");
        let told = scratch.path().join("told");
        let script = format!("printf '%s|' \"$@\" > '{}'", told.display());
        let shim = write_script(&script, &scratch.path().join("editor")).unwrap();
        let file = r"/repo/a!b $(x) 'q' \n.rs";
        for path in every_installed() {
            let shell = ScratchShell::new(path);
            let typed = format!("'{}' 'on {{path}}' {{path}}", shim.display());
            let name = program_name(&shell.path);
            let line = custom_editor_command_line(&typed, "MULTISHELL_FILE_PATH", file, name);
            let words = ["eval".to_owned(), line.text_setting_its_values(name)];
            let nothing_after = ShellStart {
                program: PathBuf::from("/usr/bin/true"),
                argument_zero: "true".into(),
                arguments: Vec::new(),
                environment: Vec::new(),
            };
            let start = command_then_shell(&words, &shell.path, &nothing_after);

            let output = output_of(&start, &shell);

            assert_eq!(
                std::fs::read_to_string(&told).unwrap_or_default(),
                format!("on {file}|{file}|"),
                "{path}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            std::fs::remove_file(&told).unwrap();
        }
    }

    #[test]
    fn a_line_ending_in_a_semicolon_hands_over_with_the_folder_intact_under_every_shell() {
        let scratch = scratch_dir("hand over");
        let tells_folder = "printf '[%s]\\n' \"$ZDOTDIR\"";
        let next_shell = write_script(tells_folder, &scratch.path().join("zsh")).unwrap();
        let folder = scratch.path().join("a!b $c 'd'").display().to_string();
        let start = ShellStart {
            program: next_shell,
            argument_zero: "-zsh".into(),
            arguments: Vec::new(),
            environment: vec![("ZDOTDIR".to_owned(), folder.clone().into())],
        };
        let words = ["eval", "/usr/bin/printf '[agent]\\n';"].map(str::to_owned);
        for path in every_installed() {
            let shell = ScratchShell::new(path);
            let handed_over = command_then_shell(&words, &shell.path, &start);

            let output = output_of(&handed_over, &shell);

            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                format!("[agent]\n[{folder}]\n"),
                "{path}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    #[test]
    fn a_tab_command_saved_with_its_hand_over_leaves_one_shell_behind_it() {
        let scratch = scratch_dir("saved with hand over");
        let own_shell = write_script("echo own shell", &scratch.path().join("own")).unwrap();
        let start = ShellStart {
            program: own_shell,
            argument_zero: "own".into(),
            arguments: Vec::new(),
            environment: Vec::new(),
        };
        let saved = |shell: &str| {
            let line = format!("echo the editor\nexec {shell}");
            ["/usr/bin/env", "FILE=a", "/bin/sh", "-c", &line].map(str::to_owned)
        };
        for shell in [
            "env 'ZDOTDIR=/state/integration/zsh' /bin/echo saved -l",
            "/bin/echo saved --init-file /state/integration/bash/init.bash -i",
            "/bin/echo saved -l -C 'source /state/integration/fish/init.fish'",
        ] {
            let started = command_then_shell(&saved(shell), Path::new("/bin/sh"), &start);
            let output = std::process::Command::new(&started.program)
                .args(&started.arguments)
                .env("HOME", scratch.path())
                .env("HISTFILE", "")
                .output()
                .unwrap();

            let said = String::from_utf8_lossy(&output.stdout);
            assert_eq!(said, "the editor\nown shell\n", "{shell}");
        }
    }

    #[test]
    fn another_shell_or_no_integration_starts_a_plain_login_shell() {
        let files = files();
        for start in [
            shell_start(Path::new("/bin/tcsh"), Some(&files), Some(OsStr::new("/u"))),
            shell_start(Path::new("/bin/zsh"), None, Some(OsStr::new("/u"))),
            shell_start(Path::new("/bin/bash"), None, None),
        ] {
            assert!(start.argument_zero.to_string_lossy().starts_with('-'));
            assert!(start.arguments.is_empty());
            assert!(start.environment.is_empty());
        }
    }
}
