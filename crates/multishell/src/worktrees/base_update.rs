//! Merge from Base and Rebase onto Base from a worktree's menu: the step its
//! row names, the question asked first, and the alert where it did not run. See
//! Docs/design/worktrees/updating-from-base.md.

mod wording;

use std::collections::HashMap;
use std::path::Path;

use gpui::{AnyWindowHandle, App, AsyncApp, Global, PromptLevel, Window};
use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::worktrees::{
    BaseUpdate, BaseUpdateCheck, BaseUpdateOutcome, BaseUpdateRefusal, CheckedBaseUpdate,
    UpdateMethod,
};
use multishell_daemon::{Client, ClientError, DefaultBranchName};

use super::refresh_project;
use super::stages::stage_of;
use crate::agent_launch::working_agent_in;
use crate::git_state::{default_branch_of, read_status_now};
use crate::hosts::Hosts;
use crate::platform::beep;
use crate::shared_settings::project_in_force;
use crate::words::t;
use crate::workspace::{alert_in_main_window, is_trust_question_up};
use crate::workspace_state::saved_workspace;

pub(crate) use wording::step_words;

/// What the app is doing about a worktree's base: its row spins and its menu
/// waits until the step ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BaseUpdateStep {
    /// Before the question, and again after the fetch.
    Checking,
    Fetching,
    Updating(UpdateMethod),
}

#[derive(Default)]
struct BaseUpdates {
    steps: HashMap<WorktreeId, BaseUpdateStep>,
    is_question_up: bool,
}

impl Global for BaseUpdates {}

pub(crate) fn base_update_step(worktree: &Path, cx: &App) -> Option<BaseUpdateStep> {
    cx.try_global::<BaseUpdates>()?.steps.get(worktree).copied()
}

/// The base its menu names, `None` where it offers neither item: detached,
/// bare, on the base itself, or in a project with none resolved.
pub(crate) fn updatable_base<'a>(
    worktree: &Worktree,
    cx: &'a App,
) -> Option<&'a DefaultBranchName> {
    let branch = worktree.branch.as_deref()?;
    default_branch_of(&worktree.project_id, cx)
        .filter(|base| !worktree.is_bare && base.name_without_remote != branch)
}

/// Nothing about the base under way there, and no create or removal.
pub(crate) fn can_update(worktree: &Path, cx: &App) -> bool {
    base_update_step(worktree, cx).is_none() && stage_of(worktree, cx).is_none()
}

/// The menu's click: refused, or asked first where an agent works there or a
/// rebase rewrites pushed commits, else run.
pub(crate) fn ask_to_update(
    worktree: &Path,
    method: UpdateMethod,
    window: AnyWindowHandle,
    cx: &mut App,
) {
    let Some(asked) = AskedUpdate::of(worktree, method, cx) else {
        return;
    };
    cx.spawn(async move |cx| {
        if let Err(not_updated) = asked.update_asking_first(window, cx).await {
            asked.tell(not_updated, cx).await;
        }
    })
    .detach();
}

/// What a Confirm agreed to. A reason found later that it does not cover asks
/// again before git writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Consent {
    over_working_agent: bool,
    rewriting_pushed_branch: bool,
}

/// The reasons to ask, as they stood when last read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Question {
    working_agent: Option<String>,
    rewrites_pushed_branch: bool,
}

impl Question {
    fn consent(&self) -> Consent {
        Consent {
            over_working_agent: self.working_agent.is_some(),
            rewriting_pushed_branch: self.rewrites_pushed_branch,
        }
    }

    fn exceeds(&self, consent: Consent) -> bool {
        (self.working_agent.is_some() && !consent.over_working_agent)
            || (self.rewrites_pushed_branch && !consent.rewriting_pushed_branch)
    }
}

#[derive(Debug)]
enum NotUpdated {
    /// A reason the consent did not cover appeared during the fetch.
    Asks(Question),
    Refused(BaseUpdateRefusal),
    Failed {
        during: BaseUpdateStep,
        error: ClientError,
    },
    /// Another step runs there, or a create or removal.
    Busy,
    /// Cancelled, or beeped at while another question stood.
    Declined,
}

/// An update as the menu named it, held to that branch and base throughout.
struct AskedUpdate {
    worktree: WorktreeId,
    project: ProjectId,
    branch: String,
    base: String,
    method: UpdateMethod,
    client: Option<Client>,
}

impl AskedUpdate {
    fn of(worktree: &Path, method: UpdateMethod, cx: &App) -> Option<AskedUpdate> {
        let listed = saved_workspace(cx)?.worktree(worktree)?;
        Some(AskedUpdate {
            worktree: listed.id().clone(),
            project: listed.project_id.clone(),
            branch: listed.branch.clone()?,
            base: updatable_base(listed, cx)?.short_name.clone(),
            method,
            client: Hosts::of_project(&listed.project_id, cx),
        })
    }

    async fn update_asking_first(
        &self,
        window: AnyWindowHandle,
        cx: &mut AsyncApp,
    ) -> Result<BaseUpdateOutcome, NotUpdated> {
        self.begin(BaseUpdateStep::Checking, cx)?;
        let checked = self.check(cx).await;
        self.end(cx);
        let (base_ref, mut question) = checked?;
        let mut consent = Consent::default();
        loop {
            if question.exceeds(consent) {
                self.ask(&question, window, cx).await?;
                consent = question.consent();
            }
            self.begin(BaseUpdateStep::Fetching, cx)?;
            let updated = self.fetch_then_update(&base_ref, consent, cx).await;
            self.end(cx);
            match updated {
                Err(NotUpdated::Asks(found)) => question = found,
                ended => return ended,
            }
        }
    }

    /// Everything is read again after the fetch, which can take minutes while
    /// an agent edits or switches branch.
    async fn fetch_then_update(
        &self,
        base_ref: &str,
        consent: Consent,
        cx: &mut AsyncApp,
    ) -> Result<BaseUpdateOutcome, NotUpdated> {
        self.client()
            .map_err(failed_during(BaseUpdateStep::Fetching))?
            .fetch_base(self.worktree.clone(), base_ref.to_owned())
            .await
            .map_err(failed_during(BaseUpdateStep::Fetching))?;
        self.advance(BaseUpdateStep::Checking, cx);
        let (base_ref, question) = self.check(cx).await?;
        if question.exceeds(consent) {
            return Err(NotUpdated::Asks(question));
        }
        let updating = BaseUpdateStep::Updating(self.method);
        self.advance(updating, cx);
        let update = BaseUpdate {
            worktree: self.worktree.clone(),
            branch: self.branch.clone(),
            base_ref,
            method: self.method,
        };
        let updated = self
            .client()
            .map_err(failed_during(updating))?
            .update_from_base(update)
            .await
            .map_err(failed_during(updating));
        self.read_again(cx).await;
        updated
    }

    /// The base's full name, and what to ask.
    async fn check(&self, cx: &mut AsyncApp) -> Result<(String, Question), NotUpdated> {
        let default_branch_override = cx.update(|cx| {
            let project = saved_workspace(cx)?.project(&self.project)?;
            project_in_force(project, cx).settings.default_branch
        });
        let check = BaseUpdateCheck {
            worktree: self.worktree.clone(),
            branch: self.branch.clone(),
            base: self.base.clone(),
            default_branch_override,
            method: self.method,
        };
        let CheckedBaseUpdate {
            base_ref,
            rewrites_pushed_branch,
        } = self
            .client()
            .map_err(failed_during(BaseUpdateStep::Checking))?
            .check_base_update(check)
            .await
            .map_err(failed_during(BaseUpdateStep::Checking))?
            .map_err(NotUpdated::Refused)?;
        let question = Question {
            working_agent: cx.update(|cx| working_agent_in(&self.worktree, cx)),
            rewrites_pushed_branch,
        };
        Ok((base_ref, question))
    }

    async fn ask(
        &self,
        question: &Question,
        window: AnyWindowHandle,
        cx: &mut AsyncApp,
    ) -> Result<(), NotUpdated> {
        let is_free = cx.update(|cx| {
            let is_question_up = cx.default_global::<BaseUpdates>().is_question_up;
            if is_question_up || is_trust_question_up(cx) {
                beep(cx);
                return false;
            }
            cx.global_mut::<BaseUpdates>().is_question_up = true;
            true
        });
        if !is_free {
            return Err(NotUpdated::Declined);
        }
        let title = wording::question_title(self.method, &self.branch, &self.base);
        let message = wording::question_message(self.method, question);
        let action = wording::action_label(self.method);
        let answer = window.update(cx, |_, window, cx| {
            confirm(&title, &message, &action, window, cx)
        });
        let is_confirmed = match answer {
            Ok(answer) => answer.await,
            Err(_) => false,
        };
        cx.update(|cx| cx.global_mut::<BaseUpdates>().is_question_up = false);
        if is_confirmed {
            Ok(())
        } else {
            Err(NotUpdated::Declined)
        }
    }

    /// A worktree gone meanwhile is no one's to be told about. A stop the row
    /// had not read is read too.
    async fn tell(&self, not_updated: NotUpdated, cx: &mut AsyncApp) {
        let (title, message) = match &not_updated {
            NotUpdated::Asks(_) | NotUpdated::Busy | NotUpdated::Declined => return,
            NotUpdated::Refused(refusal) => {
                wording::refusal_alert(refusal, self.method, &self.branch, &self.base)
            }
            NotUpdated::Failed { during, error } => wording::failure_alert(*during, error),
        };
        let is_listed = cx.update(|cx| {
            let is_listed = saved_workspace(cx)
                .is_some_and(|workspace| workspace.worktree(&self.worktree).is_some());
            if is_listed {
                alert_in_main_window(&title, &message, cx);
            }
            is_listed
        });
        let found_a_stop = matches!(
            not_updated,
            NotUpdated::Refused(BaseUpdateRefusal::UnfinishedUpdate(_))
        );
        if is_listed && found_a_stop {
            self.read_status(cx).await;
        }
    }

    /// A stopped rebase leaves the branch detached, which only the list says.
    async fn read_again(&self, cx: &mut AsyncApp) {
        let listing = cx.update(|cx| refresh_project(self.project.clone(), cx));
        listing.await;
        self.read_status(cx).await;
    }

    async fn read_status(&self, cx: &mut AsyncApp) {
        if let Some(client) = &self.client {
            read_status_now(self.worktree.clone(), client.clone(), cx).await;
        }
    }

    fn client(&self) -> Result<&Client, ClientError> {
        self.client.as_ref().ok_or(ClientError::Disconnected)
    }

    fn begin(&self, step: BaseUpdateStep, cx: &mut AsyncApp) -> Result<(), NotUpdated> {
        let has_begun = cx.update(|cx| begin(&self.worktree, step, cx));
        has_begun.then_some(()).ok_or(NotUpdated::Busy)
    }

    fn advance(&self, step: BaseUpdateStep, cx: &mut AsyncApp) {
        cx.update(|cx| set_step(&self.worktree, Some(step), cx));
    }

    fn end(&self, cx: &mut AsyncApp) {
        cx.update(|cx| set_step(&self.worktree, None, cx));
    }
}

fn failed_during(during: BaseUpdateStep) -> impl Fn(ClientError) -> NotUpdated {
    move |error| NotUpdated::Failed { during, error }
}

fn begin(worktree: &Path, step: BaseUpdateStep, cx: &mut App) -> bool {
    let can_begin = can_update(worktree, cx);
    if can_begin {
        set_step(worktree, Some(step), cx);
    }
    can_begin
}

fn set_step(worktree: &Path, step: Option<BaseUpdateStep>, cx: &mut App) {
    let steps = &mut cx.default_global::<BaseUpdates>().steps;
    match step {
        Some(step) => steps.insert(worktree.to_path_buf(), step),
        None => steps.remove(worktree),
    };
    cx.refresh_windows();
}

/// `false` for Cancel, and where the window closes first.
fn confirm(
    title: &str,
    message: &str,
    action: &str,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = bool> + use<> {
    let cancel = t!("action-cancel");
    let buttons = [action, cancel.as_str()];
    let answer = window.prompt(PromptLevel::Warning, title, Some(message), &buttons, cx);
    async move { answer.await == Ok(0) }
}

#[cfg(test)]
pub(crate) fn begin_base_update_for_test(worktree: &Path, cx: &mut App) {
    assert!(begin(worktree, BaseUpdateStep::Fetching, cx));
}

#[cfg(test)]
mod tests;
