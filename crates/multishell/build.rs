//! Records the commit for Multishell > About. Without git, or outside a
//! repository, the app builds all the same and names none.

use std::path::Path;
use std::process::Command;

/// What the app is built from, besides its own folder, so that the commit is
/// marked dirty no later than the code changes.
const SOURCES: [&str; 13] = [
    ".",
    "../multishell-core",
    "../multishell-daemon",
    "../multishell-git",
    "../multishell-highlight",
    "../multishell-platform",
    "../multishell-services",
    "../multishell-subprocess",
    "../multishell-terminal",
    "../multishell-ui",
    "../multishell-webview",
    "../../Cargo.lock",
    "../../Cargo.toml",
];

/// What a bundle's build sets, so that About names the commit its Info.plist does.
const GIVEN_COMMIT: &str = "MULTISHELL_COMMIT";

fn main() {
    println!("cargo::rerun-if-env-changed={GIVEN_COMMIT}");
    if std::env::var_os(GIVEN_COMMIT).is_some() {
        return;
    }
    for source in SOURCES {
        println!("cargo::rerun-if-changed={source}");
    }
    // A missing file would have Cargo run this every time.
    for name in ["HEAD", "logs/HEAD"] {
        let path = git(&["rev-parse", "--path-format=absolute", "--git-path", name]);
        if let Some(path) = path.filter(|path| Path::new(path).exists()) {
            println!("cargo::rerun-if-changed={path}");
        }
    }
    if let Some(commit) = git(&["rev-parse", "--short", "HEAD"]).filter(|it| !it.is_empty()) {
        let mut status = vec!["--no-optional-locks", "status", "--porcelain"];
        // Else the account's `status.showUntrackedFiles` could hide a new source file.
        status.extend(["--untracked-files=normal", "--"]);
        status.extend(SOURCES);
        let is_dirty = git(&status).is_some_and(|changed| !changed.is_empty());
        let mark = if is_dirty { "-dirty" } else { "" };
        println!("cargo::rustc-env={GIVEN_COMMIT}={commit}{mark}");
    }
}

fn git(arguments: &[&str]) -> Option<String> {
    let output = Command::new("git").args(arguments).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_owned())
}
