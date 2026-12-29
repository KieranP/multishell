use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use multishell_core::shared::text::without_byte_order_mark;

use super::config_line;
use super::setting::Setting;

/// Both names in each place Ghostty reads, in its `loadDefaultFiles` order:
/// the XDG directory, then on a Mac the Application Support one.
pub(super) fn default_files(home: &Path, xdg_config_home: Option<&Path>) -> Vec<PathBuf> {
    let xdg = xdg_config_home
        .filter(|path| path.is_absolute())
        .map_or_else(|| home.join(".config"), Path::to_path_buf)
        .join("ghostty");
    let mut directories = vec![xdg];
    if cfg!(target_os = "macos") {
        directories.push(home.join("Library/Application Support/com.mitchellh.ghostty"));
    }
    directories
        .into_iter()
        .flat_map(|directory| [directory.join("config"), directory.join("config.ghostty")])
        .collect()
}

/// Every setting in the files and their includes, each read after the files queued
/// before it and only once, which ends a cycle; a missing one costs nothing.
pub(super) fn settings(roots: &[PathBuf], home: &Path) -> Vec<Setting> {
    let mut queue: VecDeque<PathBuf> = roots.iter().cloned().collect();
    let mut seen = HashSet::new();
    let mut settings = Vec::new();
    while let Some(path) = queue.pop_front() {
        let identity = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if !seen.insert(identity) {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        // Ghostty reads lines as bytes, so a Latin-1 comment costs it nothing.
        let text = String::from_utf8_lossy(&bytes);
        let text = without_byte_order_mark(&text);
        let directory = path.parent().unwrap_or(Path::new("/"));
        for setting in config_line::lines(text).filter_map(config_line::setting) {
            if setting.key == "config-file" {
                queue.extend(included_path(&setting.value, directory, home));
            } else if setting.key == "background-image" {
                settings.push(with_absolute_path(setting, directory, home));
            } else {
                settings.push(setting);
            }
        }
    }
    settings
}

/// An empty path stays so, which puts the key back to none.
fn with_absolute_path(setting: Setting, directory: &Path, home: &Path) -> Setting {
    match included_path(&setting.value, directory, home) {
        Some(path) => Setting {
            value: path.to_string_lossy().into_owned(),
            ..setting
        },
        None => setting,
    }
}

/// Ghostty unquotes the line before its path parser reads the `?` and
/// unquotes again, so `"?x"` and `?"x"` both name x.
fn included_path(value: &str, directory: &Path, home: &Path) -> Option<PathBuf> {
    let path = config_line::unquoted(value.strip_prefix('?').unwrap_or(value));
    if path.is_empty() {
        return None;
    }
    Some(if let Some(in_home) = path.strip_prefix("~/") {
        home.join(in_home)
    } else if path.starts_with('/') {
        PathBuf::from(path)
    } else {
        directory.join(path)
    })
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    fn keys_and_values(settings: &[Setting]) -> Vec<(String, String)> {
        settings
            .iter()
            .map(|setting| (setting.key.clone(), setting.value.clone()))
            .collect()
    }

    #[test]
    fn both_file_names_are_read_in_the_xdg_directory_first() {
        let files = default_files(Path::new("/home/a"), None);
        assert_eq!(files[0], Path::new("/home/a/.config/ghostty/config"));
        assert_eq!(
            files[1],
            Path::new("/home/a/.config/ghostty/config.ghostty")
        );
        if cfg!(target_os = "macos") {
            assert_eq!(
                files[2],
                Path::new("/home/a/Library/Application Support/com.mitchellh.ghostty/config")
            );
            assert_eq!(files.len(), 4);
        } else {
            assert_eq!(files.len(), 2);
        }
    }

    #[test]
    fn an_absolute_xdg_config_home_replaces_the_dot_config_directory() {
        let files = default_files(Path::new("/home/a"), Some(Path::new("/xdg")));
        assert_eq!(files[0], Path::new("/xdg/ghostty/config"));
        let relative = default_files(Path::new("/home/a"), Some(Path::new("xdg")));
        assert_eq!(relative[0], Path::new("/home/a/.config/ghostty/config"));
    }

    #[test]
    fn an_included_file_is_read_after_the_file_that_names_it_and_from_beside_it() {
        let dir = scratch_dir("config-files");
        fs::write(
            dir.path().join("config"),
            "config-file = more\nfont-size = 9\n",
        )
        .unwrap();
        fs::write(dir.path().join("more"), "font-size = 11\n").unwrap();
        let read = settings(&[dir.path().join("config")], dir.path());
        assert_eq!(
            keys_and_values(&read),
            [
                ("font-size".to_owned(), "9".to_owned()),
                ("font-size".to_owned(), "11".to_owned())
            ]
        );
    }

    #[test]
    fn a_quoted_optional_include_is_followed_either_way_round() {
        let dir = scratch_dir("config-files");
        fs::write(
            dir.path().join("config"),
            "config-file = \"?one\"\nconfig-file = ?\"two\"\n",
        )
        .unwrap();
        fs::write(dir.path().join("one"), "term = one\n").unwrap();
        fs::write(dir.path().join("two"), "term = two\n").unwrap();
        let read = settings(&[dir.path().join("config")], dir.path());
        let values: Vec<&str> = read.iter().map(|setting| setting.value.as_str()).collect();
        assert_eq!(values, ["one", "two"]);
    }

    #[test]
    fn an_include_cycle_reads_each_file_once() {
        let dir = scratch_dir("config-files");
        fs::write(dir.path().join("a"), "config-file = b\nterm = a\n").unwrap();
        fs::write(dir.path().join("b"), "config-file = a\nterm = b\n").unwrap();
        let read = settings(&[dir.path().join("a")], dir.path());
        assert_eq!(read.len(), 2);
    }

    #[test]
    fn an_include_in_home_is_read_from_home() {
        let dir = scratch_dir("config-files");
        fs::create_dir(dir.path().join("elsewhere")).unwrap();
        fs::write(
            dir.path().join("elsewhere/config"),
            "config-file = ~/extra\n",
        )
        .unwrap();
        fs::write(dir.path().join("extra"), "term = home\n").unwrap();
        let read = settings(&[dir.path().join("elsewhere/config")], dir.path());
        assert_eq!(read[0].value, "home");
    }

    #[test]
    fn a_missing_file_costs_nothing() {
        let dir = scratch_dir("config-files");
        fs::write(dir.path().join("config"), "config-file = gone\nterm = x\n").unwrap();
        let read = settings(
            &[dir.path().join("absent"), dir.path().join("config")],
            dir.path(),
        );
        assert_eq!(
            keys_and_values(&read),
            [("term".to_owned(), "x".to_owned())]
        );
    }

    #[test]
    fn a_file_opening_with_a_byte_order_mark_keeps_its_first_line() {
        let dir = scratch_dir("config-files");
        fs::write(dir.path().join("config"), "\u{FEFF}term = first\n").unwrap();
        let read = settings(&[dir.path().join("config")], dir.path());
        assert_eq!(read[0].key, "term");
    }

    #[test]
    fn a_byte_past_utf8_costs_only_its_own_line() {
        let dir = scratch_dir("config-files");
        fs::write(
            dir.path().join("config"),
            b"# caf\xe9\nterm = after\n".as_slice(),
        )
        .unwrap();
        let read = settings(&[dir.path().join("config")], dir.path());
        assert_eq!(
            keys_and_values(&read),
            [("term".to_owned(), "after".to_owned())]
        );
    }

    #[test]
    fn a_file_with_windows_line_endings_is_read_line_by_line() {
        let dir = scratch_dir("config-files");
        fs::write(
            dir.path().join("config"),
            "font-size = 13\r\nconfig-file = more\r\ncursor-style = bar\r\n",
        )
        .unwrap();
        fs::write(dir.path().join("more"), "term = x\r\n").unwrap();
        let read = settings(&[dir.path().join("config")], dir.path());
        assert_eq!(
            keys_and_values(&read),
            [
                ("font-size".to_owned(), "13".to_owned()),
                ("cursor-style".to_owned(), "bar".to_owned()),
                ("term".to_owned(), "x".to_owned())
            ]
        );
    }
}
