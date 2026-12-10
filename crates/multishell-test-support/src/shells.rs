use std::ffi::CString;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::scratch::scratch_dir;

const FISH_CANDIDATES: [&str; 3] = [
    "/opt/homebrew/bin/fish",
    "/usr/local/bin/fish",
    "/usr/bin/fish",
];

/// The startup files a bash `-c` and an interactive sh read, emptied rather
/// than removed, as each launcher merges its variables over the inherited ones.
pub const NO_STARTUP_FILE_VARIABLES: [(&str, &str); 2] = [("BASH_ENV", ""), ("ENV", "")];

/// Whether `path` is a program this machine can run, so a missing shell
/// drops its case rather than passing it.
pub fn is_installed(path: &str) -> bool {
    let Ok(path) = CString::new(path) else {
        return false;
    };
    // SAFETY: `path` is a NUL-terminated string that outlives the call.
    unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 }
}

/// The shells named, cut to those installed.
pub fn installed<'a>(paths: &[&'a str]) -> Vec<&'a str> {
    paths
        .iter()
        .copied()
        .filter(|path| is_installed(path))
        .collect()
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

/// The inherited environment with no history or startup files: an exported
/// `HISTFILE` had bash append each test's commands to the account's own.
pub fn shell_environment() -> Vec<(String, String)> {
    let mut environment: Vec<(String, String)> = std::env::vars_os()
        .map(|(key, value)| {
            (
                key.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .filter(|(key, _)| key != "HISTFILE" && key != "BASH_ENV" && key != "ENV")
        .collect();
    environment.push(("HISTFILE".into(), String::new()));
    environment
        .extend(NO_STARTUP_FILE_VARIABLES.map(|(key, value)| (key.to_string(), value.to_string())));
    environment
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

    /// Laid over the inherited environment by the code under test: the
    /// scratch home for every shell family, no history file, no startup files.
    pub fn environment(&self) -> Vec<(String, String)> {
        let home = self.home().to_string_lossy().into_owned();
        let mut environment = vec![
            ("HOME".to_string(), home.clone()),
            ("ZDOTDIR".to_string(), home),
            ("HISTFILE".to_string(), String::new()),
        ];
        environment.extend(
            NO_STARTUP_FILE_VARIABLES.map(|(key, value)| (key.to_string(), value.to_string())),
        );
        environment
    }

    pub fn write_startup_file(&self, name: &str, text: &str) {
        let path = self.home().join(name);
        std::fs::write(&path, text).expect("a startup file in the scratch home");
    }
}
