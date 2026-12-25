use super::*;
use crate::installed_tools::ToolSource;
use crate::pull_request_writes::write_to_pull_request;
use crate::{PullRequestWrite, PullRequestWriteEnd};

const PAGE: &str = "https://github.com/octocat/app/pull/7";

impl Project {
    fn cancel_auto_merge(&self) -> impl Future<Output = PullRequestWriteEnd> + Send + use<> {
        let writes = self.writes.clone();
        let project = self.order.projects[0].place.clone();
        let tools = ToolSource::LoginShell(self.environment.clone());
        async move {
            let write = PullRequestWrite::CancelAutoMerge;
            write_to_pull_request(&writes, &project, PAGE, &write, tools).await
        }
    }

    fn release(&self, hold: &str) {
        std::fs::remove_file(self.bin().join(hold)).unwrap();
    }
}

fn has_answered(services: &ProjectServices) -> bool {
    services.pull_request_host.is_some_and(|it| it.has_answered)
}

fn accepted(end: PullRequestWriteEnd) -> u64 {
    match end {
        PullRequestWriteEnd::Accepted(number) => number,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_list_read_begun_before_a_write_ended_is_not_said_to_show_it_and_another_follows() {
    let mut project = Project::new();
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.says("gh-list-waits", "");
    project.send_order();
    project.until(|it| it.calls("gh pr list") == 1).await;

    let number = accepted(project.cancel_auto_merge().await);
    project.release("gh-list-waits");

    let first = project.services_where(has_answered).await;
    assert!(first.writes_read_through < number, "{first:?}");
    project
        .services_where(|it| it.writes_read_through >= number)
        .await;
    assert_eq!(project.calls("gh pr list"), 2);
}

#[tokio::test]
async fn a_list_read_while_a_write_is_under_way_says_nothing_of_it() {
    let mut project = Project::new();
    project.says("gh-merge-waits", "");
    let writing = tokio::spawn(project.cancel_auto_merge());
    project.until(|it| it.calls("gh pr merge") == 1).await;
    project.send_order();

    let during = project.services_where(has_answered).await;
    assert_eq!(during.writes_read_through, 0);

    project.release("gh-merge-waits");
    let number = accepted(writing.await.unwrap());
    project
        .services_where(|it| it.writes_read_through >= number)
        .await;
}

#[tokio::test]
async fn a_list_that_failed_to_read_after_a_write_does_not_show_it() {
    let mut project = Project::new();
    project.send_order();
    project.services_where(has_answered).await;
    project.says("gh-list-fails", "HTTP 502");

    let number = accepted(project.cancel_auto_merge().await);

    let failed = project
        .services_where(|it| it.branches["feat"].read_problem.is_some())
        .await;
    assert!(failed.writes_read_through < number, "{failed:?}");
}

#[tokio::test]
async fn a_refused_write_has_the_list_read_again_too() {
    let mut project = Project::new();
    project.send_order();
    project.services_where(has_answered).await;
    project.says("gh-merge-fails", "not in the queue");

    let end = project.cancel_auto_merge().await;

    assert!(
        matches!(&end, PullRequestWriteEnd::Refused { said, .. } if said == "not in the queue"),
        "{end:?}"
    );
    project.until(|it| it.calls("gh pr list") == 2).await;
}
