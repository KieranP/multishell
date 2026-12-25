# Pull requests and CI

Which machine and task reads what a row's two marks and the panel's pages show.
What a user sees is in docs/design/services/. All of it is
`crates/multishell-services`, but for what a checkout says of its repository,
the daemon's `repository_facts`, and the scans of its branches, the daemon's
`git_watch`.

## On the app's machine

- **Every `gh` and `circleci` runs on the machine the app runs on**, in its
  login shell's environment, wherever the project is. `ServicesHandle`, started
  beside the local daemon in the app's process, is the one thing that runs
  either. A host's `multishell` does not link its crate, so it can run neither.
- **A host's daemon says what only its checkout knows**, over the wire: which
  repository it is (`ReadRepository`), what came after a merge
  (`HasChangesPastHead`), and the branches of each scan.
- **`Event::GitState(ServiceBranches)` follows every scan**, and says whether a
  fetch came before it. The app passes it to `ServicesHandle::scanned` and
  redraws nothing for it.
- **`ServiceOrder` is every machine's projects in one**, where `WatchGit` is one
  host's: each project's integrations, and per worktree its branch and whether
  its row is in view. A board card is wanted for its status, but is not in view
  here.
- **`ServiceEvent::Services`** is a project's whole answer: how each service
  stands and, by local branch, its upstream, pull request, run and read problem.
  It goes out when it changes.
- **An event holds no words**: a failure is a case, and only what the tool
  itself said is text.
- **`find_web_page` answers with a page's address and opens nothing**, as the
  app checks it is one to open. `circleci` has no flag to print one, so it runs
  with scripts named `open` and `xdg-open` first on its PATH, which print what
  they are given. `gh pr create --web` takes `GH_BROWSER=echo` instead.
- **Create Pull Request is two requests of the host and that call.**
  `CheckBranchPush` asks git and the remote what a push would send, `PushBranch`
  sends it, and `find_web_page` gives GitHub's page. The app asks the question
  between them.
- **What a call starts goes on if nobody waits for its answer**, on the app's
  runtime, so a closed window stops no merge.
- **`BranchServices::is_pull_request_outgrown`** comes a moment after the pull
  request, as git is asked aside. A scan asks only where a head or tip moved,
  and each services read asks again.
- **The app weighs a merged pull request as proof**: the merge states come from
  a daemon's git watch, which asks no service. So `MergeEvidence` has a
  `PullRequest` case that never travels. A removal sends the merged head in
  `AskedDeletion::ForcedAt`, compared by the daemon once the checkout is gone.
- **`ProjectServices::is_pull_request_host_installed`** decides the page's tab,
  by the worktree in view. The watch looks for the tools as a project comes to
  it, as an integration is turned on and on the return to the front, whatever
  the integrations say, as the tab shows with all of them off.
- **`ProjectServices::can_read_ci_runs`** does the same for the CI page, once
  the `circleci` found has said a version able to list runs.
- **`ServiceOrder::panel`** names the worktree the files panel is on and which
  services' page shows. On the pull request page the watch reads its checks and
  review threads and sends `PullRequestPage`, which carries each part as it
  lands. On the CI page it lists the branch's last runs, reads the workflows of
  the newest, and its report once it ends failed, and sends `CiPage`. Only the
  panel's own worktree keeps its threads and its runs' workflows and reports.
- **`ServicePanel::opened_runs` is what an open earlier run asks by**, not a
  request of its own: the order says it once, the pace repeats it while the run
  is under way, and a close ends it. A run the list does not name is not asked
  about.
- **`CiPageReading::details` names the run each is of**, so an answer that comes
  after its run was closed is filed under that run. One that comes after the
  panel left the worktree, or after a rerun began, is dropped and the run asked
  again.
- **`BranchServices::newest_run` and `earlier_runs`** decide which run the card
  shows. The watch reads by them and the app draws by them, so the two agree.
- **`CiRunDetails::report` is parsed and cut as it is read**, so the page and
  Send work from one value: each excerpt its workflow, job and text, and how
  many lines it lost. `CiFailureReport::excerpt_of` and `unplaced_among` file it
  under the jobs listed.
- **`read_check_logs` is a Send's one request for its checks' logs**, four read
  at a time and answered in the order asked. One that failed is a case of its
  own and holds back no other. `PullRequestCheck::has_log` says beforehand which
  `gh` can read.
- **A `ReviewThread` travels whole**, every comment as written beside the first
  one as GitHub renders it, so Send reads nothing the page has not shown. A page
  of them can pass the 1 MB a tool's answer is held to, so it is given 16 MB.
- **`merge_blockers`** is here, not in the app, as the pace depends on it: a
  blocked merge with nothing else to account for it, just after a push, is asked
  about each minute as a running check is.
- **`ProjectServices::pushed_owners`** gives each remote's owner as GitHub names
  it now, which the head of a new pull request needs where the repository has
  moved.

## Naming the repository

Neither tool looks for its repository: the machine holding the checkout works it
out, and each is told, `gh` by `--repo` and `circleci` by `--project`. Local
projects go the same way. Checked against `gh` 2.108 and `circleci` 1.23, from
their source and `--help`, not by running them.

- **`RepositoryFacts` is what a checkout says, and runs neither tool.** It holds
  the remotes, GitHub's candidates, CircleCI's slug and whether
  `.circleci/config.yml` is there.
- **A read asks for them as it starts**, through `Checkouts`, and the watch
  keeps the last it was told. Reading them after every scan would run git twice
  for each change to a ref, where a read is two minutes apart.
- **A login in a remote's URL never travels**, nor is `gh` given it.
- **`GitHubAddress` and `CircleCiAddress` are what each tool is told.** One with
  no name for the repository holds the reason instead, and its tool does not
  run.
- **GitHub has candidates, as only `gh` knows its logins.** They go as `gh`
  orders them: a remote named `upstream`, then `github`, `origin` and the rest.
  `chosen_repository` runs beside `gh`. It passes over a host `gh` is not signed
  in to, takes what `gh repo set-default` chose, else the first. `GH_HOST` in
  the environment `gh` runs with leaves no other host.
- **`gh config get user --host` says whether a host is signed in to.** It prints
  the account's name and asks no service, where `gh auth status` goes to the
  network and `gh auth token` prints the login. It is asked only where a remote
  is on another host than github.com, which `gh` takes signed in to or not.
- **One difference from `gh`**: a host signed in to comes before a github.com
  that is not. `gh` does this only where that host is its one login.
- **`ssh -G <host>` is run as `gh` runs it**, for a remote reached over ssh, and
  a `Match exec` in the account's settings runs with it. A read does it once for
  each host, and not while the last "not ours" stands or where GitHub is not
  asked. An alias starting with a dash is not passed on, as ssh would read an
  option.
- **CircleCI's slug is `.circleci/info.yml`'s, else the one `origin` names**,
  with the URL as written and no alias looked up, as `circleci` does. The file
  is read by hand, in the two-level form `circleci project link` writes. One
  rewritten in YAML's flow style reads as naming no project. What is wrong with
  either is said in `circleci`'s words, less any login in the URL. `circleci`
  takes the login for part of the host, shows it, and finds "github" in it.
- **`--repo` and `--project`, not a variable**, as `GH_REPO` is stripped from
  the environment for the reason in docs/design/services/reads.md.
- **A read of one pull request names it by its page's address**: the list gave
  that address, so it is the repository the list was of. The GraphQL, log and
  merge calls name theirs the same way, and a run or a job is named by its id,
  so these take a folder to run in and nothing more.
- **A tool runs in the project's folder where this machine has it**, as asdf and
  mise pick a tool's version by the folder. With none here it runs in `/`.
- **The newest run's page takes two calls**: `circleci run open --branch` wants
  a checkout even with `--project`, so the run is listed and opened by its id.
  `run open` takes an id, though its help does not say so.

## Merging

- **`read_merge_options` and `write_to_pull_request`** are the merge form's two
  calls. The write names the pull request by its page and the head by its
  commit; a blank head is refused, as `gh` takes one for any head.
- **A write runs `gh` once, and nothing sends it again.** `ServicesHandle`
  refuses a second write of a pull request while the first has no answer.
- **A write needs nothing of the project's host**, so one in flight as the host
  drops goes on to its answer.
- **No answer is an outcome of its own**, `Unanswered`: `gh` ran past its two
  minutes or was killed, its request failed once it could have been sent, or
  GitHub answered with a server error. `gh` has no code for these, so its words
  are matched; its failures to connect at all stay refusals. The words matched
  have not been checked against a real failure, and one worded otherwise reads
  as a refusal.
- **`ProjectServices::writes_read_through`** says which writes the list is sure
  to show. Each write is numbered as it ends, and a list read carries the last
  number before it began, or none while a write is under way. The app holds a
  sent merge until that number reaches its own.

## The debug stand-in

- **`ServicesHandle::stand_in` sets what answers**, `None` handing back to the
  tools, for every project at once. It ends after the events of the reads it
  caused, and waits for no first scan of a host that is away.
- **`InstalledTool` is a program or the stand-in**, and every call of either
  tool ends in its `run_to`, so one a later step adds cannot start a process
  either. The stand-in answers `circleci`'s calls as that tool prints them.
  GitHub's readers ask it for typed values, their queries being too many shapes
  to print.

## Two tasks

A daemon's `git_watch` reads the trunk and every branch's own upstream and tip
after each scan, and `multishell-services`' `watch` hears them. Neither waits on
the other: a hung tool runs to its 30 s limit while every status read goes on.
Each read runs in a task of its own and comes back with the project's
generation, which moves when a tool or an integration does. An answer from an
earlier generation is dropped and asked for again, or only dropped where the
project was taken away meanwhile, though one is watched at its folder again.

The watch runs no git and needs no folder. What only the checkout's machine can
say, the repository and what came after a merge, it asks of `Checkouts`, which
`HostClients` answers through the daemon of the project's machine, this one's
too. While that machine is away the watch reads on by the facts and branches it
last had, and a return to the front waits for no scan. Nothing is asked for a
project whose machine never said what repository it is.

"Last asked" and "answered at" are wall-clock times, as a monotonic clock stops
while a Mac sleeps. A clock set back reads as the pace having passed.

## Tests

The app's tests never ask for a page: the login environment is the account's, so
`services/pages.rs` records the request instead. `merging/fake_gh_calls.rs` and
`send_pull_request/fake_gh_reads.rs` hold a call until the test answers it.
`multishell-cli/tests/remote_host/services.rs` reads a project of a host's real
daemon over a stand-in ssh, which drops and comes back.

The watch's tests run scripts named `gh` and `circleci` from a scratch folder
that is the whole PATH, so none can reach the account's own.
`ServicesHandle::start_finding_no_tool` looks for them with no PATH at all, and
starts no shell.
