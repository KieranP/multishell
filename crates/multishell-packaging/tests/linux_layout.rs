//! `Scripts/linux-layout.sh` over stand-in binaries and scratch prefixes, on
//! macOS too: no test builds the app or installs it in the account's own home.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use multishell_test_support::scratch::{scratch_dir, write_script};
use tempfile::TempDir;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run(script: &str, arguments: &[&str]) -> Output {
    Command::new("bash")
        .arg("-c")
        .arg(format!(
            "set -euo pipefail\nsource \"$0/build-lib.sh\"\nsource \"$0/linux-layout.sh\"\n{script}"
        ))
        .arg(repository().join("Scripts"))
        .args(arguments)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap()
}

fn said(script: &str, arguments: &[&str]) -> String {
    let output = run(script, arguments);
    let problem = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{problem}");
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

fn files_under(folder: &Path) -> Vec<String> {
    let listed = Command::new("find")
        .args([".", "!", "-type", "d", "!", "-path", "*/Licenses/*"])
        .current_dir(folder)
        .output()
        .unwrap();
    let mut files: Vec<String> = String::from_utf8(listed.stdout)
        .unwrap()
        .lines()
        .map(|it| it.trim_start_matches("./").to_owned())
        .collect();
    files.sort();
    files
}

struct Built {
    root: TempDir,
}

impl Built {
    fn new(id: &str, name: &str) -> Built {
        let built = Built {
            root: scratch_dir("linux-layout"),
        };
        for (file, word) in [("Multishell", "app"), ("multishell-cli", "helper")] {
            let executable = built.folder("built").join(file);
            fs::create_dir_all(executable.parent().unwrap()).unwrap();
            write_script(&format!("echo {word} \"$@\""), &executable).unwrap();
        }
        let crates = built.folder("crates.txt");
        fs::write(&crates, "every crate").unwrap();
        said(
            "assemble_linux_layout \"$@\"",
            &[
                &repository().display().to_string(),
                &built.text("built"),
                &crates.display().to_string(),
                &built.text("layout"),
                id,
                name,
            ],
        );
        built
    }

    fn folder(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    fn text(&self, name: &str) -> String {
        self.folder(name).display().to_string()
    }

    fn install(&self, prefix: &str) -> Output {
        run(
            "install_linux_layout \"$@\"",
            &[
                &repository().display().to_string(),
                &self.text("layout"),
                prefix,
                "multishell",
                "Multishell",
            ],
        )
    }
}

fn exec_line(prefix: &Path, id: &str) -> String {
    let entry = prefix.join(format!("share/applications/{id}.desktop"));
    let text = fs::read_to_string(entry).unwrap();
    let line = text.lines().find(|it| it.starts_with("Exec="));
    line.unwrap().to_owned()
}

#[test]
fn the_layout_holds_the_app_its_helper_the_entry_the_icon_and_every_licence() {
    let built = Built::new("multishell", "Multishell");
    let layout = built.folder("layout");

    assert_eq!(
        files_under(&layout),
        [
            "bin/multishell",
            "libexec/multishell/Multishell",
            "libexec/multishell/multishell-cli",
            "share/applications/multishell.desktop",
            "share/icons/hicolor/256x256/apps/multishell.png",
            "share/licenses/multishell/LICENSE",
            "share/licenses/multishell/THIRD-PARTY-NOTICES.md",
        ]
    );
    let licences = layout.join("share/licenses/multishell/Licenses");
    assert_eq!(
        fs::read_to_string(licences.join("crates.txt")).unwrap(),
        "every crate"
    );
    for kept in fs::read_dir(repository().join("Licenses")).unwrap() {
        let name = kept.unwrap().file_name();
        assert!(licences.join(&name).exists(), "{name:?}");
    }
}

#[test]
fn the_command_on_path_leads_to_the_helper_beside_the_app_wherever_it_is_installed() {
    let built = Built::new("multishell", "Multishell");
    let prefix = built.folder("a prefix");
    assert!(built.install(prefix.to_str().unwrap()).status.success());
    let moved = built.folder("moved");
    fs::rename(&prefix, &moved).unwrap();

    let command = moved.join("bin/multishell");
    let helper = command.canonicalize().unwrap();
    assert_eq!(helper.file_name().unwrap(), "multishell-cli");
    assert!(helper.with_file_name("Multishell").is_file());
    let ran = Command::new(command).arg("info").output().unwrap();
    assert_eq!(ran.stdout, b"helper info\n");
}

#[test]
fn installing_replaces_what_an_older_build_left_and_nothing_beside_it() {
    let built = Built::new("multishell", "Multishell");
    let prefix = built.folder("prefix");
    for old in [
        "bin/multishell",
        "bin/other",
        "libexec/multishell/multishell-linux-old",
        "libexec/other/program",
        "share/applications/multishell.desktop",
        "share/applications/other.desktop",
        "share/licenses/multishell/OLD",
        "share/multishell/state.json",
    ] {
        let old = prefix.join(old);
        fs::create_dir_all(old.parent().unwrap()).unwrap();
        fs::write(old, "old").unwrap();
    }

    let installed = built.install(prefix.to_str().unwrap());

    let problem = String::from_utf8_lossy(&installed.stderr);
    assert!(installed.status.success(), "{problem}");
    assert_eq!(
        files_under(&prefix),
        [
            "bin/multishell",
            "bin/other",
            "libexec/multishell/Multishell",
            "libexec/multishell/multishell-cli",
            "libexec/other/program",
            "share/applications/multishell.desktop",
            "share/applications/other.desktop",
            "share/icons/hicolor/256x256/apps/multishell.png",
            "share/licenses/multishell/LICENSE",
            "share/licenses/multishell/THIRD-PARTY-NOTICES.md",
            "share/multishell/state.json",
        ]
    );
    assert!(prefix.join("bin/multishell").is_symlink());
    for (file, mode) in [
        ("libexec/multishell/Multishell", 0o755),
        ("share/applications/multishell.desktop", 0o644),
    ] {
        let found = fs::metadata(prefix.join(file)).unwrap();
        assert_eq!(found.permissions().mode() & 0o777, mode, "{file}");
    }
}

#[test]
fn the_entry_starts_the_app_of_the_folder_it_is_in() {
    let built = Built::new("multishell", "Multishell");
    let prefix = built.folder("prefix");
    assert!(built.install(prefix.to_str().unwrap()).status.success());

    for folder in [built.folder("layout"), prefix] {
        let app = folder.join("libexec/multishell/Multishell");
        let expected = format!("Exec=\"{}\"", app.display());
        assert_eq!(exec_line(&folder, "multishell"), expected);
    }
}

#[test]
fn a_path_the_entrys_grammar_would_read_otherwise_is_escaped_for_it() {
    let word = |path: &str| said("desktop_exec_word \"$1\"", &[path]);

    assert_eq!(word("/a b/c&d"), r#""/a b/c&d""#);
    assert_eq!(word("/50%/x"), r#""/50%%/x""#);
    assert_eq!(word("/a$b`c\"d"), r#""/a\\$b\\`c\\"d""#);
    assert_eq!(word(r"/a\b"), r#""/a\\\\b""#);
}

#[test]
fn a_prefix_that_is_no_whole_path_is_refused_before_anything_is_copied() {
    let built = Built::new("multishell", "Multishell");

    for prefix in ["", "some/folder", "~/.local"] {
        let refused = built.install(prefix);
        assert!(!refused.status.success(), "{prefix}");
        let problem = String::from_utf8(refused.stderr).unwrap();
        assert!(problem.contains("whole path"), "{problem}");
    }
}

#[test]
fn a_debug_builds_entry_never_goes_by_the_installed_apps_id_or_name() {
    let identity = |config: &str, variant: &str| {
        let both = said(
            "linux_app_id \"$@\"; echo; linux_app_name \"$@\"",
            &[config, variant],
        );
        let (id, name) = both.split_once('\n').unwrap();
        (id.to_owned(), name.to_owned())
    };
    let expected = |id: &str, name: &str| (id.to_owned(), name.to_owned());

    assert_eq!(
        identity("release", ""),
        expected("multishell", "Multishell")
    );
    assert_eq!(
        identity("debug", ""),
        expected("multishell.debug", "Multishell (debug)")
    );
    assert_eq!(
        identity("debug", "fix_1 & co"),
        expected(
            "multishell.debug.fix-1---co",
            "Multishell (debug fix-1---co)"
        )
    );

    let id = "multishell.debug.fix-1";
    let built = Built::new(id, "Multishell (debug fix-1)");
    let shared = built.folder("layout/share");
    let entry = fs::read_to_string(shared.join(format!("applications/{id}.desktop"))).unwrap();
    for line in [
        "Name=Multishell (debug fix-1)",
        "Icon=multishell.debug.fix-1",
        "StartupWMClass=multishell.debug.fix-1",
    ] {
        assert!(entry.lines().any(|it| it == line), "{line}: {entry}");
    }
    assert!(
        shared
            .join(format!("icons/hicolor/256x256/apps/{id}.png"))
            .is_file()
    );
}

#[test]
fn a_linux_build_goes_where_cargo_is_told_so_a_shared_checkout_keeps_two_apart() {
    let target = |system: &str, asked: &str| {
        said(
            "CARGO_TARGET_DIR=\"$2\" target_folder /tree \"$1\"",
            &[system, asked],
        )
    };

    assert_eq!(target("Linux", ""), "/tree/target");
    assert_eq!(target("Linux", "/src/target/linux"), "/src/target/linux");
    assert_eq!(target("Linux", "target/linux"), "/tree/target/linux");
    assert_eq!(target("Darwin", "/elsewhere"), "/tree/target");
}
