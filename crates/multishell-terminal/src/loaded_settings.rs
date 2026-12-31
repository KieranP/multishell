//! The user's Ghostty configuration as last read, off the main thread each time.

use std::path::PathBuf;
use std::thread::JoinHandle;

use gpui::{App, Global};
use multishell_core::process_log::log_line;

use super::background_image::follow_background_image;
use super::config::{ReadSettings, Setting, TerminalSettings};

/// Panes follow it as it changes.
pub struct LoadedSettings {
    pub settings: TerminalSettings,
    folders: ConfigFolders,
}

impl Global for LoadedSettings {}

/// Where the settings' files are looked for.
#[derive(Clone)]
struct ConfigFolders {
    home: PathBuf,
    xdg_config_home: Option<PathBuf>,
}

impl ConfigFolders {
    fn read(&self) -> ReadSettings {
        TerminalSettings::load(&self.home, self.xdg_config_home.as_deref())
    }
}

/// The first read, begun before there is an app to run it.
pub struct SettingsBeingRead {
    folders: ConfigFolders,
    /// `None` where no thread could be started, which leaves the read to the wait.
    reading: Option<JoinHandle<ReadSettings>>,
}

impl SettingsBeingRead {
    /// Called once the PNG decoder is set, as the engine takes none after its first use.
    pub fn of_account(home: PathBuf) -> SettingsBeingRead {
        SettingsBeingRead::begun_in(ConfigFolders {
            home,
            xdg_config_home: std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        })
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn of_home_for_test(home: &std::path::Path) -> SettingsBeingRead {
        SettingsBeingRead::begun_in(ConfigFolders {
            home: home.to_path_buf(),
            xdg_config_home: None,
        })
    }

    fn begun_in(folders: ConfigFolders) -> SettingsBeingRead {
        let read = folders.clone();
        let thread = std::thread::Builder::new().name("terminal-settings".to_owned());
        SettingsBeingRead {
            folders,
            reading: thread.spawn(move || read.read()).ok(),
        }
    }

    /// Waits, as a pane drawn before its settings came would change its look at once.
    pub fn wait_and_load(self, cx: &mut App) {
        let read = self.reading.and_then(|reading| reading.join().ok());
        let read = read.unwrap_or_else(|| self.folders.read());
        log_newly_refused(read.refused, cx);
        cx.set_global(LoadedSettings {
            settings: read.settings,
            folders: self.folders,
        });
        follow_background_image(cx);
    }
}

/// One reread runs at a time, so the settings read last are those kept.
#[derive(Default)]
struct SettingsReread {
    is_asked_for: bool,
    is_under_way: bool,
    /// The last read's, kept apart from `LoadedSettings`, whose every change reaches the panes.
    refused: Vec<Setting>,
}

impl Global for SettingsReread {}

/// The file is edited in another app, so coming back to this one is when it can
/// have changed. The panes that come to the front together share a read.
pub fn queue_settings_reread(cx: &mut App) {
    let reread = cx.default_global::<SettingsReread>();
    reread.is_asked_for = true;
    if std::mem::replace(&mut reread.is_under_way, true) {
        return;
    }
    cx.spawn(async move |cx| {
        while let Some(folders) = cx.update(folders_to_reread) {
            let reading = async move { folders.read() };
            let read = cx.background_executor().spawn(reading).await;
            cx.update(|cx| {
                log_newly_refused(read.refused, cx);
                take_reread_settings(read.settings, cx);
            });
        }
    })
    .detach();
}

/// `None` ends the reread under way, nothing having asked for another since.
fn folders_to_reread(cx: &mut App) -> Option<ConfigFolders> {
    let reread = cx.global_mut::<SettingsReread>();
    reread.is_under_way = std::mem::take(&mut reread.is_asked_for);
    reread
        .is_under_way
        .then(|| cx.global::<LoadedSettings>().folders.clone())
}

/// Each line once while it stays, as the files are read at every return to the app.
fn log_newly_refused(refused: Vec<Setting>, cx: &mut App) {
    let known = &mut cx.default_global::<SettingsReread>().refused;
    for Setting { key, value } in refused.iter().filter(|line| !known.contains(line)) {
        log_line(format!(
            "left out a Ghostty config line, its value not one taken here: {key} = {value}"
        ));
    }
    *known = refused;
}

/// Only a change reaches the panes.
fn take_reread_settings(settings: TerminalSettings, cx: &mut App) {
    if settings != cx.global::<LoadedSettings>().settings {
        cx.global_mut::<LoadedSettings>().settings = settings;
        follow_background_image(cx);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::SystemTime;

    use gpui::{Subscription, TestAppContext};
    use multishell_core::process_log::lines_logged_since;
    use multishell_test_support::scratch::scratch_dir;
    use tempfile::TempDir;

    use super::*;

    struct EditedConfig {
        cx: TestAppContext,
        home: TempDir,
        changes: Rc<Cell<usize>>,
        _observer: Subscription,
    }

    impl EditedConfig {
        fn loaded(text: &str) -> EditedConfig {
            let home = scratch_dir("loaded-settings");
            write_config(&home, text);
            let cx = TestAppContext::single();
            let changes = Rc::new(Cell::new(0));
            let _observer = cx.update(|cx| {
                SettingsBeingRead::of_home_for_test(home.path()).wait_and_load(cx);
                let changes = changes.clone();
                cx.observe_global::<LoadedSettings>(move |_| changes.set(changes.get() + 1))
            });
            EditedConfig {
                cx,
                home,
                changes,
                _observer,
            }
        }

        fn blinks(&self) -> Option<bool> {
            self.cx
                .read(|cx| cx.global::<LoadedSettings>().settings.cursor_blinks)
        }
    }

    fn write_config(home: &TempDir, text: &str) {
        let folder = home.path().join(".config/ghostty");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("config"), text).unwrap();
    }

    #[test]
    fn the_first_settings_are_the_users_and_no_pane_sees_others_before_them() {
        let config = EditedConfig::loaded("cursor-style-blink = false\n");

        assert_eq!(config.blinks(), Some(false));
        assert_eq!(config.changes.get(), 0);
    }

    #[test]
    fn coming_back_to_the_app_picks_up_a_changed_config() {
        let config = EditedConfig::loaded("cursor-style-blink = true\n");
        write_config(&config.home, "cursor-style-blink = false\n");

        config.cx.update(|cx| {
            queue_settings_reread(cx);
            queue_settings_reread(cx);
        });
        config.cx.run_until_parked();

        assert_eq!(config.blinks(), Some(false));
        assert_eq!(config.changes.get(), 1);
    }

    #[test]
    fn an_unchanged_config_reaches_no_pane() {
        let config = EditedConfig::loaded("cursor-style-blink = true\n");

        config.cx.update(queue_settings_reread);
        config.cx.run_until_parked();

        assert_eq!(config.changes.get(), 0);
    }

    #[test]
    fn a_line_refused_for_its_value_is_logged_once_until_it_changes_and_one_not_read_never_is() {
        let before = SystemTime::now();
        let logged = || -> Vec<String> {
            let lines = lines_logged_since(before).into_iter();
            let texts = lines.map(|line| line.text);
            texts.filter(|text| text.contains("wobbly")).collect()
        };
        let refusal = |line: &str| {
            format!("left out a Ghostty config line, its value not one taken here: {line}")
        };
        let unread = "window-vsync = wobbly\ncommand = wobbly\n";
        let config = EditedConfig::loaded(&format!("cursor-style = wobbly 1\n{unread}"));
        let reread = |text: &str| {
            write_config(&config.home, text);
            config.cx.update(queue_settings_reread);
            config.cx.run_until_parked();
        };
        assert_eq!(logged(), [refusal("cursor-style = wobbly 1")]);

        reread("cursor-style = wobbly 1\n");
        assert_eq!(logged().len(), 1);

        reread("cursor-style = wobbly 1\ncursor-style = wobbly 2\n");
        assert_eq!(logged()[1..], [refusal("cursor-style = wobbly 2")]);
        assert_eq!(config.changes.get(), 0);

        reread("cursor-style = bar\n");
        reread("cursor-style = wobbly 1\n");
        assert_eq!(logged()[2..], [refusal("cursor-style = wobbly 1")]);
    }

    #[test]
    fn a_reread_asked_for_at_any_point_of_another_leaves_the_file_as_it_is_then() {
        for steps_of_the_first in 0..8 {
            let config = EditedConfig::loaded("cursor-style-blink = true\n");
            write_config(&config.home, "cursor-style-blink = false\n");
            config.cx.update(queue_settings_reread);
            for _ in 0..steps_of_the_first {
                config.cx.executor().tick();
            }

            write_config(&config.home, "cursor-style-blink = true\n");
            config.cx.update(queue_settings_reread);
            config.cx.run_until_parked();

            assert_eq!(config.blinks(), Some(true), "{steps_of_the_first}");
        }
    }

    #[test]
    fn a_reread_reads_the_file_off_the_main_thread() {
        let config = EditedConfig::loaded("cursor-style-blink = true\n");
        write_config(&config.home, "cursor-style-blink = false\n");

        config.cx.update(queue_settings_reread);

        assert_eq!(config.blinks(), Some(true));
        config.cx.run_until_parked();
        assert_eq!(config.blinks(), Some(false));
    }
}
