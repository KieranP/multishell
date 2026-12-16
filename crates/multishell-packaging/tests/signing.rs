//! How `Scripts/build-lib.sh` signs, with stand-ins for `security` and
//! `codesign` on PATH: no test reads a keychain or signs anything.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use multishell_test_support::scratch::{scratch_dir, write_script};
use tempfile::TempDir;

const OWN_CERTIFICATE: &str = "Multishell Dev";

struct Stage {
    root: TempDir,
}

impl Stage {
    /// A keychain holding `certificates`, and a `codesign` refusing `refused`.
    fn new(certificates: &[&str], refused: &str) -> Stage {
        let root = scratch_dir("signing");
        let tools = root.path().join("tools");
        fs::create_dir(&tools).unwrap();
        fs::write(root.path().join("keychain"), certificates.join("\n")).unwrap();
        let recorded = |name: &str, body: &str| {
            let log = root.path().join(format!("{name}.log"));
            let record = format!("echo \"$@\" >> '{}'", log.display());
            write_script(&format!("{record}\n{body}"), &tools.join(name)).unwrap();
        };
        let keychain = root.path().join("keychain");
        recorded(
            "security",
            &format!(
                "[ \"$1 $2\" = 'find-certificate -c' ] && grep -qxF \"$3\" '{}'",
                keychain.display()
            ),
        );
        recorded(
            "codesign",
            &format!("case \"$*\" in *\"--sign {refused} \"*) echo 'no key' >&2; exit 1 ;; esac"),
        );
        Stage { root }
    }

    fn run(&self, script: &str, arguments: &[&str], asked: Option<&str>) -> Output {
        let mut path = OsString::from(self.root.path().join("tools"));
        path.push(":/usr/bin:/bin");
        let mut command = Command::new("/bin/bash");
        command
            .args(["-c", &format!("set -euo pipefail\nsource \"$0\"\n{script}")])
            .arg(repository().join("Scripts/build-lib.sh"))
            .args(arguments)
            .env("PATH", path)
            .env_remove("MULTISHELL_SIGN_IDENTITY");
        if let Some(asked) = asked {
            command.env("MULTISHELL_SIGN_IDENTITY", asked);
        }
        command.output().unwrap()
    }

    fn calls(&self, tool: &str) -> Vec<String> {
        fs::read_to_string(self.root.path().join(format!("{tool}.log")))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn printed(output: &Output) -> String {
    assert!(output.status.success(), "{}", warned(output));
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn warned(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_build_signs_with_the_macs_own_certificate_or_the_one_asked_for() {
    let stage = Stage::new(&[OWN_CERTIFICATE, "Developer ID Application: A"], "none");

    let own = stage.run("signing_identity", &[], None);
    let other = stage.run("signing_identity", &[], Some("Developer ID Application: A"));

    assert_eq!(printed(&own), OWN_CERTIFICATE);
    assert_eq!(warned(&own), "");
    assert_eq!(printed(&other), "Developer ID Application: A");
}

#[test]
fn without_the_certificate_a_build_signs_ad_hoc_and_says_how_to_make_one() {
    let stage = Stage::new(&["Someone Else"], "none");

    let output = stage.run("signing_identity", &[], None);

    assert_eq!(printed(&output), "-");
    assert!(warned(&output).contains("no 'Multishell Dev' certificate"));
    assert!(warned(&output).contains("make signing-identity"));
}

#[test]
fn asking_for_ad_hoc_leaves_the_keychain_unread() {
    let stage = Stage::new(&[OWN_CERTIFICATE], "none");

    let output = stage.run("signing_identity", &[], Some("-"));

    assert_eq!(printed(&output), "-");
    assert_eq!(warned(&output), "");
    assert_eq!(stage.calls("security"), Vec::<String>::new());
}

#[test]
fn everything_is_signed_under_the_hardened_runtime_and_only_a_developer_id_is_timestamped() {
    let stage = Stage::new(&[], "none");

    printed(&stage.run("sign \"$@\"", &["-", "/a/helper"], None));
    printed(&stage.run("sign \"$@\"", &["Multishell Dev", "/a/App.app", "/e"], None));
    printed(&stage.run("sign \"$@\"", &["Developer ID Application: A", "/a"], None));

    assert_eq!(
        stage.calls("codesign"),
        [
            "--force --options runtime --timestamp=none --sign - /a/helper",
            "--force --options runtime --timestamp=none --entitlements /e --sign Multishell Dev /a/App.app",
            "--force --options runtime --timestamp --sign Developer ID Application: A /a",
        ]
    );
}

#[test]
fn a_certificate_codesign_refuses_is_named_before_the_build_falls_back_to_ad_hoc() {
    let stage = Stage::new(&[OWN_CERTIFICATE], OWN_CERTIFICATE);

    let output = stage.run("sign \"$@\"", &[OWN_CERTIFICATE, "/a/App.app", "/e"], None);

    printed(&output);
    assert!(warned(&output).contains("signing /a/App.app as 'Multishell Dev' failed"));
    assert!(warned(&output).contains("no key"));
    assert_eq!(
        stage.calls("codesign")[1..],
        ["--force --options runtime --timestamp=none --entitlements /e --sign - /a/App.app"]
    );
}

#[test]
fn a_bundle_that_cannot_even_be_signed_ad_hoc_stops_the_build() {
    let stage = Stage::new(&[], "-");

    let output = stage.run("sign \"$@\"", &["-", "/a/App.app"], None);

    assert!(!output.status.success());
    assert!(warned(&output).contains("no key"));
}

#[cfg(target_os = "macos")]
#[test]
fn only_a_debug_build_may_be_debugged_and_the_kept_entitlements_stay_as_they_are() {
    const DEBUGGABLE: &str = "com.apple.security.get-task-allow";
    let stage = Stage::new(&[], "none");
    let kept = repository().join("Resources/Multishell.entitlements");
    let before = fs::read_to_string(&kept).unwrap();
    let written = |config: &str| {
        let file = stage.root.path().join(format!("{config}.entitlements"));
        let (from, to) = (kept.display().to_string(), file.display().to_string());
        printed(&stage.run("write_entitlements \"$@\"", &[&from, &to, config], None));
        fs::read_to_string(file).unwrap()
    };

    let (debug, release) = (written("debug"), written("release"));

    assert!(debug.contains(DEBUGGABLE));
    assert!(debug.contains("com.apple.security.device.audio-input"));
    assert_eq!(release, before);
    assert!(!before.contains(DEBUGGABLE));
    assert_eq!(fs::read_to_string(&kept).unwrap(), before);
}
