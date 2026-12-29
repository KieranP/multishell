//! Merge from Base and Rebase onto Base from a worktree's menu: the question, the row's step or
//! stop, and the alert. See docs/design/worktrees/updating-from-base.md.

mod abort;
mod conflicts;
mod on_request;
mod wording;

use std::collections::HashMap;

use gpui::{AnyWindowHandle, App, AsyncApp, Global};
use multishell_core::model::project::HostName;
use multishell_core::model::worktree::{Worktree, WorktreeId, WorktreeRowId};
use multishell_daemon::worktrees::{
    BaseUpdate, BaseUpdateCheck, BaseUpdateOutcome, BaseUpdateRefusal, CheckedBaseUpdate,
};
use multishell_daemon::{Client, ClientError};
use multishell_git::{DefaultBranch, UnfinishedUpdate, UpdateMethod};

use super::refresh_project;
use super::stages::has_stage;
use crate::agents::working_agent_in;
use crate::dialogs::alert_words::AlertWords;
use crate::dialogs::alerts::alert_in_main_window;
use crate::dialogs::ask_failure::host_away_alert;
use crate::dialogs::questions::{Confirmation, is_confirmed};
use crate::git_state::{default_branch_of, read_status_now, status_of};
use crate::hosts::{Hosts, host_of_project};
use crate::shared_settings::project_in_force;
use crate::unlisted::forget_gone;
use crate::workspace_state::{listed_project, saved_workspace, worktree_in_row};

pub(crate) use abort::ask_to_abort;
pub(crate) use conflicts::{ConflictTab, send_conflicts_to_new_agent_tab};
pub(crate) use on_request::update_on_request;
pub(crate) use wording::{abort_label, step_words, stop_help, stop_text};

/// What the app is doing about a worktree's base: its row spins and its menu
/// waits until the step ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BaseUpdateStep {
    /// Before the question, and again after the fetch.
    Checking,
    Fetching,
    Updating(UpdateMethod),
    Aborting(UpdateMethod),
}

/// A merge or rebase stopped partway, whoever began it, as last read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UpdateStop {
    pub(crate) method: UpdateMethod,
    pub(crate) conflicts: usize,
}

#[derive(Default)]
struct BaseUpdates {
    steps: HashMap<WorktreeId, BaseUpdateStep>,
}

impl Global for BaseUpdates {}

pub(crate) fn base_update_step(worktree: &WorktreeId, cx: &App) -> Option<BaseUpdateStep> {
    cx.try_global::<BaseUpdates>()?.steps.get(worktree).copied()
}

/// `None` while the app's own update runs: a status read then can name that
/// rebase as a stop.
pub(crate) fn update_stop(worktree: &WorktreeId, cx: &App) -> Option<UpdateStop> {
    if let Some(BaseUpdateStep::Updating(_)) = base_update_step(worktree, cx) {
        return None;
    }
    let status = status_of(worktree, cx)?;
    Some(UpdateStop {
        method: status.unfinished_update?,
        conflicts: status.conflicted,
    })
}

/// The base its menu names, `None` where it offers neither item: detached,
/// bare, on the base itself, or in a project with none resolved.
pub(crate) fn updatable_base<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a DefaultBranch> {
    let branch = worktree.branch.as_deref()?;
    default_branch_of(&worktree.project_id, cx)
        .filter(|base| !worktree.is_bare && base.name_without_remote != branch)
}

/// Nothing about the base under way there, and no create or removal.
pub(crate) fn can_update(worktree: &WorktreeId, cx: &App) -> bool {
    base_update_step(worktree, cx).is_none() && !has_stage(worktree, cx)
}

/// The menu's click: refused, or asked first where an agent works there or a
/// rebase rewrites pushed commits, else run.
pub(crate) fn ask_to_update(
    row: &WorktreeRowId,
    method: UpdateMethod,
    window: AnyWindowHandle,
    cx: &mut App,
) {
    let Some(asked) = AskedUpdate::of(row, method, cx) else {
        return;
    };
    cx.spawn(
        async move |cx| match asked.update_asking_first(window, cx).await {
            Ok(ended) => asked.target.tell_if_not_opened(ended.conflict_tab, cx),
            Err(not_updated) => asked.tell(not_updated, cx).await,
        },
    )
    .detach();
}

/// An update git ran to its end or its stop.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct EndedUpdate {
    pub(crate) outcome: BaseUpdateOutcome,
    pub(crate) conflict_tab: ConflictTab,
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
    /// Cancelled, taken down with its worktree, or beeped at under another question.
    Declined,
    /// The helper that asked hung up before git wrote.
    Withdrawn,
    /// Its worktree, or the project, left the list before git wrote.
    Gone,
}

/// The worktree an update or an abort was asked of.
struct Target {
    row: WorktreeRowId,
    host: Option<HostName>,
}

impl Target {
    fn of(listed: &Worktree, cx: &App) -> Option<Target> {
        Some(Target {
            row: listed.row_id(),
            host: host_of_project(&listed.project_id, cx)?.to_host_name(),
        })
    }

    fn failure_alert(&self, during: BaseUpdateStep, error: &ClientError, cx: &App) -> AlertWords {
        match (error, self.host.as_deref()) {
            (ClientError::Disconnected, Some(host)) => wording::cut_off_alert(during, host)
                .unwrap_or_else(|| host_away_alert(Some(host), cx)),
            (error, host) => wording::failure_alert(during, error, host),
        }
    }

    fn client(&self, cx: &mut AsyncApp) -> Result<Client, ClientError> {
        Hosts::client_now(self.host.as_deref(), cx)
    }

    async fn read_unfinished_update(
        &self,
        cx: &mut AsyncApp,
    ) -> Result<Option<UnfinishedUpdate>, ClientError> {
        self.client(cx)?
            .read_unfinished_update(self.row.worktree.to_path_buf())
            .await
    }

    /// A stopped rebase detaches the worktree, so its branch is named for it.
    fn name(&self, rebased_branch: Option<String>, cx: &App) -> String {
        let id = &self.row.worktree;
        let workspace = saved_workspace(cx);
        workspace
            .and_then(|it| it.custom_name_of(id))
            .map(str::to_owned)
            .or(rebased_branch)
            .or_else(|| Some(workspace?.worktree(id)?.name()))
            .unwrap_or_default()
    }

    fn is_listed(&self, cx: &App) -> bool {
        worktree_in_row(&self.row, cx).is_some()
    }

    /// `false` where another step runs there, or a create or removal.
    fn begin(&self, step: BaseUpdateStep, cx: &mut AsyncApp) -> bool {
        cx.update(|cx| begin(&self.row.worktree, step, cx))
    }

    fn advance(&self, step: BaseUpdateStep, cx: &mut AsyncApp) {
        cx.update(|cx| set_step(&self.row.worktree, Some(step), cx));
    }

    fn end(&self, cx: &mut AsyncApp) {
        cx.update(|cx| set_step(&self.row.worktree, None, cx));
    }

    /// A stopped rebase leaves the branch detached, which only the list says.
    async fn read_again(&self, cx: &mut AsyncApp) {
        self.list_again(cx).await;
        self.read_status(cx).await;
    }

    async fn list_again(&self, cx: &mut AsyncApp) {
        let listing = cx.update(|cx| refresh_project(self.row.project.clone(), cx));
        listing.await;
    }

    async fn read_status(&self, cx: &mut AsyncApp) {
        if let Ok(client) = self.client(cx) {
            read_status_now(self.row.worktree.clone(), client, cx).await;
        }
    }

    /// A worktree gone meanwhile is no one's to be told about.
    fn alert(&self, words: &AlertWords, cx: &mut AsyncApp) {
        cx.update(|cx| {
            if self.is_listed(cx) {
                alert_in_main_window(words, cx);
            }
        });
    }
}

/// An update as the menu named it, held to that branch and base throughout.
struct AskedUpdate {
    target: Target,
    branch: String,
    base: String,
    method: UpdateMethod,
}

impl AskedUpdate {
    fn of(row: &WorktreeRowId, method: UpdateMethod, cx: &App) -> Option<AskedUpdate> {
        let listed = worktree_in_row(row, cx)?;
        Some(AskedUpdate {
            target: Target::of(listed, cx)?,
            branch: listed.branch.clone()?,
            base: updatable_base(listed, cx)?.short_name.clone(),
            method,
        })
    }

    async fn update_asking_first(
        &self,
        window: AnyWindowHandle,
        cx: &mut AsyncApp,
    ) -> Result<EndedUpdate, NotUpdated> {
        let (base_ref, mut question) = self.check_first(cx).await?;
        let mut consent = Consent::default();
        loop {
            if question.exceeds(consent) {
                self.ask(&question, window, cx).await?;
                consent = question.consent();
            }
            match self.update(&base_ref, consent, &|| false, cx).await {
                Err(NotUpdated::Asks(found)) => question = found,
                ended => return ended,
            }
        }
    }

    async fn check_first(&self, cx: &mut AsyncApp) -> Result<(String, Question), NotUpdated> {
        self.begin(BaseUpdateStep::Checking, cx)?;
        let checked = self.check(cx).await;
        self.target.end(cx);
        checked
    }

    /// Opens the project's agent on the conflicts where its settings say so,
    /// the row's step over by then.
    async fn update(
        &self,
        base_ref: &str,
        consent: Consent,
        is_withdrawn: &dyn Fn() -> bool,
        cx: &mut AsyncApp,
    ) -> Result<EndedUpdate, NotUpdated> {
        self.begin(BaseUpdateStep::Fetching, cx)?;
        let updated = self
            .fetch_then_update(base_ref, consent, is_withdrawn, cx)
            .await;
        self.target.end(cx);
        let outcome = updated?;
        let conflict_tab = self.send_conflicts_unasked(&outcome, cx).await;
        Ok(EndedUpdate {
            outcome,
            conflict_tab,
        })
    }

    /// Everything is read again after the fetch, which can take minutes while
    /// an agent edits or switches branch.
    async fn fetch_then_update(
        &self,
        base_ref: &str,
        consent: Consent,
        is_withdrawn: &dyn Fn() -> bool,
        cx: &mut AsyncApp,
    ) -> Result<BaseUpdateOutcome, NotUpdated> {
        self.target
            .client(cx)
            .map_err(failed_during(BaseUpdateStep::Fetching))?
            .fetch_base(self.target.row.worktree.to_path_buf(), base_ref.to_owned())
            .await
            .map_err(failed_during(BaseUpdateStep::Fetching))?;
        if is_withdrawn() {
            return Err(NotUpdated::Withdrawn);
        }
        self.end_if_gone(cx)?;
        self.target.advance(BaseUpdateStep::Checking, cx);
        let (base_ref, question) = self.check(cx).await?;
        if question.exceeds(consent) {
            return Err(NotUpdated::Asks(question));
        }
        if is_withdrawn() {
            return Err(NotUpdated::Withdrawn);
        }
        let updating = BaseUpdateStep::Updating(self.method);
        self.target.advance(updating, cx);
        let update = BaseUpdate {
            worktree: self.target.row.worktree.to_path_buf(),
            branch: self.branch.clone(),
            base_ref,
            method: self.method,
        };
        let updated = self
            .target
            .client(cx)
            .map_err(failed_during(BaseUpdateStep::Checking))?
            .update_from_base(update)
            .await
            .map_err(failed_during(updating));
        self.target.read_again(cx).await;
        updated
    }

    /// The base's full name, and what to ask.
    async fn check(&self, cx: &mut AsyncApp) -> Result<(String, Question), NotUpdated> {
        let default_branch_override = cx.update(|cx| {
            let project = listed_project(&self.target.row.project, cx)?;
            project_in_force(project, cx).settings.default_branch
        });
        let check = BaseUpdateCheck {
            worktree: self.target.row.worktree.to_path_buf(),
            branch: self.branch.clone(),
            base: self.base.clone(),
            default_branch_override,
            method: self.method,
        };
        let checked = self
            .target
            .client(cx)
            .map_err(failed_during(BaseUpdateStep::Checking))?
            .check_base_update(check)
            .await
            .map_err(failed_during(BaseUpdateStep::Checking))?;
        if let Err(BaseUpdateRefusal::BranchMoved { .. }) = checked {
            // The row then names the branch the alert does.
            self.target.list_again(cx).await;
        }
        self.end_if_gone(cx)?;
        let CheckedBaseUpdate {
            base_ref,
            rewrites_pushed_branch,
        } = checked.map_err(NotUpdated::Refused)?;
        let question = Question {
            working_agent: cx.update(|cx| working_agent_in(&self.target.row.worktree, cx)),
            rewrites_pushed_branch,
        };
        Ok((base_ref, question))
    }

    /// The app would write to a repository it no longer shows.
    fn end_if_gone(&self, cx: &mut AsyncApp) -> Result<(), NotUpdated> {
        cx.update(|cx| self.target.is_listed(cx))
            .then_some(())
            .ok_or(NotUpdated::Gone)
    }

    async fn ask(
        &self,
        question: &Question,
        window: AnyWindowHandle,
        cx: &mut AsyncApp,
    ) -> Result<(), NotUpdated> {
        let words = AlertWords::new(
            wording::question_title(self.method, &self.branch, &self.base),
            wording::question_message(self.method, question),
        );
        let action = wording::action_label(self.method);
        let update = Confirmation::UpdateWorktree(self.target.row.worktree.clone());
        is_confirmed(update, words, &action, window, cx)
            .await
            .then_some(())
            .ok_or(NotUpdated::Declined)
    }

    /// A stop the row had not read is read too.
    async fn tell(&self, not_updated: NotUpdated, cx: &mut AsyncApp) {
        let words = match &not_updated {
            NotUpdated::Asks(_)
            | NotUpdated::Busy
            | NotUpdated::Declined
            | NotUpdated::Withdrawn
            | NotUpdated::Gone => return,
            NotUpdated::Refused(refusal) => {
                wording::refusal_alert(refusal, self.method, &self.branch, &self.base)
            }
            NotUpdated::Failed { during, error } => {
                cx.update(|cx| self.target.failure_alert(*during, error, cx))
            }
        };
        self.target.alert(&words, cx);
        let found_a_stop = matches!(
            not_updated,
            NotUpdated::Refused(BaseUpdateRefusal::UnfinishedUpdate(_))
        );
        if found_a_stop {
            self.target.read_status(cx).await;
        }
    }

    fn begin(&self, step: BaseUpdateStep, cx: &mut AsyncApp) -> Result<(), NotUpdated> {
        self.target
            .begin(step, cx)
            .then_some(())
            .ok_or(NotUpdated::Busy)
    }
}

/// A worktree made again in the same folder starts with no step.
pub(crate) fn forget_base_updates_but(is_listed: impl Fn(&WorktreeId) -> bool, cx: &mut App) {
    forget_gone(
        |updates: &BaseUpdates| !updates.steps.keys().all(&is_listed),
        |updates| updates.steps.retain(|worktree, _| is_listed(worktree)),
        cx,
    );
}

fn failed_during(during: BaseUpdateStep) -> impl Fn(ClientError) -> NotUpdated {
    move |error| NotUpdated::Failed { during, error }
}

fn begin(worktree: &WorktreeId, step: BaseUpdateStep, cx: &mut App) -> bool {
    let can_begin = can_update(worktree, cx);
    if can_begin {
        set_step(worktree, Some(step), cx);
    }
    can_begin
}

fn set_step(worktree: &WorktreeId, step: Option<BaseUpdateStep>, cx: &mut App) {
    let steps = &mut cx.default_global::<BaseUpdates>().steps;
    match step {
        Some(step) => steps.insert(worktree.clone(), step),
        None => steps.remove(worktree),
    };
    cx.refresh_windows();
}

#[cfg(test)]
pub(crate) fn begin_base_update_for_test(worktree: &WorktreeId, cx: &mut App) {
    assert!(begin(worktree, BaseUpdateStep::Fetching, cx));
}

#[cfg(test)]
pub(crate) fn set_base_update_step_for_test(
    worktree: &WorktreeId,
    step: Option<BaseUpdateStep>,
    cx: &mut App,
) {
    set_step(worktree, step, cx);
}

#[cfg(test)]
mod tests;
