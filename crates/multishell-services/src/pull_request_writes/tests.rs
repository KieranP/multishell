use multishell_test_support::scratch::{scratch_dir, shell_wait_for, write_script};
use multishell_test_support::wait::poll_until_async;
use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::{MergeMessage, MergeMethod, PullRequestMerge, ServiceStandIn};

const PAGE: &str = "https://github.com/octocat/app/pull/7";
const HEAD: &str = "b315c8c4fa48dea06f0c9f19388c0bd949879949";
const PATIENCE: Duration = Duration::from_secs(20);

/// Each call's words in angle brackets, a line each.
const LOG: &str = r#"
here=${0%/*}
printf '<%s>' "$@" >> "$here/calls"
echo >> "$here/calls"
"#;

struct Host {
    scratch: TempDir,
    writes: PullRequestWrites,
}

impl Host {
    /// With a `gh` that logs its call and then runs `script`.
    fn answering(script: &str) -> Host {
        let scratch = scratch_dir("pull-request-writes");
        write_script(&format!("{LOG}{script}"), &scratch.path().join("gh")).unwrap();
        Host {
            scratch,
            writes: PullRequestWrites::default(),
        }
    }

    fn project(&self) -> MachineFolder {
        MachineFolder {
            host: None,
            folder: self.scratch.path().to_path_buf(),
        }
    }

    fn tools(&self) -> ToolSource {
        ToolSource::finding_only_those_in(self.scratch.path())
    }

    async fn send_within(&self, bound: Duration, write: &PullRequestWrite) -> PullRequestWriteEnd {
        let (project, tools) = (self.project(), self.tools());
        write_within(bound, &self.writes, &project, PAGE, write, tools).await
    }

    async fn send(&self, write: &PullRequestWrite) -> PullRequestWriteEnd {
        self.send_within(WRITE_TIMEOUT, write).await
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.scratch.path().join("calls")).unwrap_or_default()
    }

    async fn options(&self, page: &str) -> Result<MergeOptions, ServiceReadFailure> {
        read_merge_options(self.scratch.path(), page, self.tools()).await
    }

    async fn options_where(&self, repository: &Value) -> Result<MergeOptions, ServiceReadFailure> {
        let answer = json!({ "data": { "repository": repository } }).to_string();
        std::fs::write(self.scratch.path().join("answer"), answer).unwrap();
        self.options(PAGE).await
    }
}

fn merge(method: MergeMethod, message: Option<(&str, &str)>) -> PullRequestMerge {
    PullRequestMerge {
        method,
        message: message.map(|(subject, body)| MergeMessage {
            subject: subject.to_owned(),
            body: body.to_owned(),
        }),
        head_commit: HEAD.to_owned(),
        waits_for_checks: false,
    }
}

fn squash() -> PullRequestWrite {
    PullRequestWrite::Merge(merge(MergeMethod::Squash, Some(("Subject", "Body"))))
}

#[tokio::test]
async fn a_merge_names_the_page_and_the_only_head_it_may_land_with_each_value_joined_to_its_flag() {
    let host = Host::answering("");
    let squash = merge(
        MergeMethod::Squash,
        Some(("--admin (#7)", "First\n\nSecond")),
    );

    let end = host.send(&PullRequestWrite::Merge(squash)).await;

    assert!(matches!(end, PullRequestWriteEnd::Accepted(_)), "{end:?}");
    assert_eq!(
        host.calls(),
        format!(
            "<pr><merge><{PAGE}><--squash><--match-head-commit={HEAD}>\
             <--subject=--admin (#7)><--body=First\n\nSecond>\n"
        )
    );
}

#[tokio::test]
async fn a_rebase_sends_no_message_and_one_waiting_for_its_checks_turns_auto_merge_on() {
    let host = Host::answering("");
    let waiting = PullRequestMerge {
        waits_for_checks: true,
        ..merge(MergeMethod::Rebase, None)
    };

    host.send(&PullRequestWrite::Merge(waiting)).await;
    host.send(&PullRequestWrite::CancelAutoMerge).await;

    assert_eq!(
        host.calls(),
        format!(
            "<pr><merge><{PAGE}><--rebase><--match-head-commit={HEAD}><--auto>\n\
             <pr><merge><{PAGE}><--disable-auto>\n"
        )
    );
}

#[tokio::test]
async fn a_merge_of_no_head_or_no_pull_request_is_never_sent() {
    let host = Host::answering("");
    let of_any_head = PullRequestMerge {
        head_commit: String::new(),
        ..merge(MergeMethod::Merge, None)
    };
    let cancel = PullRequestWrite::CancelAutoMerge;
    let (project, tools) = (host.project(), host.tools());

    let headless = host.send(&PullRequestWrite::Merge(of_any_head)).await;
    let of_an_option =
        write_to_pull_request(&host.writes, &project, "--admin", &cancel, tools).await;

    assert_eq!(
        headless,
        PullRequestWriteEnd::NotSent(ServiceReadFailure::UnreadableAnswer)
    );
    let no_page = ServiceReadFailure::PageNamesNoRepository("--admin".to_owned());
    assert_eq!(of_an_option, PullRequestWriteEnd::NotSent(no_page));
    assert_eq!(host.calls(), "");
}

#[tokio::test]
async fn a_stand_in_takes_every_write_and_no_gh_hears_of_it() {
    let host = Host::answering("");
    let stand_in = ServiceStandIn::parse("{}").unwrap();
    let tools = || ToolSource::StandIn(Arc::new(stand_in.clone()));
    let project = host.project();

    for write in [squash(), PullRequestWrite::CancelAutoMerge] {
        let end = write_to_pull_request(&host.writes, &project, PAGE, &write, tools()).await;
        assert!(matches!(end, PullRequestWriteEnd::Accepted(_)), "{end:?}");
    }
    let options = read_merge_options(&project.folder, PAGE, tools()).await;

    let reason = "a stand-in pull request has no repository to merge in".to_owned();
    assert_eq!(options, Err(ServiceReadFailure::Said(reason)));
    assert_eq!(host.calls(), "");
}

#[tokio::test]
async fn a_refusal_gives_everything_gh_said_with_its_status_and_is_not_sent_again() {
    let said = "Pull request #7 is not mergeable: the head changed.\nAdd the `--auto` flag.";
    let host = Host::answering(&format!("/bin/cat >&2 <<'END'\n{said}\nEND\nexit 4"));

    let end = host.send(&squash()).await;

    let refused = PullRequestWriteEnd::Refused {
        said: said.to_owned(),
        status: 4,
    };
    assert_eq!(end, refused);
    assert_eq!(host.calls().matches("<merge>").count(), 1);
}

#[tokio::test]
async fn a_merge_whose_answer_was_lost_is_not_called_refused_and_is_not_sent_again() {
    let losses = [
        r#"echo 'Post "https://api.github.com/graphql": EOF' >&2; exit 1"#,
        "echo 'HTTP 502: 502 Bad Gateway (https://api.github.com/graphql)' >&2; exit 1",
        "echo 'GraphQL: Something went wrong while executing your query. This may be the result of a timeout.' >&2; exit 1",
        "kill -9 $$",
        "/bin/sleep 30",
    ];
    for loss in losses {
        let host = Host::answering(loss);

        let end = host.send_within(Duration::from_secs(2), &squash()).await;

        assert!(
            matches!(end, PullRequestWriteEnd::Unanswered(_)),
            "{loss}: {end:?}"
        );
        assert_eq!(host.calls().matches("<merge>").count(), 1, "{loss}");
    }
}

#[tokio::test]
async fn a_merge_that_never_left_the_host_is_called_refused() {
    let unreachable = r#"Post "https://api.github.com/graphql": dial tcp: no route to host"#;
    let host = Host::answering(&format!("echo '{unreachable}' >&2; exit 1"));
    let without_gh = Host::answering("");
    std::fs::remove_file(without_gh.scratch.path().join("gh")).unwrap();

    assert_eq!(
        host.send(&squash()).await,
        PullRequestWriteEnd::Refused {
            said: unreachable.to_owned(),
            status: 1,
        }
    );
    assert_eq!(
        without_gh.send(&squash()).await,
        PullRequestWriteEnd::NotSent(ServiceReadFailure::NotRun)
    );
}

#[tokio::test]
async fn a_second_merge_of_a_pull_request_is_not_sent_while_the_first_has_no_answer() {
    let signals = scratch_dir("signals");
    let go = signals.path().join("go");
    let host = Host::answering(&shell_wait_for(&go));
    let squash = squash();
    let second = async {
        let is_first_sent = poll_until_async(PATIENCE, || !host.calls().is_empty()).await;
        assert!(is_first_sent, "the first merge never left");
        let second = host.send(&squash).await;
        std::fs::write(&go, "").unwrap();
        second
    };

    let (first, second) = tokio::join!(host.send(&squash), second);

    assert!(
        matches!(first, PullRequestWriteEnd::Accepted(_)),
        "{first:?}"
    );
    assert_eq!(second, PullRequestWriteEnd::AlreadyUnderWay);
    assert_eq!(host.calls().matches("<merge>").count(), 1);
}

#[tokio::test]
async fn a_write_given_up_on_leaves_the_next_one_free_to_be_sent() {
    let writes = PullRequestWrites::default();
    let project = Path::new("/project");

    drop(writes.begin(project, PAGE).unwrap());

    assert!(writes.begin(project, PAGE).is_some());
}

#[tokio::test]
async fn the_options_are_the_allowed_methods_and_githubs_own_message_for_each() {
    let host = Host::answering("/bin/cat \"$here/answer\"");
    let options = host
        .options_where(&json!({
            "mergeCommitAllowed": true,
            "squashMergeAllowed": true,
            "rebaseMergeAllowed": false,
            "autoMergeAllowed": true,
            "viewerPermission": "WRITE",
            "viewerDefaultMergeMethod": "SQUASH",
            "pullRequest": {
                "mergeHeadline": "Merge pull request #7",
                "mergeBody": "Title",
                "squashHeadline": "Title (#7)",
                "squashBody": null,
            },
        }))
        .await
        .unwrap();

    let message = |subject: &str, body: &str| MergeMessage {
        subject: subject.to_owned(),
        body: body.to_owned(),
    };
    assert_eq!(
        options,
        MergeOptions {
            methods: vec![MergeMethod::Merge, MergeMethod::Squash],
            default_method: MergeMethod::Squash,
            messages: HashMap::from([
                (
                    MergeMethod::Merge,
                    message("Merge pull request #7", "Title")
                ),
                (MergeMethod::Squash, message("Title (#7)", "")),
            ]),
            allows_auto_merge: true,
            viewer_may_merge: true,
        }
    );
    let asked = host.calls();
    assert!(
        asked.starts_with(
            "<api><graphql><--hostname><github.com><-f><owner=octocat><-f><name=app>\
             <-F><number=7><-f><query=query("
        ),
        "{asked}"
    );
}

#[tokio::test]
async fn a_default_the_repository_does_not_allow_gives_way_to_the_first_it_does() {
    let host = Host::answering("/bin/cat \"$here/answer\"");
    let options = host
        .options_where(&json!({
            "rebaseMergeAllowed": true,
            "viewerDefaultMergeMethod": "MERGE",
            "viewerPermission": "READ",
            "pullRequest": {},
        }))
        .await
        .unwrap();

    assert_eq!(options.default_method, MergeMethod::Rebase);
    assert!(!options.allows_auto_merge);
    assert!(!options.viewer_may_merge);
}

#[tokio::test]
async fn only_a_role_github_says_cannot_merge_is_kept_from_it() {
    let host = Host::answering("/bin/cat \"$here/answer\"");
    for (role, may_merge) in [
        (json!("ADMIN"), true),
        (json!(null), true),
        (json!("TRIAGE"), false),
    ] {
        let repository = json!({
            "mergeCommitAllowed": true,
            "viewerPermission": role,
            "pullRequest": {},
        });

        let options = host.options_where(&repository).await.unwrap();

        assert_eq!(options.viewer_may_merge, may_merge, "{role}");
    }
}

#[tokio::test]
async fn options_naming_no_method_pull_request_or_repository_are_unreadable() {
    let host = Host::answering("/bin/cat \"$here/answer\"");

    let no_method = host.options_where(&json!({ "pullRequest": {} })).await;
    let no_pull_request = host
        .options_where(&json!({ "mergeCommitAllowed": true }))
        .await;
    let no_repository = host.options_where(&json!(null)).await;
    let page = "https://github.com/octocat";

    assert_eq!(no_repository, Err(ServiceReadFailure::UnreadableAnswer));
    assert_eq!(no_method, Err(ServiceReadFailure::UnreadableAnswer));
    assert_eq!(no_pull_request, Err(ServiceReadFailure::UnreadableAnswer));
    assert_eq!(
        host.options(page).await,
        Err(ServiceReadFailure::PageNamesNoRepository(page.to_owned()))
    );
}
