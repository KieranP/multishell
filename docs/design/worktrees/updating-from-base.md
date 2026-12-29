# Updating a worktree from its base

## The base

- **The base is the project's default branch at its remote copy, fetched
  first.** The local trunk is often stale, and the merged-branch reads already
  measure against the remote one (merged-branch.md). Only the base's remote is
  fetched, with Fetch's time limit. A project with no remote updates from its
  local default branch, with no fetch.
- **The base is named to git by its full ref name**, as every base is
  (merged-branch.md). The merge passes `-m` with the short name in git's own
  words, or its subject would read `'refs/remotes/origin/main'`.
- **Everything is read again after the fetch**: a fetch can take minutes, and a
  question can stand for longer, while an agent works. A stop, a cherry-pick,
  uncommitted changes, a branch switched or a base the project changed each
  refuses the update by name. `git merge` itself refuses only changes its own
  files touch, so other edits would ride into the merge and an Abort could not
  take them back out.
- **A base whose remote git no longer lists fails**, rather than updating from
  the copy a renamed remote leaves behind, which can be months old.
- **The base's remote is the longest name git lists that its ref starts with**,
  as a remote's name may hold a slash. Cut at the first one, `team/origin` would
  be fetched as `team`.

## Where it is asked for

- **On the shared worktree menu, not the project's**, each item naming the base:
  "Rebase onto origin/main".
- **No count of commits behind the base, and no greying at zero.** The row's ↓
  counts against the upstream, and a count against the base would cost a
  `rev-list` per worktree per refresh. A merge with nothing to take in leaves
  the branch as it was and says nothing.
- **What the click would ask about, `worktrees update` refuses**: `--force` goes
  past a working agent, `--rewrite-pushed` past a pushed branch.
- **For a script a stop is a success**: it answers with the paths and any pane
  opened, exiting 0.
- **`worktrees show` reports a stop and the step under way**, as its row does,
  so a script can poll it.

Not covered: pushing afterwards, updating every worktree of a project at once,
and a base other than the project's default branch.

## What stops or asks first

- **Uncommitted changes refuse it, the files named, and nothing is stashed.** An
  agent may be mid-edit, and the stash stack is shared by every worktree of a
  repository. Both commands take `--no-autostash`, or `rebase.autoStash` or
  `merge.autoStash` in the user's config would stash anyway.
- **It asks first where an agent works there, or where a rebase rewrites pushed
  commits**, each reason a paragraph of one dialog. A merge rewrites nothing, so
  a pushed branch's merge asks nothing. The app does not push.
- **Pushed means a branch of its name on any remote**, a fork's included. The
  upstream does not decide it: a worktree cut from `origin/main` tracks that,
  and a push to a fork may be beside it. Each remote is asked in full, as its
  name may hold a slash that a `refs/remotes/*/<branch>` pattern stops at. A
  failed read counts as pushed: asking costs a click, a rewrite unasked costs
  more. Cost: a branch pushed under another name reads as unpushed.
- **A removal and an update exclude each other.** Remove is off while the app's
  fetch, merge, rebase or Abort runs there, and a removal confirmed in its
  dialog meanwhile does nothing. A removal begun first ends the update silently.
- **A refusal over a switched branch lists the project again first**, so the row
  names the branch its alert does, on a share too, where no event says so.
- **A stop the row had not read is named as one**, not as uncommitted changes,
  which would steer the user to commit mid-rebase. The refusal reads the status,
  which brings the stop's menu.
- **A stopped cherry-pick, revert or `git am` is named the same way**, though
  its menu offers no Abort. A pick of several commits counts until
  `sequencer/todo` goes, as committing one by hand leaves the rest to replay. A
  `git am` writes `rebase-apply` as a rebase does, and `rebase-apply/applying`
  tells them apart.

## How git is run

- **The merge takes `--ff`**, as a `merge.ff=only` in the user's config refuses
  the merge commit a branch with work of its own needs.
- **It takes `--commit --no-squash`** too: with a `branch.<name>.mergeOptions`
  naming either opposite, git exits 0 with the merge unfinished, and the app
  would say it had updated.
- **The rebase takes `--no-update-refs`**, or a `rebase.updateRefs` in the
  user's config would move other branches stacked on the rebased commits, pushed
  ones too, which the question never named. The flag came in git 2.38, under the
  2.39 floor (develop/dependencies.md).
- **The worktree's host reads the branch and the base as it checks**, so neither
  is held against a list the app has yet to read again. The check, the fetch and
  the update are a request each, as the row names the step and only the app
  knows an agent is working.
- **An update ends before git writes once its worktree is no longer listed**,
  and says nothing, as after its project is removed. A merge or rebase git has
  begun runs on, and only its row goes.
- **Ctrl-C on `worktrees update` stops it before git writes**: it is checked
  after the fetch and again before the merge. A merge begun runs on, as git
  cannot be stopped partway cleanly. A stop it leaves still opens the conflict
  tab the setting asks for.
- **A held index lock fails it and says so, never retried**, as the holder may
  be mid-commit. git's words follow the app's, naming the lock file. The app
  looks for `index.lock` in those words or on disk, as git 2.39's merge does not
  name the file.
- **A merge that a held lock left begun is ended with `git merge --quit`**, as
  the next commit would otherwise call the base merged without its changes.
- **A lock met partway through a rebase leaves it stopped**, so git's words are
  shown instead, as no retry can start it afresh.

## A stop on conflicts

- **A conflict stops it and leaves it in progress**; the app never resolves one.
  "Rebasing · 2 conflicts" takes the place of the row's line counts until a
  `--continue` or an Abort ends it. Too crowded for the words, the row keeps the
  warning glyph and the words are its tooltip.
- **The stop is read from the files git leaves**, `rebase-merge`, `rebase-apply`
  or `MERGE_HEAD`, with no git run. Anyone's stopped merge or rebase reads the
  same, a hand-typed `git pull --rebase` included, and gets the same menu.
- **In a repository that keeps refs in reftable they are read through git**, as
  `ORIG_HEAD`, `CHERRY_PICK_HEAD` and `REVERT_HEAD` are no files there. It is
  `show-ref --verify`, as `rev-parse` takes a tag of the same name instead.
- **The watcher counts those three files too**, as `git merge --quit` and
  `git rebase --quit` take them away and move neither `HEAD` nor the index. Any
  other stop or end moves one of the two (watching-and-status-reads.md).
- **A stopped rebase's row shows its short commit, not its branch**, as git
  lists the worktree detached until the rebase ends. The Abort question and the
  conflicts file do name the branch, read from `rebase-merge/head-name`. A
  rebase begun detached writes "detached HEAD" there, so only a `refs/heads/`
  line names a branch.
- **Send Conflicts To writes the conflicted paths and the continue command to
  one file** and pastes a mention of it at the picked agent's prompt, Return
  left to the user, as the pull request and CI pages' handoff does
  (services/send-feedback.md).
- **The paths are read at Send, not taken from the row**, whose status may be a
  poll behind, through `ls-files --unmerged`, which writes no index.
- **An agent is handed `env GIT_EDITOR=true git <method> --continue`**: plain
  `--continue` opens the message's editor, which with no terminal waits for
  ever. `GIT_EDITOR` outranks `core.editor`, and `env` keeps it one line in any
  shell, tcsh's and fish's included. The row and the refusals say the plain
  command, which a person types.
- **A stop on conflicts needs a path left unmerged.** A `commit-msg` or
  `pre-merge-commit` hook rejecting the merge commit leaves `MERGE_HEAD` too.
  There git's failure is shown, with the hook's words, and the row still reads
  Merging, its menu offering Abort.
- **Only a stop from the commits the update began at is its own.** A merge an
  agent began a moment earlier also fails the update, and must not be reported
  as the update's conflicts.

### Send conflicts to the agent

- **The setting is off by default.** A repository's file cannot set it, so it
  asks no trust question.
- **With it on, a stop opens a new tab running the preferred agent**, not the
  worktree's own agent tab, as that agent may be mid-turn. Where the worktree is
  out of view the tab starts there without turning to it.
- **With no agent chosen its switch is greyed and drawn off**, as a switch the
  user cannot turn off must not act. It is off in every project then; one with
  an agent of its own turns it on by its override.
- **Only the switch is greyed, not the row**, so the (i) still opens. A caption
  under it names where to pick an agent, as dimming alone does not say why. The
  disabled switch dims as the settings buttons do, as AppKit's off switch looks
  the same enabled or not.

## Abort

- **Abort asks first while an agent works there**, as the update does: the agent
  may be resolving the very conflicts the abort throws away. Its button is red.
- **The confirm aborts only the merge or rebase it asked about.** The agent may
  have finished it and begun another meanwhile, even of the same kind, and a
  confirm that finds another says nothing was aborted. A stop is known by the
  commits git records for it, a rebase's `orig-head` and `onto` or a merge's
  `MERGE_HEAD`. Not both, as a `rebase -r` writes `MERGE_HEAD` at each merge
  step. A click from a menu one poll stale is held to its label the same way.
- **An abort never lists the conflicts**, as it needs no path and that read can
  fail.

## Reviewed and left as is

- **The merge or rebase has no time limit and no Cancel.** A hook waiting on
  input or a signing prompt that never answers would leave the row spinning.
  Unproven: none has been seen to hang. A rebase of many commits with slow hooks
  can rightly take minutes, so any limit would be a guess.
- **`worktrees update` exits non-zero over a stop whose conflict tab failed to
  open**: the alert is the request's answer, as every alert raised in a
  request's task is (agents/command-line.md). The rebase is still stopped; the
  alert says why no tab opened.
- **Settings search opens Worktrees on its first part, New worktrees**, whose
  rows do not hold Send conflicts. The search finds pages, and each split page,
  Agents and Hooks included, opens its first part. Finding parts is a change to
  the search for all of them.
- **A failed read of the unmerged paths shows git's failure, not a stop.** git's
  words hold its CONFLICT lines and the row still reads the stop, its menu
  offering Abort. A stop with no paths listed would tell an agent to resolve
  nothing.
- **`--ff` also stands over `merge.ff=false`.** A branch with nothing of its own
  that takes in its base gains only an empty merge commit, and honouring the
  setting would read the config before every merge.
