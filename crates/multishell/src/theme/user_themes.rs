//! Themes the user puts in the state folder's `themes`, each a `.json` file
//! a built-in's shape; one with a built-in's id replaces it.

use std::path::Path;
use std::sync::LazyLock;

use super::Theme;
use crate::app::log_error;

const THEMES_FOLDER: &str = "themes";

/// Read once a run: Swift watched the folder, which this build does not yet.
static USER_THEMES: LazyLock<Vec<Theme>> = LazyLock::new(|| {
    let Some(paths) = crate::app::state_paths() else {
        return Vec::new();
    };
    let read = read_user_themes(&paths.directory().join(THEMES_FOLDER));
    for (file, error) in &read.broken {
        log_error(&format!("reading the theme {file}"), error);
    }
    read.themes
});

#[derive(Default)]
struct ReadThemes {
    themes: Vec<Theme>,
    /// By file name, each with why it would not load.
    broken: Vec<(String, String)>,
}

/// Hidden files are skipped, as Finder hides them; no folder is no themes.
fn read_user_themes(folder: &Path) -> ReadThemes {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return ReadThemes::default();
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().map(|it| it.to_string_lossy().into_owned());
            path.extension().is_some_and(|it| it == "json")
                && name.is_some_and(|name| !name.starts_with('.'))
        })
        .collect();
    files.sort();
    let mut read = ReadThemes::default();
    for file in files {
        let name = file
            .file_name()
            .map(|it| it.to_string_lossy().into_owned())
            .unwrap_or_default();
        let loaded = std::fs::read_to_string(&file)
            .map_err(|error| error.to_string())
            .and_then(|text| Theme::from_json(&text).map_err(|error| error.to_string()));
        match loaded {
            Ok(theme) => read.themes.push(theme),
            Err(error) => read.broken.push((name, error)),
        }
    }
    read
}

pub(super) fn user_themes() -> &'static [Theme] {
    &USER_THEMES
}

pub(super) fn user_theme(id: &str) -> Option<&'static Theme> {
    USER_THEMES.iter().find(|theme| theme.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = r#"{ "id": "mine", "name": "Mine", "is_dark": false }"#;

    #[test]
    fn json_files_in_the_folder_load_and_broken_or_hidden_ones_do_not() {
        let folder = tempfile::tempdir().expect("a scratch folder");
        let write = |name: &str, text: &str| {
            std::fs::write(folder.path().join(name), text).expect("a theme file");
        };
        write("mine.json", MINIMAL);
        write("broken.json", "{");
        write(".hidden.json", MINIMAL);
        write("notes.txt", MINIMAL);
        let read = read_user_themes(folder.path());
        let ids: Vec<&str> = read.themes.iter().map(|it| it.id.as_str()).collect();
        assert_eq!(ids, ["mine"]);
        let broken: Vec<&str> = read.broken.iter().map(|(it, _)| it.as_str()).collect();
        assert_eq!(broken, ["broken.json"]);
    }

    #[test]
    fn a_missing_themes_folder_reads_as_none() {
        let folder = tempfile::tempdir().expect("a scratch folder");
        let read = read_user_themes(&folder.path().join(THEMES_FOLDER));
        assert!(read.themes.is_empty() && read.broken.is_empty());
    }
}
