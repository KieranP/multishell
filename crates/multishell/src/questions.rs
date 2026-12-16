//! The one question that may stand at a time, whichever window asked it: a
//! second beeps, and one whose subject or window goes is answered no.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use gpui::{App, Global, PromptButton, PromptLevel, Subscription, Window, WindowId};
use multishell_core::model::project::ProjectId;
use multishell_core::model::tabs::TabId;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::SessionId;
use tokio::sync::oneshot;

use crate::platform::{beep, dismiss_alert};
use crate::words::t;
use crate::workspace_state::{WorkspaceState, saved_workspace};

/// What a question is about. It is taken down as that leaves the workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Subject {
    App,
    Project(ProjectId),
    Worktree(WorktreeId),
    Pane(SessionId),
    Tab(TabId),
}

impl Subject {
    fn is_listed(&self, cx: &App) -> bool {
        let Some(workspace) = saved_workspace(cx) else {
            return true;
        };
        match self {
            Subject::App => true,
            Subject::Project(id) => workspace.project(id).is_some(),
            Subject::Worktree(id) => workspace.worktree(id).is_some(),
            Subject::Pane(id) => workspace.session(*id).is_some(),
            Subject::Tab(id) => workspace.tab_ref(*id).is_some(),
        }
    }
}

/// Held by what shows a question for as long as it is up, and by nothing else.
pub(crate) struct QuestionHold(
    #[expect(dead_code, reason = "dropping it is its use")] Rc<Standing>,
);

struct Standing {
    subject: Subject,
    window: WindowId,
    withdraw: RefCell<Option<oneshot::Sender<()>>>,
}

struct Questions {
    standing: Weak<Standing>,
    _watches: [Subscription; 2],
}

impl Global for Questions {}

pub(crate) fn is_question_standing(cx: &App) -> bool {
    standing(cx).is_some()
}

fn standing(cx: &App) -> Option<Rc<Standing>> {
    cx.try_global::<Questions>()?.standing.upgrade()
}

/// `None` with a beep while another question stands. A sheet takes itself down
/// as its subject goes, so it is never withdrawn from here.
pub(crate) fn hold_for_sheet(window: &Window, cx: &mut App) -> Option<QuestionHold> {
    hold(Subject::App, None, window, cx)
}

fn hold(
    subject: Subject,
    withdraw: Option<oneshot::Sender<()>>,
    window: &Window,
    cx: &mut App,
) -> Option<QuestionHold> {
    if is_question_standing(cx) {
        beep(cx);
        return None;
    }
    let held = Rc::new(Standing {
        subject,
        window: window.window_handle().window_id(),
        withdraw: RefCell::new(withdraw),
    });
    let standing = Rc::downgrade(&held);
    if cx.has_global::<Questions>() {
        cx.global_mut::<Questions>().standing = standing;
    } else {
        let _watches = [
            cx.observe_global::<WorkspaceState>(|cx| {
                withdraw_where(|question, cx| !question.subject.is_listed(cx), cx);
            }),
            cx.on_window_closed(|cx, closed| {
                withdraw_where(|question, _| question.window == closed, cx);
            }),
        ];
        cx.set_global(Questions { standing, _watches });
    }
    Some(QuestionHold(held))
}

fn withdraw_where(is_moot: impl FnOnce(&Standing, &App) -> bool, cx: &App) {
    if let Some(question) = standing(cx)
        && is_moot(&question, cx)
        && let Some(withdraw) = question.withdraw.take()
    {
        let _answered_meanwhile = withdraw.send(());
    }
}

/// `action` takes Return and Cancel takes Escape, whatever language they are in.
/// `false` too where it was withdrawn, or beeped at.
pub(crate) fn confirm(
    subject: Subject,
    title: &str,
    message: &str,
    action: &str,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = bool> + use<> {
    let action = PromptButton::new(action.to_owned());
    let answer = choose(subject, title, message, vec![action], window, cx);
    async move { answer.await == Some(0) }
}

/// The index of the action chosen, or `None` for the Cancel put after them,
/// a question withdrawn, or one beeped at.
pub(crate) fn choose(
    subject: Subject,
    title: &str,
    message: &str,
    actions: Vec<PromptButton>,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = Option<usize>> + use<> {
    let (answered, answer) = oneshot::channel();
    let (withdraw, withdrawn) = oneshot::channel();
    if let Some(held) = hold(subject, Some(withdraw), window, cx) {
        let cancel = actions.len();
        let mut buttons = actions;
        buttons.push(PromptButton::cancel(t!("action-cancel")));
        let prompt = window.prompt(PromptLevel::Warning, title, Some(message), &buttons, cx);
        let title = title.to_owned();
        // Detached: an asker that goes first would leave the question up for good.
        cx.spawn(async move |cx| {
            let chosen = tokio::select! {
                chosen = prompt => chosen.ok().filter(|chosen| *chosen != cancel),
                _ = withdrawn => {
                    dismiss_alert(&title, cancel, cx);
                    None
                }
            };
            drop(held);
            let _asker_gone = answered.send(chosen);
        })
        .detach();
    }
    async move { answer.await.ok().flatten() }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use gpui::{Empty, TestAppContext, WindowHandle};
    use tempfile::TempDir;

    use super::*;
    use crate::components::drawn_alert;
    use crate::platform::beeps_for_test;
    use crate::workspace::tests::{store_with_one_project, window_over};
    use crate::workspace_state::change;

    const REPOSITORY: &str = "/repos/demo";
    const FEATURE: &str = "/repos/feature";

    struct Asking {
        _folder: TempDir,
        cx: TestAppContext,
        window: WindowHandle<Empty>,
        tab: TabId,
        pane: SessionId,
        answers: Rc<RefCell<Vec<(&'static str, bool)>>>,
    }

    fn asking() -> Asking {
        let (folder, mut store) = store_with_one_project();
        let tab = store.open_tab(Path::new(FEATURE), None, None).unwrap();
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
        fn ask(&mut self, title: &'static str, subject: Subject) {
            let answers = self.answers.clone();
            self.window
                .update(&mut self.cx, |_, window, cx| {
                    let answer = confirm(subject, title, "Why.", "Go Ahead", window, cx);
                    cx.spawn(async move |_, _| {
                        let is_confirmed = answer.await;
                        answers.borrow_mut().push((title, is_confirmed));
                    })
                    .detach();
                })
                .unwrap();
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

        asking.ask("First?", Subject::App);
        asking.ask("Second?", Subject::App);
        assert_eq!(asking.cx.read(beeps_for_test), 1);
        assert_eq!(asking.answers(), [("Second?", false)]);
        assert_eq!(asking.cx.pending_prompt().unwrap().0, "First?");

        asking.cx.simulate_prompt_answer("Go Ahead");
        asking.cx.run_until_parked();
        assert_eq!(asking.answers(), [("Second?", false), ("First?", true)]);
        assert!(!asking.is_standing());

        asking.ask("Third?", Subject::App);
        assert_eq!(asking.cx.pending_prompt().unwrap().0, "Third?");
        assert_eq!(asking.cx.read(beeps_for_test), 1);
    }

    #[test]
    fn a_question_is_taken_down_and_answered_no_as_its_subject_goes() {
        let mut subjects = asking();
        let (tab, pane) = (subjects.tab, subjects.pane);
        for subject in [
            Subject::Project(PathBuf::from(REPOSITORY)),
            Subject::Worktree(PathBuf::from(FEATURE)),
            Subject::Pane(pane),
            Subject::Tab(tab),
        ] {
            let mut asking = asking();
            let subject = match subject {
                Subject::Pane(_) => Subject::Pane(asking.pane),
                Subject::Tab(_) => Subject::Tab(asking.tab),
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
                crate::projects::remove_project(&PathBuf::from(REPOSITORY), cx);
            });
            asking.cx.run_until_parked();

            assert_eq!(asking.answers(), [("Sure?", false)], "{subject:?}");
            assert!(!asking.is_drawn(), "{subject:?}");
            assert!(!asking.is_standing(), "{subject:?}");
        }
        subjects.ask("Still?", Subject::App);
        subjects.cx.update(|cx| {
            crate::projects::remove_project(&PathBuf::from(REPOSITORY), cx);
        });
        subjects.cx.run_until_parked();
        assert!(subjects.is_standing());
    }

    #[test]
    fn a_question_goes_with_the_window_it_was_asked_over() {
        let mut asking = asking();
        asking.ask("Sure?", Subject::App);

        asking
            .window
            .update(&mut asking.cx, |_, window, _| window.remove_window())
            .unwrap();
        asking.cx.run_until_parked();

        assert_eq!(asking.answers(), [("Sure?", false)]);
        assert!(!asking.is_standing());
    }
}
