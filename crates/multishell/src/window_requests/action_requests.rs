//! The helper's `actions list` and `actions run`.

use gpui::App;
use multishell_daemon::control::{ControlRefusal, ControlReply};
use serde_json::{Value, json};

use super::{alert_answer, json_reply, known_worktree, main_window, no_window, unless_alerted};
use crate::project_actions::{
    ActionRunState, RunConsent, RunRefusal, actions_of, run_in_background, run_state,
};

pub(super) fn list_actions(id: &str, cx: &App) -> ControlReply {
    let worktree = match known_worktree(id, cx) {
        Ok(worktree) => worktree,
        Err(refusal) => return ControlReply::refused(refusal),
    };
    let Some(window) = main_window(cx).and_then(|handle| handle.read(cx).ok()) else {
        return no_window();
    };
    let panes = window.panes().read(cx);
    let of_project = actions_of(&worktree, cx);
    let actions: Vec<Value> = of_project
        .in_force
        .iter()
        .flatten()
        .map(|action| {
            let state = run_state(&action.name, &worktree, panes, cx);
            let mut entry = json!({ "name": action.name, "state": state_word(state) });
            if let Some(keys) = action.keys {
                entry["keys"] = json!(keys.spelled());
            }
            entry
        })
        .collect();
    json_reply(&json!({
        "worktree": id,
        "actions": actions,
        "awaitingTrust": of_project.untrusted,
    }))
}

/// Read by scripts, so a word never changes.
fn state_word(state: ActionRunState) -> &'static str {
    match state {
        ActionRunState::Idle => "idle",
        ActionRunState::Running { .. } => "running",
        ActionRunState::Done => "done",
        ActionRunState::Failed => "failed",
    }
}

pub(super) fn run_action(id: &str, name: &str, consent: RunConsent, cx: &mut App) -> ControlReply {
    let worktree = match known_worktree(id, cx) {
        Ok(worktree) => worktree,
        Err(refusal) => return ControlReply::refused(refusal),
    };
    if main_window(cx).is_none() {
        return no_window();
    }
    let name = name.to_owned();
    let run = |cx: &mut App| run_in_background(&name, &worktree, consent, cx);
    let ran = unless_alerted(run, cx).and_then(|ran| {
        ran.map_err(|refusal| match refusal {
            RunRefusal::NotFound => ControlRefusal::ActionNotFound { name },
            RunRefusal::NotTrusted => ControlRefusal::ActionNotTrusted { name },
            RunRefusal::TabOccupied => ControlRefusal::ActionTabOccupied { name },
            RunRefusal::AgentWorking => ControlRefusal::AgentWorking {},
            RunRefusal::WorktreeNotReady => ControlRefusal::WorktreeNotReady { id: id.to_owned() },
            RunRefusal::FolderRefused(words) => alert_answer(words),
        })
    });
    ran.map_or_else(ControlReply::refused, |()| ControlReply::done())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use gpui::{TestAppContext, WindowHandle};
    use multishell_core::model::settings::{ConfinedPaths, KeyCombination, ProjectAction};
    use multishell_core::shared::id::SessionId;
    use multishell_daemon::control::control_id;
    use multishell_daemon::{ActionRun, SessionSummary, SessionUpdate, SharedSettingsReading};

    use super::*;
    use crate::project_actions::hear_run;
    use crate::questions::is_question_standing;
    use crate::shared_settings::hear_reading;
    use crate::terminal::RunFirst;
    use crate::window_requests::MainWindow;
    use crate::workspace::Workspace;
    use crate::workspace::tests::{store_with_one_project, window_over};
    use crate::workspace_state::saved_workspace;
    use crate::worktrees::{lose_folder_for_test, show_running_creation_for_test};

    const REPOSITORY: &str = "/repos/demo";
    const FEATURE: &str = "/repos/feature";
    const FILE: &str = r#"{ "actions": [{ "name": "Seed", "command": "bin/seed" }] }"#;
    const ASKING_NOTHING: RunConsent = RunConsent {
        restart: false,
        over_working_agent: false,
    };
    const RESTARTING: RunConsent = RunConsent {
        restart: true,
        over_working_agent: false,
    };
    const FORCING: RunConsent = RunConsent {
        restart: true,
        over_working_agent: true,
    };

    struct Scripted {
        _folder: tempfile::TempDir,
        window: WindowHandle<Workspace>,
        cx: TestAppContext,
    }

    /// Serve and Test are the user's own, Seed an untrusted file's, and the
    /// repository's own worktree is in view.
    fn scripted() -> Scripted {
        let (folder, mut store) = store_with_one_project();
        store.set_opens_terminal_on_select(false);
        store.select_worktree(Some(Path::new(REPOSITORY)));
        let project = store.workspace().project(Path::new(REPOSITORY)).unwrap();
        let mut settings = project.settings.clone();
        settings.actions = vec![
            ProjectAction::new("Serve", "npm run dev"),
            ProjectAction::new("Test", "make test"),
        ];
        let keys = KeyCombination::from_spelling("ctrl+alt+s").unwrap();
        settings.action_shortcuts.set(Some(keys), "Serve");
        store.set_project_settings(Path::new(REPOSITORY), settings);
        let (cx, window) = window_over(store);
        cx.update(|cx| {
            cx.set_global(MainWindow(window));
            let reading = SharedSettingsReading::File {
                text: FILE.to_owned(),
                confined_paths: ConfinedPaths::default(),
            };
            hear_reading(PathBuf::from(REPOSITORY), reading, cx);
        });
        cx.run_until_parked();
        Scripted {
            _folder: folder,
            window,
            cx,
        }
    }

    impl Scripted {
        fn list(&mut self, worktree: &str) -> Value {
            let reply = self
                .cx
                .update(|cx| list_actions(&control_id::worktree(worktree), cx));
            serde_json::from_str(&reply.output.unwrap()).unwrap()
        }

        fn run(&mut self, worktree: &str, name: &str, consent: RunConsent) -> ControlReply {
            let id = control_id::worktree(worktree);
            let reply = self.cx.update(|cx| run_action(&id, name, consent, cx));
            self.cx.run_until_parked();
            reply
        }

        fn refusal(
            &mut self,
            worktree: &str,
            name: &str,
            consent: RunConsent,
        ) -> Option<ControlRefusal> {
            self.run(worktree, name, consent).refusal
        }

        fn sessions(&mut self) -> Vec<SessionId> {
            self.cx.update(|cx| {
                let sessions = &saved_workspace(cx).unwrap().sessions;
                sessions.iter().map(|it| it.id).collect()
            })
        }

        fn selected(&mut self) -> Option<PathBuf> {
            self.cx
                .update(|cx| saved_workspace(cx).unwrap().selected_worktree_id.clone())
        }

        fn runs_first(&mut self, session: SessionId) -> RunFirst {
            self.window
                .read_with(&self.cx, |workspace, cx| {
                    let pane = workspace.panes().read(cx).pane(session).unwrap();
                    pane.read(cx).run_first_for_test().clone()
                })
                .unwrap()
        }

        fn end_run_with_an_agent_working_in_its_tab(&mut self, session: SessionId) {
            let summary = SessionSummary {
                agent: Some("claude".to_owned()),
                is_agent_working: true,
                ..SessionSummary::default()
            };
            self.window
                .update(&mut self.cx, |workspace, _, cx| {
                    hear_run(session, Some(ActionRun::Ended), cx);
                    let pane = workspace.panes().read(cx).pane(session).unwrap().clone();
                    pane.update(cx, |pane, cx| {
                        pane.hold_shell_for_test();
                        pane.apply_for_test(vec![SessionUpdate::Changed(summary)], cx);
                    });
                })
                .unwrap();
            self.cx.run_until_parked();
        }
    }

    fn occupied(name: &str) -> Option<ControlRefusal> {
        Some(ControlRefusal::ActionTabOccupied {
            name: name.to_owned(),
        })
    }

    #[test]
    fn the_list_names_each_action_with_its_state_and_keys_then_those_awaiting_trust() {
        let mut scripted = scripted();
        scripted.run(FEATURE, "Serve", ASKING_NOTHING);

        assert_eq!(
            scripted.list(FEATURE),
            json!({
                "worktree": control_id::worktree(FEATURE),
                "actions": [
                    { "name": "Serve", "state": "running", "keys": "ctrl+alt+s" },
                    { "name": "Test", "state": "idle" },
                ],
                "awaitingTrust": ["Seed"],
            })
        );
        assert_eq!(scripted.list(REPOSITORY)["actions"][0]["state"], "idle");
    }

    #[test]
    fn a_run_in_another_worktree_starts_there_and_leaves_the_view_where_it_was() {
        let mut scripted = scripted();

        assert_eq!(
            scripted.run(FEATURE, "Serve", ASKING_NOTHING),
            ControlReply::done()
        );

        let [session] = scripted.sessions()[..] else {
            panic!("not one session");
        };
        assert_eq!(
            scripted.runs_first(session),
            RunFirst::Action("npm run dev".into())
        );
        assert_eq!(scripted.selected(), Some(PathBuf::from(REPOSITORY)));

        assert_eq!(
            scripted.run(FEATURE, "Serve", RESTARTING),
            ControlReply::done()
        );
        let [restarted] = scripted.sessions()[..] else {
            panic!("not one session");
        };
        assert_ne!(restarted, session);
        assert_eq!(
            scripted.runs_first(restarted),
            RunFirst::Action("npm run dev".into())
        );
        assert_eq!(scripted.selected(), Some(PathBuf::from(REPOSITORY)));
    }

    #[test]
    fn a_tab_in_use_is_refused_and_never_asked_about_and_an_agent_in_it_takes_force() {
        let mut scripted = scripted();
        scripted.run(REPOSITORY, "Serve", ASKING_NOTHING);
        let running = scripted.sessions();

        assert_eq!(
            scripted.refusal(REPOSITORY, "Serve", ASKING_NOTHING),
            occupied("Serve")
        );
        assert!(!scripted.cx.read(is_question_standing));

        scripted.end_run_with_an_agent_working_in_its_tab(running[0]);
        assert_eq!(
            scripted.refusal(REPOSITORY, "Serve", ASKING_NOTHING),
            occupied("Serve")
        );
        assert_eq!(
            scripted.refusal(REPOSITORY, "Serve", RESTARTING),
            Some(ControlRefusal::AgentWorking {})
        );
        assert_eq!(scripted.sessions(), running);

        assert_eq!(scripted.refusal(REPOSITORY, "Serve", FORCING), None);
        assert_eq!(scripted.sessions().len(), 1);
        assert_ne!(scripted.sessions(), running);
    }

    #[test]
    fn an_unknown_action_and_an_untrusted_files_are_refused_apart_and_start_nothing() {
        let mut scripted = scripted();
        for consent in [ASKING_NOTHING, FORCING] {
            assert_eq!(
                scripted.refusal(REPOSITORY, "Seed", consent),
                Some(ControlRefusal::ActionNotTrusted {
                    name: "Seed".to_owned()
                })
            );
            assert_eq!(
                scripted.refusal(REPOSITORY, "Deploy", consent),
                Some(ControlRefusal::ActionNotFound {
                    name: "Deploy".to_owned()
                })
            );
        }
        assert!(scripted.sessions().is_empty());
    }

    #[test]
    fn a_worktree_being_made_is_refused_as_not_ready_though_its_actions_are_listed() {
        let mut scripted = scripted();
        scripted.cx.update(|cx| {
            let repository = PathBuf::from(REPOSITORY);
            show_running_creation_for_test(&repository, &repository, cx);
        });

        let id = control_id::worktree(REPOSITORY);
        assert_eq!(
            scripted.refusal(REPOSITORY, "Serve", ASKING_NOTHING),
            Some(ControlRefusal::WorktreeNotReady { id })
        );
        assert_eq!(scripted.list(REPOSITORY)["actions"][0]["name"], "Serve");
        assert!(scripted.sessions().is_empty());
    }

    #[test]
    fn a_missing_folders_alert_is_the_answer_to_a_run_there_and_none_goes_up_in_the_window() {
        let mut scripted = scripted();
        scripted
            .cx
            .update(|cx| lose_folder_for_test(REPOSITORY, cx));

        let refusal = scripted.refusal(REPOSITORY, "Serve", ASKING_NOTHING);

        assert!(
            matches!(&refusal, Some(ControlRefusal::Alert { title, message })
                if title == "Worktree directory is missing" && message.contains(REPOSITORY)),
            "{refusal:?}"
        );
        assert!(!scripted.cx.has_pending_prompt());
        assert!(scripted.sessions().is_empty());
    }

    #[test]
    fn a_worktree_the_app_does_not_know_is_refused_by_its_id() {
        let mut scripted = scripted();
        let id = control_id::worktree("/repos/other");
        let refusal = Some(ControlRefusal::NoWorktree { id: id.clone() });
        assert_eq!(
            scripted.refusal("/repos/other", "Serve", ASKING_NOTHING),
            refusal
        );
        let listed = scripted.cx.update(|cx| list_actions(&id, cx));
        assert_eq!(listed.refusal, refusal);
    }
}
