use std::collections::BTreeSet;
use std::path::Path;

use gpui::TestAppContext;
use multishell_core::model::settings::ProjectSettings;
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_services::{
    BranchServices, CiRunStatus, LastRead, MergeMessage, MergeOptions, ProjectServices,
    PullRequestCheck, PullRequestChecks, PullRequestMerge, PullRequestPageReading,
    PullRequestState, ServiceReadFailure, ServiceStanding, ServiceState,
};

use super::super::pending_merge::MergeFormContent;
use super::super::samples::{check, pull_request};
use super::super::{hear, hear_page};
use super::fake_gh_calls::{answer_options_for_test, answer_write_for_test, writes_for_test};
use super::*;
use crate::alert_words::AlertWords;
use crate::alerts::alerts_before_window_for_test;
use crate::workspace_state::{change, set_store_for_test};

const PROJECT: &str = "/code/widgets";
const FEAT: &str = "/code/widgets-feat";

/// One worktree on `feat` with an open pull request, and what is heard of it.
struct Merging {
    cx: TestAppContext,
    worktree: Worktree,
    shown: Option<PullRequest>,
    checks: Option<Vec<PullRequestCheck>>,
    read_through: WriteNumber,
    has_answered: bool,
    _folder: tempfile::TempDir,
}

fn merging(checks: Vec<PullRequestCheck>) -> Merging {
    let folder = tempfile::tempdir().unwrap();
    let (mut store, _) =
        WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
    let repository = &ProjectId::new(PROJECT);
    store.add_project(repository, None);
    let mut worktree = Worktree::new(Path::new(FEAT), repository.clone(), "abc".to_owned());
    worktree.branch = Some("feat".to_owned());
    store.replace_worktrees(vec![worktree.clone()], repository, &BTreeSet::new());
    let cx = TestAppContext::single();
    cx.update(|cx| set_store_for_test(store, cx));
    let merging = Merging {
        cx,
        worktree,
        shown: Some(pull_request(7, PullRequestState::Open)),
        checks: Some(checks),
        read_through: 0,
        has_answered: true,
        _folder: folder,
    };
    merging.hear();
    merging
}

fn passed() -> Vec<PullRequestCheck> {
    vec![check("build", CiRunStatus::Passed, true)]
}

fn running() -> Vec<PullRequestCheck> {
    vec![check("build", CiRunStatus::Running, true)]
}

fn message(subject: &str, body: &str) -> MergeMessage {
    MergeMessage {
        subject: subject.to_owned(),
        body: body.to_owned(),
    }
}

fn options() -> MergeOptions {
    MergeOptions {
        methods: vec![MergeMethod::Merge, MergeMethod::Squash, MergeMethod::Rebase],
        default_method: MergeMethod::Squash,
        messages: [
            (MergeMethod::Merge, message("Merge pull request #7", "")),
            (MergeMethod::Squash, message("Read runs (#7)", "Body")),
        ]
        .into(),
        allows_auto_merge: true,
        viewer_may_merge: true,
    }
}

impl Merging {
    fn hear(&self) {
        let services = BranchServices {
            pull_request: self.shown.clone(),
            ..BranchServices::default()
        };
        let heard = ProjectServices {
            is_pull_request_host_installed: true,
            pull_request_host: Some(ServiceState {
                has_answered: self.has_answered,
                standing: ServiceStanding::Read,
            }),
            writes_read_through: self.read_through,
            branches: [("feat".to_owned(), services)].into(),
            ..ProjectServices::default()
        };
        let page = PullRequestPageReading {
            checks: self.shown.as_ref().map(|it| PullRequestChecks {
                pull_request: it.number,
                head_commit: it.head_commit.clone(),
                checks: LastRead {
                    answer: self.checks.clone(),
                    failure: None,
                },
            }),
            threads: None,
        };
        self.cx.update(|cx| {
            hear(ProjectId::new(PROJECT), heard, cx);
            hear_page(WorktreeId::new(FEAT), page, cx);
        });
        self.cx.run_until_parked();
    }

    fn act(&self, act: impl FnOnce(&WorktreeId, &mut App)) {
        self.cx.update(|cx| act(self.worktree.id(), cx));
        self.cx.run_until_parked();
    }

    fn perform(&self, action: MergeAction) {
        self.act(|worktree, cx| perform_merge_action(worktree, action, cx));
    }

    fn open(&self, action: MergeAction, options: MergeOptions) {
        self.perform(action);
        self.act(|_, cx| answer_options_for_test(Ok(options), cx));
    }

    fn confirm(&self) {
        self.act(confirm_merge);
    }

    fn host_answers(&self, answer: PullRequestWriteEnd) {
        self.act(|_, cx| answer_write_for_test(answer, cx));
    }

    fn form(&self) -> Option<PendingMerge> {
        self.cx
            .update(|cx| pending_merge(&self.worktree, cx).cloned())
    }

    fn end(&self) -> MergePathEnd {
        self.cx.update(|cx| {
            let shown = heard_pull_request(&self.worktree, cx).unwrap();
            merge_path(shown, &self.worktree, false, cx).end
        })
    }

    fn writes(&self) -> Vec<(String, PullRequestWrite)> {
        self.cx.update(|cx| writes_for_test(cx))
    }

    fn alerts(&self) -> Vec<AlertWords> {
        self.cx.update(|cx| alerts_before_window_for_test(cx))
    }

    fn is_cancelling(&self) -> bool {
        self.cx
            .update(|cx| is_cancelling_auto_merge(&self.worktree, cx))
    }
}

#[test]
fn a_merge_goes_once_to_the_page_and_head_the_form_showed_with_githubs_own_message() {
    let merging = merging(passed());
    let shown = merging.shown.clone().unwrap();
    merging.open(MergeAction::Merge, options());

    merging.confirm();
    merging.confirm();
    merging.act(dismiss_merge_form);
    merging.perform(MergeAction::Merge);

    let merge = PullRequestMerge {
        method: MergeMethod::Squash,
        message: Some(message("Read runs (#7)", "Body")),
        head_commit: shown.head_commit,
        waits_for_checks: false,
    };
    assert_eq!(
        merging.writes(),
        [(shown.url, PullRequestWrite::Merge(merge))]
    );
    assert!(merging.form().unwrap().is_sending());
}

#[test]
fn a_push_closes_the_form_so_the_head_it_showed_is_never_swapped_for_the_new_one() {
    let mut merging = merging(passed());
    merging.open(MergeAction::Merge, options());

    merging.shown.as_mut().unwrap().head_commit = "another".to_owned();
    merging.hear();
    merging.confirm();

    assert_eq!(merging.form(), None);
    assert_eq!(merging.writes(), []);
}

#[test]
fn a_refused_merge_says_why_keeps_what_was_typed_and_waits_for_another_confirm() {
    let mut merging = merging(passed());
    merging.open(MergeAction::Merge, options());
    merging.act(|worktree, cx| set_merge_subject(worktree, "Mine".to_owned(), cx));
    merging.confirm();

    let said = "not mergeable".to_owned();
    merging.host_answers(PullRequestWriteEnd::Refused { said, status: 1 });
    merging.read_through = 9;
    merging.hear();

    let alerts = merging.alerts();
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].title, "#7 was not merged");
    assert_eq!(alerts[0].message, "not mergeable\n\nExited with status 1.");
    let form = merging.form().unwrap();
    assert!(form.can_confirm());
    assert_eq!(form.message().unwrap().subject, "Mine");
    assert_eq!(merging.writes().len(), 1);
}

#[test]
fn a_merge_with_no_answer_is_never_called_refused_and_offers_nothing_until_the_list_is_read() {
    let mut merging = merging(passed());
    merging.read_through = 4;
    merging.hear();
    merging.open(MergeAction::Merge, options());
    merging.confirm();

    merging.host_answers(PullRequestWriteEnd::Unanswered(9));
    merging.hear();

    let alerts = merging.alerts();
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].title, "GitHub gave no answer about #7");
    let form = merging.form().unwrap();
    assert!(!form.can_confirm());
    assert_eq!(form.confirm_label(), None);
    assert!(form.status_note().unwrap().contains("did not say"));
    merging.confirm();
    merging.act(dismiss_merge_form);
    assert_eq!(merging.form(), None);
    assert_eq!(merging.end(), MergePathEnd::Sent(SentMerge::Unanswered));
    merging.perform(MergeAction::Merge);
    assert_eq!(merging.form(), None);

    merging.read_through = 9;
    merging.hear();

    assert_eq!(merging.end(), MergePathEnd::Offers(MergeAction::Merge));
    assert_eq!(merging.writes().len(), 1);
}

#[test]
fn an_accepted_merge_is_held_until_a_list_read_begun_after_it() {
    let mut merging = merging(passed());
    merging.open(MergeAction::Merge, options());
    merging.confirm();
    merging.host_answers(PullRequestWriteEnd::Accepted(9));

    merging.read_through = 8;
    merging.hear();
    let form = merging.form().unwrap();
    assert_eq!(
        form.status_note().unwrap(),
        "GitHub took the merge. Reading #7 again."
    );
    assert_eq!(form.dismiss_label(), "Done");
    merging.act(dismiss_merge_form);
    assert_eq!(merging.end(), MergePathEnd::Sent(SentMerge::Accepted));

    merging.read_through = 9;
    merging.hear();

    assert_eq!(merging.end(), MergePathEnd::Offers(MergeAction::Merge));
    assert!(merging.alerts().is_empty());
}

#[test]
fn an_accepted_merge_ends_as_the_list_shows_it_merged_or_its_auto_merge_on() {
    let mut merged = merging(passed());
    merged.open(MergeAction::Merge, options());
    merged.confirm();
    merged.host_answers(PullRequestWriteEnd::Accepted(9));
    merged.shown = Some(pull_request(7, PullRequestState::Merged));
    merged.hear();
    assert_eq!(merged.form(), None);

    let mut waiting = merging(running());
    waiting.open(MergeAction::MergeWhenReady, options());
    waiting.confirm();
    waiting.host_answers(PullRequestWriteEnd::Accepted(9));
    assert!(waiting.form().is_some());
    waiting.shown.as_mut().unwrap().auto_merges_when_ready = true;
    waiting.hear();
    assert_eq!(waiting.form(), None);
    let (_, write) = waiting.writes().remove(0);
    assert!(matches!(write, PullRequestWrite::Merge(it) if it.waits_for_checks));
}

#[test]
fn each_method_keeps_its_own_edits_until_restore_default_and_a_rebase_writes_none() {
    let merging = merging(passed());
    merging.open(MergeAction::Merge, options());
    let choose = |method| merging.act(|id, cx| choose_merge_method(id, method, cx));
    let shown = || merging.form().unwrap();

    merging.act(|id, cx| set_merge_subject(id, "Mine".to_owned(), cx));
    merging.act(|id, cx| set_merge_body(id, "Why".to_owned(), cx));
    choose(MergeMethod::Merge);
    assert_eq!(
        shown().message(),
        Some(message("Merge pull request #7", ""))
    );
    assert!(!shown().is_edited());
    choose(MergeMethod::Rebase);
    assert_eq!(shown().message(), None);
    assert!(shown().no_message_note().is_some() && shown().can_confirm());
    choose(MergeMethod::Squash);
    assert_eq!(shown().message(), Some(message("Mine", "Why")));
    assert!(shown().is_edited());

    merging.act(restore_merge_message);

    assert_eq!(shown().message(), Some(message("Read runs (#7)", "Body")));
    assert!(!shown().is_edited());
}

#[test]
fn a_blank_subject_a_role_that_cannot_merge_or_auto_merge_off_sends_nothing() {
    let blank = merging(passed());
    blank.open(MergeAction::Merge, options());
    blank.act(|id, cx| set_merge_subject(id, "  ".to_owned(), cx));

    let reader = merging(passed());
    let read_only = MergeOptions {
        viewer_may_merge: false,
        ..options()
    };
    reader.open(MergeAction::Merge, read_only);

    let unable_to_wait = merging(running());
    let without_auto_merge = MergeOptions {
        allows_auto_merge: false,
        ..options()
    };
    unable_to_wait.open(MergeAction::MergeWhenReady, without_auto_merge);

    let notes = [&blank, &reader, &unable_to_wait].map(|merging| {
        merging.confirm();
        assert_eq!(merging.writes(), []);
        merging.form().unwrap().status_note()
    });
    assert_eq!(
        notes,
        [
            None,
            Some("Your account on GitHub cannot merge into this repository.".to_owned()),
            Some(
                "Auto-merge is turned off for this repository on GitHub. \
                 Merge once the checks pass."
                    .to_owned()
            ),
        ]
    );
}

#[test]
fn an_open_form_follows_the_checks_and_goes_where_the_offer_does() {
    let mut merging = merging(running());
    merging.open(MergeAction::MergeWhenReady, options());
    let label = |merging: &Merging| merging.form().unwrap().confirm_label();
    assert_eq!(label(&merging).unwrap(), "Enable Auto-Merge");

    merging.checks = Some(passed());
    merging.hear();
    assert_eq!(label(&merging).unwrap(), "Squash and Merge");
    merging.checks = None;
    merging.hear();
    assert_eq!(label(&merging).unwrap(), "Squash and Merge");

    merging.checks = Some(vec![check("build", CiRunStatus::Failed, true)]);
    merging.hear();
    assert_eq!(merging.form(), None);
    merging.checks = Some(passed());
    merging.hear();
    assert_eq!(merging.form(), None);
}

#[test]
fn an_answer_for_a_form_since_closed_is_not_given_to_the_next_one() {
    let merging = merging(passed());
    merging.perform(MergeAction::Merge);
    merging.act(dismiss_merge_form);
    merging.perform(MergeAction::Merge);

    merging.act(|_, cx| answer_options_for_test(Ok(options()), cx));
    let form = merging.form().unwrap();
    assert_eq!(form.content(), MergeFormContent::Reading);

    merging.act(|_, cx| answer_options_for_test(Err(ServiceReadFailure::TimedOut), cx));
    let form = merging.form().unwrap();
    assert_eq!(
        form.content(),
        MergeFormContent::Unread(&ServiceReadFailure::TimedOut)
    );
    assert_eq!(form.confirm_label(), None);
}

#[test]
fn auto_merge_is_called_off_once_and_its_button_stays_off_until_the_list_is_read() {
    let mut merging = merging(running());
    merging.shown.as_mut().unwrap().auto_merges_when_ready = true;
    merging.hear();

    merging.perform(MergeAction::CancelAutoMerge);
    merging.perform(MergeAction::CancelAutoMerge);
    let page = merging.shown.clone().unwrap().url;
    assert_eq!(
        merging.writes(),
        [(page, PullRequestWrite::CancelAutoMerge)]
    );
    merging.host_answers(PullRequestWriteEnd::Accepted(9));
    merging.hear();
    assert!(merging.is_cancelling());

    let other = pull_request(8, PullRequestState::Open);
    let queued = merging.shown.replace(other);
    merging.hear();
    assert!(!merging.is_cancelling());
    merging.shown = queued;
    merging.hear();
    assert!(merging.is_cancelling());

    merging.read_through = 9;
    merging.hear();
    assert!(!merging.is_cancelling());
}

#[test]
fn auto_merge_is_called_off_for_two_pull_requests_of_a_worktree_at_once() {
    let mut merging = merging(running());
    merging.shown.as_mut().unwrap().auto_merges_when_ready = true;
    merging.hear();
    merging.perform(MergeAction::CancelAutoMerge);

    let mut other = pull_request(8, PullRequestState::Open);
    other.auto_merges_when_ready = true;
    let first = merging.shown.replace(other);
    merging.hear();
    merging.perform(MergeAction::CancelAutoMerge);

    assert_eq!(merging.writes().len(), 2);
    assert!(merging.is_cancelling());
    merging.host_answers(PullRequestWriteEnd::AlreadyUnderWay);
    assert!(merging.is_cancelling());
    merging.shown = first;
    merging.hear();
    assert!(!merging.is_cancelling());
}

#[test]
fn a_checkout_to_a_branch_with_none_and_back_keeps_a_merge_taken_and_a_cancel_sent() {
    let check_out_and_back = |merging: &mut Merging| {
        let shown = merging.shown.take();
        merging.hear();
        merging.shown = shown;
        merging.hear();
    };
    let mut taken = merging(passed());
    taken.open(MergeAction::Merge, options());
    taken.confirm();
    taken.host_answers(PullRequestWriteEnd::Accepted(9));
    let mut cancelling = merging(running());
    cancelling.shown.as_mut().unwrap().auto_merges_when_ready = true;
    cancelling.hear();
    cancelling.perform(MergeAction::CancelAutoMerge);

    check_out_and_back(&mut taken);
    check_out_and_back(&mut cancelling);

    assert_eq!(taken.end(), MergePathEnd::Sent(SentMerge::Accepted));
    assert!(cancelling.is_cancelling());
}

#[test]
fn a_form_stays_open_while_github_looks_for_conflicts_again_and_waits_as_the_page_would() {
    let mut merging = merging(passed());
    merging.open(MergeAction::Merge, options());

    merging.shown.as_mut().unwrap().has_conflict_answer = false;
    merging.hear();

    let label = merging.form().unwrap().confirm_label();
    assert_eq!(label.unwrap(), "Enable Auto-Merge");
}

#[test]
fn auto_merge_not_called_off_says_so_and_can_be_tried_again() {
    let mut merging = merging(running());
    merging.shown.as_mut().unwrap().auto_merges_when_ready = true;
    merging.hear();

    merging.perform(MergeAction::CancelAutoMerge);
    merging.host_answers(PullRequestWriteEnd::AlreadyUnderWay);

    assert_eq!(
        merging.alerts()[0].title,
        "Auto-merge for #7 was not cancelled"
    );
    assert!(!merging.is_cancelling());
}

#[test]
fn a_host_turned_off_or_a_worktree_gone_drops_the_form_and_one_not_read_yet_keeps_it() {
    let mut merging = merging(passed());
    let reopen = |merging: &mut Merging| {
        merging.has_answered = true;
        merging.shown = Some(pull_request(7, PullRequestState::Open));
        merging.hear();
        merging.open(MergeAction::Merge, options());
        assert!(merging.form().is_some());
    };
    reopen(&mut merging);
    merging.has_answered = false;
    merging.shown = None;
    merging.hear();
    merging.shown = Some(pull_request(7, PullRequestState::Open));
    merging.has_answered = true;
    merging.hear();
    assert!(merging.form().is_some());

    let turn = |is_on: bool, merging: &Merging| {
        merging.cx.update(|cx| {
            change(cx, |store| {
                let mut settings = ProjectSettings::default();
                settings.set_integration(ServiceIntegration::GitHub, is_on);
                store.set_project_settings(&ProjectId::new(PROJECT), settings);
            });
        });
        merging.hear();
    };
    turn(false, &merging);
    turn(true, &merging);
    assert_eq!(merging.form(), None);

    reopen(&mut merging);
    merging.cx.update(|cx| {
        change(cx, |store| {
            store.replace_worktrees(Vec::new(), &ProjectId::new(PROJECT), &BTreeSet::new());
        });
    });
    merging.hear();
    assert_eq!(merging.form(), None);
}
