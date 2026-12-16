//! `make helpers`, and what a release takes of it, in a scratch tree with
//! stand-ins for `cargo`, `rustc` and `uname` on PATH: nothing is compiled.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use multishell_test_support::scratch::{scratch_dir, write_script};
use tempfile::TempDir;

const X86_64: &str = "x86_64-unknown-linux-musl";
const AARCH64: &str = "aarch64-unknown-linux-musl";
const MAC: &str = "aarch64-apple-darwin";

const CARGO: &str = r#"
echo "$*" >> "$TREE/cargo.log"
env | grep '^CARGO_TARGET_.*_LINKER=' >> "$TREE/linkers.log"
profile=release
while [ $# -gt 0 ]; do
    case "$1" in
        --target-dir) folder="$2" ;;
        --target) triple="$2/" ;;
        --profile) profile="$2" ;;
        multishell-packaging) echo "crates"; exit ;;
    esac
    shift
done
[ "$profile" != dev ] || profile=debug
mkdir -p "$folder/$triple$profile"
for built in Multishell multishell-cli; do
    echo "$built for ${triple:-here}" > "$folder/$triple$profile/$built"
done
"#;

struct Tree {
    root: TempDir,
}

impl Tree {
    fn new(system: &str, installed: &[&str]) -> Tree {
        let root = scratch_dir("helper-builds");
        let tree = Tree { root };
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for kept in [
            "Scripts",
            "Resources",
            "Licenses",
            "LICENSE",
            "THIRD-PARTY-NOTICES.md",
        ] {
            let copied = Command::new("cp")
                .arg("-R")
                .args([repository.join(kept), tree.path(kept)])
                .status()
                .unwrap();
            assert!(copied.success());
        }
        for target in installed {
            fs::create_dir_all(tree.path("rust").join(target)).unwrap();
        }
        fs::create_dir(tree.path("tools")).unwrap();
        for (tool, body) in [
            ("uname", format!("echo {system}")),
            ("rustc", "echo \"$TREE/rust/$4\"".to_owned()),
            ("cargo", CARGO.to_owned()),
        ] {
            write_script(&body, &tree.path("tools").join(tool)).unwrap();
        }
        tree
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    fn run(&self, script: &str, arguments: &[&str]) -> Output {
        let mut path = OsString::from(self.path("tools"));
        path.push(":/usr/bin:/bin");
        Command::new("/bin/bash")
            .arg(self.path("Scripts").join(script))
            .args(arguments)
            .env("PATH", path)
            .env("TREE", self.root.path())
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .unwrap()
    }

    fn logged(&self, log: &str) -> String {
        fs::read_to_string(self.path(log)).unwrap_or_default()
    }

    fn files(&self, folder: &str) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.path(folder)) else {
            return Vec::new();
        };
        let mut files: Vec<String> = entries
            .map(|it| it.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        files
    }
}

fn complained(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn a_missing_rust_target_stops_the_strict_build_with_the_command_that_adds_it() {
    let tree = Tree::new("Darwin", &[X86_64, MAC]);

    let refused = tree.run("make-helpers.sh", &[]);

    assert!(!refused.status.success());
    let complaint = complained(&refused);
    assert!(complaint.contains("cannot build for linux-aarch64 here"));
    assert!(complaint.contains(&format!("    rustup target add {AARCH64}\n")));
    assert_eq!(tree.logged("cargo.log"), "");
}

#[test]
fn the_strict_build_makes_every_hosts_helper_its_machine_can_and_a_mac_the_macs_too() {
    for (system, made) in [
        (
            "Darwin",
            &[
                "multishell-linux-aarch64",
                "multishell-linux-x86_64",
                "multishell-macos-aarch64",
            ][..],
        ),
        (
            "Linux",
            &["multishell-linux-aarch64", "multishell-linux-x86_64"],
        ),
    ] {
        let tree = Tree::new(system, &[X86_64, AARCH64, MAC]);

        let built = tree.run("make-helpers.sh", &[]);

        assert!(built.status.success(), "{}", complained(&built));
        assert_eq!(tree.files("target/bundle/helpers"), made);
        for (file, target) in [
            ("multishell-linux-aarch64", AARCH64),
            ("multishell-linux-x86_64", X86_64),
        ] {
            let text = tree.logged(&format!("target/bundle/helpers/{file}"));
            assert_eq!(text, format!("multishell-cli for {target}/\n"));
        }
        assert_eq!(
            tree.logged("linkers.log"),
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld\n\
             CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld\n"
        );
    }
}

#[test]
fn a_release_takes_the_helpers_it_can_build_and_says_which_it_left_out() {
    let tree = Tree::new("Linux", &[X86_64]);

    let built = tree.run("make-app.sh", &["release"]);

    assert!(built.status.success(), "{}", complained(&built));
    let beside_the_app = "target/bundle/release/multishell/libexec/multishell";
    assert_eq!(
        tree.files(beside_the_app),
        ["Multishell", "multishell-cli", "multishell-linux-x86_64"]
    );
    let note = complained(&built);
    assert!(note.contains("left out the builds for remote hosts on linux-aarch64."));
    assert!(note.contains(&format!("rustup target add {AARCH64} and build again")));
    let licences = tree.logged("cargo.log");
    let licences = licences
        .lines()
        .find(|it| it.contains("multishell-packaging"));
    assert!(licences.unwrap().ends_with(&format!("-- {X86_64}")));

    fs::remove_dir(tree.path("rust").join(X86_64)).unwrap();
    let bare = tree.run("make-app.sh", &["release"]);
    assert!(bare.status.success(), "{}", complained(&bare));
    assert_eq!(tree.files(beside_the_app), ["Multishell", "multishell-cli"]);
}

#[test]
fn a_release_with_every_helper_and_a_debug_app_with_none_say_nothing_of_them() {
    let tree = Tree::new("Linux", &[X86_64, AARCH64]);

    for (config, helpers) in [("release", 2), ("debug", 0)] {
        let built = tree.run("make-app.sh", &[config]);

        assert!(built.status.success(), "{}", complained(&built));
        assert!(!complained(&built).contains("left out"));
        let folder = format!("target/bundle/{config}/multishell/libexec/multishell");
        assert_eq!(tree.files(&folder).len(), 2 + helpers, "{config}");
    }
}
