# Pull requests and CI in the Rust build

Where the reads behind a row's two marks run, and what later steps add to them.
What a user sees is in Docs/design/services/.

## On the host's daemon

- **The daemon runs `gh` and `circleci`**, in its host's login environment, so a
  remote project is read with that host's tools and logins.
- **`WatchGit` carries what the reads need**: each project's integrations, and
  per worktree whether its row is in view and whether the app made its folder. A
  board card is wanted for its status, but is not in view here.
- **`Event::GitState(Services)`** is a project's whole answer: how each service
  stands and, by local branch, its upstream, pull request, run and read problem.
  It goes out when it changes, the age of an old answer aside.
- **The daemon sends no words**: a failure is a case, and only what the tool
  itself said travels as text.
- **An answer's age travels, not its time**, as two hosts' clocks differ. The app
  keeps when it heard each one, so "Not updated since" stays right between events.
- **`FindWebPage` answers with a page's address and opens nothing**, as a
  browser on the host may be nobody's desktop. `circleci` has no flag to print
  one, so it runs with scripts named `open` and `xdg-open` first on its PATH,
  which print what they are given. `gh pr create --web` takes
  `GH_BROWSER=echo` instead.
- **Create Pull Request is two requests and that one.** `CheckBranchPush` asks
  git and the remote what a push would send, `PushBranch` sends it, and
  `FindWebPage` gives GitHub's page. The app asks the question between them.
- **`BranchServices::is_pull_request_outgrown`** comes a moment after the pull
  request, as git is asked aside. A scan asks only where a head or tip moved, and
  each services read asks again.
- **`ProjectServices::is_pull_request_host_installed`** decides the page's tab,
  by the host of the worktree in view. The daemon looks for the tools as a project
  comes to it, as an integration is turned on and on the return to the front,
  whatever the integrations say, as the tab shows with all of them off.
- **`ProjectServices::can_read_ci_runs`** does the same for the CI page, once
  the `circleci` found has said a version able to list runs.
- **`GitWatchOrder::panel`** names the worktree the files panel is on and which
  services' page shows. On the pull request page the daemon reads its checks and
  review threads and sends `PullRequestPage`, which carries each part as it
  lands. On the CI page it reads the newest run's workflows, and its report once
  it ends failed, and sends `CiPage`. Only the panel's own worktree keeps its
  threads, its run's workflows and its report.
- **A `CiPage` names the run it is of**, as the row's list can tell the app of a
  newer run first. The app then draws no workflows rather than the old run's.
- **`CiRunDetails::report` is parsed and cut by the daemon**, so the page and
  Send work from one value: each excerpt its workflow, job and text, and how many
  lines it lost. `CiFailureReport::excerpt_of` and `unplaced_among` file it under
  the jobs listed.
- **`merge_blockers`** is here, not in the app, as the pace depends on it: a
  blocked merge with nothing else to account for it, just after a push, is asked
  about each minute as a running check is.
- **`ProjectServices::pushed_owners`** gives each remote's owner today, which
  names the head of a new pull request once the host moved the repository.

## Two tasks

`git_watch` owns `services::watch`, hands it each order, each finished branch
scan and each fetch, and waits on nothing from it: a hung tool runs to its 30 s
limit while every status read goes on. Each read runs in a task of its own and
comes back with the project's generation, which moves when a tool or an
integration does. An answer from an earlier generation is dropped and asked for
again.

"Last asked" and "answered at" are wall-clock times, as a monotonic clock stops
while a Mac sleeps. A clock set back reads as the pace having passed.

## Later steps

Each adds a request to the same module, answered off the read loop: a pull
request's merge options, the merge and a branch's earlier runs.

## Tests

The app's tests never ask the daemon for a page: its login environment is the
account's, so `services/pages.rs` records the request instead.

The watch's tests run scripts named `gh` and `circleci` from a scratch folder
that is the whole PATH, so none can reach the account's own. A daemon started
in a test with `DaemonSetup::finds_tools_through_login_shell` off looks for them
with no PATH at all, and starts no shell.
