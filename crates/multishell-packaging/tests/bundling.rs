//! `Scripts/build-lib.sh` and the Makefile, run as a build runs them but over
//! scratch folders: no test builds a bundle, installs one or cleans this tree.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use multishell_test_support::scratch::scratch_dir;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A shell with the library sourced, `arguments` as `$1` and on.
fn library(script: &str, arguments: &[&str]) -> Output {
    Command::new("bash")
        .args(["-c", &format!("set -euo pipefail\nsource \"$0\"\n{script}")])
        .arg(repository().join("Scripts/build-lib.sh"))
        .args(arguments)
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout.clone())
        .unwrap()
        .trim_end()
        .to_owned()
}

/// No configuration of the account's, which may sign every commit.
fn git(folder: &Path, arguments: &[&str]) {
    let output = Command::new("git")
        .current_dir(folder)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "a")
        .env("GIT_AUTHOR_EMAIL", "a@example.com")
        .env("GIT_COMMITTER_NAME", "a")
        .env("GIT_COMMITTER_EMAIL", "a@example.com")
        .env("GIT_COMMITTER_DATE", "2026-03-04T12:00:00+0000")
        .args(arguments)
        .output()
        .unwrap();
    said(&output);
}

fn committed(folder: &Path) {
    fs::create_dir_all(folder).unwrap();
    git(folder, &["init", "-q", "-b", "main"]);
    git(folder, &["commit", "-q", "--allow-empty", "-m", "one"]);
}

fn of_tree(function: &str, tree: &Path, more: &[&str]) -> String {
    let tree = tree.display().to_string();
    let arguments: Vec<&str> = [tree.as_str()].iter().chain(more).copied().collect();
    said(&library(&format!("{function} \"$@\""), &arguments))
}

#[test]
fn the_version_is_a_release_tags_else_the_commits_date_and_never_a_candidates() {
    let root = scratch_dir("bundle");
    let tree = root.path();
    committed(tree);
    assert_eq!(of_tree("bundle_version", tree, &[]), "2026.3.4");

    git(tree, &["tag", "-a", "-m", "rc", "v1.2.0-rc1"]);
    assert_eq!(of_tree("bundle_version", tree, &[]), "2026.3.4");

    git(tree, &["tag", "v1.2.0"]);
    assert_eq!(of_tree("bundle_version", tree, &[]), "1.2.0");
}

#[test]
fn the_commit_says_dirty_over_uncommitted_work_and_the_build_number_counts_commits() {
    let root = scratch_dir("bundle");
    let tree = root.path();
    committed(tree);
    git(tree, &["commit", "-q", "--allow-empty", "-m", "two"]);
    let clean = of_tree("bundle_commit", tree, &[]);
    fs::write(tree.join("new.txt"), "").unwrap();

    assert!(clean.len() >= 7 && clean.chars().all(|it| it.is_ascii_hexdigit()));
    assert_eq!(
        of_tree("bundle_commit", tree, &[]),
        format!("{clean}-dirty")
    );
    assert_eq!(of_tree("bundle_build_number", tree, &[]), "2");
}

#[test]
fn a_debug_bundle_is_named_for_its_worktree_and_never_takes_the_installed_apps_id() {
    let root = scratch_dir("bundle");
    let main = root.path().join("main");
    let worktree = root.path().join("fix_1 & co");
    committed(&main);
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            worktree.to_str().unwrap(),
        ],
    );
    let identity = |tree: &Path, config: &str| {
        let variant = of_tree("bundle_variant", tree, &[config]);
        let identifier = said(&library(
            "bundle_identifier \"$@\"",
            &[config, variant.as_str()],
        ));
        (variant, identifier)
    };
    let expected = |variant: &str, identifier: &str| (variant.to_owned(), identifier.to_owned());

    let installed = expected("", "io.multishell.app");
    assert_eq!(identity(&main, "release"), installed);
    assert_eq!(identity(&worktree, "release"), installed);
    assert_eq!(
        identity(&main, "debug"),
        expected("", "io.multishell.app.debug")
    );
    assert_eq!(
        identity(&worktree, "debug"),
        expected("fix_1 & co", "io.multishell.app.debug.fix-1---co")
    );
}

#[test]
fn every_placeholder_of_the_info_plist_is_one_the_build_fills() {
    let template = fs::read_to_string(repository().join("Resources/Info.plist.in")).unwrap();
    let script = fs::read_to_string(repository().join("Scripts/make-app.sh")).unwrap();
    let placeholders: Vec<&str> = template
        .split('@')
        .filter(|it| !it.is_empty() && it.chars().all(|it| it.is_ascii_uppercase()))
        .collect();

    assert_eq!(placeholders.len(), 6);
    for placeholder in placeholders {
        assert!(
            script.contains(&format!("@{placeholder}@ ")),
            "{placeholder}"
        );
    }
}

#[test]
fn the_info_plist_gives_a_reason_for_each_permission_a_pane_can_ask_for() {
    let template = fs::read_to_string(repository().join("Resources/Info.plist.in")).unwrap();
    let mut asked_for = Vec::new();
    for entry in template.split("<key>").skip(1) {
        let (key, value) = entry.split_once("</key>").unwrap();
        let Some(service) = key
            .strip_prefix("NS")
            .and_then(|it| it.strip_suffix("UsageDescription"))
        else {
            continue;
        };
        let reason = value
            .trim_start()
            .strip_prefix("<string>")
            .and_then(|it| it.split_once("</string>"))
            .map(|(reason, _)| reason.trim());
        assert!(reason.is_some_and(|it| !it.is_empty()), "{service}");
        asked_for.push(service);
    }
    asked_for.sort_unstable();

    assert_eq!(
        asked_for,
        [
            "AppleEvents",
            "AppleMusic",
            "BluetoothAlways",
            "Calendars",
            "CalendarsFullAccess",
            "CalendarsWriteOnlyAccess",
            "Camera",
            "Contacts",
            "DesktopFolder",
            "DocumentsFolder",
            "DownloadsFolder",
            "FileProviderDomain",
            "FocusStatus",
            "LocalNetwork",
            "LocationWhenInUse",
            "Microphone",
            "NetworkVolumes",
            "PhotoLibrary",
            "PhotoLibraryAdd",
            "Reminders",
            "RemindersFullAccess",
            "RemovableVolumes",
            "SpeechRecognition",
            "SystemAdministration",
        ]
    );
}

#[test]
fn a_template_is_filled_verbatim_and_refused_while_a_placeholder_is_left() {
    let root = scratch_dir("bundle");
    let template = root.path().join("template");
    fs::write(&template, "a @ONE@ b @TWO@").unwrap();
    let path = template.display().to_string();

    let filled = library(
        "render_template \"$@\"",
        &[&path, "@ONE@", "x & \"y\"\nz", "@TWO@", "\\1"],
    );
    let refused = library("render_template \"$@\"", &[&path, "@ONE@", "x"]);

    assert_eq!(said(&filled), "a x & \"y\"\nz b \\1");
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("still holds @TWO@"));
}

#[test]
fn installing_replaces_the_folder_whole_and_touches_nothing_beside_it() {
    let root = scratch_dir("bundle");
    let built = root.path().join("built/Multishell.app");
    let applications = root.path().join("Applications");
    let installed = applications.join("Multishell.app");
    for (file, text) in [
        (built.join("new"), "new"),
        (installed.join("old"), "old"),
        (applications.join("Other.app/file"), "other"),
    ] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let install = |from: &Path, into: &Path| {
        let (from, into) = (from.display().to_string(), into.display().to_string());
        library("install_folder \"$@\"", &[&from, &into])
    };
    let names = |folder: &Path| {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|it| it.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };

    assert!(
        !install(&root.path().join("gone/Multishell.app"), &applications)
            .status
            .success()
    );
    assert_eq!(names(&installed), ["old"]);
    assert!(
        !install(&built, &root.path().join("nowhere"))
            .status
            .success()
    );

    said(&install(&built, &applications));
    assert_eq!(names(&installed), ["new"]);
    assert_eq!(names(&applications), ["Multishell.app", "Other.app"]);
}

#[test]
fn clean_removes_the_build_output_of_the_makefiles_own_tree_from_any_folder() {
    let root = scratch_dir("bundle");
    let tree = root.path().join("a tree");
    let elsewhere = root.path().join("elsewhere");
    for folder in [tree.join("target/debug"), elsewhere.join("target/debug")] {
        fs::create_dir_all(folder).unwrap();
    }
    fs::create_dir(tree.join("src")).unwrap();
    for (file, text) in [
        ("src/lib.rs", ""),
        (
            "Cargo.toml",
            "[package]\nname = \"scratch\"\nedition = \"2024\"\n",
        ),
    ] {
        fs::write(tree.join(file), text).unwrap();
    }
    fs::copy(repository().join("Makefile"), tree.join("Makefile")).unwrap();

    let cleaned = Command::new("make")
        .current_dir(&elsewhere)
        .arg("-f")
        .arg(tree.join("Makefile"))
        .arg("clean")
        .env("CARGO_TARGET_DIR", elsewhere.join("target"))
        .output()
        .unwrap();

    said(&cleaned);
    assert!(!tree.join("target").exists());
    assert!(tree.join("src/lib.rs").exists());
    assert!(elsewhere.join("target/debug").exists());
}

#[test]
fn install_goes_where_it_is_told_and_to_the_systems_own_place_untold() {
    let printed = |arguments: &[&str]| {
        let output = Command::new("make")
            .arg("--dry-run")
            .arg("-C")
            .arg(repository())
            .args(arguments)
            .env_remove("INSTALL_DIR")
            .env_remove("PREFIX")
            .env("HOME", "/home/someone")
            .output()
            .unwrap();
        said(&output)
    };

    for (arguments, destination) in [
        (&["SYSTEM=Darwin"][..], "/Applications"),
        (
            &["SYSTEM=Darwin", "INSTALL_DIR=/tmp/my apps"],
            "/tmp/my apps",
        ),
        (&["SYSTEM=Linux"], "/home/someone/.local"),
        (&["SYSTEM=Linux", "PREFIX=/tmp/my prefix"], "/tmp/my prefix"),
    ] {
        let install = printed(&[&["install"], arguments].concat());
        let expected = format!("make-app.sh\" release \"{destination}\"");
        assert!(install.contains(&expected), "{install}");
    }
    let identity = printed(&["signing-identity"]);
    assert!(identity.contains("Scripts/make-signing-identity.sh"));
}

#[test]
fn two_builds_of_one_tree_run_one_after_the_other() {
    let root = scratch_dir("bundle");
    let script = root.path().join("build.sh");
    let log = root.path().join("log");
    fs::write(
        &script,
        "#!/bin/bash\nset -euo pipefail\nsource \"$1\"\n\
         rerun_holding_lock \"$2/bundle/.lock\" SCRATCH_BUILD_LOCKED \"$0\" \"$@\"\n\
         echo start >> \"$2/log\"\nsleep 0.3\necho end >> \"$2/log\"\n",
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let build = || {
        Command::new("bash")
            .arg(&script)
            .arg(repository().join("Scripts/build-lib.sh"))
            .arg(root.path())
            .env_remove("SCRATCH_BUILD_LOCKED")
            .spawn()
            .unwrap()
    };

    let mut builds = [build(), build()];

    for build in &mut builds {
        assert!(build.wait().unwrap().success());
    }
    assert_eq!(fs::read_to_string(log).unwrap(), "start\nend\nstart\nend\n");
}
