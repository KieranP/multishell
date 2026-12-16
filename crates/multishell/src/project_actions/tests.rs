use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{Modifiers, VisualTestContext, WindowHandle};
use multishell_core::model::settings::{
    ConfinedPaths, KeyCombination, ProjectAction, ProjectSettings, ShortcutCommand,
    ShortcutOverride, ShortcutOverrides, ShortcutPlatform,
};
use multishell_core::model::tabs::TerminalTab;
use multishell_core::shared::hex_digest::sha256_hex;
use multishell_daemon::SharedSettingsReading;

use super::*;
use crate::menus::{self, MenuFacts, listed_items};
use crate::quick_switcher::{SwitcherRow, SwitcherRowKind};
use crate::shared_settings::hear_reading;
use crate::terminal::RunFirst;
use crate::workspace::Workspace;
use crate::workspace::tests::{store_with_one_project, window_over};
use crate::worktrees::show_running_creation_for_test;

const REPOSITORY: &str = "/repos/demo";
const SERVE_KEYS: &str = "ctrl-alt-s";
const FILE: &str = r#"{ "actions": [{ "name": "Serve", "command": "npm run dev" }] }"#;

struct Opened {
    _folder: tempfile::TempDir,
    window: WindowHandle<Workspace>,
    cx: VisualTestContext,
}

/// The repository in view with no tab, the Mac's menus and keys bound.
fn opened() -> Opened {
    let (folder, mut store) = store_with_one_project();
    store.set_shortcut_overrides(ShortcutOverrides::on(ShortcutPlatform::Mac));
    store.set_opens_terminal_on_select(false);
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (cx, window) = window_over(store);
    cx.update(|cx| {
        cx.set_global(crate::window_requests::MainWindow(window));
        menus::init(cx);
    });
    let mut cx = VisualTestContext::from_window(window.into(), &cx);
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    Opened {
        _folder: folder,
        window,
        cx,
    }
}

fn opened_with(actions: &[(&str, &str)]) -> Opened {
    let mut opened = opened();
    opened.change_settings(|settings| {
        settings.actions = actions
            .iter()
            .map(|(name, command)| ProjectAction::new(*name, *command))
            .collect();
    });
    opened
}

fn opened_with_untrusted_file() -> Opened {
    let mut opened = opened();
    opened.cx.update(|_, cx| {
        let reading = SharedSettingsReading::File {
            text: FILE.to_owned(),
            confined_paths: ConfinedPaths::default(),
        };
        hear_reading(PathBuf::from(REPOSITORY), reading, cx);
    });
    opened.change_settings(|settings| {
        let keys = KeyCombination::from_spelling("ctrl+alt+s").unwrap();
        settings.action_shortcuts.set(Some(keys), "Serve");
    });
    opened
}

impl Opened {
    fn change_settings(&mut self, change_to: impl FnOnce(&mut ProjectSettings)) {
        self.cx.update(|_, cx| {
            let workspace = saved_workspace(cx).unwrap();
            let project = workspace.project(Path::new(REPOSITORY)).unwrap();
            let mut settings = project.settings.clone();
            change_to(&mut settings);
            change(cx, |store| {
                store.set_project_settings(Path::new(REPOSITORY), settings)
            });
        });
        self.cx.run_until_parked();
    }

    fn trust_file(&mut self) {
        self.change_settings(|settings| {
            settings.record_trust_decision(&sha256_hex(FILE.as_bytes()), true);
        });
    }

    fn run(&mut self, name: &'static str) {
        self.cx.update(|_, cx| {
            cx.defer(move |cx| run_action(name, &PathBuf::from(REPOSITORY), cx));
        });
        self.cx.run_until_parked();
    }

    fn hear(&mut self, run: ActionRun) {
        let session = self.only_tab().focused_session_id;
        self.cx.update(|_, cx| hear_run(session, Some(run), cx));
    }

    fn tabs(&mut self) -> Vec<TerminalTab> {
        self.cx
            .update(|_, cx| saved_workspace(cx).unwrap().tabs.clone())
    }

    fn only_tab(&mut self) -> TerminalTab {
        let mut tabs = self.tabs();
        assert_eq!(tabs.len(), 1);
        tabs.remove(0)
    }

    fn run_first(&mut self) -> RunFirst {
        let session = self.only_tab().focused_session_id;
        self.window
            .read_with(&self.cx, |workspace, cx| {
                let panes = workspace.panes().read(cx);
                let pane = panes.pane(session).unwrap();
                pane.read(cx).run_first_for_test().clone()
            })
            .unwrap()
    }

    fn menu_paths(&mut self) -> Vec<String> {
        self.window
            .read_with(&self.cx, |workspace, cx| {
                listed_items(&MenuFacts::of(workspace, cx))
                    .iter()
                    .map(|item| item.path.join(" > "))
                    .filter(|path| path.starts_with("Terminal > Actions"))
                    .collect()
            })
            .unwrap()
    }

    fn switcher_lists(&mut self, title: &str) -> bool {
        self.switcher_row(ShortcutCommand::QuickSwitcherCommands, title)
            .is_some()
    }

    fn switcher_row(&mut self, scope: ShortcutCommand, title: &str) -> Option<SwitcherRow> {
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                workspace.run_menu_command(scope, window, cx);
                let switcher = workspace.quick_switcher().unwrap().clone();
                let results = switcher.update(cx, |switcher, cx| {
                    switcher.type_text(title, cx);
                    switcher.results(cx)
                });
                let mut rows = results.sections.into_iter().flat_map(|it| it.rows);
                let found = rows.find(|row| row.title.ends_with(title));
                workspace.run_menu_command(scope, window, cx);
                found
            })
            .unwrap()
    }

    fn press_serve_keys(&mut self) {
        self.cx.simulate_keystrokes(SERVE_KEYS);
        self.cx.run_until_parked();
    }

    fn click(&mut self, selector: &'static str) {
        let place = self.cx.debug_bounds(selector).unwrap().center();
        self.cx.simulate_click(place, Modifiers::none());
        self.cx.run_until_parked();
    }
}

#[test]
fn an_action_runs_in_one_tab_of_its_name_which_its_next_run_takes_again() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);

    opened.run("Serve");
    let first = opened.only_tab();
    assert_eq!(opened.run_first(), RunFirst::Action("npm run dev".into()));
    let name = opened.cx.update(|_, cx| {
        let workspace = saved_workspace(cx).unwrap();
        let session = workspace.session(first.focused_session_id).unwrap();
        (session.title.clone(), session.action_name.clone())
    });
    assert_eq!(name, ("Serve".to_owned(), Some("Serve".to_owned())));

    opened.hear(ActionRun::Ended);
    opened.run("Serve");
    let second = opened.only_tab();
    assert_eq!(second.id, first.id);
    assert_ne!(second.focused_session_id, first.focused_session_id);
    assert_eq!(opened.run_first(), RunFirst::Action("npm run dev".into()));
}

#[test]
fn an_action_still_running_is_shown_and_not_started_again() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);
    opened.run("Serve");
    let running = opened.only_tab();
    opened.cx.update(|_, cx| {
        change(cx, |store| {
            store.open_tab(Path::new(REPOSITORY), None, None)
        });
    });
    opened.cx.run_until_parked();

    opened.run("Serve");

    let tabs = opened.tabs();
    assert_eq!(tabs.len(), 2);
    assert!(tabs.contains(&running));
    let shown = opened.cx.update(|_, cx| {
        let workspace = saved_workspace(cx).unwrap();
        workspace.active_tab(Path::new(REPOSITORY)).map(|it| it.id)
    });
    assert_eq!(shown, Some(running.id));
}

#[test]
fn an_untrusted_files_action_starts_from_nowhere_until_the_user_trusts_it() {
    let mut opened = opened_with_untrusted_file();

    opened.run("Serve");
    opened.press_serve_keys();
    opened.cx.update(|_, cx| {
        let command = menus::MenuCommand::RunAction(OfferedAction {
            name: "Serve".to_owned(),
            keys: None,
        });
        cx.defer(move |cx| menus::perform(command, cx));
    });
    opened.click(crate::workspace::PLAY_BUTTON);
    opened.click("context-menu-item 1");
    assert!(opened.tabs().is_empty());
    assert!(opened.menu_paths().is_empty());
    assert!(!opened.switcher_lists("Serve"));

    opened.trust_file();

    assert_eq!(opened.menu_paths(), ["Terminal > Actions > Serve"]);
    assert!(opened.switcher_lists("Serve"));
    opened.press_serve_keys();
    assert_eq!(opened.run_first(), RunFirst::Action("npm run dev".into()));
}

#[test]
fn the_play_menu_runs_the_action_clicked() {
    let mut opened = opened_with(&[("Test", "make test"), ("Serve", "npm run dev")]);
    opened.click(crate::workspace::PLAY_BUTTON);
    opened.click("context-menu-item 1");
    assert_eq!(opened.run_first(), RunFirst::Action("npm run dev".into()));
    assert!(opened.cx.debug_bounds("context-menu-item 1").is_none());
}

#[test]
fn a_menu_command_given_an_actions_keys_wins_them() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);
    let keys = KeyCombination::from_spelling("ctrl+alt+s").unwrap();
    opened.change_settings(|settings| settings.action_shortcuts.set(Some(keys), "Serve"));
    opened.cx.update(|_, cx| {
        let mut shortcuts = ShortcutOverrides::on(ShortcutPlatform::Mac);
        shortcuts.set(Some(ShortcutOverride::Keys(keys)), ShortcutCommand::NewTab);
        change(cx, |store| store.set_shortcut_overrides(shortcuts));
    });
    opened.cx.run_until_parked();

    opened.press_serve_keys();

    assert_eq!(opened.run_first(), RunFirst::Nothing);
}

#[test]
fn an_actions_pane_is_told_from_a_shells_in_the_sidebar_and_the_switcher() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);
    opened.run("Serve");

    let rows = opened
        .window
        .read_with(&opened.cx, |workspace, cx| {
            let area = workspace.tab_area_in_view(cx).unwrap();
            area.read(cx).pane_rows(cx)
        })
        .unwrap();
    let marks: Vec<_> = rows.iter().map(|row| row.is_action).collect();
    assert_eq!(marks, [true]);
    let row = opened
        .switcher_row(ShortcutCommand::QuickSwitcher, "Serve")
        .unwrap();
    assert_eq!(row.kind, SwitcherRowKind::Shell { is_action: true });
}

#[test]
fn an_action_not_filled_in_or_in_a_worktree_being_made_starts_nothing() {
    let mut opened = opened_with(&[("Blank", " "), ("Serve", "npm run dev")]);
    opened.run("Blank");
    opened.run("Nonesuch");
    assert!(opened.tabs().is_empty());

    opened.cx.update(|_, cx| {
        let repository = PathBuf::from(REPOSITORY);
        show_running_creation_for_test(&repository, &repository, cx);
    });
    opened.run("Serve");
    assert!(opened.tabs().is_empty());
    assert!(opened.menu_paths().is_empty());
}

#[test]
fn a_run_reported_from_before_a_relaunch_is_dated_by_its_age() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);
    opened.run("Serve");
    let session = opened.only_tab().focused_session_id;
    opened.hear(ActionRun::Ended);

    let age = Duration::from_secs(60);
    opened.hear(ActionRun::Running { age });

    let since = opened
        .cx
        .update(|_, cx| running_since(session, cx))
        .unwrap();
    assert!(since.elapsed() >= age);
}

#[test]
fn a_shell_with_a_command_or_an_agent_in_it_is_occupied_and_an_idle_one_is_not() {
    let summary = |state: Option<SessionState>, agent: Option<&str>| SessionSummary {
        state,
        agent: agent.map(str::to_owned),
        ..SessionSummary::default()
    };
    for (state, agent, is_occupied) in [
        (None, None, false),
        (Some(SessionState::Done), None, false),
        (Some(SessionState::Failed), None, false),
        (Some(SessionState::Running), None, true),
        (Some(SessionState::Waiting), None, true),
        (None, Some("claude"), true),
    ] {
        let summary = summary(state, agent);
        assert_eq!(is_shell_occupied(Some(&summary), None), is_occupied);
    }
}
