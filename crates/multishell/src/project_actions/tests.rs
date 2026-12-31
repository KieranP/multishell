use multishell_core::model::project::ProjectId;
use std::path::Path;
use std::time::Duration;

use gpui::{VisualTestContext, WindowHandle, px};
use multishell_core::model::settings::{
    ConfinedPaths, KeyCombination, ProjectAction, ProjectSettings, ShortcutCommand,
    ShortcutOverride, ShortcutOverrides, ShortcutPlatform,
};
use multishell_core::model::tabs::TerminalTab;
use multishell_core::shared::hex_digest::sha256_hex;
use multishell_daemon::{ActionRun, SessionSummary, SessionUpdate, SharedSettingsReading};
use multishell_ui::appearance::Appearance;
use multishell_ui::components::drawn_alert;
use multishell_ui::metrics::STATE_DOT_DIAMETER;
use multishell_ui::nodes_for_test::SpokenNodes;

use super::*;
use crate::dialogs::presentations::presented;
use crate::menus::{self, ListedMenuItem, MenuFacts, listed_items};
use crate::quick_switcher::{SwitcherRow, SwitcherRowKind};
use crate::shared_settings::hear_reading;
use crate::terminal::RunFirst;
use crate::test_support::drawn_dots::draws_a_dot;
use crate::test_support::drawn_elements::click;
use crate::workspace::Workspace;
use crate::workspace::tests::{activated, store_with_one_project, update_pane, window_over};
use crate::workspace_state::change_project_settings;
use crate::worktrees::{Stage, begin_creation_for_test, begin_stage_for_test};

const REPOSITORY: &str = "/repos/demo";
const SERVE_KEYS: &str = "ctrl-alt-s";
const RESTART: usize = 0;
const CANCEL: usize = 1;
const FILE: &str = r#"{ "actions": [{ "name": "Serve", "command": "npm run dev" }] }"#;

type WayOut = (&'static str, fn(&mut Opened));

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
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (cx, window) = window_over(store);
    cx.update(|cx| {
        menus::init(cx);
        drawn_alert::init(cx);
    });
    let cx = activated(cx, window);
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
        hear_reading(ProjectId::new(REPOSITORY), reading, cx);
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
            change_project_settings(&ProjectId::new(REPOSITORY), change_to, cx);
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
            cx.defer(move |cx| run_action(name, &WorktreeId::new(REPOSITORY), cx));
        });
        self.cx.run_until_parked();
    }

    fn read_no_file(&mut self) {
        self.cx.update(|_, cx| {
            hear_reading(
                ProjectId::new(REPOSITORY),
                SharedSettingsReading::NoFile,
                cx,
            );
        });
        self.cx.run_until_parked();
    }

    fn row(&mut self, index: usize) -> uuid::Uuid {
        self.cx.update(|_, cx| {
            let workspace = saved_workspace(cx).unwrap();
            let project = workspace.project(&ProjectId::new(REPOSITORY)).unwrap();
            project.settings.actions[index].row
        })
    }

    fn rename(&mut self, index: usize, name: &str) -> String {
        let row = self.row(index);
        let stored = self
            .cx
            .update(|_, cx| rename_action(&ProjectId::new(REPOSITORY), row, name, cx));
        self.cx.run_until_parked();
        stored
    }

    fn remove(&mut self, index: usize) {
        let row = self.row(index);
        self.cx
            .update(|_, cx| remove_action(&ProjectId::new(REPOSITORY), row, cx));
        self.cx.run_until_parked();
    }

    fn questions(&mut self) -> Vec<String> {
        self.cx.cx.update(|cx| {
            presented(cx)
                .iter()
                .map(|it| it.json()["kind"].as_str().unwrap().to_owned())
                .collect()
        })
    }

    fn answer(&mut self, title: &str, button: usize) {
        self.cx
            .update(|_, cx| drawn_alert::answer_for_test(title, button, cx));
        self.cx.run_until_parked();
    }

    fn actions_with_tabs(&mut self) -> Vec<Option<String>> {
        self.cx.update(|_, cx| {
            let sessions = &saved_workspace(cx).unwrap().sessions;
            sessions.iter().map(|it| it.action_name.clone()).collect()
        })
    }

    fn hear(&mut self, run: ActionRun) {
        let session = self.only_tab().focused_session_id;
        self.cx.update(|_, cx| hear_run(session, Some(run), cx));
    }

    fn end_run_as_done(&mut self) {
        self.hear(ActionRun::Ended);
        let session = self.only_tab().focused_session_id;
        let summary = SessionSummary {
            state: Some(SessionState::Done),
            ..SessionSummary::default()
        };
        update_pane(self.window, session, &mut self.cx, |pane, _, cx| {
            pane.hold_shell_for_test(cx);
            pane.apply_for_test(vec![SessionUpdate::Changed(summary)], cx);
        });
        self.cx.run_until_parked();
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
        update_pane(self.window, session, &mut self.cx, |pane, _, _| {
            pane.run_first_for_test().clone()
        })
    }

    /// The Terminal menu's Actions.
    fn menu_items(&mut self) -> Vec<ListedMenuItem> {
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                let mut items = listed_items(&MenuFacts::of(workspace, window, cx));
                items.retain(|item| item.path.join(" > ").starts_with("Terminal > Actions"));
                items
            })
            .unwrap()
    }

    fn menu_paths(&mut self) -> Vec<String> {
        let items = self.menu_items();
        items.iter().map(|item| item.path.join(" > ")).collect()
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
        click(selector, &mut self.cx);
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
fn a_pick_over_a_run_asks_and_restarts_it_only_on_a_yes() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);
    opened.run("Serve");
    let running = opened.only_tab();

    opened.run("Serve");
    assert_eq!(opened.questions(), ["action-restart"]);
    opened.answer("Restart Serve?", CANCEL);
    assert_eq!(opened.only_tab(), running);
    assert_eq!(opened.questions(), [] as [&str; 0]);

    opened.run("Serve");
    opened.answer("Restart Serve?", RESTART);
    let restarted = opened.only_tab();
    assert_eq!(restarted.id, running.id);
    assert_ne!(restarted.focused_session_id, running.focused_session_id);
    assert_eq!(opened.run_first(), RunFirst::Action("npm run dev".into()));
}

#[test]
fn a_restart_question_outlives_the_run_and_still_starts_it_again() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);
    opened.run("Serve");
    let first = opened.only_tab();
    opened.run("Serve");

    opened.hear(ActionRun::Ended);
    opened.cx.run_until_parked();
    assert_eq!(opened.questions(), ["action-restart"]);

    opened.answer("Restart Serve?", RESTART);
    assert_ne!(
        opened.only_tab().focused_session_id,
        first.focused_session_id
    );
}

#[test]
fn a_rename_takes_the_actions_tab_along_and_asks_its_restart_again_under_the_new_name() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);
    opened.read_no_file();
    opened.run("Serve");
    let running = opened.only_tab();
    opened.run("Serve");

    assert_eq!(opened.rename(0, " Start "), "Start");
    assert_eq!(opened.actions_with_tabs(), [Some("Start".to_owned())]);
    assert_eq!(opened.questions(), ["action-restart"]);
    opened.answer("Restart Serve?", RESTART);
    assert_eq!(opened.only_tab(), running);

    opened.answer("Restart Start?", RESTART);
    assert_ne!(
        opened.only_tab().focused_session_id,
        running.focused_session_id
    );
    assert_eq!(opened.actions_with_tabs(), [Some("Start".to_owned())]);
    assert_eq!(opened.questions(), [] as [&str; 0]);
}

#[test]
fn a_removed_actions_tab_is_not_taken_over_by_the_next_action_of_its_name() {
    let mut opened = opened_with(&[("Serve", "npm run dev"), ("Test", "make test")]);
    opened.read_no_file();
    opened.run("Serve");
    opened.run("Serve");

    opened.remove(0);
    assert_eq!(opened.questions(), [] as [&str; 0]);
    assert_eq!(opened.actions_with_tabs(), [None]);

    opened.rename(0, "Serve");
    assert_eq!(opened.actions_with_tabs(), [None]);
    opened.run("Serve");
    assert_eq!(opened.actions_with_tabs(), [None, Some("Serve".to_owned())]);
}

#[test]
fn until_the_file_is_read_a_rename_or_a_removal_leaves_the_tabs_as_they_were() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);
    opened.run("Serve");

    opened.rename(0, "Start");
    assert_eq!(opened.actions_with_tabs(), [Some("Serve".to_owned())]);
    opened.remove(0);
    assert_eq!(opened.actions_with_tabs(), [Some("Serve".to_owned())]);
}

#[test]
fn a_restart_question_goes_with_its_tab_or_once_its_action_is_out_of_force() {
    let ways_out: [WayOut; 4] = [
        ("the tab closed", |opened| {
            let tab = opened.only_tab().id;
            opened
                .cx
                .update(|_, cx| change(cx, |store| store.close_tab(tab)));
        }),
        ("the trust taken back", |opened| {
            opened.change_settings(|settings| {
                settings.record_trust_decision(&sha256_hex(FILE.as_bytes()), false);
            });
        }),
        ("the file read without it", Opened::read_no_file),
        ("the tab moved", |opened| {
            let tab = opened.only_tab().id;
            opened.cx.update(|_, cx| {
                change(cx, |store| {
                    store.move_tab_to_worktree(tab, &WorktreeId::new("/repos/feature"))
                })
            });
        }),
    ];
    for (way_out, go) in ways_out {
        let mut opened = opened_with_untrusted_file();
        opened.trust_file();
        opened.run("Serve");
        opened.run("Serve");
        assert_eq!(opened.questions(), ["action-restart"], "{way_out}");

        go(&mut opened);
        opened.cx.run_until_parked();

        assert_eq!(opened.questions(), [] as [&str; 0], "{way_out}");
        let is_drawn = opened.cx.update(|window, _| window.has_active_prompt());
        assert!(!is_drawn, "{way_out}");
    }
}

#[test]
fn a_restart_question_goes_once_its_actions_command_is_cleared() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);
    opened.run("Serve");
    opened.run("Serve");
    assert_eq!(opened.questions(), ["action-restart"]);

    opened.change_settings(|settings| settings.actions[0].command.clear());

    assert_eq!(opened.questions(), [] as [&str; 0]);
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
    opened.cx.simulate_keystrokes("escape");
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
fn an_actions_keys_run_it_only_while_its_row_has_a_command() {
    let mut opened = opened_with(&[("Serve", "")]);
    opened.change_settings(|settings| {
        let keys = KeyCombination::from_spelling("ctrl+alt+s").unwrap();
        settings.action_shortcuts.set(Some(keys), "Serve");
    });
    opened.press_serve_keys();
    assert!(opened.tabs().is_empty());

    opened.change_settings(|settings| settings.actions[0].command = "npm run dev".to_owned());
    opened.press_serve_keys();
    assert_eq!(opened.run_first(), RunFirst::Action("npm run dev".into()));

    opened.hear(ActionRun::Ended);
    let ran_in = opened.only_tab();
    opened.change_settings(|settings| settings.actions[0].command.clear());
    opened.press_serve_keys();
    assert_eq!(opened.only_tab(), ran_in);
}

#[test]
fn an_actions_tab_from_before_a_relaunch_opens_a_shell_and_starts_nothing() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);

    opened.cx.update(|_, cx| {
        change(cx, |store| {
            store.open_action_tab(&WorktreeId::new(REPOSITORY), "Serve")
        });
    });
    opened.cx.run_until_parked();

    assert_eq!(opened.run_first(), RunFirst::Nothing);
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
fn the_play_button_says_one_is_running_and_its_menu_each_actions_run_and_keys() {
    let mut opened = opened_with(&[("Test", "make test"), ("Serve", "npm run dev")]);
    let keys = KeyCombination::from_spelling("ctrl+alt+s").unwrap();
    opened.change_settings(|settings| settings.action_shortcuts.set(Some(keys), "Serve"));
    let button = |opened: &mut Opened| {
        let spoken = SpokenNodes::of(&mut opened.cx);
        spoken.labelled("Run an Action")[0].clone()
    };
    assert_eq!(button(&mut opened).value, "");

    opened.run("Serve");
    assert_eq!(button(&mut opened).value, "Working");
    assert_eq!(button(&mut opened).actions, ["Click"]);

    opened.click(crate::workspace::PLAY_BUTTON);
    let spoken = SpokenNodes::of(&mut opened.cx);
    let items = spoken.labels("MenuItem");
    let [edit, serve, test] = items[..] else {
        panic!("{items:?}");
    };
    assert_eq!([edit, test], ["Edit Actions…", "Test"]);
    assert!(serve.starts_with("Serve, running "), "{serve}");
    let platform = opened
        .cx
        .update(|_, cx| menus::shortcuts_in_force(cx).platform());
    let keys = keys.label(platform);
    assert!(serve.ends_with(&format!("s, {keys}")), "{serve}");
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
fn an_action_runs_without_the_unseen_characters_pasted_round_its_command() {
    let mut opened = opened_with(&[("Serve", " npm run dev\u{200b}\n")]);

    opened.run("Serve");

    assert_eq!(opened.run_first(), RunFirst::Action("npm run dev".into()));
}

#[test]
fn an_action_not_filled_in_or_in_a_worktree_being_made_starts_nothing() {
    let mut opened = opened_with(&[("Blank", " "), ("Serve", "npm run dev")]);
    opened.run("Blank");
    opened.run("Nonesuch");
    assert!(opened.tabs().is_empty());

    opened.cx.update(|_, cx| {
        let (worktree, project) = (WorktreeId::new(REPOSITORY), ProjectId::new(REPOSITORY));
        begin_creation_for_test(&worktree, &project, cx);
    });
    opened.run("Serve");
    assert!(opened.tabs().is_empty());
}

#[test]
fn an_action_runs_in_a_worktree_a_terminals_git_is_still_checking_out() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);
    opened.cx.update(|_, cx| {
        change(cx, |store| {
            let repository = Path::new(REPOSITORY);
            let mut adding = store
                .workspace()
                .worktree(&WorktreeId::new(repository))
                .unwrap()
                .clone();
            adding.is_initializing = true;
            store.replace_worktrees(
                vec![adding],
                &ProjectId::new(repository),
                &Default::default(),
            );
        });
    });
    opened.run("Serve");
    assert_eq!(opened.run_first(), RunFirst::Action("npm run dev".into()));
}

#[test]
fn a_worktree_mid_stage_keeps_its_headers_two_buttons_and_lists_its_actions_greyed() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);
    let can_act = |opened: &mut Opened| {
        let listed = opened.menu_items();
        let found: Vec<_> = listed
            .iter()
            .map(|it| (it.path.join(" > "), it.can_act))
            .collect();
        found
    };
    let serve = |can_act| [("Terminal > Actions > Serve".to_owned(), can_act)];
    assert_eq!(can_act(&mut opened), serve(true));

    opened.cx.update(|_, cx| {
        let (worktree, project) = (WorktreeId::new(REPOSITORY), ProjectId::new(REPOSITORY));
        begin_stage_for_test(&worktree, &project, Stage::PostCreateHook, cx);
    });
    opened.cx.run_until_parked();

    assert_eq!(can_act(&mut opened), serve(false));
    assert!(opened.cx.debug_bounds("worktree-actions").is_some());
    assert_eq!(opened.cx.debug_bounds("files-panel-toggle"), None);
    opened.click(crate::workspace::PLAY_BUTTON);
    opened.click("context-menu-item 0");
    assert!(opened.tabs().is_empty());
    assert!(opened.cx.debug_bounds("context-menu-item 0").is_some());
}

#[test]
fn the_play_menu_opens_4_points_under_its_button_with_a_runs_words_under_the_actions_name() {
    let mut opened = opened_with(&[("Serve", "npm run dev"), ("Test", "make test")]);
    opened.run("Serve");
    let age = Duration::from_secs(60);
    opened.hear(ActionRun::Running { age });

    opened.click(crate::workspace::PLAY_BUTTON);

    let mut bounds = |selector| opened.cx.debug_bounds(selector).unwrap();
    let button = bounds(crate::workspace::PLAY_BUTTON);
    assert_eq!(bounds("context-menu").top(), button.bottom() + px(4.0));
    let running = bounds("context-menu-item 0");
    let idle = bounds("context-menu-item 1");
    assert_eq!(running.size.height, idle.size.height + px(12.0));
    let words = bounds("context-menu-subtitle");
    assert!(words.top() > running.center().y, "{words:?} {running:?}");
    assert!(words.bottom() <= running.bottom(), "{words:?} {running:?}");
}

#[test]
fn a_runs_dot_in_the_play_menu_is_the_size_the_theme_gives_every_state_dot() {
    let mut opened = opened_with(&[("Serve", "npm run dev")]);
    opened.run("Serve");
    opened.end_run_as_done();
    let side = opened
        .cx
        .update(|_, cx| cx.global::<Appearance>().theme.state_dot_diameter());
    assert!(side > STATE_DOT_DIAMETER);

    opened.click(crate::workspace::PLAY_BUTTON);

    let item = opened.cx.debug_bounds("context-menu-item 0").unwrap();
    assert!(draws_a_dot(item, side, &mut opened.cx));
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
