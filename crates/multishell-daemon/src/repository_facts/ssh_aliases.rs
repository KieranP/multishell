//! The host each ssh alias stands for, asked of `ssh -G` as `gh` asks it and
//! no oftener. See docs/develop/services.md.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use multishell_subprocess::bounded_run::{BoundedEnd, OUTPUT_KEPT};
use multishell_subprocess::executable::find_executable;
use multishell_subprocess::program_output::OutputTo;

use super::github_candidates::GITHUB_HOST;
use crate::blocking_work::on_blocking_thread;
use crate::login_environment::{LoginEnvironment, ToolRun, run_tool};

/// GitHub's own name for ssh over the HTTPS port.
const GITHUB_OVER_HTTPS_PORT: &str = "ssh.github.com";
/// Past it a `Match exec` of the user's own hangs, and the alias stands for itself.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);

pub(super) struct SshAliases<'a> {
    environment: &'a LoginEnvironment,
    folder: &'a Path,
    /// By the alias in lower case.
    known: HashMap<String, String>,
}

impl<'a> SshAliases<'a> {
    pub(super) fn new(environment: &'a LoginEnvironment, folder: &'a Path) -> SshAliases<'a> {
        SshAliases {
            environment,
            folder,
            known: HashMap::new(),
        }
    }

    /// `alias` itself where ssh is not installed or says nothing of it.
    pub(super) async fn host_of(&mut self, alias: &str) -> String {
        let key = alias.to_lowercase();
        if let Some(host) = self.known.get(&key) {
            return host.clone();
        }
        let host = match self.ask_ssh(alias).await {
            Some(host) if host.eq_ignore_ascii_case(GITHUB_OVER_HTTPS_PORT) => {
                GITHUB_HOST.to_owned()
            }
            Some(host) => host,
            None => alias.to_owned(),
        };
        self.known.insert(key, host.clone());
        host
    }

    async fn ask_ssh(&self, alias: &str) -> Option<String> {
        // ssh would read it as an option.
        if alias.starts_with('-') {
            return None;
        }
        let search_path = self.environment.path()?.to_owned();
        let ssh = on_blocking_thread(move || find_executable("ssh", OsStr::new(&search_path)))
            .await
            .ok()??;
        let run = ToolRun {
            executable: &ssh,
            arguments: &["-G", alias],
            directory: self.folder,
            quiet: &[],
            unset: &[],
            bound: ANSWER_TIMEOUT,
            output: OutputTo::Memory(OUTPUT_KEPT),
            recorded_name: None,
        };
        match run_tool(run, self.environment).await {
            Ok(BoundedEnd::Exited(output)) if output.succeeded() => {
                host_in(&String::from_utf8_lossy(&output.standard_output))
            }
            _ => None,
        }
    }
}

fn host_in(said: &str) -> Option<String> {
    said.lines()
        .filter_map(|line| line.strip_prefix("hostname "))
        .next_back()
        .filter(|host| !host.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    const SSH: &str = r#"
echo "$*" >> "${0%/*}/asked"
case "$2" in
  work) printf 'user git\nhostname ghe.corp\nport 22\n' ;;
  over-https) echo 'hostname SSH.github.com' ;;
  broken) echo 'hostname elsewhere'; exit 255 ;;
  silent) echo 'user git' ;;
esac
"#;

    fn environment(bin: &Path) -> LoginEnvironment {
        LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from([("PATH".to_owned(), bin.display().to_string())]),
            fallback_reason: None,
        }
    }

    #[tokio::test]
    async fn an_alias_is_the_host_ssh_says_and_is_itself_where_ssh_fails_or_does_not_say() {
        let bin = scratch_dir("ssh-aliases");
        write_script(SSH, &bin.path().join("ssh")).unwrap();
        let environment = environment(bin.path());
        let mut aliases = SshAliases::new(&environment, bin.path());

        for (alias, host) in [
            ("work", "ghe.corp"),
            ("over-https", "github.com"),
            ("broken", "broken"),
            ("silent", "silent"),
        ] {
            assert_eq!(aliases.host_of(alias).await, host, "{alias}");
        }
    }

    #[tokio::test]
    async fn ssh_is_asked_once_of_each_alias_and_never_of_one_it_would_take_for_an_option() {
        let bin = scratch_dir("ssh-aliases");
        write_script(SSH, &bin.path().join("ssh")).unwrap();
        let environment = environment(bin.path());
        let mut aliases = SshAliases::new(&environment, bin.path());

        for alias in ["work", "Work", "-Fconfig"] {
            aliases.host_of(alias).await;
        }

        let asked = std::fs::read_to_string(bin.path().join("asked")).unwrap();
        assert_eq!(asked, "-G work\n");
    }

    #[tokio::test]
    async fn with_no_ssh_installed_an_alias_stands_for_itself() {
        let bin = scratch_dir("ssh-aliases");
        let environment = environment(bin.path());

        let host = SshAliases::new(&environment, bin.path())
            .host_of("work")
            .await;

        assert_eq!(host, "work");
    }
}
