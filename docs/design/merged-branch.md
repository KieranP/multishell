# The merged-branch badge

How a worktree's branch is judged to have landed, without ever writing to the
repository. The **base** is the branch merges are measured against, usually the
trunk.

## The signs

- **Ancestry alone cannot tell "landed" from "never began"**, as a branch is cut
  at its start commit, nor from "was carried up", as a pull in a worktree cut
  before the trunk moved fast-forwards it. So four signs are read.
- **All four badge a row; only the three that are proof** lead the removal
  dialog with the button that deletes the branch. The gone upstream is
  inference.

### 1. The branch's reflog shows work of its own

- **It is read as a deny list**: creation, a rename or copy, reset, clone,
  fetch, a fast-forward and a rebase that replayed nothing are arrivals, and
  everything else is the branch's own work. The arrivals are the closed set, so
  a message a later git invents reads as work.
- **A bare rebase with nothing to replay writes the same words as one that
  replayed**, and `git branch --merged` then lists the branch. So a finish whose
  new value is the commit it names is an arrival; one naming no commit, or one
  the branch rested past, stays work.
- **With no reflog, nothing is claimed.** A bare repository logs no branch
  creation, and guessing from the tips would badge most of the worktrees it
  holds. Cost: no badge where a reflog expired, and nothing tells the user that
  worktree can go.

### 2. Its patches are on the base

- **A rebase-merge or a run of cherry-picks leaves no reachable tip**, so
  `git cherry` compares patch ids. It must give at least one `-` and no `+`. "No
  `+`" alone is not enough: cherry skips merge commits, so a worktree that
  merged the trunk in and wrote nothing of its own prints nothing, which would
  read as "every patch landed".

### 3. Its upstream is gone

- **A squash merge leaves neither sign above**, and detecting one would need a
  write. What is left is a `[gone]` upstream, as "delete branch on merge" leaves
  behind.
- **`[gone]` alone also fits other stories, so two more reads must agree.**
  - The base has moved on since. A branch's config outlives the branch, so a
    reused name inherits an upstream that was never on the remote.
  - The branch's own changes read the same on the base: what it changed since it
    forked, against where the two differ now, has nothing in both. A path the
    base changed counts as differing, erring towards no badge.
- **It is still inference**, as a pull request closed unmerged leaves it too.

### 4. Its pull request merged at its tip

- **That is proof**, taken ahead of git's inference but not of its proof
  (services/branch-matching.md).

## When the badge shows

- **It hides while the worktree holds uncommitted or unpushed work.** Unpushed
  means ahead of an upstream: a branch with none counts ahead of the base, and
  those are the commits signs 2 and 3 found landed.
- **A failed read is not a verdict.** It answers nothing rather than an empty
  set, or a failed ref read would say a project has no branches and drop every
  badge it has. git answers "no reflog" with success and no output, so a real
  failure there is told apart. A verdict is kept only where git answered.
- **A branch whose ref is gone has no verdict**, or it would keep the badge of a
  branch that is not there.
- **Verdicts are never saved**: recomputed from git, no badge comes off disk
  describing a branch that has moved since.
- **Nothing is redrawn unless a verdict changed**, or the sidebar would redraw
  on every poll.

## The base

- **It is `origin/HEAD`, then the usual trunk names, with a project override.**
  A remote-tracking ref beats a local branch of the same name, and an override
  resolving to nothing means no badges rather than a guess.
- **An override with a slash is read by the remotes git lists**, so with a
  remote `team/origin`, `team/origin/main` is `main`, while `origin/team/main`
  is `team/main`. Cut at the first slash, it would offer Create Pull Request on
  the trunk's own worktree.
- **Multishell does not fetch on a timer**: that is network, credentials and a
  git call that can hang. So a badge is only as fresh as the last fetch, and
  Fetch is a menu item with a timeout and a spinner.

## When the reads run

- **They run on the changes worktrees/watching-and-status-reads.md counts in the
  project's `.git`**, and on the backstop poll. Four projects are scanned at
  once, as ten one after another are the tick's longest wait.
- **Each verdict is remembered by base, base tip, branch, branch tip and whether
  the upstream was gone.** The branch, because two may sit on one commit with
  only one gone upstream; the upstream, because a first push puts one back
  without moving either tip.
- **A base that moves re-asks every branch**, so a fetch, pull or push misses no
  landing. Keying on the merge-base instead would miss a rebase-merge, which
  leaves the merge-base where it is.
- **Re-asks are paced by cost.** `git cherry` takes 0.6 to 1.3 s a branch on a
  7,700-commit repository, so thirty long-lived branches after one fetch would
  start 20 to 40 s of git together. Each round starts re-asks until their last
  costs reach 2 s across all its projects, the longest since answered first, and
  always one a project, so every branch is reached in turn. A lone project's
  refresh has a budget of its own. Cost: after a fetch the last of thirty such
  branches changes about 75 s later.
- **A branch never read is not paced**, having no badge to show meanwhile:
  paced, a project of forty would take five rounds at launch to badge them all.
  Each counts as 250 ms against the round, so re-asks beside them get what is
  left.
- **A failed read counts at its cost like an answer**, or the branch would stay
  never read and go unpaced every round.
- **All projects' per-branch reads share eight slots.** Four projects are
  scanned at once, and eight branches each would start up to 32 git processes
  after a fetch moved every base. A read's cost is timed from when it gets a
  slot.

## Asking git without being misled

- **The user's git config cannot change what a read means.** Every call turns
  signature printing and columns off and untracked files on, through the
  environment rather than `-c`, which a failure would show in its arguments. A
  caller's own entry still wins. Each of the three would mislead:
  - `column.ui=always` lays `branch --merged` out in columns, `--format`
    notwithstanding. One line of every name matches no branch, and each loses
    its badge.
  - A printed signature splits a reflog subject into an action no prefix
    matches, so every freshly cut branch would claim to have landed, with the
    dialog led by the delete button.
  - Hidden untracked files leave the status empty for a worktree whose work is
    all untracked, which reads as clean, and the directory would be trashed or
    deleted.
- **A branch is named to git by its full ref name, never bare.** A bare name
  reaches a tag of that name first, and git's ambiguity warning goes to stderr,
  which the poll's reads discard. The short printed form is wrong the other way:
  where a tag ties it answers a `heads/`-prefixed name, which matches no
  worktree's branch. Either way a branch loses a badge it earned, or one holding
  unlanded work is called merged for certain.
- **The base goes by its full ref name too**, as a tag can tie with a local
  trunk and with a remote-tracking one alike, a tag named `origin/main`
  included. The short form stays for what a badge says it was merged into.
- **`--` follows every name**, or a branch sharing its name with a path is "both
  revision and filename" and the read fails instead of answering.
