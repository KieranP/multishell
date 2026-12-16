//! Themes the user puts in the state folder's `themes`, each a `.json` file
//! a built-in's shape; one with a built-in's id replaces it.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{App, AppContext, Global};
use multishell_core::file_write::write_atomically_creating_directory;
use multishell_daemon::FolderWatcher;
use tokio::sync::mpsc;

use super::{Theme, theme_or_default};
use crate::alert_words::AlertWords;
use crate::app::log_error;
use crate::appearance::Appearance;
use crate::platform::open_in_default_application;
use crate::window_requests::draw_in_theme;
use crate::words::t;
use crate::workspace::alert;
use crate::workspace_state::saved_workspace;

const THEMES_FOLDER: &str = "themes";
const EXAMPLES_FOLDER: &str = "examples";
/// A burst of writes is read once it settles, or a save half landed on Linux
/// would be alerted about as a broken theme.
const SETTLE: Duration = Duration::from_millis(250);

/// The themes folder as last read.
#[derive(Default)]
pub(super) struct UserThemes {
    themes: Vec<&'static Theme>,
    /// The files that would not load, each told once while it stays broken.
    broken: BTreeSet<String>,
    reads: u64,
}

impl Global for UserThemes {}

pub(crate) fn themes_folder() -> Option<PathBuf> {
    Some(crate::app::state_paths()?.directory().join(THEMES_FOLDER))
}

/// Reads the folder before the first window draws, then again at each save in
/// it; made first, as a folder not there cannot be watched.
pub(crate) fn watch_user_themes(cx: &mut App) {
    if let Some(folder) = themes_folder() {
        watch_folder(folder, cx);
    }
}

fn watch_folder(folder: PathBuf, cx: &mut App) {
    if let Err(error) = std::fs::create_dir_all(&folder) {
        log_error("making the themes folder", &error);
    }
    adopt(read_user_themes(&folder), cx);
    let (batches, mut changes) = mpsc::unbounded_channel();
    let watcher = match FolderWatcher::start(batches) {
        Ok(watcher) => watcher,
        Err(error) => return log_error("watching the themes folder", &error),
    };
    cx.spawn(async move |cx| {
        watcher.watch_only(&[], std::slice::from_ref(&folder)).await;
        // What was saved while the watch was being armed raised no event.
        cx.update(|cx| reload_from(folder.clone(), cx));
        while changes.recv().await.is_some() {
            cx.background_executor().timer(SETTLE).await;
            while changes.try_recv().is_ok() {}
            cx.update(|cx| reload_from(folder.clone(), cx));
        }
    })
    .detach();
}

/// Settings' button, for a folder whose events do not arrive, a share's say.
pub(crate) fn reload_user_themes(cx: &mut App) {
    if let Some(folder) = themes_folder() {
        reload_from(folder, cx);
    }
}

/// Read off the UI thread. A read overtaken by a later one is dropped, or a
/// slow one would put an older theme back until the next save.
fn reload_from(folder: PathBuf, cx: &mut App) {
    let themes = cx.default_global::<UserThemes>();
    themes.reads += 1;
    let read_number = themes.reads;
    let reading = cx.background_spawn(async move { read_user_themes(&folder) });
    cx.spawn(async move |cx| {
        let read = reading.await;
        cx.update(|cx| {
            if cx.default_global::<UserThemes>().reads == read_number {
                adopt(read, cx);
            }
        });
    })
    .detach();
}

/// Redraws in the theme in force where its file changed, and names the files
/// newly broken in one alert.
fn adopt(read: ReadThemes, cx: &mut App) {
    for (file, error) in &read.broken {
        log_error(&format!("reading the theme {file}"), error);
    }
    let known = cx.default_global::<UserThemes>();
    let fresh: Vec<String> = read
        .broken
        .iter()
        .filter(|(file, _)| !known.broken.contains(file))
        .map(|(file, error)| format!("{file}: {error}"))
        .collect();
    known.broken = read.broken.into_iter().map(|(file, _)| file).collect();
    known.themes = read
        .themes
        .into_iter()
        .map(|theme| for_the_whole_run(theme, &known.themes))
        .collect();
    draw_saved_theme(cx);
    if !fresh.is_empty() {
        let words = AlertWords {
            title: t!("error-theme-unreadable-title"),
            message: fresh.join("\n\n"),
        };
        alert(&words, cx);
    }
}

/// Every view holds its theme for as long as it likes, so one is never freed:
/// each edit that changes a theme costs the few kilobytes it takes.
fn for_the_whole_run(theme: Theme, known: &[&'static Theme]) -> &'static Theme {
    known
        .iter()
        .copied()
        .find(|it| **it == theme)
        .unwrap_or_else(|| Box::leak(Box::new(theme)))
}

fn draw_saved_theme(cx: &mut App) {
    let Some(saved) = saved_workspace(cx).map(|it| it.appearance.theme_id.clone()) else {
        return;
    };
    let theme = theme_or_default(&saved, cx);
    if cx
        .try_global::<Appearance>()
        .is_some_and(|appearance| *appearance.theme != *theme)
    {
        draw_in_theme(theme, cx);
    }
    cx.refresh_windows();
}

/// The folder with its examples beside, opened for the user to copy from.
pub(crate) fn open_themes_folder(cx: &mut App) {
    let Some(folder) = themes_folder() else {
        return;
    };
    let examples = folder.join(EXAMPLES_FOLDER);
    let writing = cx.background_spawn(async move { write_examples(&examples) });
    cx.spawn(async move |cx| {
        let written = writing.await;
        cx.update(|cx| {
            if let Err(error) = written {
                let words = AlertWords {
                    title: t!("error-something-went-wrong"),
                    message: error.to_string(),
                };
                alert(&words, cx);
            }
            open_in_default_application(&folder, cx);
        });
    })
    .detach();
}

/// Each built-in's bytes. One that differs is rewritten, as a stale example
/// hides keys; the copy to edit is the user's own, beside the folder.
fn write_examples(examples: &Path) -> io::Result<()> {
    for (id, text) in super::builtins::FILES {
        let file = examples.join(format!("{id}.json"));
        if !std::fs::read(&file).is_ok_and(|it| it == text.as_bytes()) {
            write_atomically_creating_directory(&file, text.as_bytes())?;
        }
    }
    Ok(())
}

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

pub(super) fn user_themes(cx: &App) -> &[&'static Theme] {
    cx.try_global::<UserThemes>()
        .map_or(&[], |known| &known.themes)
}

pub(super) fn user_theme(id: &str, cx: &App) -> Option<&'static Theme> {
    user_themes(cx).iter().copied().find(|theme| theme.id == id)
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::super::Rgb;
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

    #[test]
    fn a_theme_saved_again_is_drawn_at_once_and_one_unchanged_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let write = |foreground: &str| {
            let text = format!(
                r##"{{ "id": "mine", "name": "Mine", "terminal": {{ "foreground": "{foreground}" }} }}"##
            );
            std::fs::write(folder.path().join("mine.json"), text).unwrap();
        };
        let (_state, mut store) = crate::workspace::tests::store_with_one_project();
        store.set_theme_id("mine");
        let (mut cx, _window) = crate::workspace::tests::window_over(store);
        let reload = |cx: &mut TestAppContext| {
            cx.update(|cx| reload_from(folder.path().to_owned(), cx));
            cx.run_until_parked();
            cx.read(|cx| cx.global::<Appearance>().theme)
        };

        write("#111111");
        let first = reload(&mut cx);
        let unchanged = reload(&mut cx);
        write("#222222");
        let second = reload(&mut cx);

        let foreground =
            |theme: &Theme| theme.terminal_rgb(super::super::TerminalColorKey::Foreground);
        assert_eq!(foreground(first), Rgb::parse_hex("#111111"));
        assert!(std::ptr::eq(first, unchanged));
        assert_eq!(foreground(second), Rgb::parse_hex("#222222"));
    }

    #[test]
    fn a_users_theme_is_listed_in_the_theme_menu() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("mine.json"), MINIMAL).unwrap();
        let (_state, store) = crate::workspace::tests::store_with_one_project();
        let (cx, window) = crate::workspace::tests::window_over(store);
        cx.update(|cx| {
            cx.set_global(crate::window_requests::MainWindow(window));
            reload_from(folder.path().to_owned(), cx);
        });
        cx.run_until_parked();

        let listed = cx.update(crate::menus::menu_items_now);

        let path = ["View", "Theme", "Mine"];
        assert!(listed.iter().any(|item| item.path == path));
    }

    #[test]
    fn a_theme_saved_in_the_watched_folder_is_listed_without_a_reload() {
        let scratch = tempfile::tempdir().unwrap();
        let folder = scratch.path().canonicalize().unwrap().join("themes");
        let cx = TestAppContext::single();
        cx.executor().allow_parking();
        cx.update(|cx| watch_folder(folder.clone(), cx));
        let until = |holds: fn(&UserThemes) -> bool| {
            multishell_test_support::wait::poll_until(Duration::from_secs(20), || {
                cx.executor().advance_clock(SETTLE);
                cx.run_until_parked();
                cx.read(|cx| holds(cx.global::<UserThemes>()))
            })
        };
        let is_armed = until(|known| known.reads > 0);
        std::fs::write(folder.join("mine.json"), MINIMAL).unwrap();

        assert!(is_armed);
        assert!(until(|known| !known.themes.is_empty()));
    }

    #[test]
    fn a_broken_theme_file_is_alerted_once_by_name_until_it_is_fixed() {
        let folder = tempfile::tempdir().unwrap();
        let write =
            |name: &str, text: &str| std::fs::write(folder.path().join(name), text).unwrap();
        let (_state, store) = crate::workspace::tests::store_with_one_project();
        let (mut cx, _window) = crate::workspace::tests::window_over(store);
        let reload = |cx: &mut TestAppContext| {
            cx.update(|cx| reload_from(folder.path().to_owned(), cx));
            cx.run_until_parked();
            let prompt = cx.pending_prompt();
            if prompt.is_some() {
                cx.simulate_prompt_answer("OK");
                cx.run_until_parked();
            }
            prompt.map(|(_, message)| message)
        };

        write("a.json", "{");
        write("b.json", "[]");
        let both = reload(&mut cx).unwrap();
        write("a.json", "{ still");
        let still_broken = reload(&mut cx);
        write("a.json", MINIMAL);
        let one_fixed = reload(&mut cx);
        write("a.json", "{");
        let broken_again = reload(&mut cx).unwrap();

        assert!(
            both.contains("a.json: ") && both.contains("b.json: "),
            "{both}"
        );
        assert_eq!((still_broken, one_fixed), (None, None));
        assert!(
            broken_again.contains("a.json") && !broken_again.contains("b.json"),
            "{broken_again}"
        );
    }

    #[test]
    fn the_examples_are_each_built_ins_bytes_and_an_edited_one_is_put_back() {
        let folder = tempfile::tempdir().unwrap();
        let examples = folder.path().join(EXAMPLES_FOLDER);
        write_examples(&examples).unwrap();
        let edited = examples.join("nord.json");
        std::fs::write(&edited, "{}").unwrap();

        write_examples(&examples).unwrap();

        for (id, text) in super::super::builtins::FILES {
            let file = examples.join(format!("{id}.json"));
            assert_eq!(std::fs::read_to_string(file).unwrap(), *text);
        }
        assert!(read_user_themes(folder.path()).themes.is_empty());
    }
}
