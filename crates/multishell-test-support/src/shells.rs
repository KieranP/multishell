use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::scratch::scratch_dir;

const FISH_CANDIDATES: [&str; 3] = [
    "/opt/homebrew/bin/fish",
    "/usr/local/bin/fish",
    "/usr/bin/fish",
];

/// Whether `path` is a program this machine can run, so a missing shell
/// drops its case rather than passing it.
pub fn is_installed(path: &str) -> bool {
    rustix::fs::access(path, rustix::fs::Access::EXEC_OK).is_ok()
}

/// The shells named, cut to those installed.
pub fn installed<'a>(paths: &[&'a str]) -> Vec<&'a str> {
    paths
        .iter()
        .copied()
        .filter(|path| is_installed(path))
        .collect()
}

/// Every shell installed here, for a test of what holds in any of them.
pub fn every_installed() -> Vec<&'static str> {
    let shells = ["/bin/zsh", "/bin/bash", "/bin/sh", "/bin/tcsh", "/bin/dash"];
    installed(&shells).into_iter().chain(fish()).collect()
}

/// The first fish installed, from Homebrew or the distribution.
pub fn fish() -> Option<&'static str> {
    FISH_CANDIDATES.into_iter().find(|path| is_installed(path))
}

/// A zsh-format history longer than any `HISTFILESIZE` a test sets, so a
/// shell that trimmed it on exit would show.
pub fn long_history() -> String {
    (1..=600)
        .map(|index| format!(": 1700000000:0;command {index}\n"))
        .collect()
}

/// A shell's whole environment: the system PATH, no history file and a
/// scratch home, so nothing of the account's is read or written.
pub fn bare_shell_environment(home: &Path) -> Vec<(String, String)> {
    vec![
        ("PATH".into(), "/usr/bin:/bin".into()),
        ("HISTFILE".into(), String::new()),
        ("HOME".into(), home.to_string_lossy().into_owned()),
    ]
}

/// Every place a shell of any family reads startup files or keeps its history,
/// moved to `home` or emptied: a launcher lays these over the inherited ones.
pub fn scratch_home_environment(home: &Path) -> Vec<(String, String)> {
    let home = home.to_string_lossy().into_owned();
    vec![
        ("XDG_CONFIG_HOME".to_string(), format!("{home}/.config")),
        ("XDG_DATA_HOME".to_string(), format!("{home}/.local/share")),
        ("HOME".to_string(), home.clone()),
        ("ZDOTDIR".to_string(), home),
        ("HISTFILE".to_string(), String::new()),
        ("BASH_ENV".to_string(), String::new()),
        ("ENV".to_string(), String::new()),
    ]
}

/// A shell named outright over a home the test owns, so no test reads the
/// account's `$SHELL` or rc files. The home goes when this is dropped.
pub struct ScratchShell {
    pub path: PathBuf,
    home: TempDir,
}

impl ScratchShell {
    pub fn new(path: &str) -> Self {
        Self {
            path: PathBuf::from(path),
            home: scratch_dir("home"),
        }
    }

    pub fn home(&self) -> &Path {
        self.home.path()
    }

    /// Laid over the inherited environment by the code under test.
    pub fn environment(&self) -> Vec<(String, String)> {
        scratch_home_environment(self.home())
    }

    pub fn write_startup_file(&self, name: &str, text: &str) {
        let path = self.home().join(name);
        std::fs::write(&path, text).expect("a startup file in the scratch home");
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn fish_reads_no_startup_file_from_the_folders_the_account_exports() {
        let Some(fish) = fish() else {
            return;
        };
        let accounts = scratch_dir("account");
        for startup_file in ["fish/config.fish", "fish/vendor_conf.d/noise.fish"] {
            let startup_file = accounts.path().join(startup_file);
            std::fs::create_dir_all(startup_file.parent().unwrap()).unwrap();
            std::fs::write(startup_file, "echo $XDG_CONFIG_HOME read\n").unwrap();
        }
        let shell = ScratchShell::new(fish);

        let ran = Command::new(&shell.path)
            .args(["-c", "echo ran"])
            .env("XDG_CONFIG_HOME", accounts.path())
            .env("XDG_DATA_HOME", accounts.path())
            .envs(shell.environment())
            .output()
            .unwrap();

        assert_eq!(String::from_utf8_lossy(&ran.stdout), "ran\n");
    }
}
