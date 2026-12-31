use tokio::runtime::Builder;

use super::*;

/// So that nothing but a refresh has the tools looked for again.
const WITHOUT_TICKS: ServicePace = ServicePace {
    tick: NEVER,
    ..PACE
};

const TOO_OLD: &str = "0.1.31425+7ba21d2\n";

impl Project {
    fn refresh_login(&self, change: impl FnOnce(&mut LoginEnvironment)) {
        let mut login = LoginEnvironment::clone(&self.login.borrow());
        change(&mut login);
        self.login.send_replace(Arc::new(login));
        self.services.look_for_tools_again();
    }

    /// Seen by a `circleci` too old being asked its version once more.
    async fn until_the_refreshed_tools_are_in_use(&mut self) {
        self.until(|it| it.calls("circleci version") == 2).await;
    }
}

fn set_token(login: &mut LoginEnvironment) {
    let token = ("GH_TOKEN".to_owned(), "fresh".to_owned());
    login.variables.extend([token]);
}

#[tokio::test]
async fn a_changed_token_drops_the_read_under_way_and_is_read_with_at_once() {
    let mut project = Project::at_pace(WITHOUT_TICKS);
    project.says("circleci-version", TOO_OLD);
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.answers("gh-list-fresh", &json!([record(8, &json!({}))]));
    project.says("gh-list-waits", "");
    project.send_order();
    project
        .until(|it| it.calls("gh pr list") == 1 && it.calls("circleci version") == 1)
        .await;

    project.refresh_login(set_token);
    project.until_the_refreshed_tools_are_in_use().await;
    project.release("gh-list-waits");
    let feat = project.branch_where(|it| it.pull_request.is_some()).await;

    assert_eq!(feat.pull_request.unwrap().number, 8);
    assert_eq!(project.calls("gh pr list"), 2);
}

#[tokio::test]
async fn a_changed_token_is_read_with_at_once_though_the_last_read_is_recent() {
    let mut project = Project::at_pace(WITHOUT_TICKS);
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.answers("gh-list-fresh", &json!([record(8, &json!({}))]));
    project.send_order();
    project.branch_where(|it| it.pull_request.is_some()).await;

    project.refresh_login(set_token);

    let is_fresh = |it: &BranchServices| it.pull_request.as_ref().is_some_and(|it| it.number == 8);
    project.branch_where(is_fresh).await;
}

#[tokio::test]
async fn a_refresh_that_changed_no_variable_drops_no_read_and_runs_nothing() {
    let mut project = Project::at_pace(WITHOUT_TICKS);
    project.says("circleci-version", TOO_OLD);
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.says("gh-list-waits", "");
    project.send_order();
    project
        .until(|it| it.calls("gh pr list") == 1 && it.calls("circleci version") == 1)
        .await;
    tokio::time::sleep(QUIET_SPELL).await;
    let remotes_read = project.git_calls(REMOTES);

    project.refresh_login(|login| login.fallback_reason = Some("timed out".to_owned()));
    tokio::time::sleep(QUIET_SPELL).await;
    project.release("gh-list-waits");
    let feat = project.branch_where(|it| it.pull_request.is_some()).await;
    tokio::time::sleep(QUIET_SPELL).await;

    assert_eq!(feat.pull_request.unwrap().number, 7);
    assert_eq!(project.calls("gh pr list"), 1);
    assert_eq!(project.calls("gh repo view"), 1);
    assert_eq!(project.calls("circleci"), 1);
    assert_eq!(project.git_calls(REMOTES), remotes_read);
}

#[test]
fn a_refresh_during_a_search_for_the_tools_has_them_looked_for_again_after_it() {
    let runtime = Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut project = Project::at_pace(WITHOUT_TICKS);
        let bin = project.bin().display().to_string();
        let without_tools = LoginEnvironment::finding_no_tool();
        project.login.send_replace(Arc::new(without_tools));
        let (let_search_run, may_run) = std::sync::mpsc::channel::<()>();
        let holding = tokio::task::spawn_blocking(move || may_run.recv());
        project.services.order(project.order.clone());
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }

        project.refresh_login(|login| *login = LoginEnvironment::finding_tools_on(bin));
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
        let_search_run.send(()).unwrap();
        holding.await.unwrap().unwrap();

        project
            .until_told_of_tools(|it| it.is_pull_request_host_installed)
            .await;
    });
}
