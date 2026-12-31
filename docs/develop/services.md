# Pull requests and CI

Which machine and task reads what a row's two marks and the panel's pages show,
and why. What a user sees is in docs/design/services/. All of it is
`crates/multishell-services`, but for what a checkout says of its repository,
the daemon's `repository_facts`, and the scans of its branches, the daemon's
`git_watch`.

## On the app's machine

- **Every `gh` and `circleci` runs on the machine the app runs on**, in its
  login shell's environment, wherever the project is
  (docs/design/services/reads.md). `ServicesHandle` is the one thing that runs
  either. A host's `multishell` does not link its crate, so it can run neither.
- **An event holds no words**: a failure is a case for the app to word in the
  user's language, and only what the tool itself said is text.
- **`find_web_page` answers with a page's address and opens nothing**, as the
  app checks it is one to open. `circleci` has no flag to print one, so it runs
  with scripts named `open` and `xdg-open` first on its PATH, which print what
  they are given. `gh pr create --web` takes `GH_BROWSER=echo` instead.
- **Create Pull Request asks what a push would send before it pushes**, as two
  requests, since the app puts the question to the user between them.
- **What a call starts goes on if nobody waits for its answer**, on the app's
  runtime, so a closed window stops no merge.
- **The app weighs a merged pull request as proof**: the merge states come from
  a daemon's git watch, which asks no service. So `MergeEvidence` has a
  `PullRequest` case that never travels. A removal sends the merged head in
  `AskedDeletion::ForcedAt`, compared by the daemon once the checkout is gone.
- **The tools are looked for whatever the integrations say**, as the page's tab
  shows with all of them off.
- **`ServicePanel::opened_runs` is what an open earlier run asks by**, not a
  request of its own: the order says it once, the pace repeats it while the run
  is under way, and a close ends it.
- **The watch reads by `BranchServices::newest_run` and `earlier_runs`, and the
  app draws by them**, so the two agree on which run the card shows.
- **`CiRunDetails::report` is parsed and cut as it is read**, so the page and
  Send work from one value.
- **A `ReviewThread` travels whole**, so Send reads nothing the page has not
  shown. A page of them can pass the 1 MB a tool's answer is held to, so it is
  given 16 MB.
- **`merge_blockers` is here, not in the app**, as the pace depends on it
  (docs/design/services/reads.md).
- **`ProjectServices::pushed_owners` is each owner as GitHub names it now**,
  which the head of a new pull request needs where the repository has moved.

## Naming the repository

Neither tool looks for its repository, since the checkout may be on another
machine: that machine works it out, and each tool is told, `gh` by `--repo` and
`circleci` by `--project`. Checked against `gh` 2.108 and `circleci` 1.23, from
their source and `--help`, not by running them.

- **A read asks for `RepositoryFacts` as it starts**, and the watch keeps the
  last it was told. Reading them after every scan would run git twice for each
  change to a ref, where a read is two minutes apart.
- **A login in a remote's URL never travels**, nor is `gh` given it.
- **GitHub has candidates, as only `gh` knows its logins.** They go as `gh`
  orders them, and the choice among them is made beside `gh`, as `gh` makes it:
  by its logins, `gh repo set-default` and `GH_HOST`.
- **`gh config get user --host` says whether a host is signed in to.** It prints
  the account's name and asks no service, where `gh auth status` goes to the
  network and `gh auth token` prints the login. It is asked only where a remote
  is on another host than github.com, which `gh` takes signed in to or not.
- **One difference from `gh`**: a host signed in to comes before a github.com
  that is not. `gh` does this only where that host is its one login.
- **`ssh -G <host>` is run as `gh` runs it**, for a remote reached over ssh. A
  `Match exec` in the account's settings runs with it, so a read does it only
  once for each host. An alias starting with a dash is not passed on, as ssh
  would read an option.
- **CircleCI's slug is `.circleci/info.yml`'s, else the one `origin` names**,
  with the URL as written and no alias looked up, as `circleci` does. The file
  is read by hand, in the two-level form `circleci project link` writes. Cost:
  one rewritten in YAML's flow style reads as naming no project.
- **What is wrong with the slug is said in `circleci`'s words, less any login in
  the URL**: `circleci` takes the login for part of the host, shows it, and
  finds "github" in it.
- **`--repo` and `--project`, not a variable**, as `GH_REPO` is stripped from
  the environment for the reason in docs/design/services/reads.md.
- **A read of one pull request names it by its page's address**: the list gave
  that address, so it is the repository the list was of.
- **A tool runs in the project's folder where this machine has it**, as asdf and
  mise pick a tool's version by the folder. With none here it runs in `/`.
- **The newest run's page takes two calls**: `circleci run open --branch` wants
  a checkout even with `--project`, so the run is listed and opened by its id.
  `run open` takes an id, though its help does not say so.

## Merging

- **A write names the head by its commit**, and a blank head is refused, as `gh`
  takes one for any head.
- **A write runs `gh` once, and nothing sends it again**, as the first may have
  landed though no answer came.
- **No answer is an outcome of its own**, `Unanswered`: the merge may have
  happened. `gh` has no code for it, so its words are matched. They have not
  been checked against a real failure, and one worded otherwise reads as a
  refusal.
- **Each write is numbered as it ends, and a list read carries the last number
  before it began**, so the app knows which writes the list is sure to show and
  holds a sent merge until then.

## The debug stand-in

- **`InstalledTool` is a program or the stand-in**, and every call of either
  tool ends in its `run_to`, so a call added later cannot start a process
  either.
- **The stand-in answers `circleci`'s calls as that tool prints them.** GitHub's
  readers ask it for typed values, their queries being too many shapes to print.

## Two tasks

A daemon's `git_watch` scans the branches, and `multishell-services`' `watch`
hears of each scan. Neither waits on the other: a hung tool runs to its 30 s
limit while every status read goes on. Each read comes back with the project's
generation, which moves when a tool or an integration does, so an answer from
the tool before is dropped and asked for again.

The watch runs no git and needs no folder, so a remote project is read as a
local one is. What only the checkout's machine can say it asks of `Checkouts`,
answered by that machine's daemon.

"Last asked" and "answered at" are wall-clock times, as a monotonic clock stops
while a Mac sleeps. A clock set back reads as the pace having passed.

## Tests

The app's tests never ask for a page: the login environment is the account's, so
`services/web_pages.rs` records the request instead.

The watch's tests run scripts named `gh` and `circleci` from a scratch folder
that is the whole PATH, so none can reach the account's own.
`ServicesHandle::start_finding_no_tool` looks for them with no PATH at all, and
starts no shell.
