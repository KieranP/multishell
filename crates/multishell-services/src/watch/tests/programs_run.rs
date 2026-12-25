use super::*;

/// Every read of the services asks git for these two, whatever else moved.
const REMOTES: &str = "remote -v";
const REMOTE_SETTINGS: &str = "config --null --get-regexp";

const SSH: &str = r#"
echo "ssh $*" >> "${0%/*}/calls"
echo 'hostname github.com'
"#;

impl Project {
    async fn scan_again(&self) {
        let scanning = self.git.read_branches(self.top.clone());
        scanning.await.unwrap();
    }

    fn git_calls(&self, words: &str) -> usize {
        let log = logged_calls(&self.scratch.path().join("logging-git"));
        log.iter().filter(|it| it.contains(words)).count()
    }

    fn programs_run(&self) -> [usize; 3] {
        [
            self.git_calls(REMOTES),
            self.git_calls(REMOTE_SETTINGS),
            self.calls("ssh"),
        ]
    }

    async fn programs_run_once_quiet(&mut self) -> [usize; 3] {
        loop {
            let before = self.programs_run();
            tokio::time::sleep(QUIET_SPELL).await;
            while self.events.try_recv().is_ok() {}
            if before == self.programs_run() {
                return before;
            }
        }
    }
}

#[tokio::test]
async fn a_read_runs_git_twice_and_ssh_once_and_a_scan_or_a_page_with_no_read_neither() {
    let mut project = Project::new();
    write_script(SSH, &project.bin().join("ssh")).unwrap();
    let origin = "git@github-work:octocat/app.git";
    git_in(&project.top, &["remote", "set-url", "origin", origin]);
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.answers(
        "circleci-list",
        &json!([run("r1", "feat", "ended", "failed")]),
    );

    project.send_order();
    project.branch_where(|it| it.ci_run.is_some()).await;
    assert_eq!(project.programs_run_once_quiet().await, [1, 1, 1]);

    project.push_a_commit();
    project.scan_again().await;
    assert_eq!(project.programs_run_once_quiet().await, [2, 2, 2]);

    project.scan_again().await;
    assert_eq!(project.programs_run_once_quiet().await, [2, 2, 2]);

    project.git.note_fetch(project.top.clone());
    project.scan_again().await;
    assert_eq!(project.programs_run_once_quiet().await, [3, 3, 3]);

    project.order.panel = Some(ServicePanel {
        worktree: project.top.clone(),
        page: Some(ServicePage::CiRuns),
        opened_runs: Vec::new(),
    });
    project.send_order();
    project.until(|it| it.asks_about("--limit 10") > 0).await;
    assert_eq!(project.programs_run_once_quiet().await, [3, 3, 3]);
}

#[tokio::test]
async fn ssh_is_not_asked_again_of_remotes_github_was_just_refused() {
    let mut project = Project::new();
    let on_no_service = SSH.replace("github.com", "git.example");
    write_script(&on_no_service, &project.bin().join("ssh")).unwrap();
    let origin = "git@elsewhere:octocat/app.git";
    git_in(&project.top, &["remote", "set-url", "origin", origin]);
    project.says("gh-list-fails", "no login for that host");
    project.send_order();
    project.until(|it| it.calls("gh config get user") > 0).await;
    let [first_reads, ..] = project.programs_run_once_quiet().await;

    project.push_a_commit();
    project.scan_again().await;

    let [reads, _, asked_of_ssh] = project.programs_run_once_quiet().await;
    assert!(reads > first_reads);
    assert_eq!(asked_of_ssh, 1);
    assert_eq!(project.calls("gh pr list"), 0);
}

#[tokio::test]
async fn a_project_whose_branches_cannot_be_read_is_still_asked_about() {
    let mut project = Project::new();
    std::fs::write(project.scratch.path().join("logging-git/scans-fail"), "").unwrap();

    project.send_order();

    project.until(|it| it.calls("gh pr list") > 0).await;
}
