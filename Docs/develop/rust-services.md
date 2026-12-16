# Pull requests and CI in the Rust build

Where the reads behind a row's two marks and the panel's pages run.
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
- **The app, not the daemon, weighs a merged pull request as proof**: the merge
  states come from the git watch, which asks no host. So `MergeEvidence` has a
  `PullRequest` case that never travels. A removal sends the merged head as
  `force_only_at_tip`, which the daemon compares once the checkout is gone.
- **`ProjectServices::is_pull_request_host_installed`** decides the page's tab,
  by the host of the worktree in view. The daemon looks for the tools as a project
  comes to it, as an integration is turned on and on the return to the front,
  whatever the integrations say, as the tab shows with all of them off.
- **`ProjectServices::can_read_ci_runs`** does the same for the CI page, once
  the `circleci` found has said a version able to list runs.
- **`GitWatchOrder::panel`** names the worktree the files panel is on and which
  services' page shows. On the pull request page the daemon reads its checks and
  review threads and sends `PullRequestPage`, which carries each part as it
  lands. On the CI page it lists the branch's last runs, reads the workflows of
  the newest, and its report once it ends failed, and sends `CiPage`. Only the
  panel's own worktree keeps its threads and its runs' workflows and reports.
- **`WatchedPanel::opened_runs` is what an open earlier run asks by**, not a
  request of its own: the order says it once, the pace repeats it while the run is
  under way, and a close ends it. A run the list does not name is not asked about.
- **`CiPageReading::details` names the run each is of**, so an answer that comes
  after its run was closed is filed under that run. One that comes after the panel
  left the worktree, or after a rerun began, is dropped and the run asked again.
- **`BranchServices::newest_run` and `earlier_runs`** decide which run the card
  shows. The daemon reads by them and the app draws by them, so the two agree.
- **`CiRunDetails::report` is parsed and cut by the daemon**, so the page and
  Send work from one value: each excerpt its workflow, job and text, and how many
  lines it lost. `CiFailureReport::excerpt_of` and `unplaced_among` file it under
  the jobs listed.
- **`ReadCheckLogs` is a Send's one request for its checks' logs**, four read at
  a time and answered in the order asked. One that failed is a case of its own
  and holds back no other. `PullRequestCheck::has_log` says beforehand which the
  host's tool can read.
- **A `ReviewThread` travels whole**, every comment as written beside the first
  one as GitHub renders it, so Send reads nothing the page has not shown. A page
  of them can pass the 1 MB a tool's answer is held to, so it is given 16 MB.
- **`merge_blockers`** is here, not in the app, as the pace depends on it: a
  blocked merge with nothing else to account for it, just after a push, is asked
  about each minute as a running check is.
- **`ProjectServices::pushed_owners`** gives each remote's owner today, which
  names the head of a new pull request once the host moved the repository.

## Merging

- **`ReadMergeOptions` and `WriteToPullRequest`** are the merge form's two
  requests. The write names the pull request by its page and the head by its
  commit; a blank head is refused, as `gh` takes one for any head.
- **A write runs `gh` once, and nothing sends it again**, in the daemon or in the
  app. The daemon refuses a second write of a pull request while the first has no
  answer, whichever connection asks, as `gh` outlives an app that quit.
- **No answer is an outcome of its own**, `Unanswered`: `gh` ran past its two
  minutes or was killed, its request failed once it could have been sent, or
  GitHub answered with a server error. The app reads a lost connection the same
  way. `gh` has no code for these, so its words are matched; its failures to
  connect at all stay refusals. The words matched have not been checked against
  a real failure, and one worded otherwise reads as a refusal.
- **`ProjectServices::writes_read_through`** says which writes the list is sure
  to show. The daemon numbers each write as it ends, and a list read carries the
  last number before it began, or none while a write is under way. The app holds
  a sent merge until that number reaches its own.
- **The numbers start from the clock, and each watch takes one as it starts**, so
  after a daemon restart or a lost connection the next read counts past every
  earlier write.

## The debug stand-in

- **`StandInServices` sets what answers for one connection**, `None` handing back
  to the tools, and goes with the connection. The reply follows the events of
  the reads it caused.
- **`InstalledTool` is a program or the stand-in**, and every call of either tool
  ends in its `run_to`, so one a later step adds cannot start a process either.
  The stand-in answers `circleci`'s calls as that tool prints them. GitHub's
  readers ask it for typed values, their queries being too many shapes to print.
- **`HostsStandIn` is the app's copy for hosts that connect later.** A host is
  listed as connected under its lock, so none is missed between the two.

## Two tasks

`git_watch` owns `services::watch`, hands it each order, each finished branch
scan and each fetch, and waits on nothing from it: a hung tool runs to its 30 s
limit while every status read goes on. Each read runs in a task of its own and
comes back with the project's generation, which moves when a tool or an
integration does. An answer from an earlier generation is dropped and asked for
again.

"Last asked" and "answered at" are wall-clock times, as a monotonic clock stops
while a Mac sleeps. A clock set back reads as the pace having passed.

## Tests

The app's tests never ask the daemon for a page: its login environment is the
account's, so `services/pages.rs` records the request instead, and
`services/merging/fake_daemon_calls.rs` holds a merge until the test answers it.

The watch's tests run scripts named `gh` and `circleci` from a scratch folder
that is the whole PATH, so none can reach the account's own. A daemon started
in a test with `DaemonSetup::finds_tools_through_login_shell` off looks for them
with no PATH at all, and starts no shell.
