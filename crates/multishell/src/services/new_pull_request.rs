//! Create Pull Request: the branch pushed once asked, where the remote lacks any
//! of it, then its host's page for a new one. See docs/design/services/create-and-merge.md.

use std::collections::BTreeSet;

use gpui::{AnyWindowHandle, App, AsyncApp, Global};
use multishell_core::model::project::{HostName, ProjectId};
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::worktrees::{
    BranchPush, BranchPushCheck, BranchPushRefusal, CheckedBranchPush, PushReason,
};
use multishell_daemon::{ClientError, RequestFailure};
use multishell_git::BranchUpstream;
use multishell_services::ServiceWebPage;

use super::merging::listed;
use super::pages::{find_and_open, trunk_or_usual};
use super::{heard_of_project, of_worktree};
use crate::alert_words::{AlertWords, connection_dropped, failure_then_status};
use crate::alerts::alert_in_main_window;
use crate::ask_failure::host_away_alert;
use crate::hosts::{Hosts, host_of_project};
use crate::questions::{Confirmation, is_confirmed};
use crate::words::t;
use crate::workspace_state::{is_worktree_listed, saved_workspace};
use crate::worktrees::read_branches_again;

/// The worktrees whose commits are being counted, pushed or opened, not those
/// whose question waits.
#[derive(Default)]
struct Creating(BTreeSet<WorktreeId>);

impl Global for Creating {}

pub(super) fn is_creating(worktree: &WorktreeId, cx: &App) -> bool {
    cx.try_global::<Creating>()
        .is_some_and(|creating| creating.0.contains(worktree))
}

/// Nothing while the last click's reads of a slow remote go on.
pub(crate) fn create_pull_request(worktree: &WorktreeId, window: AnyWindowHandle, cx: &mut App) {
    let creation = saved_workspace(cx)
        .and_then(|workspace| workspace.worktree(worktree))
        .and_then(|listed| Creation::of(listed, cx));
    if let Some(creation) = creation
        && creation.begin(cx)
    {
        cx.spawn(async move |cx| creation.run(window, cx).await)
            .detach();
    }
}

struct Creation {
    worktree: WorktreeId,
    project: ProjectId,
    branch: String,
    upstream: Option<BranchUpstream>,
    host: Option<HostName>,
}

impl Creation {
    fn of(listed: &Worktree, cx: &App) -> Option<Creation> {
        Some(Creation {
            worktree: listed.id().clone(),
            project: listed.project_id.clone(),
            branch: listed.branch.clone()?,
            upstream: of_worktree(listed, cx).and_then(|it| it.upstream.clone()),
            host: host_of_project(&listed.project_id, cx)?
                .remote_name()
                .map(str::to_owned),
        })
    }

    /// Begun by the click, so its menu item is off from then on.
    async fn run(&self, window: AnyWindowHandle, cx: &mut AsyncApp) {
        let question = self.open_unless_a_push_is_needed(cx).await;
        self.end(cx);
        let Some((push, reason)) = question else {
            return;
        };
        let confirmation = Confirmation::PushBranch(self.worktree.clone());
        let words = question_words(&push, reason);
        let is_pushed = is_confirmed(confirmation, words, &t!("publish-push"), window, cx).await;
        if is_pushed && cx.update(|cx| self.begin(cx)) {
            self.push_then_open(push, cx).await;
            self.end(cx);
        }
    }

    /// What to ask, where anything is to be pushed first.
    async fn open_unless_a_push_is_needed(
        &self,
        cx: &mut AsyncApp,
    ) -> Option<(BranchPush, PushReason)> {
        let checked = self.check(cx).await;
        // One removed while git asked has nothing left to push, open or report.
        if !cx.update(|cx| self.is_listed(cx)) {
            return None;
        }
        match checked {
            Ok(Ok(CheckedBranchPush::NothingToPush {
                remote,
                remote_branch,
            })) => {
                self.open_page(&remote, remote_branch, cx).await;
                None
            }
            Ok(Ok(CheckedBranchPush::Needed {
                remote,
                remote_branch,
                reason,
            })) => {
                let push = BranchPush {
                    worktree: self.worktree.to_path_buf(),
                    branch: self.branch.clone(),
                    remote,
                    remote_branch,
                };
                Some((push, reason))
            }
            Ok(Err(refusal)) => {
                self.tell(&refusal_alert(refusal, &self.branch), cx);
                None
            }
            Err(error) => {
                let words = match (&error, &self.host) {
                    (ClientError::Disconnected, Some(_)) => self.host_away(cx),
                    _ => AlertWords::new(not_started(&self.branch), failure_then_status(&error)),
                };
                self.tell(&words, cx);
                None
            }
        }
    }

    async fn check(
        &self,
        cx: &mut AsyncApp,
    ) -> Result<Result<CheckedBranchPush, BranchPushRefusal>, ClientError> {
        let check = BranchPushCheck {
            worktree: self.worktree.to_path_buf(),
            branch: self.branch.clone(),
            upstream: self.upstream.clone(),
        };
        Hosts::client_now(self.host.as_deref(), cx)?
            .check_branch_push(check)
            .await
    }

    /// The page opens from what was pushed, whatever the scan after it finds.
    async fn push_then_open(&self, push: BranchPush, cx: &mut AsyncApp) {
        let (remote, remote_branch) = (push.remote.clone(), push.remote_branch.clone());
        let Ok(client) = Hosts::client_now(self.host.as_deref(), cx) else {
            return self.tell(&self.host_away(cx), cx);
        };
        if let Err(error) = client.push_branch(push).await {
            let words = push_failure(&error, &self.branch, self.host.as_deref());
            return self.tell(&words, cx);
        }
        read_branches_again(self.project.clone(), &client).await;
        if cx.update(|cx| self.is_listed(cx)) {
            self.open_page(&remote, remote_branch, cx).await;
        }
    }

    /// Nothing where the project's pull requests were turned off meanwhile.
    async fn open_page(&self, remote: &str, head: String, cx: &mut AsyncApp) {
        let page = cx.update(|cx| {
            let services = heard_of_project(&self.project, cx)?;
            services.pull_request_host?;
            Some(ServiceWebPage::NewPullRequest {
                head,
                head_owner: services.pushed_owners.get(remote).cloned(),
                base: trunk_or_usual(&self.project, cx),
            })
        });
        let listed = cx.update(|cx| listed(&self.worktree, cx).cloned());
        if let (Some(page), Some(listed)) = (page, listed) {
            find_and_open(&listed, page, ServiceIntegration::GitHub, cx).await;
        }
    }

    fn host_away(&self, cx: &mut AsyncApp) -> AlertWords {
        cx.update(|cx| host_away_alert(self.host.as_deref(), cx))
    }

    fn is_listed(&self, cx: &App) -> bool {
        is_worktree_listed(&self.worktree, cx)
    }

    fn tell(&self, words: &AlertWords, cx: &mut AsyncApp) {
        cx.update(|cx| alert_in_main_window(words, cx));
    }

    /// `false` where one is under way there already.
    fn begin(&self, cx: &mut App) -> bool {
        let creating = &mut cx.default_global::<Creating>().0;
        let is_first = creating.insert(self.worktree.clone());
        cx.refresh_windows();
        is_first
    }

    fn end(&self, cx: &mut AsyncApp) {
        cx.update(|cx| {
            cx.default_global::<Creating>().0.remove(&self.worktree);
            cx.refresh_windows();
        });
    }
}

/// A title and why it asks: a pull request is made from what the remote has.
fn question_words(push: &BranchPush, reason: PushReason) -> AlertWords {
    let (remote, remote_branch) = (push.remote.as_str(), push.remote_branch.as_str());
    let message = match reason {
        PushReason::NewBranch => {
            t!(
                "publish-message-new-branch",
                remote = remote,
                branch = remote_branch
            )
        }
        PushReason::UntrackedBranch => {
            t!(
                "publish-message-untracked-branch",
                remote = remote,
                branch = remote_branch
            )
        }
        PushReason::UnpushedCommits(count) => {
            t!("publish-message-unpushed", remote = remote, count = count)
        }
    };
    let title = t!(
        "publish-title",
        branch = push.branch.as_str(),
        target = format!("{remote}/{remote_branch}")
    );
    AlertWords::new(title, message)
}

fn refusal_alert(refusal: BranchPushRefusal, branch: &str) -> AlertWords {
    let (title, message) = match refusal {
        BranchPushRefusal::NoRemote => (not_pushed(branch), t!("error-no-remote-to-push-to")),
        BranchPushRefusal::RemotesUnknown => (not_started(branch), t!("error-remotes-unknown")),
        BranchPushRefusal::UnpushedCommitsUnknown => {
            (not_started(branch), t!("error-unpushed-commits-unknown"))
        }
    };
    AlertWords::new(title, message)
}

fn push_failure(error: &ClientError, branch: &str, host: Option<&str>) -> AlertWords {
    let reason = match (error, host) {
        (ClientError::Refused(RequestFailure::RemoteTimedOut), _) => {
            t!("error-fetch-timed-out-message")
        }
        (ClientError::Disconnected, Some(host)) => {
            return connection_dropped(host, t!("error-push-cut-off", branch = branch));
        }
        _ => failure_then_status(error),
    };
    AlertWords::new(not_pushed(branch), reason)
}

fn not_started(branch: &str) -> String {
    t!("error-pull-request-not-started", branch = branch)
}

fn not_pushed(branch: &str) -> String {
    t!("error-branch-not-pushed", branch = branch)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use gpui::Empty;
    use multishell_platform::{beeps_for_test, opened_urls_for_test};
    use multishell_services::{BranchServices, ProjectServices};
    use multishell_test_support::scratch::write_script;

    use super::super::pages::{PAGE_FOUND_FOR_TEST, asked_pages_for_test};
    use super::super::{PullRequestOffer, hear, hear_branch_for_test, pull_request_offer};
    use super::*;
    use crate::alerts::alerts_before_window_for_test;
    use crate::scratch_project::{
        DROPPED, Scratch, connect_again, cut_link, cut_once_begun, git, host_not_connected, let_go,
        scratch, scratch_on_a_host, try_git, waiting_script,
    };
    use crate::workspace_state::change;
    use crate::worktrees::refresh_project;

    /// A `feat` worktree nobody pushed, its project read by its host.
    struct Unpushed {
        scratch: Scratch,
        feat: WorktreeId,
        window: AnyWindowHandle,
    }

    fn unpushed() -> Unpushed {
        unpushed_in(scratch())
    }

    fn unpushed_in(mut scratch: Scratch) -> Unpushed {
        let repository = ProjectId::new(&scratch.repository);
        let (origin, feat) = (scratch.root.join("origin.git"), scratch.root.join("feat"));
        let (at, folder) = (origin.to_str().unwrap(), feat.to_str().unwrap());
        git(&repository, &["clone", "-q", "--bare", ".", at]);
        git(&repository, &["remote", "add", "origin", at]);
        git(
            &repository,
            &["worktree", "add", "-q", "-b", "feat", folder],
        );
        let window = scratch.cx.add_window(|_, _| Empty).into();
        let refreshed = scratch
            .cx
            .update(|cx| refresh_project(repository.clone(), cx));
        scratch.finish(refreshed);
        let mut unpushed = Unpushed {
            scratch,
            feat: WorktreeId::new(&feat),
            window,
        };
        unpushed.hear_upstream(None);
        unpushed
    }

    impl Unpushed {
        fn hear_upstream(&mut self, upstream: Option<BranchUpstream>) {
            let feat = self.listed();
            self.scratch.cx.update(|cx| {
                let services = BranchServices {
                    upstream,
                    ..BranchServices::default()
                };
                hear_branch_for_test(&feat, services, cx);
            });
        }

        fn listed(&mut self) -> Worktree {
            let feat = self.feat.clone();
            self.scratch.cx.update(|cx| {
                let workspace = saved_workspace(cx).unwrap();
                workspace.worktree(&feat).unwrap().clone()
            })
        }

        fn create(&mut self) {
            let (feat, window) = (self.feat.clone(), self.window);
            self.scratch
                .cx
                .update(|cx| create_pull_request(&feat, window, cx));
        }

        fn until_asked(&mut self) -> (String, String) {
            self.scratch.until(|cx| cx.has_pending_prompt());
            self.scratch.cx.pending_prompt().unwrap()
        }

        fn until_idle(&mut self) {
            let feat = self.feat.clone();
            self.scratch
                .until(|cx| cx.update(|cx| !is_creating(&feat, cx)));
        }

        fn offer(&mut self) -> Option<PullRequestOffer> {
            let feat = self.listed();
            self.scratch.cx.update(|cx| pull_request_offer(&feat, cx))
        }

        fn pages(&mut self) -> Vec<ServiceWebPage> {
            let asked = self.scratch.cx.update(|cx| asked_pages_for_test(cx));
            assert!(asked.iter().all(|(folder, _)| *folder == *self.feat));
            asked.into_iter().map(|(_, page)| page).collect()
        }

        fn until_alerted(&mut self) -> Vec<AlertWords> {
            self.scratch
                .until(|cx| cx.update(|cx| !alerts_before_window_for_test(cx).is_empty()));
            self.until_idle();
            self.alerts()
        }

        fn alerts(&mut self) -> Vec<AlertWords> {
            self.scratch
                .cx
                .update(|cx| alerts_before_window_for_test(cx))
        }

        fn has_pushed(&self, branch: &str) -> bool {
            let reference = format!("refs/heads/{branch}");
            !git(&self.feat, &["ls-remote", "origin", &reference]).is_empty()
        }
    }

    fn page(head: &str, head_owner: Option<&str>) -> ServiceWebPage {
        ServiceWebPage::NewPullRequest {
            head: head.to_owned(),
            head_owner: head_owner.map(str::to_owned),
            base: "main".to_owned(),
        }
    }

    #[test]
    fn a_branch_nobody_pushed_is_pushed_only_once_asked_then_its_page_opens() {
        let mut unpushed = unpushed();

        unpushed.create();
        assert_eq!(
            unpushed.offer(),
            Some(PullRequestOffer::Create { is_under_way: true })
        );
        assert_eq!(
            unpushed.until_asked(),
            (
                "Push feat to origin/feat?".to_owned(),
                "A pull request is made from what origin has, and it has no feat yet.".to_owned(),
            )
        );
        assert_eq!(
            unpushed.offer(),
            Some(PullRequestOffer::Create {
                is_under_way: false
            })
        );
        assert!(!unpushed.has_pushed("feat"));
        assert_eq!(unpushed.pages(), []);

        unpushed.scratch.cx.simulate_prompt_answer("Push");
        unpushed.scratch.until(|cx| {
            cx.update(|cx| opened_urls_for_test(cx) == [PAGE_FOUND_FOR_TEST.to_owned()])
        });
        unpushed.until_idle();
        assert!(unpushed.has_pushed("feat"));
        assert_eq!(unpushed.pages(), [page("feat", None)]);
        assert_eq!(unpushed.alerts(), []);
    }

    #[test]
    fn cancelling_pushes_and_opens_nothing() {
        let mut unpushed = unpushed();
        unpushed.create();
        unpushed.until_asked();

        unpushed.scratch.cx.simulate_prompt_answer("Cancel");
        unpushed.scratch.cx.run_until_parked();

        unpushed.until_idle();
        assert!(!unpushed.has_pushed("feat"));
        assert_eq!(unpushed.pages(), []);
        assert!(!unpushed.scratch.cx.has_pending_prompt());
    }

    #[test]
    fn a_branch_with_nothing_unpushed_opens_its_page_unasked_headed_by_the_owner_today() {
        let mut unpushed = unpushed();
        git(&unpushed.feat, &["push", "-q", "origin", "feat:kp/feat"]);
        unpushed.hear_upstream(Some(BranchUpstream {
            remote: "origin".to_owned(),
            branch: "kp/feat".to_owned(),
            tip: Some(git(&unpushed.feat, &["rev-parse", "HEAD"])),
        }));
        let project = ProjectId::new(&unpushed.scratch.repository);
        unpushed.scratch.cx.update(|cx| {
            let services = ProjectServices {
                pushed_owners: [("origin".to_owned(), "acme".to_owned())].into(),
                ..heard_of_project(&project, cx).unwrap().clone()
            };
            hear(project, services, cx);
        });

        unpushed.create();
        unpushed.until_idle();

        assert!(!unpushed.scratch.cx.has_pending_prompt());
        assert_eq!(unpushed.pages(), [page("kp/feat", Some("acme"))]);
    }

    #[test]
    fn a_second_click_while_the_first_reads_asks_nothing_and_under_its_question_beeps() {
        let mut unpushed = unpushed();
        unpushed.create();
        unpushed.create();
        unpushed.until_asked();
        assert_eq!(unpushed.scratch.cx.update(|cx| beeps_for_test(cx)), 0);

        unpushed.create();
        unpushed
            .scratch
            .until(|cx| cx.update(|cx| beeps_for_test(cx) == 1));
        unpushed.until_idle();

        unpushed.scratch.cx.simulate_prompt_answer("Cancel");
        unpushed.scratch.cx.run_until_parked();
        assert!(!unpushed.scratch.cx.has_pending_prompt());
    }

    #[test]
    fn a_worktree_gone_while_its_remote_is_asked_raises_nothing() {
        let mut unpushed = unpushed();
        unpushed.create();
        let project = ProjectId::new(&unpushed.scratch.repository);
        unpushed.scratch.cx.update(|cx| {
            change(cx, |store| store.remove_project(&project));
        });

        unpushed.until_idle();

        assert!(!unpushed.scratch.cx.has_pending_prompt());
        assert_eq!(unpushed.pages(), []);
        assert_eq!(unpushed.alerts(), []);
    }

    #[test]
    fn a_repository_with_no_remote_and_a_push_refused_each_say_the_branch_was_not_pushed() {
        let mut unpushed = unpushed();
        unpushed.create();
        unpushed.until_asked();
        git(
            &unpushed.feat,
            &["remote", "set-url", "origin", "/no/such/repository"],
        );
        unpushed.scratch.cx.simulate_prompt_answer("Push");
        unpushed.until_alerted();
        try_git(&unpushed.feat, &["remote", "remove", "origin"]);
        unpushed.create();
        unpushed.until_idle();

        let alerts = unpushed.alerts();
        assert_eq!(alerts.len(), 2);
        assert!(alerts.iter().all(|it| it.title == "feat was not pushed"));
        let AlertWords { message, .. } = &alerts[0];
        assert!(message.contains("/no/such/repository"));
        assert!(
            message.ends_with("\n\nExited with status 128."),
            "{message}"
        );
        assert_eq!(
            alerts[1].message,
            "This repository has no remote to push the branch to, so there is nowhere to open a \
             pull request."
        );
        assert_eq!(unpushed.pages(), []);
    }

    #[test]
    fn a_host_away_at_the_click_or_by_the_answer_is_named_and_nothing_is_pushed() {
        for goes_under_the_question in [false, true] {
            let (scratch, daemon) = scratch_on_a_host();
            let mut unpushed = unpushed_in(scratch);
            if goes_under_the_question {
                unpushed.create();
                unpushed.until_asked();
            }
            unpushed.scratch.cx.update(|cx| cut_link(&daemon, cx));
            if goes_under_the_question {
                unpushed.scratch.cx.simulate_prompt_answer("Push");
            } else {
                unpushed.create();
            }

            assert_eq!(unpushed.until_alerted(), [host_not_connected()]);
            assert!(!unpushed.has_pushed("feat"));
        }
    }

    #[test]
    fn a_push_confirmed_once_its_host_is_back_goes_over_the_new_connection() {
        let (scratch, daemon) = scratch_on_a_host();
        let mut unpushed = unpushed_in(scratch);
        unpushed.create();
        unpushed.until_asked();

        let _again = unpushed.scratch.cx.update(|cx| {
            cut_link(&daemon, cx);
            connect_again(&daemon, cx)
        });
        unpushed.scratch.cx.simulate_prompt_answer("Push");
        unpushed.until_idle();

        assert_eq!(unpushed.alerts(), []);
        assert!(unpushed.has_pushed("feat"));
    }

    #[test]
    fn a_push_cut_off_says_the_host_may_finish_it_and_opens_no_page() {
        let (scratch, daemon) = scratch_on_a_host();
        let mut unpushed = unpushed_in(scratch);
        let hook = unpushed.scratch.repository.join(".git/hooks/pre-push");
        write_script(&waiting_script(&unpushed.scratch), &hook).unwrap();
        unpushed.create();
        unpushed.until_asked();
        unpushed.scratch.cx.simulate_prompt_answer("Push");

        cut_once_begun(&mut unpushed.scratch, &daemon);

        let alerts = unpushed.until_alerted();
        let_go(&unpushed.scratch);
        let message = "The host may still finish pushing feat. No pull request was started for it.";
        let dropped = AlertWords::new(DROPPED.to_owned(), message.to_owned());
        assert_eq!(alerts, [dropped]);
        assert_eq!(unpushed.pages(), []);
    }

    #[test]
    fn the_question_says_what_the_remote_lacks_of_the_branch() {
        let push = BranchPush {
            worktree: PathBuf::new(),
            branch: "feat".to_owned(),
            remote: "origin".to_owned(),
            remote_branch: "kp/feat".to_owned(),
        };
        let message = |reason| question_words(&push, reason).message;

        assert_eq!(
            question_words(&push, PushReason::NewBranch).title,
            "Push feat to origin/kp/feat?"
        );
        assert_eq!(
            message(PushReason::UnpushedCommits(1)),
            "A pull request is made from what origin has, and 1 commit is not there yet."
        );
        assert_eq!(
            message(PushReason::UnpushedCommits(3)),
            "A pull request is made from what origin has, and 3 commits are not there yet."
        );
        assert_eq!(
            message(PushReason::UntrackedBranch),
            "origin already has kp/feat, which this branch does not track. The push adds its \
             commits to it, if they follow on."
        );
    }

    #[test]
    fn what_git_could_not_say_starts_no_pull_request_and_a_silent_remote_names_the_password() {
        for refusal in [
            BranchPushRefusal::RemotesUnknown,
            BranchPushRefusal::UnpushedCommitsUnknown,
        ] {
            let AlertWords { title, message } = refusal_alert(refusal, "feat");
            assert_eq!(title, "No pull request started for feat");
            assert!(message.ends_with("Try again once it answers."), "{message}");
        }
        let timed_out = ClientError::Refused(RequestFailure::RemoteTimedOut);
        let AlertWords { title, message } = push_failure(&timed_out, "feat", None);
        assert_eq!(title, "feat was not pushed");
        assert!(message.contains("asked for a password"), "{message}");
    }
}
