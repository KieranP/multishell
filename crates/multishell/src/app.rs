use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Action, App, KeyBinding, KeyBindingContextPredicate, Menu, MenuItem, OperatingSystem,
    TitlebarOptions, WindowBounds, WindowOptions, actions, point, prelude::*, px,
};

use multishell_daemon::{
    BroughtForward, StatePaths, bring_running_copy_forward, raise_open_file_limit,
};

use crate::agents;
use crate::appearance::{Appearance, chosen_ui_font_family};
use crate::components::text_field;
use crate::files;
use crate::files_panel::{self, PanelPage};
use crate::find;
use crate::git_state;
use crate::helper_hand_over;
use crate::hosts::Hosts;
use crate::icons::Icons;
use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use crate::notifications;
use crate::platform;
use crate::quick_switcher;
use crate::quitting;
use crate::review_comments;
use crate::screenshot;
use crate::settings;
use crate::shared_settings;
use crate::tabs;
use crate::terminal;
use crate::terminal::unsafe_paste_sheet;
use crate::theme::{self, Theme, default_theme, theme_or_default};
use crate::window_frame::{self, MINIMUM_WINDOW_SIZE};
use crate::window_requests::MainWindow;
use crate::words::t;
use crate::workspace::{Workspace, show_alerts_before_window};
use crate::workspace_state::{self, saved_workspace};
use crate::worktrees;

actions!(
    multishell,
    [
        Quit,
        ToggleAgentBoard,
        FilterProjects,
        ShowFilesPane,
        ShowChangesPane,
        ShowSearchPane,
        ToggleQuickSwitcher,
        ToggleQuickSwitcherCommands,
        ShowSettings
    ]
);

const APP_NAME: &str = "Multishell";
/// The window's app id on Linux, which names its desktop entry.
pub(crate) const APP_ID: &str = "multishell";
/// Centres macOS's 14 pt buttons in the 40 pt header band, and sets them as
/// far in from the window's left edge.
const TRAFFIC_LIGHT_INSET: f32 = 13.0;
const SHELL_SETTLE_BEFORE_SHOT: Duration = Duration::from_secs(1);

/// This build's state folder. A test gets none, so it never reads the
/// account's widths or themes.
pub(crate) fn state_paths() -> Option<StatePaths> {
    if cfg!(test) {
        None
    } else {
        StatePaths::for_this_build()
    }
}

fn takes_no_focus() -> bool {
    screenshot::requested_path().is_some() || screenshot::is_unattended_run()
}

/// Long for a running copy to answer; one still opening its window is waited for.
const RUNNING_COPY_PATIENCE: Duration = Duration::from_secs(5);

/// Before anything of the state folder is read, so a second copy writes nothing
/// there. One not brought forward goes on to its alert, the socket being held.
fn is_running_copy_brought_forward() -> bool {
    !takes_no_focus()
        && state_paths().is_some_and(|paths| {
            let socket = paths.socket_file();
            bring_running_copy_forward(&socket, RUNNING_COPY_PATIENCE) == BroughtForward::Done
        })
}

/// Starts the app and opens the workspace window; returns when the app quits,
/// or at once where a copy of this build was running and came forward.
pub fn run() {
    helper_hand_over::become_helper_if_asked();
    if is_running_copy_brought_forward() {
        return;
    }
    raise_open_file_limit();
    let application = gpui_platform::application().with_assets(Icons);
    application.run(|cx: &mut App| {
        cx.on_action(|_: &Quit, cx| quitting::request_quit(cx));
        cx.on_action(|_: &ToggleAgentBoard, cx| agents::toggle_board(cx));
        cx.on_action(|_: &ShowFilesPane, cx| files_panel::toggle_pane(PanelPage::Files, cx));
        cx.on_action(|_: &ShowChangesPane, cx| {
            files_panel::toggle_pane(PanelPage::Changes, cx);
        });
        cx.on_action(|_: &ShowSearchPane, cx| files_panel::toggle_pane(PanelPage::Search, cx));
        cx.on_action(|_: &ShowSettings, cx| settings::show_from_menu(cx));
        notifications::init(cx);
        workspace_state::load(cx);
        theme::watch_user_themes(cx);
        let (theme, ui_font_size) = saved_appearance(cx);
        cx.set_global(Appearance {
            theme,
            metrics: Metrics::new(ui_font_size),
            ui_font_family: chosen_ui_font_family(saved_ui_font_name(cx).as_deref(), cx),
        });
        terminal::init(cx);
        if let Err(error) = Hosts::start(cx) {
            log_error("starting this machine's terminal daemon", &error);
        }
        // Once the socket is known to be ours: a second copy would take the running one's.
        if !workspace_state::yields_to_running_copy(cx) {
            notifications::withdraw_last_runs(cx);
        }
        let screenshot_path = screenshot::requested_path();
        let is_unattended = takes_no_focus();
        // No window of an unattended run comes to the front, and its git
        // state must still be read.
        git_state::start(is_unattended, cx);
        platform::follow_reduce_motion(cx);
        worktrees::refresh_every_project(cx);
        worktrees::tell_if_git_is_missing(cx);
        bind_keys(cx);
        cx.set_menus(app_menus());
        open_workspace_window(cx, screenshot_path, is_unattended);
        review_comments::start(cx);
        if !is_unattended {
            cx.activate(true);
        }
    });
}

/// The menu bar, which `ui menu` reaches by its items' names too.
fn app_menus() -> Vec<Menu> {
    vec![
        Menu::new(APP_NAME).items([
            MenuItem::action(t!("menu-settings"), ShowSettings),
            MenuItem::separator(),
            MenuItem::action(t!("menu-quit"), Quit),
        ]),
        Menu::new(t!("menu-view")).items([
            MenuItem::action(t!("menu-quick-switcher"), ToggleQuickSwitcher),
            MenuItem::action(
                t!("menu-quick-switcher-commands"),
                ToggleQuickSwitcherCommands,
            ),
            MenuItem::separator(),
            MenuItem::action(t!("label-agents-dashboard"), ToggleAgentBoard),
            MenuItem::action(t!("menu-filter-projects"), FilterProjects),
            MenuItem::separator(),
            MenuItem::action(t!("menu-files-pane"), ShowFilesPane),
            MenuItem::action(t!("menu-changes-pane"), ShowChangesPane),
            MenuItem::action(t!("menu-search-pane"), ShowSearchPane),
        ]),
    ]
}

/// What the menu item at `path`, a menu's name then each item's, runs.
pub(crate) fn menu_action(path: &[String]) -> Option<Box<dyn Action>> {
    let (menu_name, item_names) = path.split_first()?;
    let menu = app_menus()
        .into_iter()
        .find(|menu| menu.name.as_ref() == menu_name)?;
    let mut items = menu.items;
    let (last, submenus) = item_names.split_last()?;
    for name in submenus {
        items = items.into_iter().find_map(|item| match item {
            MenuItem::Submenu(menu) if menu.name.as_ref() == name => Some(menu.items),
            _ => None,
        })?;
    }
    items.into_iter().find_map(|item| match item {
        MenuItem::Action { name, action, .. } if name.as_ref() == last => Some(action),
        _ => None,
    })
}

/// A menu item the quick switcher's Commands scope lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MenuCommand {
    /// The menu's name, then each item's.
    pub(crate) path: Vec<String>,
    /// The keys as the menu draws them.
    pub(crate) shortcut: Option<String>,
    pub(crate) is_checked: bool,
    pub(crate) is_in_app_menu: bool,
}

/// Every enabled item of the menu bar but the switcher's own, in order. Two of
/// one path would only ever run the first, so a later one is left out.
pub(crate) fn menu_commands(os: OperatingSystem) -> Vec<MenuCommand> {
    let shortcuts = app_shortcuts(os);
    let mut commands: Vec<MenuCommand> = Vec::new();
    for (index, menu) in app_menus().into_iter().enumerate() {
        let path = vec![menu.name.to_string()];
        let mut items = Vec::new();
        menu_items(menu.items, path, &mut items);
        for (path, action, is_checked) in items {
            let is_switchers_own = action.partial_eq(&ToggleQuickSwitcher)
                || action.partial_eq(&ToggleQuickSwitcherCommands);
            if is_switchers_own || commands.iter().any(|it| it.path == path) {
                continue;
            }
            let keys = shortcuts
                .iter()
                .find(|(_, bound)| bound.partial_eq(action.as_ref()))
                .map(|(keys, _)| shortcut_label(keys, os));
            commands.push(MenuCommand {
                path,
                shortcut: keys,
                is_checked,
                is_in_app_menu: index == 0,
            });
        }
    }
    commands
}

/// The enabled items under `path`, submenus walked in place.
fn menu_items(
    items: Vec<MenuItem>,
    path: Vec<String>,
    found: &mut Vec<(Vec<String>, Box<dyn Action>, bool)>,
) {
    for item in items {
        match item {
            MenuItem::Action {
                name,
                action,
                checked,
                disabled: false,
                ..
            } => {
                let mut item_path = path.clone();
                item_path.push(name.to_string());
                found.push((item_path, action, checked));
            }
            MenuItem::Submenu(menu) => {
                let mut menu_path = path.clone();
                menu_path.push(menu.name.to_string());
                menu_items(menu.items, menu_path, found);
            }
            _ => {}
        }
    }
}

fn saved_ui_font_name(cx: &App) -> Option<String> {
    saved_workspace(cx).and_then(|it| it.appearance.ui_font_name.clone())
}

/// The theme and UI font size the state file names, the defaults where it
/// was not read.
fn saved_appearance(cx: &App) -> (&'static Theme, f32) {
    saved_workspace(cx).map_or((default_theme(), DEFAULT_UI_FONT_SIZE), |workspace| {
        let appearance = &workspace.appearance;
        (
            theme_or_default(&appearance.theme_id, cx),
            appearance.ui_font_size as f32,
        )
    })
}

/// Bound wherever the keyboard is. Ctrl+Shift+A is the terminal's Select
/// All off macOS, so the board takes Ctrl+Alt+A there.
fn app_shortcuts(os: OperatingSystem) -> Vec<Shortcut> {
    vec![
        (window_keys(os, "cmd-q", "ctrl-shift-q"), Box::new(Quit)),
        (window_keys(os, "cmd-,", "ctrl-,"), Box::new(ShowSettings)),
        (
            window_keys(os, "cmd-shift-a", "ctrl-alt-a"),
            Box::new(ToggleAgentBoard),
        ),
        (filter_projects_keys(os), Box::new(FilterProjects)),
        (
            window_keys(os, "cmd-p", "ctrl-shift-p"),
            Box::new(ToggleQuickSwitcher),
        ),
        (
            switcher_commands_keys(os),
            Box::new(ToggleQuickSwitcherCommands),
        ),
        (
            window_keys(os, "cmd-shift-f", "ctrl-alt-f"),
            Box::new(ShowFilesPane),
        ),
        (
            window_keys(os, "cmd-shift-c", "ctrl-alt-c"),
            Box::new(ShowChangesPane),
        ),
        (
            window_keys(os, "cmd-shift-s", "ctrl-alt-s"),
            Box::new(ShowSearchPane),
        ),
    ]
}

pub(crate) fn filter_projects_keys(os: OperatingSystem) -> &'static str {
    window_keys(os, "alt-cmd-p", "ctrl-alt-p")
}

/// Off macOS Ctrl+Alt+P is Filter Projects, so Commands adds Shift to it.
fn switcher_commands_keys(os: OperatingSystem) -> &'static str {
    window_keys(os, "cmd-shift-p", "ctrl-alt-shift-p")
}

/// Picks `mac` on macOS and `other` elsewhere. Off macOS a window command adds
/// Shift, as Ghostty's do, since Ctrl+letter belongs to readline and the tty.
pub(crate) fn window_keys(
    os: OperatingSystem,
    mac: &'static str,
    other: &'static str,
) -> &'static str {
    if os == OperatingSystem::Mac {
        mac
    } else {
        other
    }
}

/// Keys as GPUI spells them (`cmd-shift-d`), as a menu or tooltip names
/// them: `⇧⌘D` in Apple's modifier order on macOS, `Ctrl+Alt+D` elsewhere.
pub(crate) fn shortcut_label(keys: &str, os: OperatingSystem) -> String {
    let mut parts: Vec<&str> = keys.split('-').collect();
    let key = parts.pop().unwrap_or_default();
    let key = match key.chars().count() {
        1 => key.to_uppercase(),
        _ => capitalized(key),
    };
    if os == OperatingSystem::Mac {
        const MAC_ORDER: [(&str, &str); 4] =
            [("ctrl", "⌃"), ("alt", "⌥"), ("shift", "⇧"), ("cmd", "⌘")];
        let modifiers: String = MAC_ORDER
            .iter()
            .filter(|(name, _)| parts.contains(name))
            .map(|(_, symbol)| *symbol)
            .collect();
        return format!("{modifiers}{key}");
    }
    let mut words: Vec<String> = parts.into_iter().map(capitalized).collect();
    words.push(key);
    words.join("+")
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn bind_keys(cx: &mut App) {
    let os = cx.platform_info().os;
    for (keys, action) in app_shortcuts(os) {
        match KeyBinding::load(keys, action, None, false, None, cx) {
            Ok(binding) => cx.bind_keys([binding]),
            Err(error) => log_error(&format!("binding {keys}"), &error),
        }
    }
    bind_keys_in(tabs::KEY_CONTEXT, tabs::shortcuts(os), cx);
    bind_keys_in(files::KEY_CONTEXT, files::shortcuts(os), cx);
    bind_keys_in(text_field::KEY_CONTEXT, text_field::shortcuts(), cx);
    bind_keys_in(terminal::FIND_KEY_CONTEXT, terminal::find_shortcuts(os), cx);
    bind_keys_in(
        terminal::FIND_FIELD_KEY_CONTEXT,
        find::field_shortcuts(),
        cx,
    );
    bind_keys_in(files::FIND_FIELD_KEY_CONTEXT, find::field_shortcuts(), cx);
    bind_keys_in(
        files_panel::SEARCH_KEY_CONTEXT,
        files_panel::search_shortcuts(),
        cx,
    );
    bind_keys_in(
        text_field::MULTI_LINE_KEY_CONTEXT,
        text_field::multi_line_shortcuts(),
        cx,
    );
    bind_keys_in(quick_switcher::KEY_CONTEXT, quick_switcher::shortcuts(), cx);
    bind_keys_in(
        quick_switcher::FIELD_KEY_CONTEXT,
        quick_switcher::field_shortcuts(),
        cx,
    );
    bind_keys_in(
        shared_settings::KEY_CONTEXT,
        shared_settings::shortcuts(),
        cx,
    );
    bind_keys_in(
        unsafe_paste_sheet::KEY_CONTEXT,
        unsafe_paste_sheet::shortcuts(),
        cx,
    );
    settings::bind_keys(os, cx);
}

/// Keys as GPUI spells them and the action they run.
pub(crate) type Shortcut = (&'static str, Box<dyn Action>);

/// Binds each shortcut where the focused view's key context matches
/// `context`, `TextField` or `QuickSwitcher > TextField`.
pub(crate) fn bind_keys_in(context: &str, shortcuts: Vec<Shortcut>, cx: &mut App) {
    let predicate = match KeyBindingContextPredicate::parse(context) {
        Ok(predicate) => Rc::new(predicate),
        Err(error) => return log_error(&format!("reading the key context {context}"), &error),
    };
    for (keys, action) in shortcuts {
        match KeyBinding::load(keys, action, Some(predicate.clone()), false, None, cx) {
            Ok(binding) => cx.bind_keys([binding]),
            Err(error) => log_error(&format!("binding {keys}"), &error),
        }
    }
}

/// An unattended run, a shot or a script driving the helper, never takes
/// focus from the user's work.
fn open_workspace_window(cx: &mut App, screenshot_path: Option<PathBuf>, is_unattended: bool) {
    let requested_size = screenshot::requested_window_size();
    let place = match requested_size {
        Some(window_size) => window_frame::centered(window_size, cx),
        None => window_frame::opening_place(cx),
    };
    let window_bounds = place.bounds;
    // A size asked for one run is not where the user left the window.
    let frame_file = window_frame::frame_file().filter(|_| requested_size.is_none());
    let options = WindowOptions {
        window_bounds: Some(window_bounds),
        display_id: place.screen,
        window_min_size: Some(MINIMUM_WINDOW_SIZE),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(TRAFFIC_LIGHT_INSET), px(TRAFFIC_LIGHT_INSET))),
        }),
        focus: !is_unattended,
        show: !is_unattended || screenshot::SHOWS_WINDOW_FOR_SHOT,
        app_id: Some(APP_ID.to_owned()),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        // macOS 27 opens the content a point taller than asked; a resize holds.
        if let WindowBounds::Windowed(bounds) = window_bounds {
            window.resize(bounds.size);
        }
        if let Some(path) = screenshot_path {
            let handle = window.window_handle();
            // Queued behind the resize, which the platform applies on a later turn,
            // and after the first tab's shell has drawn its prompt.
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(SHELL_SETTLE_BEFORE_SHOT)
                    .await;
                let shot = handle.update(cx, |_, window, cx| {
                    screenshot::save_when_drawn_and_quit(window, cx, path);
                });
                if let Err(error) = shot {
                    log_error("taking the screenshot", &error);
                }
            })
            .detach();
        }
        cx.new(|cx| {
            cx.observe_window_activation(window, |_, window, cx| {
                git_state::set_frontmost(window.is_window_active(), cx);
                if window.is_window_active() {
                    platform::follow_reduce_motion(cx);
                }
            })
            .detach();
            if let Some(file) = frame_file {
                window_frame::keep(file, window, cx);
            }
            Workspace::new(window, cx)
        })
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(handle) => cx.update(|cx| {
            cx.set_global(MainWindow(handle));
            show_alerts_before_window(cx);
        }),
        Err(error) => log_error("opening the window", &error),
    })
    .detach();
}

pub(crate) fn log_error(doing: &str, error: &dyn std::fmt::Display) {
    eprintln!("multishell: {doing}: {error}");
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use gpui::Keystroke;

    use super::*;

    #[test]
    fn a_shortcut_is_named_in_apples_modifier_order_on_macos_and_in_words_elsewhere() {
        assert_eq!(shortcut_label("cmd-shift-d", OperatingSystem::Mac), "⇧⌘D");
        assert_eq!(
            shortcut_label("ctrl-alt-left", OperatingSystem::Mac),
            "⌃⌥Left"
        );
        assert_eq!(
            shortcut_label("ctrl-alt-d", OperatingSystem::Linux),
            "Ctrl+Alt+D"
        );
    }

    #[test]
    fn every_shortcut_parses_on_macos_and_linux() {
        for os in [OperatingSystem::Mac, OperatingSystem::Linux] {
            let shortcuts = tabs::shortcuts(os)
                .into_iter()
                .chain(files::shortcuts(os))
                .chain(find::field_shortcuts())
                .chain(terminal::find_shortcuts(os))
                .chain(text_field::shortcuts())
                .chain(text_field::multi_line_shortcuts())
                .chain(files_panel::search_shortcuts())
                .chain(quick_switcher::shortcuts())
                .chain(quick_switcher::field_shortcuts())
                .chain(shared_settings::shortcuts())
                .chain(unsafe_paste_sheet::shortcuts())
                .chain(app_shortcuts(os));
            for (keys, _) in shortcuts {
                assert!(
                    Keystroke::parse_with_os(keys, os).is_ok(),
                    "{keys} on {os:?}"
                );
            }
        }
    }

    #[test]
    fn no_two_window_shortcuts_share_keys() {
        for os in [OperatingSystem::Mac, OperatingSystem::Linux] {
            let mut keys: Vec<&str> = tabs::shortcuts(os)
                .into_iter()
                .chain(terminal::find_shortcuts(os))
                .chain(app_shortcuts(os))
                .map(|(keys, _)| keys)
                .collect();
            let count = keys.len();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), count, "{os:?}");
        }
    }

    #[test]
    fn a_menu_item_is_found_by_its_menu_and_name_and_nothing_else_is() {
        let path = |words: &[&str]| {
            words
                .iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>()
        };
        let action = menu_action(&path(&["View", "Search Pane"])).unwrap();
        assert!(action.partial_eq(&ShowSearchPane));
        assert!(menu_action(&path(&["View", "Nothing"])).is_none());
        assert!(menu_action(&path(&["View"])).is_none());
        assert!(menu_action(&[]).is_none());
    }

    #[test]
    fn the_commands_list_each_menu_item_once_with_its_keys_and_the_app_menu_marked() {
        let commands = menu_commands(OperatingSystem::Mac);
        let quit = commands
            .iter()
            .find(|it| it.path == ["Multishell", "Quit Multishell"])
            .unwrap();
        assert_eq!(quit.shortcut.as_deref(), Some("⌘Q"));
        assert!(quit.is_in_app_menu);
        let files = commands
            .iter()
            .find(|it| it.path == ["View", "Files Pane"])
            .unwrap();
        assert_eq!(files.shortcut.as_deref(), Some("⇧⌘F"));
        assert!(!files.is_in_app_menu);
        let paths: HashSet<&Vec<String>> = commands.iter().map(|it| &it.path).collect();
        assert_eq!(paths.len(), commands.len());
    }

    #[test]
    fn the_commands_leave_out_the_switchers_own_two_items() {
        let commands = menu_commands(OperatingSystem::Mac);
        let titles: Vec<&str> = commands
            .iter()
            .filter_map(|it| it.path.last())
            .map(String::as_str)
            .collect();
        assert!(titles.contains(&"Agents Dashboard"));
        assert!(!titles.contains(&"Quick Switcher…"));
        assert!(!titles.contains(&"Quick Switcher Commands…"));
    }

    #[test]
    fn no_window_shortcut_on_linux_takes_a_control_letter_from_the_shell() {
        let linux = OperatingSystem::Linux;
        let tab_keys = tabs::shortcuts(linux).into_iter().map(|(keys, _)| keys);
        let app_keys = app_shortcuts(linux).into_iter().map(|(keys, _)| keys);
        let find_keys = terminal::find_shortcuts(linux)
            .into_iter()
            .map(|(keys, _)| keys);
        for keys in tab_keys.chain(app_keys).chain(find_keys) {
            let keystroke = Keystroke::parse_with_os(keys, OperatingSystem::Linux).unwrap();
            let modifiers = keystroke.modifiers;
            let is_bare_control_letter = modifiers.control
                && !modifiers.shift
                && !modifiers.alt
                && keystroke.key.len() == 1
                && keystroke.key.chars().all(|c| c.is_ascii_alphabetic());
            assert!(!is_bare_control_letter, "{keys}");
        }
    }
}
