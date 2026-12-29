# Reading pull requests and CI runs

A worktree's pull request and its newest CI run, read through each service's own
command-line tool.

## How they are read

- **There are two kinds of service**, a pull request host, which is GitHub
  through `gh`, and a CI provider, which is CircleCI through `circleci`.
  develop/adding/agents-hooks-and-services.md says how another is added.
- **They are kept apart because CI runs on a branch before any pull request
  exists**, so the row draws the two marks apart and either can be missing.
- **Every call comes from the machine Multishell runs on**, a remote project's
  too: one login serves every project, a host needs neither tool, and a host
  that is away stops no read. That machine is taken to reach every server, so
  there is no falling back to the host's tools and no setting for it.
- **A remote project's host still says which repository its checkout is and
  which branches were pushed**, and pushing stays its git's. Until it first has
  said, nothing is read. While it is away the project is read by what it last
  said, so a push made there shows once it is back.
- **The tools run with the login shell's environment**, so a login kept there,
  `GH_TOKEN` or `CIRCLE_TOKEN`, reaches them. Its repository variables,
  `GIT_DIR` and `GH_REPO`, are left out: exported in an rc file, one would aim
  every project's reads at that repository.
- **The app calls the tool, never the service's API.** The tool keeps the login,
  so the app never reads or stores a token. Calling the API would mean reading
  the tool's keychain item, for no fewer calls.
- **A project whose remotes name no hosted repository runs no tool**, as the
  tool would answer that it is not on the service.
- **The tools are looked for again on a return to the front, each minute in
  front and after a Refresh in Settings**, so one just installed is used without
  a restart. Cost: a stat of each PATH folder.
- **A Refresh that finds any login variable changed reads again at once**, as a
  new `GH_TOKEN` may be another account's. One that finds none changed drops no
  read and runs neither tool. Cost: an rc file that exports a new value each
  time has every Refresh read again.
- **The first read waits for the project's first branch scan**, and a return to
  the front for that return's own. Read before it, the branches the scan finds
  pushed would be read for a second time.
- **CI is asked only where a checkout holds `.circleci/config.yml`**, and not
  where the provider said the repository is not its own. A bare repository's own
  folder has no checkout, so its worktrees are looked in too.
- **Each project has a toggle per service on its Integrations page**, on until
  turned off, with no global and nothing in the repository's file. The reads are
  display only, and a repository without the service already shows nothing.
- **The page says a tool is installed but reads nothing where the project's host
  has no git**, as only its git names the repository to ask about.
- **The reads run beside git's rounds, never inside them**, or a hung tool would
  hold every status read for its 30 s timeout.
- **A read asked for while one runs follows it**, as the running one began
  before what moved.

## Pull requests

- **Every read lists the whole project at once**, the newest hundred pull
  requests and the newest fifty runs, and asks on its own about a branch either
  list left out.
- **A left-out branch's pull requests are asked with `gh pr list --head`.** A
  busy repository's hundred covers only weeks. A branch gone from the remote is
  still asked, as GitHub deletes a merged one and its pull request is the proof
  the removal dialog leads with.
- **There is no list of every open pull request**, as GitHub works out
  `mergeStateStatus` per open pull request and fails at a hundred open
  (rails/rails, 2026-11-02).
- **The trunk is not asked on its own**, as forks open pull requests from their
  own `main`. `--head` matches a branch name in any repository, and the match
  then drops a fork's.
- **A pull request found so is asked again while it is open**, as its review,
  checks and merge move with no push. One merged or closed stands until the
  branch moves. A fork's open one of the same branch name does not count, or a
  branch named `dev` would be asked for every two minutes.
- **Cost of the hundred**: a closed or merged pull request older than those, on
  a branch no worktree has out, reads as none.
- **What was found of a branch goes once the remote has deleted the branch**, as
  it is never asked again: a run still going when the branch merged would spin
  on the row for good.
- **The checks are kept only where the pull request still heads the listed
  commit**, read with `gh pr view --json headRefOid` once they answer.
  `gh pr checks` reads the head as it is now, so after a push the list had not
  seen, the new head's empty checks would stand as the old head's passing ones
  and the page would offer Merge. Cost: one more `gh` call per checks read.
- **A merged or closed pull request's checks are read once at its head**, and
  again only while any still runs or the last read failed. Cost: a status its
  service left pending for good is asked each minute while that page shows.

## CI runs

- **A branch asked on its own is not asked again until it is pushed to, or until
  its run ends**, or every round would pay a call for each old or never-run
  branch. Cost: a run a schedule or an API call starts is seen only once its
  branch moves or the recent runs list it.
- **A run on hold or of unknown status is asked each round**, as an approval
  raises no event.
- **After a push, such a branch is asked each round until a run of the pushed
  tip appears, for ten minutes at most.** The read straight after a push can
  beat CircleCI to making the run. Past ten minutes the tip is taken never to
  run, as with a `[skip ci]` commit.
- **A run matches the local tip by prefix, seven characters at least**, as
  CircleCI's tool prints commits cut to seven.
- **An empty run list may come as `null`**, Go's nil slice, read as no runs.
- **A run has ended at an ended phase with a settled outcome**, as a rerun moves
  the outcome back to running first, **or at a phase that is itself a settled
  outcome**, such as `errored`. `failing` still runs. A phase in neither list
  leaves it to the outcome, or a new word would poll its run every minute for
  good.
- **CircleCI's phase and outcome words are not documented**, so they are read in
  this order: the current outcome, the outcome, then the phase. The words its
  API lists are matched exactly and any other loosely, so a rerun's new word
  still outranks the first attempt's.
- **A word nothing matches is not guessed**: the run, workflow or job reads as
  status unknown. Dropped, the run before it would show as the branch's newest.
- **A run or workflow under way says `started` and no outcome at all**, as 1.13
  prints it.
- **A branch hidden for a round keeps what was found of it**, as long as a
  worktree follows it, so clearing a filter asks nothing again.

## How often

- **They are polled, unlike `git fetch`.** A review, a teammate's push, a run
  finishing and a pull request opened on the web raise no local event. These
  reads write nothing local and ask for no credentials.
- **Every two minutes for each project with a row in view, while the app is in
  front**, and every minute where a shown run is under way. A run on hold is not
  under way: it waits on a person, perhaps for days.
- **A return to the front reads again past thirty seconds**, so switching apps
  asks nothing. Where an upstream moved meanwhile it reads however recent the
  last read. A launch in the background asks nothing until it comes to the
  front.
- **The pull request page reads its checks every minute too while nothing it
  read accounts for GitHub's blocked.** Straight after a push `gh` lists no
  required check until GitHub makes the runs, 44 s later in one push, and the
  page would name a rule as the blocker for two minutes. A required review does
  account for it. Cost: a pull request held by a rule Multishell cannot read,
  such as signed commits, is asked each minute while its page shows.

## A read that fails

- **A failed read is not a verdict**: the row keeps the last answer, and the
  tooltip says since when and why. A branch whose own read of pull requests
  fails, fails the whole read, which keeps the list before it. One whose own
  read of runs fails keeps its last run while the others take their new ones.
- **Unread is not "none" either.** Before a list answers, Create Pull Request is
  not offered, as the branch may have one. Checks not read keep a pull request
  from reading ready.
- **"Not ours" is asked again when the remotes change, else after ten minutes**:
  it turns on the remotes and on `gh`'s logins, and an Enterprise host is not
  ours until `gh auth login` names it, which changes no remote.
- **`circleci` prints its errors as JSON on stderr**: `project.not_found` is
  "not ours" and an `auth.` code logged out. Its login error is unseen, so plain
  text naming a login reads as logged out too.

## The tools' versions and logins

- **`gh auth status` failing for one host while another is logged in reads as
  logged in**, as the reads for that host work.
- **The Integrations page asks each tool's version and login as it opens, never
  on the poll**: both `gh auth status` and `circleci auth me` go to the network.
- **`circleci` must be 1.0 or later**, the release that brought the run
  commands. Only a tool known to be older gets no reads and no tab: a version
  that fails to run or read is no verdict.
- **A `gh` before 2.97 is called too old on the Integrations page and still
  read**: only a job's log needs the flag that release brought
  (develop/dependencies.md).

## Reviewed and left as is

- **A run's workflows or report read across a tool change are dropped**, not
  read again at once: the CI page's poll asks again.
- **Every tool adoption drops the reads under way**, one from reading the login
  shell again included: they asked tools since replaced, and each is read again
  at once.
- **The branch scan's ref query has no retry.** Every field it asks for predates
  the 2.39 floor, so no supported git refuses one.
- **Whether the provider's file is there is read from disk on each CI read**,
  the project's checkout first and each worktree after. A worktree on a mount
  that has gone stalls only its own project's read, off the main thread, and the
  status poll stats that worktree first anyway.
- **A tooltip says one read's failure, the pull request host's first.** It dates
  what the row shows; a second line for the run's would repeat the reason for
  one glyph out of two. The CI page gives the runs' own, whichever else failed.
- **A project removed and re-added at its path mid-read** may take that read's
  answer. Unproven: the fake host cannot tell the two reads apart, and the
  window is the read's few seconds.
- **CircleCI words no fixture has shown keep the rules they have.** An unknown
  current outcome falls back to the outcome, as an unknown phase does; a
  `succeed…` word other than `succeeded`, a phase on hold over a failing
  outcome, and an `authentication.` error code are guesses at output 1.11 has
  never printed.
