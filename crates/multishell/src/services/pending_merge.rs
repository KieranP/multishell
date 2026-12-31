//! The merge form as plain values: what it offers, what was typed over the host's messages and
//! where its merge stands. See docs/design/services/create-and-merge.md.

mod wording;

use std::collections::HashMap;

use multishell_services::{
    MergeMessage, MergeMethod, MergeOptions, PullRequest, PullRequestCheck, PullRequestMerge,
    PullRequestState, ServiceReadFailure, WriteNumber, merge_blockers,
};

use super::merge_path::{MergeAction, waits_on_checks_read};
pub(crate) use wording::method_name;

/// What the host said of a merge it did not refuse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SentMerge {
    Accepted,
    /// It may have merged it.
    Unanswered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MergePhase {
    Editing,
    /// Until the host answers: nothing is sent again from here.
    Sending,
    /// Held until the list is sure to show what became of it.
    Sent {
        shown_by: WriteNumber,
        answer: SentMerge,
        is_hidden: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MergeRefusal {
    Role,
    AutoMergeIsOff,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingMerge {
    /// Which opening it is, as an answer may come for an earlier one.
    pub(crate) opening: u64,
    pub(super) number: u64,
    pub(super) pull_request_url: String,
    base_branch: String,
    /// The listed head whose checks decided the offer, the only one merged.
    head_commit: String,
    waits_for_checks: bool,
    /// `None` until the host answers.
    options: Option<Result<MergeOptions, ServiceReadFailure>>,
    method: Option<MergeMethod>,
    /// What was typed over the host's own message, for each method.
    edits: HashMap<MergeMethod, MergeMessage>,
    phase: MergePhase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MergeFormContent<'a> {
    Reading,
    Unread(&'a ServiceReadFailure),
    Methods {
        allowed: &'a [MergeMethod],
        chosen: MergeMethod,
    },
}

impl PendingMerge {
    pub(super) fn new(
        pull_request: &PullRequest,
        waits_for_checks: bool,
        opening: u64,
    ) -> PendingMerge {
        PendingMerge {
            opening,
            number: pull_request.number,
            pull_request_url: pull_request.url.clone(),
            base_branch: pull_request.base_branch.clone(),
            head_commit: pull_request.head_commit.clone(),
            waits_for_checks,
            options: None,
            method: None,
            edits: HashMap::new(),
            phase: MergePhase::Editing,
        }
    }

    pub(super) fn take_options(&mut self, answer: Result<MergeOptions, ServiceReadFailure>) {
        self.method = answer.as_ref().ok().map(|it| it.default_method);
        self.options = Some(answer);
    }

    fn known_options(&self) -> Option<&MergeOptions> {
        self.options.as_ref()?.as_ref().ok()
    }

    pub(crate) fn content(&self) -> MergeFormContent<'_> {
        match (&self.options, self.method) {
            (Some(Err(failure)), _) => MergeFormContent::Unread(failure),
            (Some(Ok(options)), Some(chosen)) => MergeFormContent::Methods {
                allowed: &options.methods,
                chosen,
            },
            _ => MergeFormContent::Reading,
        }
    }

    /// Blank where the host gave the method none.
    fn own_message(&self, method: MergeMethod) -> MergeMessage {
        self.known_options()
            .and_then(|it| it.messages.get(&method))
            .cloned()
            .unwrap_or_default()
    }

    /// What the chosen method would write, `None` where each commit keeps its own.
    pub(crate) fn message(&self) -> Option<MergeMessage> {
        let method = self.method.filter(|it| *it != MergeMethod::Rebase)?;
        let edited = self.edits.get(&method).cloned();
        Some(edited.unwrap_or_else(|| self.own_message(method)))
    }

    /// Whether Restore Default would change anything.
    pub(crate) fn is_edited(&self) -> bool {
        self.method.is_some_and(|method| {
            let edited = self.edits.get(&method);
            edited.is_some_and(|it| *it != self.own_message(method))
        })
    }

    pub(crate) fn is_editable(&self) -> bool {
        self.phase == MergePhase::Editing
    }

    pub(crate) fn is_sending(&self) -> bool {
        self.phase == MergePhase::Sending
    }

    fn was_sent(&self) -> bool {
        matches!(self.phase, MergePhase::Sent { .. })
    }

    pub(super) fn is_hidden(&self) -> bool {
        matches!(
            self.phase,
            MergePhase::Sent {
                is_hidden: true,
                ..
            }
        )
    }

    /// Sent and not refused, so nothing more is offered of its pull request.
    pub(super) fn sent_of(&self, pull_request_url: &str) -> Option<SentMerge> {
        match self.phase {
            MergePhase::Sent { answer, .. } if self.pull_request_url == pull_request_url => {
                Some(answer)
            }
            _ => None,
        }
    }

    pub(super) fn waits_for_checks(&self) -> bool {
        self.waits_for_checks
    }

    /// A role the host never lets merge is said before a setting it has off.
    fn refusal(&self) -> Option<MergeRefusal> {
        let options = self.known_options()?;
        if !options.viewer_may_merge {
            return Some(MergeRefusal::Role);
        }
        let is_auto_merge_off = self.waits_for_checks && !options.allows_auto_merge;
        is_auto_merge_off.then_some(MergeRefusal::AutoMergeIsOff)
    }

    /// What Confirm sends; `None` where it is off.
    pub(super) fn merge_to_send(&self) -> Option<PullRequestMerge> {
        self.known_options()?;
        let method = self.method?;
        let message = self.message();
        let has_subject = message
            .as_ref()
            .is_none_or(|it| !it.subject.trim().is_empty());
        let can_send = self.is_editable() && self.refusal().is_none() && has_subject;
        can_send.then(|| PullRequestMerge {
            method,
            message,
            head_commit: self.head_commit.clone(),
            waits_for_checks: self.waits_for_checks,
        })
    }

    pub(crate) fn can_confirm(&self) -> bool {
        self.merge_to_send().is_some()
    }

    pub(super) fn choose(&mut self, method: MergeMethod) {
        let is_allowed = self
            .known_options()
            .is_some_and(|it| it.methods.contains(&method));
        if self.is_editable() && is_allowed {
            self.method = Some(method);
        }
    }

    pub(super) fn edit_message(&mut self, edit: impl FnOnce(&mut MergeMessage)) {
        let (Some(method), Some(shown)) = (self.method, self.message()) else {
            return;
        };
        let mut edited = shown.clone();
        edit(&mut edited);
        if self.is_editable() && edited != shown {
            self.edits.insert(method, edited);
        }
    }

    pub(super) fn restore_message(&mut self) {
        if self.is_editable()
            && let Some(method) = self.method
        {
            self.edits.remove(&method);
        }
    }

    pub(super) fn begin_sending(&mut self) {
        self.phase = MergePhase::Sending;
    }

    pub(super) fn take_refusal(&mut self) {
        self.phase = MergePhase::Editing;
    }

    pub(super) fn hold_until_shown(&mut self, shown_by: WriteNumber, answer: SentMerge) {
        self.phase = MergePhase::Sent {
            shown_by,
            answer,
            is_hidden: false,
        };
    }

    /// `None` for one that was only a question; one sent is kept out of sight.
    pub(super) fn dismissed(mut self) -> Option<PendingMerge> {
        match &mut self.phase {
            MergePhase::Editing => return None,
            MergePhase::Sending => {}
            MergePhase::Sent { is_hidden, .. } => *is_hidden = true,
        }
        Some(self)
    }

    /// Weighed against the list and the checks by the offer's own rule; `None`
    /// where the question no longer stands or the list has answered it.
    pub(super) fn weighed(
        mut self,
        shown: Option<&PullRequest>,
        checks: Option<&[PullRequestCheck]>,
        writes_read_through: WriteNumber,
    ) -> Option<PendingMerge> {
        let shown = shown.filter(|it| it.url == self.pull_request_url);
        match self.phase {
            MergePhase::Sending => Some(self),
            MergePhase::Sent { shown_by, .. } => {
                let is_settled = writes_read_through >= shown_by;
                // Another or none shown, as after a checkout, says nothing of it.
                let is_shown_taken = shown.is_some_and(|it| {
                    it.state != PullRequestState::Open
                        || (self.waits_for_checks && it.auto_merges_when_ready)
                });
                (!is_settled && !is_shown_taken).then_some(self)
            }
            MergePhase::Editing => {
                let shown = shown.filter(|it| {
                    it.state == PullRequestState::Open && it.head_commit == self.head_commit
                })?;
                let blockers = merge_blockers(shown, checks);
                match MergeAction::of(shown, &blockers) {
                    Some(MergeAction::Merge) => self.waits_for_checks = false,
                    Some(MergeAction::MergeWhenReady) => self.waits_for_checks = true,
                    Some(MergeAction::CancelAutoMerge) => return None,
                    None if waits_on_checks_read(&blockers) => {}
                    None => return None,
                }
                Some(self)
            }
        }
    }
}
