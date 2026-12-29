use std::os::unix::fs::symlink;

use multishell_test_support::scratch::{scratch_dir, set_mode};

use super::*;
use crate::file_url::this_host_name;

const NOWHERE: &str = "/nonexistent-in-test";

fn folder() -> (impl Sized, PathBuf) {
    let scratch = scratch_dir("clicked-link");
    let path = scratch.path().to_path_buf();
    (scratch, path)
}

fn write(folder: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let file = folder.join(name);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, bytes).unwrap();
    file
}

fn opened(link: &str, directory: &Path) -> LinkOpening {
    link_opening(link, directory, None)
}

fn opened_path(path: &Path) -> LinkOpening {
    opened(path.to_str().unwrap(), Path::new(NOWHERE))
}

fn url(path: &Path) -> String {
    format!("file://{}", path.display())
}

fn text_at(path: &Path, line: Option<usize>, column: Option<usize>) -> LinkOpening {
    LinkOpening::TextFile {
        path: path.to_path_buf(),
        resolved_path: std::fs::canonicalize(path).unwrap(),
        line,
        column,
    }
}

fn text(path: &Path) -> LinkOpening {
    text_at(path, None, None)
}

fn in_default_application(path: &Path) -> LinkOpening {
    LinkOpening::DefaultApplication {
        target: std::fs::canonicalize(path).unwrap(),
    }
}

#[test]
fn a_relative_path_is_looked_for_in_the_panes_directory() {
    let (_scratch, folder) = folder();
    let notes = write(&folder, "sub/notes.txt", b"notes");

    assert_eq!(opened("sub/notes.txt", &folder), text(&notes));
    assert_eq!(opened("./sub/notes.txt", &folder), text(&notes));
    assert_eq!(opened("notes.txt", &folder), LinkOpening::Refused);
}

#[test]
fn a_path_climbing_with_two_dots_is_handed_over_resolved() {
    let (_scratch, folder) = folder();
    let notes = write(&folder, "sub/notes.txt", b"notes");
    let resolved = std::fs::canonicalize(&notes).unwrap();

    let opening = opened("../sub/notes.txt", &folder.join("sub"));

    assert_eq!(opening, text(&resolved));
}

#[test]
fn a_diffs_side_or_a_path_from_the_root_is_read_from_the_repositorys_root() {
    let (_scratch, root) = folder();
    write(&root, ".git", b"gitdir: /elsewhere");
    let source = write(&root, "src/launch/editor.rs", b"fn main() {}");
    let launch = root.join("src/launch");

    for link in [
        "a/src/launch/editor.rs",
        "b/src/launch/editor.rs",
        "src/launch/editor.rs",
    ] {
        assert_eq!(opened(link, &launch), text(&source), "{link}");
    }
    assert_eq!(
        opened("b/src/launch/editor.rs:3", &launch),
        text_at(&source, Some(3), None)
    );
}

#[test]
fn a_path_in_the_panes_directory_wins_over_the_same_one_under_the_root() {
    let (_scratch, root) = folder();
    std::fs::create_dir(root.join(".git")).unwrap();
    let in_folder_a = write(&root, "a/notes.txt", b"a");
    write(&root, "notes.txt", b"root");

    assert_eq!(opened("a/notes.txt", &root), text(&in_folder_a));
}

#[test]
fn a_line_and_column_are_taken_off_where_no_file_has_the_whole_name() {
    let (_scratch, folder) = folder();
    let source = write(&folder, "src/a.rs", b"fn main() {}");
    let printed = source.display();

    assert_eq!(
        opened(&format!("{printed}:12:5"), &folder),
        text_at(&source, Some(12), Some(5))
    );
    assert_eq!(
        opened("src/a.rs:12", &folder),
        text_at(&source, Some(12), None)
    );
    assert_eq!(
        opened("src/a.rs:12:fn", &folder),
        text_at(&source, Some(12), None)
    );
    for (match_with_a_slash, column) in [("src/a.rs:12://", None), ("src/a.rs:12:5:a/b", Some(5))] {
        assert_eq!(
            opened(match_with_a_slash, &folder),
            text_at(&source, Some(12), column)
        );
    }
    assert_eq!(
        opened(&format!("{}:12:5", url(&source)), &folder),
        text_at(&source, Some(12), Some(5))
    );
    assert_eq!(opened("src/a.rs:0", &folder), text(&source));
    assert_eq!(opened("src/a.rs:x", &folder), LinkOpening::Refused);
    let named_so = write(&folder, "src/a.rs:12", b"fn main() {}");
    assert_eq!(opened("src/a.rs:12", &folder), text(&named_so));
}

#[test]
fn home_and_the_panes_directory_expand_and_no_other_variable() {
    let (_scratch, folder) = folder();
    let notes = write(&folder, "pane/notes.txt", b"notes");
    let in_home = write(&folder, "home/notes.txt", b"notes");
    let (pane, home) = (folder.join("pane"), folder.join("home"));
    let opened = |link: &str| link_opening(link, &pane, Some(&home));

    assert_eq!(opened("$PWD/notes.txt"), text(&notes));
    assert_eq!(opened("$HOME/notes.txt"), text(&in_home));
    assert_eq!(opened("~/notes.txt:2"), text_at(&in_home, Some(2), None));
    assert_eq!(opened("~//notes.txt"), text(&in_home));
    assert_eq!(opened("~/."), in_default_application(&home));
    assert_eq!(opened("$UNSET_IN_TEST/notes.txt"), LinkOpening::Refused);
}

#[test]
fn a_tilde_and_an_accounts_name_are_that_accounts_home() {
    let (_scratch, folder) = folder();
    let account = User::from_uid(nix::unistd::getuid()).unwrap().unwrap();
    let link = |name: &str| link_opening(name, &folder, Some(&folder));

    let its_home = link(&format!("~{}/.", account.name));

    assert_eq!(its_home, in_default_application(&account.dir));
    assert_eq!(link("~no-such-account-in-test/."), LinkOpening::Refused);
}

#[test]
fn an_editor_is_handed_the_name_the_pane_printed_and_where_it_leads() {
    let (_scratch, folder) = folder();
    let notes = write(&folder, "notes.txt", b"notes");
    let link = folder.join("link.txt");
    symlink(&notes, &link).unwrap();

    assert_eq!(opened_path(&link), text(&link));
    assert_eq!(opened(&url(&link), &folder), text(&link));
}

#[test]
fn a_text_file_opens_whatever_its_name_or_mode() {
    let (_scratch, folder) = folder();
    let script = write(&folder, "deploy.sh", b"#!/bin/sh\ntrue\n");
    set_mode(&script, 0o755);
    assert_eq!(opened_path(&script), text(&script));
    for name in [
        "run.py",
        "index.ts",
        "Dockerfile",
        ".gitignore",
        "server.key",
    ] {
        let file = write(&folder, name, b"text\n");
        assert_eq!(opened_path(&file), text(&file), "{name}");
    }
    let empty = write(&folder, "empty.conf", b"");
    assert_eq!(opened_path(&empty), text(&empty));
}

#[test]
fn a_folder_opens_in_its_default_app() {
    let (_scratch, folder) = folder();
    assert_eq!(opened_path(&folder), in_default_application(&folder));
}

#[test]
fn a_document_picture_or_archive_opens_in_its_default_app() {
    let (_scratch, folder) = folder();
    for name in [
        "icon.png",
        "photo.HEIC",
        "song.mp3",
        "clip.ts",
        "source.zip",
        "logs.tar.gz",
        "build.tgz",
        "backup.7z",
        "notes.docx",
        "old.doc",
        "draft.odt",
        "letter.pages",
        "sheet.xlsx",
        "deck.pptx",
        "talk.key",
        "shot.CR3",
        "photo.jxl",
        "render.exr",
        "book.m4b",
        "score.mid",
        "clip.flv",
        "camera.3gp",
        "budget.xlt",
        "slides.pot",
    ] {
        let file = write(&folder, name, b"\0\x01");
        assert_eq!(opened_path(&file), in_default_application(&file), "{name}");
    }
    let report = write(&folder, "report.pdf", b"%PDF-1.4\n1 0 obj\n");
    assert_eq!(opened_path(&report), in_default_application(&report));
}

#[test]
fn a_file_of_any_other_kind_is_refused() {
    let (_scratch, folder) = folder();
    for name in [
        "tool",
        "blob.bin",
        "flow.shortcut",
        "disk.dmg",
        "image.iso",
        "setup.pkg",
        "app.jar",
        "macros.docm",
        "macros.xlsm",
        "macros.pptm",
        "page.webarchive",
        "place.fileloc",
    ] {
        let file = write(&folder, name, b"\xcf\xfa\0\x01");
        assert_eq!(opened_path(&file), LinkOpening::Refused, "{name}");
    }
    assert_eq!(opened_path(Path::new("/dev/null")), LinkOpening::Refused);
}

#[test]
fn a_finder_alias_is_refused_whatever_it_is_named() {
    let (_scratch, folder) = folder();
    for name in ["notes.pdf", "notes.txt", "notes"] {
        let alias = write(&folder, name, b"book\0\0\0\0mark\0\0\0\0rest of a bookmark");
        assert_eq!(opened_path(&alias), LinkOpening::Refused, "{name}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_file_finder_is_told_is_an_alias_is_refused_whatever_it_holds() {
    let (_scratch, folder) = folder();
    let mut finder_info = [0; 32];
    finder_info[8] = 0x80;
    for name in ["notes.pdf", "notes.txt"] {
        let alias = write(&folder, name, b"plain");
        let is_flagged = rustix::fs::setxattr(
            &alias,
            "com.apple.FinderInfo",
            &finder_info,
            rustix::fs::XattrFlags::empty(),
        );
        is_flagged.unwrap();
        assert_eq!(opened_path(&alias), LinkOpening::Refused, "{name}");
    }
}

#[test]
fn a_link_is_judged_by_what_its_name_resolves_to() {
    let (_scratch, folder) = folder();
    let tool = write(&folder, "tool", b"\xcf\xfa\0\x01");
    let disguised = folder.join("readme.pdf");
    symlink(&tool, &disguised).unwrap();

    assert_eq!(opened_path(&disguised), LinkOpening::Refused);
}

#[cfg(target_os = "macos")]
#[test]
fn a_bundle_is_no_folder_to_open() {
    let (_scratch, folder) = folder();
    for name in [
        "Thing.app",
        "Helper.prefPane",
        "Dream.saver",
        "Extra.plugin",
    ] {
        let bundle = folder.join(name);
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        assert_eq!(opened_path(&bundle), LinkOpening::Refused, "{name}");
        let link = url(&bundle);
        assert_eq!(opened(&link, &folder), LinkOpening::Refused, "{link}");
    }
}

#[test]
fn a_file_url_opens_only_a_path_on_this_machine() {
    let (_scratch, folder) = folder();
    let notes = write(&folder, "my notes.txt", b"notes");
    let path = folder.display();
    let this_host = String::from_utf8(this_host_name()).unwrap();

    for link in [
        format!("file://{path}/my%20notes.txt"),
        format!("FILE:{path}/my%20notes.txt"),
        format!("file://LocalHost{path}/my%20notes.txt"),
        format!("file://{this_host}{path}/my%20notes.txt"),
    ] {
        assert_eq!(opened(&link, &folder), text(&notes), "{link}");
    }
    for link in [
        format!("file://server{path}/my%20notes.txt"),
        format!("file://{path}/my%20notes.txt#top"),
        format!("file://{path}/my%20notes.txt?raw=1"),
        "file:my%20notes.txt".to_owned(),
        format!("file://{path}/gone.txt"),
    ] {
        assert_eq!(opened(&link, &folder), LinkOpening::Refused, "{link}");
    }
}
