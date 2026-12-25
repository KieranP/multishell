//! The one question that may stand at a time, whichever window asked it: a
//! second beeps, and one whose subject or window goes is answered no.

use std::rc::{Rc, Weak};

use gpui::{
    AnyWindowHandle, App, AsyncApp, Global, PromptButton, PromptLevel, Subscription, Window,
};
use multishell_core::model::project::ProjectId;
use multishell_core::model::tabs::TabId;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;
use multishell_platform::beep;
use tokio::sync::oneshot;

use crate::alert_words::AlertWords;
use crate::presentations::PresentationKind;
use crate::project_actions::action_in_force_in;
use crate::prompts::{self, Prompt, PromptId, raise};
use crate::shared_settings::SharedSettings;
use crate::words::t;
use crate::workspace_state::{WorkspaceState, saved_workspace};

/// What a yes would do, and to what. The question is taken down as that leaves
/// the workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Confirmation {
    Quit,
    ClosePane(PaneId),
    CloseTab(TabId),
    RemoveProject(ProjectId),
    RemoveWorktree(WorktreeId),
    UpdateWorktree(WorktreeId),
    AbortUpdate(WorktreeId),
    PushBranch(WorktreeId),
    /// Under the name asked about, as a rename asks again.
    RestartAction(PaneId, String),
}

impl Confirmation {
    fn kind(&self) -> PresentationKind {
        match self {
            Confirmation::Quit => PresentationKind::QuitConfirmation,
            Confirmation::ClosePane(_) | Confirmation::CloseTab(_) => {
                PresentationKind::CloseConfirmation
            }
            Confirmation::RemoveProject(_) => PresentationKind::ProjectRemoval,
            Confirmation::RemoveWorktree(_) => PresentationKind::WorktreeRemoval,
            Confirmation::UpdateWorktree(_) => PresentationKind::BaseUpdate,
            Confirmation::AbortUpdate(_) => PresentationKind::UpdateAbort,
            Confirmation::PushBranch(_) => PresentationKind::BranchPublish,
            Confirmation::RestartAction(..) => PresentationKind::ActionRestart,
        }
    }

    /// Its button is red, as it ends or removes something; a quit's is not.
    fn is_destructive(&self) -> bool {
        match self {
            Confirmation::ClosePane(_)
            | Confirmation::CloseTab(_)
            | Confirmation::RemoveProject(_)
            | Confirmation::RemoveWorktree(_)
            | Confirmation::AbortUpdate(_)
            | Confirmation::RestartAction(..) => true,
            Confirmation::Quit | Confirmation::UpdateWorktree(_) | Confirmation::PushBranch(_) => {
                false
            }
        }
    }

    fn is_moot(&self, cx: &App) -> bool {
        let Some(workspace) = saved_workspace(cx) else {
            return false;
        };
        match self {
            Confirmation::Quit => false,
            Confirmation::ClosePane(id) => workspace.session(*id).is_none(),
            Confirmation::CloseTab(id) => workspace.tab_ref(*id).is_none(),
            Confirmation::RemoveProject(id) => workspace.project(id).is_none(),
            Confirmation::RemoveWorktree(id)
            | Confirmation::UpdateWorktree(id)
            | Confirmation::AbortUpdate(id)
            | Confirmation::PushBranch(id) => workspace.worktree(id).is_none(),
            Confirmation::RestartAction(session, name) => {
                action_in_force_in(*session, cx) != Some(name)
            }
        }
    }
}

/// Held by what shows a question for as long as it is up, and by nothing else.
pub(crate) struct QuestionHold(
    #[expect(dead_code, reason = "dropping it is its use")] Rc<Standing>,
);

/// A sheet takes itself down as its subject goes, so nothing is kept of one.
enum Standing {
    Sheet,
    Prompt(Confirmation, PromptId),
}

struct Questions {
    standing: Weak<Standing>,
    _subject_watches: [Subscription; 2],
}

impl Global for Questions {}

pub(crate) fn is_question_standing(cx: &App) -> bool {
    standing(cx).is_some()
}

fn standing(cx: &App) -> Option<Rc<Standing>> {
    cx.try_global::<Questions>()?.standing.upgrade()
}

/// `None` with a beep while another question stands.
pub(crate) fn hold_for_sheet(cx: &mut App) -> Option<QuestionHold> {
    if is_question_standing(cx) {
        beep(cx);
        return None;
    }
    Some(hold(Standing::Sheet, cx))
}

fn hold(question: Standing, cx: &mut App) -> QuestionHold {
    let held = Rc::new(question);
    let standing = Rc::downgrade(&held);
    if cx.has_global::<Questions>() {
        cx.global_mut::<Questions>().standing = standing;
    } else {
        let _subject_watches = [
            cx.observe_global::<WorkspaceState>(withdraw_if_moot),
            cx.observe_global::<SharedSettings>(withdraw_if_moot),
        ];
        cx.set_global(Questions {
            standing,
            _subject_watches,
        });
    }
    QuestionHold(held)
}

fn withdraw_if_moot(cx: &mut App) {
    if let Some(question) = standing(cx)
        && let Standing::Prompt(confirmation, id) = &*question
        && confirmation.is_moot(cx)
    {
        prompts::withdraw(*id, cx);
    }
}

/// `action` takes Return and Cancel takes Escape, whatever language they are in.
/// `false` too where it was withdrawn, or beeped at.
pub(crate) fn confirm(
    confirmation: Confirmation,
    title: &str,
    message: &str,
    action: &str,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = bool> + use<> {
    let action = PromptButton::new(action.to_owned());
    let answer = choose(confirmation, title, message, vec![action], window, cx);
    async move { answer.await == Some(0) }
}

/// `confirm` over a window that may have closed since, which answers no.
pub(crate) async fn is_confirmed(
    confirmation: Confirmation,
    words: AlertWords,
    action: &str,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
) -> bool {
    let answer = window.update(cx, |_, window, cx| {
        confirm(
            confirmation,
            &words.title,
            &words.message,
            action,
            window,
            cx,
        )
    });
    match answer {
        Ok(answer) => answer.await,
        Err(_) => false,
    }
}

/// The index of the action chosen, or `None` for the Cancel put after them,
/// a question withdrawn, or one beeped at.
pub(crate) fn choose(
    confirmation: Confirmation,
    title: &str,
    message: &str,
    actions: Vec<PromptButton>,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = Option<usize>> + use<> {
    let (answered, answer) = oneshot::channel();
    if is_question_standing(cx) {
        beep(cx);
    } else {
        let cancel = actions.len();
        let mut buttons = actions;
        buttons.push(PromptButton::cancel(t!("action-cancel")));
        let question = Prompt {
            kind: confirmation.kind(),
            level: PromptLevel::Warning,
            words: AlertWords {
                title: title.to_owned(),
                message: message.to_owned(),
            },
            buttons,
            is_destructive: confirmation.is_destructive(),
        };
        let (id, chosen) = raise(question, window, cx);
        let held = hold(Standing::Prompt(confirmation, id), cx);
        // Detached: the question stands until answered, though its asker goes first.
        cx.spawn(async move |_| {
            let chosen = chosen.await.filter(|chosen| *chosen != cancel);
            drop(held);
            let _asker_gone = answered.send(chosen);
        })
        .detach();
    }
    async move { answer.await.ok().flatten() }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::{Empty, TestAppContext, VisualTestContext, WindowHandle};
    use multishell_platform::beeps_for_test;
    use multishell_ui::components::drawn_alert;
    use tempfile::TempDir;

    use super::*;
    use crate::alerts::show_alert;
    use crate::workspace::tests::{store_with_one_project, window_over};
    use crate::workspace_state::change;

    const REPOSITORY: &str = "/repos/demo";
    const FEATURE: &str = "/repos/feature";

    struct Asking {
        _folder: TempDir,
        cx: TestAppContext,
        window: WindowHandle<Empty>,
        tab: TabId,
        pane: PaneId,
        answers: Rc<RefCell<Vec<(&'static str, bool)>>>,
    }

    fn asking() -> Asking {
        let (folder, mut store) = store_with_one_project();
        let tab = store
            .open_tab(&WorktreeId::new(FEATURE), None, None)
            .unwrap();
        let (mut cx, _) = window_over(store);
        let window = cx.add_window(|_, _| Empty);
        Asking {
            _folder: folder,
            cx,
            window,
            tab: tab.id,
            pane: tab.focused_session_id,
            answers: Rc::default(),
        }
    }

    impl Asking {
        fn ask(&mut self, title: &'static str, confirmation: Confirmation) {
            let answers = self.answers.clone();
            self.window
                .update(&mut self.cx, |_, window, cx| {
                    let answer = confirm(confirmation, title, "Why.", "Go Ahead", window, cx);
                    cx.spawn(async move |_, _| {
                        let is_confirmed = answer.await;
                        answers.borrow_mut().push((title, is_confirmed));
                    })
                    .detach();
                })
                .unwrap();
            self.cx.run_until_parked();
        }

        fn tell(&mut self, title: &str) {
            let words = AlertWords::new(title.to_owned(), "What happened.".to_owned());
            self.window
                .update(&mut self.cx, |_, window, cx| {
                    drop(show_alert(&words, window, cx));
                })
                .unwrap();
            self.cx.run_until_parked();
        }

        fn answer_drawn(&mut self, title: &str, answer: usize) {
            self.cx
                .update(|cx| drawn_alert::answer_for_test(title, answer, cx));
            self.cx.run_until_parked();
        }

        fn answers(&self) -> Vec<(&'static str, bool)> {
            self.answers.borrow().clone()
        }

        fn is_standing(&mut self) -> bool {
            self.cx.read(is_question_standing)
        }

        fn is_drawn(&mut self) -> bool {
            self.window
                .update(&mut self.cx, |_, window, _| window.has_active_prompt())
                .unwrap()
        }
    }

    #[test]
    fn a_second_question_beeps_and_is_answered_no_while_the_first_waits_for_its_own_answer() {
        let mut asking = asking();

        asking.ask("First?", Confirmation::Quit);
        asking.ask("Second?", Confirmation::Quit);
        assert_eq!(asking.cx.read(beeps_for_test), 1);
        assert_eq!(asking.answers(), [("Second?", false)]);
        assert_eq!(asking.cx.pending_prompt().unwrap().0, "First?");

        asking.cx.simulate_prompt_answer("Go Ahead");
        asking.cx.run_until_parked();
        assert_eq!(asking.answers(), [("Second?", false), ("First?", true)]);
        assert!(!asking.is_standing());

        asking.ask("Third?", Confirmation::Quit);
        assert_eq!(asking.cx.pending_prompt().unwrap().0, "Third?");
        assert_eq!(asking.cx.read(beeps_for_test), 1);
    }

    #[test]
    fn a_question_is_taken_down_and_answered_no_as_its_subject_goes() {
        let mut subjects = asking();
        let (tab, pane) = (subjects.tab, subjects.pane);
        for subject in [
            Confirmation::RemoveProject(ProjectId::new(REPOSITORY)),
            Confirmation::RemoveWorktree(WorktreeId::new(FEATURE)),
            Confirmation::ClosePane(pane),
            Confirmation::CloseTab(tab),
        ] {
            let mut asking = asking();
            let subject = match subject {
                Confirmation::ClosePane(_) => Confirmation::ClosePane(asking.pane),
                Confirmation::CloseTab(_) => Confirmation::CloseTab(asking.tab),
                other => other,
            };
            asking.cx.update(drawn_alert::init);
            asking.ask("Sure?", subject.clone());
            asking
                .cx
                .update(|cx| change(cx, |store| store.set_preferred_agent(Some("codex"))));
            asking.cx.run_until_parked();
            assert!(asking.is_standing() && asking.is_drawn(), "{subject:?}");

            asking.cx.update(|cx| {
                crate::projects::remove_project(&ProjectId::new(REPOSITORY), cx);
            });
            asking.cx.run_until_parked();

            assert_eq!(asking.answers(), [("Sure?", false)], "{subject:?}");
            assert!(!asking.is_drawn(), "{subject:?}");
            assert!(!asking.is_standing(), "{subject:?}");
        }
        subjects.ask("Still?", Confirmation::Quit);
        subjects.cx.update(|cx| {
            crate::projects::remove_project(&ProjectId::new(REPOSITORY), cx);
        });
        subjects.cx.run_until_parked();
        assert!(subjects.is_standing());
    }

    #[test]
    fn only_what_ends_or_removes_something_is_red_and_never_its_cancel() {
        let asked = asking();
        let worktree = WorktreeId::new(FEATURE);
        for (question, is_red) in [
            (Confirmation::ClosePane(asked.pane), true),
            (Confirmation::CloseTab(asked.tab), true),
            (
                Confirmation::RemoveProject(ProjectId::new(REPOSITORY)),
                true,
            ),
            (Confirmation::RemoveWorktree(worktree.clone()), true),
            (Confirmation::AbortUpdate(worktree.clone()), true),
            (
                Confirmation::RestartAction(asked.pane, "Test".to_owned()),
                true,
            ),
            (Confirmation::Quit, false),
            (Confirmation::UpdateWorktree(worktree.clone()), false),
            (Confirmation::PushBranch(worktree), false),
        ] {
            let mut asking = asking();
            asking.cx.update(drawn_alert::init);
            asking.ask("Sure?", question.clone());

            let red = asking
                .cx
                .update(|cx| drawn_alert::red_buttons_for_test("Sure?", cx));
            let expected: &[&str] = if is_red { &["Go Ahead"] } else { &[] };
            assert_eq!(red, expected, "{question:?}");
        }
    }

    #[test]
    fn a_question_goes_with_the_window_it_was_asked_over() {
        let mut asking = asking();
        asking.ask("Sure?", Confirmation::Quit);

        asking
            .window
            .update(&mut asking.cx, |_, window, _| window.remove_window())
            .unwrap();
        asking.cx.run_until_parked();

        assert_eq!(asking.answers(), [("Sure?", false)]);
        assert!(!asking.is_standing());
    }

    #[test]
    fn an_alert_raised_under_a_question_waits_behind_it_and_leaves_it_unanswered() {
        let mut asking = asking();
        asking.cx.update(drawn_alert::init);
        asking.ask("Sure?", Confirmation::Quit);

        asking.tell("Not Fetched");
        assert_eq!(asking.answers(), []);
        assert!(asking.is_standing());

        asking.answer_drawn("Sure?", 0);
        assert_eq!(asking.answers(), [("Sure?", true)]);
        assert!(asking.is_drawn());

        asking.answer_drawn("Not Fetched", 0);
        assert!(!asking.is_drawn());
    }

    #[test]
    fn a_drawn_alert_is_gone_once_put_away_from_a_window_where_nothing_had_the_keyboard() {
        const BUTTON: &str = "drawn-alert-button-0";
        let mut asking = asking();
        asking.cx.update(drawn_alert::init);
        asking.tell("Not Fetched");
        let mut cx = VisualTestContext::from_window(asking.window.into(), &asking.cx);
        assert!(cx.debug_bounds(BUTTON).is_some());

        asking.answer_drawn("Not Fetched", 0);

        assert!(cx.debug_bounds(BUTTON).is_none());
    }
}
