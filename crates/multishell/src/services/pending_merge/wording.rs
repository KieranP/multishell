//! What the merge form says, and the alert for a merge the host did not take.

use multishell_core::model::settings::ServiceIntegration;
use multishell_services::{MergeMethod, ServiceReadFailure};

use super::{MergeFormContent, MergePhase, MergeRefusal, PendingMerge, SentMerge};
use crate::services::service_name;
use crate::services::wording::failure_text;
use crate::words::t;

const HOST: ServiceIntegration = ServiceIntegration::GitHub;

pub(crate) fn method_name(method: MergeMethod) -> String {
    match method {
        MergeMethod::Merge => t!("merge-method-merge"),
        MergeMethod::Squash => t!("merge-method-squash"),
        MergeMethod::Rebase => t!("merge-method-rebase"),
    }
}

impl PendingMerge {
    pub(crate) fn heading(&self) -> String {
        let number = self.number.to_string();
        match self.waits_for_checks {
            true => t!("merge-form-heading-when-ready", number = number),
            false => t!(
                "merge-form-heading",
                number = number,
                base = self.base_branch.as_str()
            ),
        }
    }

    pub(crate) fn lede(&self) -> Option<String> {
        self.waits_for_checks
            .then(|| t!("merge-form-lede", service = service_name(HOST)))
    }

    pub(crate) fn reading_text() -> String {
        t!("merge-form-reading", service = service_name(HOST))
    }

    pub(crate) fn read_problem(failure: &ServiceReadFailure) -> String {
        match failure {
            ServiceReadFailure::PageNamesNoRepository(page) => {
                t!("merge-form-page-names-no-repository", page = page.as_str())
            }
            failure => failure_text(failure, HOST),
        }
    }

    /// In the fields' place where the method writes no message.
    pub(crate) fn no_message_note(&self) -> Option<String> {
        let is_chosen = matches!(self.content(), MergeFormContent::Methods { .. });
        (is_chosen && self.message().is_none())
            .then(|| t!("merge-form-no-message", base = self.base_branch.as_str()))
    }

    pub(crate) fn status_note(&self) -> Option<String> {
        let service = service_name(HOST);
        let number = self.number.to_string();
        if let MergePhase::Sent { answer, .. } = self.phase {
            return Some(match (answer, self.waits_for_checks) {
                (SentMerge::Unanswered, _) => {
                    t!("merge-form-unanswered", service = service, number = number)
                }
                (SentMerge::Accepted, true) => {
                    t!(
                        "merge-form-accepted-when-ready",
                        service = service,
                        number = number
                    )
                }
                (SentMerge::Accepted, false) => {
                    t!("merge-form-accepted", service = service, number = number)
                }
            });
        }
        Some(match self.refusal()? {
            MergeRefusal::Role => t!("merge-form-role-refused", service = service),
            MergeRefusal::AutoMergeIsOff => t!("merge-form-auto-merge-off", service = service),
        })
    }

    pub(crate) fn dismiss_label(&self) -> String {
        match self.was_sent() {
            true => t!("merge-form-done"),
            false => t!("action-cancel"),
        }
    }

    /// `None` until a method is chosen, and once it was sent.
    pub(crate) fn confirm_label(&self) -> Option<String> {
        let method = self.method.filter(|_| !self.was_sent())?;
        Some(match (self.waits_for_checks, method) {
            (true, _) => t!("merge-form-confirm-when-ready"),
            (false, MergeMethod::Merge) => t!("merge-form-confirm-merge"),
            (false, MergeMethod::Squash) => t!("merge-form-confirm-squash"),
            (false, MergeMethod::Rebase) => t!("merge-form-confirm-rebase"),
        })
    }
}
